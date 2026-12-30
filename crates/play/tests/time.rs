//! Only the time that a plugin works counts against it. Computers stand still for many reasons, and
//! none of them is a reason to stop a plugin.

#[allow(dead_code)]
mod support;

use openwarband_play::{Host, Options, Play, Status, Ticks};
use std::{
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use support::{Folder, deep, log, status, steps};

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

#[test]
fn a_plugin_goes_on_after_the_computer_stood_still_in_the_middle_of_it() {
    let _alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
    deep(|| {
        let folder = Folder::new("stood-still");
        folder.write("worker/still.glb", "");
        folder.write(
            "worker/main.lua",
            "plugin.on_step(function(step)
    if step.number == 4 then plugin.body('still.glb') end
    plugin.log(step.number)
end)",
        );
        // In the middle of the call, the thread does nothing for four times as long as it may work.
        let still: openwarband_play::Models = Box::new(|_| {
            std::thread::sleep(Duration::from_secs(2));
            Ok(vec![("hips".into(), glam::Vec3::ZERO)])
        });
        let step_limit = Duration::from_millis(500);
        let options = Options { step_limit, models: Some(still), ..folder.options() };
        let mut play = Play::new(Host::new(options).unwrap());
        steps(&mut play, 5);
        let problems = play.plugins.problems();
        assert!(problems.is_empty(), "{}", problems[0]);
        assert_eq!(log(&mut play), ["1", "2", "3", "4", "5"]);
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
        play.plugins.spent();
        steps(&mut play, 1);
        assert!(play.plugins.problems()[0].what.contains("took too long"));
        // Not on the wall: that depends on how many others want the processors.
        let worked = play.plugins.spent().iter().map(|spent| spent.worked).max().unwrap();
        assert!(worked < Duration::from_secs(1), "{worked:?}");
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
