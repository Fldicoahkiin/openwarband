//! Stops scripts that do not come back.
//!
//! A thread looks at how long the thread with the scripts has been working. When a call takes too
//! long, it sets a hook in LuaJIT that runs before the next instruction and raises an error. LuaJIT
//! allows that from another thread, and `openwarband-luajit` is built so that compiled loops look for the
//! hook too.

use super::processor::ThreadClock;
use mlua::ffi;
use std::{
    ffi::CStr,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread::JoinHandle,
    time::Duration,
};

/// How often the thread looks at the clock. Only this goes by the clock on the wall.
const EVERY: Duration = Duration::from_millis(20);

struct Shared {
    state: usize,
    /// Counts the beginnings and the ends of calls, so it is odd while one runs.
    calls: AtomicU64,
    /// Nanoseconds that this call may work.
    limit: AtomicU64,
    /// Held while the hook is set or taken away.
    fired: Mutex<bool>,
    end: AtomicBool,
}

pub struct Watchdog {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

pub const LATE: &CStr = c"took too long";

/// Chunks of the engine are named like this. They finish by themselves.
const ENGINE: &[u8] = b"=engine";

unsafe extern "C-unwind" fn stop(state: *mut ffi::lua_State, at: *mut ffi::lua_Debug) {
    // SAFETY: LuaJIT calls this with its own state and record, between two instructions.
    unsafe {
        if ffi::lua_getinfo(state, c"S".as_ptr(), at) != 0
            && !(*at).source.is_null()
            && CStr::from_ptr((*at).source).to_bytes().starts_with(ENGINE)
        {
            return;
        }
        ffi::luaL_where(state, 0);
        ffi::lua_pushstring(state, LATE.as_ptr());
        ffi::lua_concat(state, 2);
        ffi::lua_error(state);
    }
}

impl Watchdog {
    /// `state` has to outlive the watchdog, and to be used only in the thread that calls this.
    pub fn new(state: *mut ffi::lua_State) -> Self {
        let shared = Arc::new(Shared {
            state: state as usize,
            calls: AtomicU64::new(0),
            limit: AtomicU64::new(0),
            fired: Mutex::new(false),
            end: AtomicBool::new(false),
        });
        let watched = shared.clone();
        let clock = ThreadClock::here().expect("a clock for this thread");
        let look = move || {
            // The call that was seen last, and what the clock said then.
            let (mut seen, mut begin) = (0, Duration::ZERO);
            while !watched.end.load(Ordering::Acquire) {
                std::thread::park_timeout(EVERY);
                let mut fired = watched.fired.lock().unwrap_or_else(PoisonError::into_inner);
                let call = watched.calls.load(Ordering::Acquire);
                if call.is_multiple_of(2) || *fired {
                    continue;
                }
                let Some(now) = clock.time() else { continue };
                if call != seen {
                    (seen, begin) = (call, now);
                    continue;
                }
                let limit = Duration::from_nanos(watched.limit.load(Ordering::Acquire));
                if now.saturating_sub(begin) > limit {
                    // SAFETY: the state lives, and `lua_sethook` may be called while it runs.
                    unsafe {
                        ffi::lua_sethook(watched.state as _, Some(stop), ffi::LUA_MASKCOUNT, 1);
                    }
                    *fired = true;
                }
            }
        };
        let thread =
            std::thread::Builder::new().name("openwarband script watchdog".into()).spawn(look);
        Self { shared, thread: Some(thread.expect("a thread for the watchdog")) }
    }

    /// Runs something that calls plugins, and says whether it had to be stopped. It has to be if it has
    /// worked for longer than `limit`, however long that took on the wall.
    pub fn watch<T>(&self, limit: Duration, run: impl FnOnce() -> T) -> (T, bool) {
        let shared = &self.shared;
        shared.limit.store(limit.as_nanos() as u64, Ordering::Release);
        shared.calls.fetch_add(1, Ordering::AcqRel);
        let result = run();
        let mut fired = shared.fired.lock().unwrap_or_else(PoisonError::into_inner);
        shared.calls.fetch_add(1, Ordering::AcqRel);
        let late = std::mem::take(&mut *fired);
        if late {
            // SAFETY: as above, and nothing runs now.
            unsafe { ffi::lua_sethook(shared.state as _, None, 0, 0) };
        }
        (result, late)
    }

    /// Whether the call that is running has been told to stop.
    pub fn late(&self) -> bool {
        *self.shared.fired.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        self.shared.end.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            thread.thread().unpark();
            // It only ends early by a panic, which has been printed.
            let _ = thread.join();
        }
    }
}
