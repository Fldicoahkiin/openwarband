//! Only the time that a plugin works counts against it. Computers stand still for many reasons, and
//! none of them is a reason to stop a plugin.

#[allow(dead_code)]
mod support;

use std::{
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use support::{Folder, deep, log, status, steps};
use wse3_play::{Host, Options, Play, Status, Ticks};

/// These tests fill the processors or measure time, so they run one after the other.
static ALONE: Mutex<()> = Mutex::new(());

/// Works as long in every step as the first steps have found out, and writes how long that took on the
/// wall.
fn worker(seconds: f64) -> String {
    format!(
        "local count = 1000000
plugin.on_step(function(step)
    local start, x = plugin.stopwatch(), 0
    for i = 1, count do x = (x * 3 + i) % 1000003 end
    local took = plugin.stopwatch() - start
    if step.number <= 3 then count = math.ceil(count * {seconds} / took) end
    plugin.log(took)
end)"
    )
}

/// A game with this plugin after three steps. The folder has to stay as long as the game.
fn play(name: &str, main: &str, step_limit: Duration) -> (Folder, Play) {
    let folder = Folder::new(name);
    folder.write("worker/main.lua", main);
    let options = Options { step_limit, ..folder.options() };
    let mut play = Play::new(Host::new(options).unwrap());
    steps(&mut play, 3);
    log(&mut play);
    (folder, play)
}

/// Seconds on the wall of the last step.
fn took(play: &mut Play) -> f64 {
    log(play).last().expect("it writes in every step").parse().unwrap()
}

#[cfg(windows)]
mod stand {
    use std::time::Duration;
    use windows::Win32::System::Threading::{
        GetCurrentThreadId, OpenThread, ResumeThread, SuspendThread, THREAD_SUSPEND_RESUME,
    };

    pub struct Thread(u32);

    impl Thread {
        pub fn here() -> Self {
            // SAFETY: it only asks for a number.
            Self(unsafe { GetCurrentThreadId() })
        }

        /// The thread does nothing for this long.
        pub fn stand_still(&self, time: Duration) {
            // SAFETY: the thread runs a test that waits for this one, and nothing here needs a lock that
            // it could hold meanwhile.
            unsafe {
                let thread = OpenThread(THREAD_SUSPEND_RESUME, false, self.0).unwrap();
                assert_ne!(SuspendThread(thread), u32::MAX);
                std::thread::sleep(time);
                assert_ne!(ResumeThread(thread), u32::MAX);
            }
        }
    }
}

#[cfg(unix)]
mod stand {
    use std::{
        sync::atomic::{AtomicU64, Ordering},
        time::Duration,
    };

    static NANOSECONDS: AtomicU64 = AtomicU64::new(0);

    pub struct Thread(libc::pthread_t);

    // SAFETY: the number of a thread can be used everywhere.
    unsafe impl Send for Thread {}

    extern "C" fn sleep(_: libc::c_int) {
        let time = Duration::from_nanos(NANOSECONDS.load(Ordering::Relaxed));
        let time =
            libc::timespec { tv_sec: time.as_secs() as _, tv_nsec: time.subsec_nanos() as _ };
        // SAFETY: this is allowed in the middle of anything.
        unsafe { libc::nanosleep(&time, std::ptr::null_mut()) };
    }

    impl Thread {
        pub fn here() -> Self {
            // SAFETY: it only asks for a number.
            Self(unsafe { libc::pthread_self() })
        }

        /// The thread does nothing for this long.
        pub fn stand_still(&self, time: Duration) {
            NANOSECONDS.store(time.as_nanos() as u64, Ordering::Relaxed);
            // SAFETY: the thread runs a test that waits for this one, and `sleep` only sleeps.
            unsafe {
                libc::signal(libc::SIGUSR1, sleep as *const () as libc::sighandler_t);
                assert_eq!(libc::pthread_kill(self.0, libc::SIGUSR1), 0);
            }
            std::thread::sleep(time);
        }
    }
}

#[test]
fn a_plugin_goes_on_after_the_computer_stood_still_in_the_middle_of_it() {
    let _alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
    deep(|| {
        let (_folder, mut play) = play("stood-still", &worker(0.3), Duration::from_secs(1));
        let begin = Instant::now();
        // Until it has been in the middle of the script, and not beside it.
        loop {
            let thread = stand::Thread::here();
            let other = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(100));
                thread.stand_still(Duration::from_secs(2));
            });
            steps(&mut play, 1);
            other.join().unwrap();
            let problems = play.plugins.problems();
            assert!(problems.is_empty(), "{}", problems[0]);
            if took(&mut play) > 2.0 {
                break;
            }
            assert!(begin.elapsed() < Duration::from_secs(60), "it never met the script");
        }
        steps(&mut play, 1);
        assert_eq!(status(&play.plugins, "worker"), &Status::Running);
    });
}

/// Keeps all processors busy with many times as many threads until it is dropped.
struct Crowd(std::sync::Arc<AtomicBool>, Vec<std::thread::JoinHandle<()>>);

impl Crowd {
    fn new(each: usize) -> Self {
        let end = std::sync::Arc::new(AtomicBool::new(false));
        let count = each * std::thread::available_parallelism().map_or(4, |n| n.get());
        let spin = || {
            let end = end.clone();
            std::thread::spawn(move || {
                while !end.load(Ordering::Relaxed) {
                    std::hint::spin_loop();
                }
            })
        };
        Self(end.clone(), (0..count).map(|_| spin()).collect())
    }
}

impl Drop for Crowd {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
        self.1.drain(..).for_each(|thread| thread.join().unwrap());
    }
}

#[test]
fn a_plugin_goes_on_while_other_programs_have_all_processors() {
    let _alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
    deep(|| {
        let (_folder, mut play) = play("crowded", &worker(0.06), Duration::from_millis(500));
        let _crowd = Crowd::new(16);
        steps(&mut play, 8);
        let problems = play.plugins.problems();
        assert!(problems.is_empty(), "{}", problems[0]);
        println!("seconds on the wall: {:?}", log(&mut play));
    });
}

#[test]
fn a_loop_without_an_end_is_broken_off_while_other_programs_have_all_processors() {
    let _alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
    deep(|| {
        let main = "plugin.on_step(function(step) while step.number == 4 do end end)";
        let (_folder, mut play) = play("crowded-loop", main, Duration::from_millis(100));
        let _crowd = Crowd::new(2);
        let start = Instant::now();
        steps(&mut play, 1);
        assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
        assert!(play.plugins.problems()[0].what.contains("took too long"));
    });
}

#[test]
fn a_single_step_that_takes_too_long_is_broken_off_and_the_next_one_runs() {
    let _alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
    deep(|| {
        // Twice in a row, and once more after eleven seconds.
        let main = "plugin.on_step(function(step)
    local n = step.number
    while n == 4 or n == 5 or n == 670 do end
    plugin.log(n)
end)";
        let (_folder, mut play) = play("late-once", main, Duration::from_millis(50));
        steps(&mut play, 3);
        assert_eq!(log(&mut play), ["6"]);
        steps(&mut play, 664);
        assert_eq!(status(&play.plugins, "worker"), &Status::Running);
        let problems = play.plugins.problems();
        assert_eq!(problems.len(), 3, "{problems:?}");
        for problem in &problems {
            assert!(problem.to_string().contains("goes on with the next step"), "{problem}");
        }
    });
}

#[test]
fn a_plugin_that_always_takes_too_long_is_stopped_and_can_be_started_again() {
    let _alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
    deep(|| {
        let main = "plugin.log('begins')\nplugin.on_step(function() while true do end end)";
        let (_folder, mut play) = play("late-always", main, Duration::from_millis(50));
        let stopped = |play: &Play| matches!(status(&play.plugins, "worker"), Status::Stopped(_));
        assert!(stopped(&play));
        let problems = play.plugins.problems();
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(problems[2].to_string().contains("is stopped, because this has happened 3 times"));
        assert_eq!(play.plugins.restart_stopped(), 1);
        assert_eq!(log(&mut play), ["begins"]);
        assert!(!stopped(&play));
        steps(&mut play, 3);
        assert!(stopped(&play));
    });
}

#[test]
fn an_hour_of_sleep_is_a_moment_for_plugins() {
    let _alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
    deep(|| {
        let main = "plugin.on_step(function() plugin.log('step') end)
plugin.on_frame(function(frame) plugin.log(frame.length < 0.2) end)";
        let (_folder, mut play) = play("slept", main, Duration::from_millis(500));
        let due = play.frame(Ticks::from_seconds(3600.0));
        assert_eq!(due.steps, 6);
        assert_eq!(log(&mut play), ["step", "step", "step", "step", "step", "step", "true"]);
    });
}
