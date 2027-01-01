//! Where the memory has gone, for whoever finds that it grows.

use openwarband_words::{Words, say};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    sync::atomic::{AtomicI64, Ordering},
};

/// Bytes that the program has asked for and not given back, those of Lua included.
static HELD: AtomicI64 = AtomicI64::new(0);

/// The allocator of the system, which is told how much it holds.
struct Counting;

#[global_allocator]
static COUNTING: Counting = Counting;

fn note(bytes: i64) {
    HELD.fetch_add(bytes, Ordering::Relaxed);
}

// SAFETY: everything is passed on as it came.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note(layout.size() as i64);
        // SAFETY: as above.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        note(layout.size() as i64);
        // SAFETY: as above.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, place: *mut u8, layout: Layout) {
        note(-(layout.size() as i64));
        // SAFETY: as above.
        unsafe { System.dealloc(place, layout) }
    }

    unsafe fn realloc(&self, place: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        note(size as i64 - layout.size() as i64);
        // SAFETY: as above.
        unsafe { System.realloc(place, layout, size) }
    }
}

/// Bytes that this program holds and shares with no other, if the system says so.
#[cfg(windows)]
fn whole() -> Option<u64> {
    use windows::Win32::System::{
        ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX},
        Threading::GetCurrentProcess,
    };
    let mut counters = PROCESS_MEMORY_COUNTERS_EX::default();
    let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    // SAFETY: the longer structure begins like the one that is asked for, and `size` says which it is.
    unsafe { GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut counters).cast(), size) }.ok()?;
    Some(counters.PrivateUsage as u64)
}

#[cfg(target_os = "linux")]
fn whole() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find_map(|line| line.strip_prefix("RssAnon:"))?;
    let kilobytes: u64 = line.trim().trim_end_matches(" kB").parse().ok()?;
    Some(kilobytes << 10)
}

#[cfg(target_os = "macos")]
fn whole() -> Option<u64> {
    let mut usage = std::mem::MaybeUninit::<libc::rusage_info_v0>::zeroed();
    // SAFETY: the flavor says which structure stands there, and it has room for all of it.
    let failed = unsafe {
        libc::proc_pid_rusage(libc::getpid(), libc::RUSAGE_INFO_V0, usage.as_mut_ptr().cast())
    };
    // SAFETY: every number is fine in it, and it began with zeros.
    (failed == 0).then(|| unsafe { usage.assume_init() }.ri_phys_footprint)
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn whole() -> Option<u64> {
    None
}

fn mb(bytes: u64) -> f64 {
    bytes as f64 / f64::from(1 << 20)
}

fn engine() -> u64 {
    HELD.load(Ordering::Relaxed).max(0) as u64
}

/// Megabytes that the program holds, as the system counts them where it does.
pub fn megabytes() -> f64 {
    mb(whole().unwrap_or_else(engine))
}

/// The whole, what the program has asked for, and what of that is Lua, in one line. `when` begins it.
pub fn line(when: Words, lua: u64) -> Words {
    let (engine, lua) = (mb(engine() - lua.min(engine())), mb(lua));
    let line = say!(
        "{when}: Lua {lua:.1} MB, engine {engine:.1} MB",
        "{when}：Lua {lua:.1} MB，引擎 {engine:.1} MB",
        when = when
    );
    match whole().map(mb) {
        Some(all) => {
            let rest = all - lua - engine;
            say!(
                "{line}, graphics driver and system {rest:.1} MB, together {all:.1} MB",
                "{line}，显卡驱动和系统 {rest:.1} MB，一共 {all:.1} MB",
                line = line
            )
        }
        None => line,
    }
}

/// Prints what each part of it holds, the largest first. `lua` has been told already.
pub fn print(lua: u64, mut parts: Vec<(Words, u64)>) {
    println!("{}", line(say!("memory", "内存"), lua));
    let known: u64 = parts.iter().map(|(_, bytes)| bytes).sum();
    let rest = engine().saturating_sub(lua + known);
    let what = say!(
        "the engine: models, the scene and what stops people in it",
        "引擎：模型、场景和挡人的形状"
    );
    parts.push((what, rest));
    parts.sort_by_key(|(_, bytes)| std::cmp::Reverse(*bytes));
    for (what, bytes) in &parts {
        println!("    {:.1} MB {what}", mb(*bytes));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_is_taken_is_counted() {
        let before = super::engine();
        let taken = vec![1u8; 64 << 20];
        let after = super::engine();
        // Other tests take and give back meanwhile, but not as much.
        assert!(after - before > 60 << 20, "{before} {after} {}", taken.len());
        if let Some(whole) = super::whole() {
            assert!(whole > 64 << 20, "{whole}");
        }
    }
}
