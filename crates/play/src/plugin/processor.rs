//! How long a thread has been working.
//!
//! The clock on the wall goes on while a computer sleeps, while the disk is read for memory that was
//! put there, and while other programs have the processors. None of that is the fault of a script. This
//! clock only counts while the thread itself runs.

use std::time::Duration;

/// The time that the processors have spent on one thread, readable from any other one.
pub struct ThreadClock(system::Thread);

impl ThreadClock {
    /// The clock of the thread that asks.
    pub fn here() -> Option<Self> {
        system::Thread::here().map(Self)
    }

    /// It moves on in steps of up to 16 ms.
    pub fn time(&self) -> Option<Duration> {
        self.0.time()
    }
}

#[cfg(windows)]
mod system {
    use std::time::Duration;
    use windows::Win32::{
        Foundation::{CloseHandle, DUPLICATE_SAME_ACCESS, DuplicateHandle, FILETIME, HANDLE},
        System::Threading::{GetCurrentProcess, GetCurrentThread, GetThreadTimes},
    };

    /// A handle of its own, which is closed at the end.
    pub struct Thread(HANDLE);

    // SAFETY: a handle can be used in every thread of the process.
    unsafe impl Send for Thread {}
    // SAFETY: as above, and reading the times changes nothing.
    unsafe impl Sync for Thread {}

    impl Thread {
        pub fn here() -> Option<Self> {
            let mut handle = HANDLE::default();
            // SAFETY: `GetCurrentThread` stands for whichever thread uses it, so the others need a real
            // handle. `handle` is valid for the call.
            unsafe {
                let process = GetCurrentProcess();
                let same = DUPLICATE_SAME_ACCESS;
                DuplicateHandle(process, GetCurrentThread(), process, &mut handle, 0, false, same)
            }
            .ok()?;
            Some(Self(handle))
        }

        pub fn time(&self) -> Option<Duration> {
            let [mut start, mut end, mut system, mut own] = [FILETIME::default(); 4];
            // SAFETY: the handle is open, and every place is valid for the call.
            unsafe { GetThreadTimes(self.0, &mut start, &mut end, &mut system, &mut own) }.ok()?;
            let ticks = |time: FILETIME| {
                u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)
            };
            Some(Duration::from_nanos((ticks(system) + ticks(own)) * 100))
        }
    }

    impl Drop for Thread {
        fn drop(&mut self) {
            // SAFETY: it was opened in `here`, and nobody has it any more.
            let closed = unsafe { CloseHandle(self.0) };
            debug_assert!(closed.is_ok(), "{closed:?}");
        }
    }
}

#[cfg(target_vendor = "apple")]
mod system {
    use std::{mem::MaybeUninit, time::Duration};

    pub struct Thread(libc::mach_port_t);

    impl Thread {
        pub fn here() -> Option<Self> {
            // SAFETY: the port belongs to the running thread, which outlives whoever asks for its time.
            Some(Self(unsafe { libc::pthread_mach_thread_np(libc::pthread_self()) }))
        }

        pub fn time(&self) -> Option<Duration> {
            let mut info = MaybeUninit::<libc::thread_basic_info>::uninit();
            let mut count = libc::THREAD_BASIC_INFO_COUNT;
            // SAFETY: there is room for as many words as `count` says.
            let info = unsafe {
                let place = info.as_mut_ptr().cast();
                let flavor = libc::THREAD_BASIC_INFO as libc::thread_flavor_t;
                if libc::thread_info(self.0, flavor, place, &mut count) != libc::KERN_SUCCESS {
                    return None;
                }
                info.assume_init()
            };
            let time = |time: libc::time_value_t| {
                Duration::new(time.seconds as u64, time.microseconds as u32 * 1000)
            };
            Some(time(info.user_time) + time(info.system_time))
        }
    }
}

#[cfg(all(unix, not(target_vendor = "apple")))]
mod system {
    use std::{mem::MaybeUninit, time::Duration};

    pub struct Thread(libc::clockid_t);

    impl Thread {
        pub fn here() -> Option<Self> {
            let mut clock = 0;
            // SAFETY: the running thread exists, and `clock` is valid for the call.
            let failed = unsafe { libc::pthread_getcpuclockid(libc::pthread_self(), &mut clock) };
            (failed == 0).then_some(Self(clock))
        }

        pub fn time(&self) -> Option<Duration> {
            let mut time = MaybeUninit::<libc::timespec>::uninit();
            // SAFETY: `time` is valid for the call, and filled if it says so.
            let time = unsafe {
                if libc::clock_gettime(self.0, time.as_mut_ptr()) != 0 {
                    return None;
                }
                time.assume_init()
            };
            Some(Duration::new(time.tv_sec as u64, time.tv_nsec as u32))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::Arc, time::Instant};

    const MOST: Duration = Duration::from_secs(60);

    #[test]
    fn it_stands_still_while_the_thread_does_nothing() {
        let clock = ThreadClock::here().unwrap();
        let start = clock.time().unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert!(clock.time().unwrap() - start < Duration::from_millis(50));
        let begin = Instant::now();
        while clock.time().unwrap() - start < Duration::from_millis(100) {
            assert!(begin.elapsed() < MOST, "it stands still while the thread works");
        }
    }

    #[test]
    fn it_can_be_read_from_another_thread_while_this_one_works() {
        let clock = Arc::new(ThreadClock::here().unwrap());
        let other = clock.clone();
        let reader = std::thread::spawn(move || {
            let (start, begin) = (other.time().unwrap(), Instant::now());
            while other.time().unwrap() - start < Duration::from_millis(100) {
                assert!(begin.elapsed() < MOST, "it stands still while the thread works");
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        while !reader.is_finished() {
            std::hint::spin_loop();
        }
        reader.join().unwrap();
    }
}
