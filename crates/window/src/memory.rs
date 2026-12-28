//! Where the memory has gone, for whoever finds that it grows.

/// Bytes that this program holds and shares with no other, if the system says so.
#[cfg(windows)]
fn held() -> Option<u64> {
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
fn held() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find_map(|line| line.strip_prefix("RssAnon:"))?;
    let kilobytes: u64 = line.trim().trim_end_matches(" kB").parse().ok()?;
    Some(kilobytes << 10)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn held() -> Option<u64> {
    None
}

/// Prints what each part holds, the largest first, and what is left of the whole.
pub fn print(mut parts: Vec<(String, u64)>) {
    let mb = |bytes: u64| bytes as f64 / f64::from(1 << 20);
    parts.sort_by_key(|(_, bytes)| std::cmp::Reverse(*bytes));
    let known: u64 = parts.iter().map(|(_, bytes)| bytes).sum();
    match held() {
        Some(all) => {
            println!("{:.1} MB of memory", mb(all));
            let what = "everything else: the program, the graphics driver, models and the scene";
            parts.push((what.into(), all.saturating_sub(known)));
        }
        None => println!("{:.1} MB of memory, without the program itself", mb(known)),
    }
    for (what, bytes) in &parts {
        println!("    {:.1} MB {what}", mb(*bytes));
    }
}

#[cfg(test)]
mod tests {
    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn what_is_taken_is_counted() {
        let before = super::held().unwrap();
        let taken = vec![1u8; 64 << 20];
        let after = super::held().unwrap();
        assert!(after - before > 60 << 20, "{before} {after} {}", taken.len());
    }
}
