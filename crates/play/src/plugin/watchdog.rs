//! Stops scripts that do not come back.
//!
//! A thread looks at the clock. When a call takes too long, it sets a hook in LuaJIT that runs
//! before the next instruction and raises an error. LuaJIT allows that from another thread, and
//! `wse3-luajit` is built so that compiled loops look for the hook too.

use mlua::ffi;
use std::{
    ffi::CStr,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// How often the thread looks at the clock.
const EVERY: Duration = Duration::from_millis(20);

struct Shared {
    state: usize,
    start: Instant,
    /// Nanoseconds since `start`, or 0 while nothing is watched.
    deadline: AtomicU64,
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
    /// `state` has to outlive the watchdog.
    pub fn new(state: *mut ffi::lua_State) -> Self {
        let shared = Arc::new(Shared {
            state: state as usize,
            start: Instant::now(),
            deadline: AtomicU64::new(0),
            fired: Mutex::new(false),
            end: AtomicBool::new(false),
        });
        let watched = shared.clone();
        let look = move || {
            while !watched.end.load(Ordering::Acquire) {
                std::thread::park_timeout(EVERY);
                let mut fired = watched.fired.lock().unwrap_or_else(PoisonError::into_inner);
                let deadline = watched.deadline.load(Ordering::Acquire);
                if deadline != 0 && !*fired && watched.start.elapsed().as_nanos() as u64 > deadline
                {
                    // SAFETY: the state lives, and `lua_sethook` may be called while it runs.
                    unsafe {
                        ffi::lua_sethook(watched.state as _, Some(stop), ffi::LUA_MASKCOUNT, 1);
                    }
                    *fired = true;
                }
            }
        };
        let thread = std::thread::Builder::new().name("wse3 script watchdog".into()).spawn(look);
        Self { shared, thread: Some(thread.expect("a thread for the watchdog")) }
    }

    /// Runs something that calls plugins, and says whether it had to be stopped.
    pub fn watch<T>(&self, limit: Duration, run: impl FnOnce() -> T) -> (T, bool) {
        let shared = &self.shared;
        let deadline = shared.start.elapsed() + limit;
        shared.deadline.store(deadline.as_nanos() as u64, Ordering::Release);
        let result = run();
        let mut fired = shared.fired.lock().unwrap_or_else(PoisonError::into_inner);
        shared.deadline.store(0, Ordering::Release);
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
