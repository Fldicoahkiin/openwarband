//! The action mod runs in the engine as it is, and does the same whatever the number of pictures.
//!
//! `OPENWARBAND_MOD` names its folder. None of its files is changed or kept.

#[allow(dead_code)]
mod support;

use glam::DVec3;
use openwarband_play::{Change, Choice, Event, Hand, Host, Key, Options, Play, Recording, Ticks};
use std::{collections::BTreeMap, path::PathBuf, time::Duration};
use support::{Folder, copy, deep, log, texts};

fn folder(name: &str) -> Folder {
    let source = std::env::var_os("OPENWARBAND_MOD")
        .expect("OPENWARBAND_MOD names the folder of the action mod");
    let source = PathBuf::from(source);
    let folder = Folder::new(name);
    let plugin = folder.0.join("action_mod");
    for part in ["core", "show", "tests", "tools"] {
        copy(&source.join(part), &plugin.join(part));
    }
    copy(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/action_mod"), &plugin);
    folder
}

fn play(folder: &Folder, settings: &[(&str, Choice)]) -> Play {
    // The settings are there before the plugin loads.
    let path = folder.0.join("settings.json");
    let values: BTreeMap<_, _> = settings.iter().cloned().collect();
    let text = serde_json::to_string(&BTreeMap::from([("action_mod", values)])).unwrap();
    std::fs::write(&path, text).unwrap();
    let load_limit = Duration::from_secs(120);
    let options = Options { settings: Some(path), load_limit, ..folder.options() };
    let mut host = Host::new(options).unwrap();
    let problems = host.problems();
    assert!(problems.is_empty(), "{}", texts(&problems));
    Play::new(host)
}

fn text(value: &str) -> Choice {
    Choice::Text(value.into())
}

/// What the plugin says it wants pressed, and for how many steps.
fn script(play: &mut Play) -> (Recording, u64) {
    let mut recording = Recording::default();
    let mut steps = 0;
    for line in log(play) {
        let words: Vec<&str> = line.split('\t').collect();
        match words[0] {
            "event" => {
                let first = Ticks::of_step(words[1].parse::<u64>().unwrap() + 1);
                let time = Ticks(first.0 + Ticks::from_seconds(words[2].parse().unwrap()).0);
                let change = if words[4] == "true" { Change::Down } else { Change::Up };
                let (key, hand) = (Key::named(words[3]).unwrap(), Hand::Player);
                recording.events.push(Event { time, key, change, hand });
            }
            "steps" => {
                steps = words[1].parse().unwrap();
                println!("{} plays, {steps} steps", words[2]);
            }
            _ => println!("{line}"),
        }
    }
    recording.events.sort_by_key(|e| e.time);
    println!("{} events", recording.events.len());
    (recording, steps)
}

/// A number for all numbers that were handed over in each step.
fn bones(play: &mut Play, frames: &mut dyn FnMut() -> Ticks, steps: u64) -> Vec<u64> {
    play.plugins.world_mut().poses = Some(vec![]);
    let mut sums = vec![];
    while play.clock().steps() < steps {
        play.frame(frames());
        let poses = std::mem::take(play.plugins.world_mut().poses.as_mut().unwrap());
        for pose in poses {
            // The square is a body as well.
            if pose.values.len() == 10 {
                continue;
            }
            let mut sum = 0xcbf2_9ce4_8422_2325u64;
            for value in &pose.values {
                sum = (sum ^ value.to_bits()).wrapping_mul(0x0100_0000_01b3);
            }
            if pose.step <= steps {
                sums.push(sum);
            }
        }
    }
    let problems = play.plugins.problems();
    assert!(problems.is_empty(), "{}", texts(&problems[..problems.len().min(3)]));
    sums
}

/// Frames between 1 and 180 ms, in no order. Above 100 ms the engine skips time.
fn uneven() -> impl FnMut() -> Ticks {
    let mut state = 1u64;
    move || {
        state =
            state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        let share = (state >> 40) as f64 / (1u64 << 24) as f64;
        let long = share.powi(3) * 0.179 + 0.001;
        Ticks::from_seconds(long)
    }
}

fn every_step_is_the_same(mode: &'static [(&'static str, &'static str)]) {
    deep(move || {
        let folder = folder(&format!("mod-{}", mode.iter().map(|(_, v)| *v).collect::<String>()));
        let settings: Vec<_> = mode.iter().map(|(k, v)| (*k, text(v))).collect();
        let run = |frames: &mut dyn FnMut() -> Ticks| {
            let mut play = play(&folder, &settings);
            let (recording, steps) = script(&mut play);
            play.input = recording.input();
            bones(&mut play, frames, steps)
        };
        let of = |rate: u64| move || Ticks(Ticks::PER_SECOND / rate);
        let sixty = run(&mut of(60));
        assert!(sixty.len() > 800);
        let different: std::collections::BTreeSet<_> = sixty.iter().collect();
        println!("{} poses, {} of them different", sixty.len(), different.len());
        assert!(different.len() * 2 > sixty.len());
        for (name, frames) in [
            ("15", &mut of(15) as &mut dyn FnMut() -> Ticks),
            ("144", &mut of(144)),
            ("uneven", &mut uneven()),
        ] {
            let other = run(frames);
            let first = sixty.iter().zip(&other).position(|(a, b)| a != b);
            assert_eq!((first, other.len()), (None, sixty.len()), "{name} frames a second");
        }
    });
}

#[test]
#[ignore = "needs OPENWARBAND_MOD"]
fn the_presses_of_its_tests_give_the_same_bones_at_any_number_of_pictures() {
    every_step_is_the_same(&[("mode", "tests")]);
}

#[test]
#[ignore = "needs OPENWARBAND_MOD"]
fn sessions_on_its_square_give_the_same_bones_at_any_number_of_pictures() {
    every_step_is_the_same(&[("mode", "square"), ("session", "move")]);
    every_step_is_the_same(&[("mode", "square"), ("session", "fight")]);
    every_step_is_the_same(&[("mode", "square"), ("session", "power")]);
}

#[test]
#[ignore = "needs OPENWARBAND_MOD"]
fn a_recording_plays_again_as_it_was() {
    deep(|| {
        let folder = folder("mod-recording");
        let settings = [("mode", text("square")), ("session", text("move"))];
        let mut first = play(&folder, &settings);
        let (recording, _) = script(&mut first);
        first.input = recording.input();
        first.record();
        let mut frames = uneven();
        let bones_before = bones(&mut first, &mut frames, 400);
        let path = folder.0.join("recording.json");
        first.recording().unwrap().write(&path).unwrap();

        let read = Recording::read(&path).unwrap();
        let mut again = play(&folder, &settings);
        again.input = read.input();
        let mut frames = read.frames.iter().copied();
        let mut next = || frames.next().expect("as many frames as before");
        assert_eq!(bones(&mut again, &mut next, 400), bones_before);
    });
}

fn middle(mut times: Vec<Duration>) -> (f64, f64) {
    times.sort();
    let at = |share: f64| times[((times.len() - 1) as f64 * share) as usize].as_secs_f64() * 1e3;
    (at(0.5), at(0.99))
}

#[test]
#[ignore = "needs OPENWARBAND_MOD, a release build and a quiet machine"]
fn how_long_it_takes() {
    deep(|| {
        let folder = folder("mod-timing");
        println!("milliseconds: middle, 99 of 100");
        for bodies in [1.0, 40.0] {
            for round in 0..3 {
                let mut play =
                    play(&folder, &[("mode", text("hero")), ("bodies", Choice::Number(bodies))]);
                let (mut steps, mut pictures) = (vec![], vec![]);
                for i in 0..3000 {
                    play.frame(Ticks::STEP);
                    if i < 600 {
                        continue;
                    }
                    steps.push(play.plugins.plugins().next().unwrap().step_time);
                    let world = play.plugins.world();
                    let start = std::time::Instant::now();
                    let mut sum = 0.0;
                    for (_, body) in world.bodies() {
                        for joint in body.joints(play.clock().steps(), 0.37) {
                            sum += joint.translation.x;
                        }
                    }
                    pictures.push(start.elapsed());
                    assert!(sum.is_finite());
                }
                let (step, picture) = (middle(steps), middle(pictures));
                println!(
                    "{bodies} bodies, round {round}: step {:.4} {:.4}, bones of a picture {:.4} {:.4}",
                    step.0, step.1, picture.0, picture.1
                );
                let problems = play.plugins.problems();
                assert!(problems.is_empty(), "{}", texts(&problems[..1]));
            }
        }
        for round in 0..3 {
            let mut play = play(&folder, &[("mode", text("questions"))]);
            let mut steps = vec![];
            for i in 0..1200 {
                play.frame(Ticks::STEP);
                if i >= 600 {
                    steps.push(play.plugins.plugins().next().unwrap().step_time);
                }
            }
            // The same number of questions without Lua.
            let world = play.plugins.world();
            let mut alone = vec![];
            let mut state = 1u64;
            let mut chance = || {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                (state >> 11) as f64 / (1u64 << 53) as f64
            };
            for _ in 0..600 {
                let start = std::time::Instant::now();
                for _ in 0..40 {
                    let place = DVec3::new(chance() * 44.0 - 22.0, chance() * 44.0 - 22.0, 1.0);
                    let (y, x) = (chance() * std::f64::consts::TAU).sin_cos();
                    let way = DVec3::new(x, y, 0.0);
                    let z = world.scene.ground(place, 3.0).map_or(0.0, |g| g.height);
                    std::hint::black_box(world.scene.ground(place + way * 0.3, 3.0));
                    let foot = place.with_z(z + 0.5);
                    std::hint::black_box(world.scene.sweep(foot, 0.35, 1.3, way * 0.83));
                    let foot = place.with_z(z + 1.4);
                    let back = way * -5.0 + DVec3::Z * 1.2;
                    std::hint::black_box(world.scene.sweep(foot, 0.2, 0.4, back));
                    let far = (way + DVec3::Z * 0.1).normalize() * 60.0;
                    std::hint::black_box(world.scene.ray(place.with_z(z + 1.6), far));
                }
                alone.push(start.elapsed());
            }
            drop(world);
            let alone = middle(alone);
            println!("200 questions without Lua, round {round}: {:.4} {:.4}", alone.0, alone.1);
            let (step, words) = (middle(steps), log(&mut play).join(", "));
            println!("200 questions, round {round}: {:.4} {:.4} ({words})", step.0, step.1);
        }
        for session in ["move", "fight", "power"] {
            let mut play = play(&folder, &[("mode", text("square")), ("session", text(session))]);
            let (recording, count) = script(&mut play);
            play.input = recording.input();
            let (mut steps, mut frames) = (vec![], vec![]);
            while play.clock().steps() < count {
                let start = std::time::Instant::now();
                play.frame(Ticks::STEP);
                let step = play.plugins.plugins().next().unwrap().step_time;
                steps.push(step);
                frames.push(start.elapsed().saturating_sub(step));
            }
            let (step, frame) = (middle(steps), middle(frames));
            println!(
                "square, {session}: step {:.4} {:.4}, on_frame {:.4} {:.4}",
                step.0, step.1, frame.0, frame.1
            );
        }
    });
}
