//! Effects as plugins use them.

#[allow(dead_code)]
mod support;

use glam::{DVec3, Vec3};
use openwarband_effects::{Batch, BatchKind, Eye};
use openwarband_play::{Host, Options, Play, SoundEvent, Ticks, Whence};
use std::{path::Path, time::SystemTime};
use support::{Folder, no_problems, steps, texts};

const HIT: &str = r#"return {
    takes = { drop = { from = 0, to = 250, start = 8 } },
    { mark = "crack", radius = 1, when = { drop = { 8, 250 } } },
    { particles = "dust", count = { by = "drop", { 0, 0 }, { 40, 40 } }, throw = "ring", speed = 5, drag = 9, life = 0.4, size = 0.3 },
    { particles = "grit", count = 20, speed = { 2, 5 }, gravity = 16, bounce = 0.3, life = 0.9, size = 0.02 },
    { sound = { "1.ogg", "2.ogg" }, volume = { by = "drop", { 0, 0 }, { 40, 1 } }, pitch = { 0.9, 1.1 } },
}"#;

/// Sounds take half a second, unless they are broken.
fn play(folder: &Folder) -> Play {
    folder.write("a/1.ogg", "1").write("a/2.ogg", "2");
    let read = |path: &Path| match std::fs::read_to_string(path) {
        Ok(text) if text == "broken" => Err("it is damaged".to_owned()),
        Ok(_) => Ok(0.5),
        Err(error) => Err(error.to_string()),
    };
    let options = Options { sounds: Some(Box::new(read)), ..folder.options() };
    Play::new(Host::new(options).unwrap())
}

const EYE: Eye =
    Eye { place: DVec3::new(0.0, -5.0, 2.0), right: Vec3::X, up: Vec3::Z, forward: Vec3::Y };

fn drawn(play: &mut Play) -> Vec<Batch> {
    play.plugins.world_mut().effects(&EYE)
}

/// A floor, and an effect in the second step.
const LAND: &str = r#"
    plugin.scene.add_shape({ -20, -20, 0,  20, -20, 0,  20, 20, 0,  -20, -20, 0,  20, 20, 0,  -20, 20, 0 }, "stone")
    plugin.effect("hit")
    plugin.on_step(function(step)
        if step.number == 2 then plugin.effect("hit", { at = { 1, 2, 0 }, drop = 40, seed = 7 }) end
    end)
"#;

#[test]
fn an_effect_is_seen_and_heard_with_the_step_that_starts_it() {
    let folder = Folder::new("effect-once");
    folder.write("a/hit.lua", HIT).write("a/main.lua", LAND);
    let mut play = play(&folder);
    steps(&mut play, 1);
    assert_eq!(drawn(&mut play).len(), 0);
    assert_eq!(play.plugins.world_mut().take_sounds(), []);
    steps(&mut play, 1);
    no_problems(&mut play);
    let events = play.plugins.world_mut().take_sounds();
    let [SoundEvent::Start { file, whence, volume, pitch, looped, .. }] = &events[..] else {
        panic!("{events:?}")
    };
    assert!(file.ends_with("a/1.ogg") || file.ends_with("a/2.ogg"));
    assert_eq!(*whence, Whence::At(DVec3::new(1.0, 2.0, 0.0)));
    assert_eq!((*volume, *looped), (1.0, false));
    assert!((0.9..1.1).contains(pitch));
    let kinds: Vec<_> = drawn(&mut play).iter().map(|batch| batch.kind).collect();
    use BatchKind::{Mark, Mix};
    assert_eq!(kinds, [Mark, Mark, Mix, Mix]);
    steps(&mut play, 60);
    assert_eq!(play.plugins.world_mut().take_sounds(), []);
    // Only the cracks are left.
    assert_eq!(drawn(&mut play).len(), 2);
}

/// Every bit of what is drawn at each third of a second.
fn thirds(pictures: u64) -> Vec<Vec<u32>> {
    let folder = Folder::new(&format!("effect-rate-{pictures}"));
    folder.write("a/hit.lua", HIT).write("a/main.lua", LAND);
    let mut play = play(&folder);
    let mut out = vec![];
    for n in 1..=pictures {
        play.frame(Ticks(Ticks::PER_SECOND / pictures));
        if n * 3 % pictures == 0 {
            let corners = drawn(&mut play).into_iter().flat_map(|batch| batch.corners);
            out.push(corners.flat_map(|c| c.position.map(f32::to_bits)).collect());
        }
    }
    no_problems(&mut play);
    out
}

#[test]
fn an_effect_is_the_same_at_any_number_of_pictures() {
    let first = thirds(60);
    assert!(first[0].len() > 1000 && first[0] != first[1]);
    assert_eq!(first, thirds(15));
    assert_eq!(first, thirds(144));
}

#[test]
fn a_lasting_effect_follows_its_handle() {
    let folder = Folder::new("effect-lasting");
    folder
        .write(
            "a/hum.lua",
            r#"return {
                takes = { charge = { from = 0, to = 1 } },
                { sound = "1.ogg", loop = true, volume = { by = "charge", { 0, 0.1 }, { 1, 0.9 } } },
            }"#,
        )
        .write(
            "a/main.lua",
            r#"
            local hum
            plugin.on_step(function(step)
                if step.number == 1 then hum = plugin.effect("hum.lua", { at = { 0, 0, 0 } }) end
                if step.number == 3 then hum:set("charge", 1) hum:move(1, 2, 3) end
                if step.number == 5 then hum:stop() end
                if step.number == 9 then hum:set("charge", 0) hum:move(0, 0, 0) hum:stop() end
            end)
            "#,
        );
    let mut play = play(&folder);
    let mut events = vec![];
    for _ in 0..10 {
        steps(&mut play, 1);
        events.push(play.plugins.world_mut().take_sounds());
    }
    no_problems(&mut play);
    let [SoundEvent::Start { voice, volume, looped: true, .. }] = events[0][..] else {
        panic!("{events:?}")
    };
    assert!((volume - 0.1).abs() < 1e-6);
    let whence = Some(Whence::At(DVec3::new(1.0, 2.0, 3.0)));
    let change = SoundEvent::Change { voice, whence, volume: Some(0.9), pitch: Some(1.0) };
    assert_eq!(events[3], [change]);
    assert!(matches!(events[5][..], [SoundEvent::Stop { voice: which, .. }] if which == voice));
    assert!([1, 2, 4, 6, 7, 8, 9].iter().all(|n| events[*n].is_empty()));
}

#[test]
fn a_mistake_in_a_call_says_what_was_meant() {
    let cases = [
        (r#"plugin.effect("hit", { at = { 0, 0, 0 }, dorp = 4 })"#, "Did you mean `drop`?"),
        (r#"plugin.effect("hit", { drop = 4 })"#, "options.at is missing"),
        (r#"plugin.effect("hit", { at = { 0, 0 } })"#, "options.at has to be three numbers"),
        (r#"plugin.effect("hit", { at = { 0, 0, 0 }, drop = 0 / 0 })"#, "options.drop has to be"),
        (r#"plugin.effect("hot")"#, "hot.lua is not in the folder of the plugin"),
        (r#"plugin.effect("../b/hit")"#, "outside the folder of the plugin"),
        (r#"plugin.effect("bad")"#, "bad.lua:2: 3.ogg is not in the folder of the plugin"),
        (r#"plugin.effect("hit", { at = { 0, 0, 0 } }):set("height", 3)"#, "no value `height`"),
    ];
    for (n, (call, message)) in cases.into_iter().enumerate() {
        let folder = Folder::new(&format!("effect-mistake-{n}"));
        folder.write("a/hit.lua", HIT).write("a/main.lua", call);
        folder.write("a/bad.lua", "return {\n{ sound = \"3.ogg\" } }");
        let mut play = play(&folder);
        let problems = texts(&play.plugins.problems());
        assert!(problems.contains(message) && problems.contains("a/main.lua:1"), "{problems}");
    }
}

/// Saves a file a second later than the last time, whatever the clock of the disk can tell apart.
fn save(folder: &Folder, path: &str, text: &str, second: u64) {
    folder.write(path, text);
    let time = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000 + second);
    let file = std::fs::File::options().write(true).open(folder.0.join(path)).unwrap();
    file.set_modified(time).unwrap();
}

#[test]
fn a_file_that_is_saved_counts_from_the_next_time_on() {
    let folder = Folder::new("effect-saved");
    let one = |count: u32| {
        format!("return {{\n{{ particles = \"dust\", life = 9, size = 1,\ncount = {count} }} }}")
    };
    folder.write(
        "a/main.lua",
        r#"plugin.on_step(function() plugin.effect("one", { at = { 0, 0, 0 }, seed = 1 }) end)"#,
    );
    save(&folder, "a/one.lua", &one(1), 1);
    let mut play = play(&folder);
    let puffs = |play: &mut Play| {
        play.plugins.refresh();
        let before: usize = drawn(play).iter().map(|batch| batch.corners.len() / 6).sum();
        steps(play, 1);
        drawn(play).iter().map(|batch| batch.corners.len() / 6).sum::<usize>() - before
    };
    assert_eq!(puffs(&mut play), 1);
    save(&folder, "a/one.lua", &one(3), 2);
    assert_eq!(puffs(&mut play), 3);
    no_problems(&mut play);

    save(&folder, "a/one.lua", &one(3).replace("count", "cuont"), 3);
    assert_eq!(puffs(&mut play), 3);
    let problems = play.plugins.problems();
    assert_eq!((problems.len(), problems[0].line), (1, Some(3)), "{}", texts(&problems));
    assert_eq!(problems[0].file.as_deref(), Some("a/one.lua"));
    assert!(problems[0].what.contains("Did you mean `count`?"));
    // Once is enough.
    assert_eq!(puffs(&mut play), 3);
    no_problems(&mut play);

    save(&folder, "a/one.lua", &one(5), 4);
    assert_eq!(puffs(&mut play), 5);
    no_problems(&mut play);
}

#[test]
fn effects_go_with_their_plugin() {
    let folder = Folder::new("effect-gone");
    folder.write("a/hit.lua", HIT).write("a/main.lua", LAND);
    let mut play = play(&folder);
    steps(&mut play, 5);
    assert_eq!(drawn(&mut play).len(), 4);
    play.plugins.reload("a");
    no_problems(&mut play);
    assert_eq!(drawn(&mut play).len(), 0);
}
