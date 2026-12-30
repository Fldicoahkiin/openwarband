//! What plugins can hear themselves do.

#[allow(dead_code)]
mod support;

use glam::DVec3;
use openwarband_play::{Host, Options, Play, SoundEvent, Ticks, Whence};
use std::{collections::HashSet, path::Path};
use support::{Folder, no_problems, steps, texts};

/// Every file takes half a second, except for one that is broken.
fn play(folder: &Folder) -> Play {
    for name in ["1.ogg", "2.ogg", "3.ogg"] {
        folder.write(&format!("a/sounds/{name}"), name);
    }
    let read = |path: &Path| match std::fs::read_to_string(path) {
        Ok(text) if text == "broken" => Err("it is damaged".to_owned()),
        Ok(_) => Ok(0.5),
        Err(error) => Err(error.to_string()),
    };
    let options = Options { sounds: Some(Box::new(read)), ..folder.options() };
    Play::new(Host::new(options).unwrap())
}

fn heard(play: &mut Play) -> Vec<SoundEvent> {
    play.plugins.world_mut().take_sounds()
}

/// Files and pitches of the voices that started.
fn started(events: &[SoundEvent]) -> Vec<(String, f32)> {
    let start = |event: &SoundEvent| match event {
        SoundEvent::Start { file, pitch, .. } => {
            Some((file.file_name().unwrap().to_str().unwrap().to_owned(), *pitch))
        }
        _ => None,
    };
    events.iter().filter_map(start).collect()
}

#[test]
fn a_sound_starts_once_with_what_the_script_says() {
    let folder = Folder::new("sound-once");
    folder.write(
        "a/main.lua",
        r#"
        local land = plugin.sound("sounds/1.ogg")
        plugin.on_step(function(step)
            if step.number == 2 then land:play({ at = { 1, 2, 3 }, volume = 0.5, pitch = 1.5, near = 4, far = 30 }) end
        end)
        "#,
    );
    let mut play = play(&folder);
    steps(&mut play, 1);
    assert_eq!(heard(&mut play), []);
    steps(&mut play, 1);
    no_problems(&mut play);
    let events = heard(&mut play);
    let [SoundEvent::Start { file, whence, volume, pitch, looped, near, far, .. }] = &events[..]
    else {
        panic!("{events:?}")
    };
    assert!(file.ends_with("a/sounds/1.ogg"));
    assert_eq!(*whence, Whence::At(DVec3::new(1.0, 2.0, 3.0)));
    assert_eq!((*volume, *pitch, *looped, *near, *far), (0.5, 1.5, false, 4.0, 30.0));
    steps(&mut play, 60);
    assert_eq!(heard(&mut play), []);
}

/// Plays in every step and in every frame.
const BUSY: &str = r#"
    local any = plugin.sound({ "sounds/1.ogg", "sounds/2.ogg", "sounds/3.ogg" })
    plugin.on_step(function() any:play({ pitch = { 0.9, 1.1 } }) end)
    plugin.on_frame(function() any:play({ volume = 0 }) end)
"#;

/// What the steps of [`BUSY`] picked in one second.
fn picked(frame: Ticks) -> Vec<(String, f32)> {
    let folder = Folder::new(&format!("sound-chance-{}", frame.0));
    folder.write("a/main.lua", BUSY);
    let mut play = play(&folder);
    let mut events = vec![];
    while play.clock().steps() < 60 {
        play.frame(frame);
        events.extend(heard(&mut play));
    }
    no_problems(&mut play);
    events.retain(|event| matches!(event, SoundEvent::Start { volume: 1.0, .. }));
    let mut list = started(&events);
    // The last frame may have brought more than one step.
    list.truncate(60);
    list
}

#[test]
fn chance_is_the_same_at_any_number_of_pictures() {
    let slow = picked(Ticks(Ticks::PER_SECOND / 15));
    assert_eq!(slow, picked(Ticks(Ticks::PER_SECOND / 144)));
    let files: HashSet<_> = slow.iter().map(|(file, _)| file).collect();
    assert_eq!((slow.len(), files.len()), (60, 3));
    assert!(slow.iter().all(|(_, pitch)| (0.9..=1.1).contains(pitch)));
}

#[test]
fn the_same_seed_picks_the_same_sound() {
    let folder = Folder::new("sound-seed");
    folder.write(
        "a/main.lua",
        r#"
        local any = plugin.sound({ "sounds/1.ogg", "sounds/2.ogg", "sounds/3.ogg" })
        for seed = 1, 20 do any:play({ seed = seed, pitch = { 1, 2 } }) end
        any:play()
        for seed = 1, 20 do any:play({ seed = seed, pitch = { 1, 2 } }) end
        "#,
    );
    let mut play = play(&folder);
    no_problems(&mut play);
    let list = started(&heard(&mut play));
    assert_eq!(list[..20], list[21..]);
    assert!(list[..20].iter().any(|one| one != &list[0]));
}

#[test]
fn a_voice_can_follow_a_bone_change_and_stop() {
    let folder = Folder::new("sound-voice");
    folder.write(
        "a/main.lua",
        r#"
        local body = plugin.body({ bones = { { name = "hips" }, { name = "hand" } } })
        local hum = plugin.sound("sounds/1.ogg")
        local voice
        plugin.on_step(function(step)
            local n = step.number
            body:pose({ 0, 0, 1, 0, 0, 0, 1, 1, 1, 1,  n, 0, 1, 0, 0, 0, 1, 1, 1, 1 })
            if n == 1 then voice = hum:play({ body = body, bone = "hand", loop = true }) end
            if n == 3 then voice:set({ volume = 0.2 }) end
            if n == 100 then voice:stop(0.5) end
            if n == 101 then voice:set({ volume = 1 }) voice:stop() end
        end)
        "#,
    );
    let mut play = play(&folder);
    steps(&mut play, 2);
    // Half a step later, the picture lies between two steps.
    play.frame(Ticks(Ticks::STEP.0 / 2 * 3));
    let place = play.plugins.world().carried_sounds().next().unwrap().1;
    assert_eq!(place, DVec3::new(2.5, 0.0, 1.0));
    steps(&mut play, 100);
    no_problems(&mut play);
    let events = heard(&mut play);
    let [SoundEvent::Start { voice, looped: true, .. }, change, stop] = &events[..] else {
        panic!("{events:?}")
    };
    let (voice, seconds) = (*voice, 0.5);
    let volume = Some(0.2);
    assert_eq!(*change, SoundEvent::Change { voice, whence: None, volume, pitch: None });
    assert_eq!(*stop, SoundEvent::Stop { voice, seconds });
    assert_eq!(play.plugins.world().carried_sounds().count(), 0);
}

#[test]
fn a_voice_that_has_ended_takes_no_orders() {
    let folder = Folder::new("sound-ended");
    folder.write(
        "a/main.lua",
        r#"
        -- Half a second, twice as fast.
        local voice = plugin.sound("sounds/1.ogg"):play({ pitch = 2 })
        plugin.on_step(function(step)
            if step.number == 14 or step.number == 17 then voice:move(step.number, 0, 0) end
        end)
        "#,
    );
    let mut play = play(&folder);
    steps(&mut play, 30);
    no_problems(&mut play);
    let events = heard(&mut play);
    assert!(
        matches!(
            events[..],
            [SoundEvent::Start { .. }, SoundEvent::Change { whence: Some(Whence::At(at)), .. }]
                if at.x == 14.0
        ),
        "{events:?}"
    );
}

#[test]
fn loops_stop_with_the_plugin_that_started_them() {
    let folder = Folder::new("sound-reload");
    folder.write("a/main.lua", r#"plugin.sound("sounds/1.ogg"):play({ loop = true })"#);
    let mut play = play(&folder);
    let first = heard(&mut play);
    play.plugins.reload("a");
    play.frame(Ticks::STEP);
    let events = heard(&mut play);
    let [SoundEvent::Start { voice: old, .. }] = first[..] else { panic!("{first:?}") };
    assert!(
        events.iter().any(|e| matches!(e, SoundEvent::Stop { voice, .. } if *voice == old)),
        "{events:?}"
    );
    assert_eq!(started(&events).len(), 1);
}

#[test]
fn mistakes_name_what_is_wrong() {
    let folder = Folder::new("sound-mistakes");
    folder.write("a/sounds/bad.ogg", "broken").write(
        "a/main.lua",
        r#"
        local good = plugin.sound("sounds/1.ogg")
        local body = plugin.body({ bones = { { name = "hips" } } })
        local tries = {
            function() plugin.sound("sounds/bad.ogg") end,
            function() plugin.sound("sounds/none.ogg") end,
            function() plugin.sound("../secret.ogg") end,
            function() plugin.sound({}) end,
            function() good:play({ volum = 1 }) end,
            function() good:play({ volume = 11 }) end,
            function() good:play({ pitch = { 2, 1 } }) end,
            function() good:play({ at = { 1, 2 } }) end,
            function() good:play({ body = body, bone = "hand" }) end,
            function() good:play({ body = body }) end,
            function() for _ = 1, 1001 do good:play() end end,
        }
        for _, try in ipairs(tries) do plugin.log(tostring(select(2, pcall(try)))) end
        "#,
    );
    let mut play = play(&folder);
    no_problems(&mut play);
    let log = support::log(&mut play);
    let wanted = [
        "sounds/bad.ogg: it is damaged",
        "sounds/none.ogg is not in the folder",
        "is outside the folder",
        "there have to be 1 to 64",
        "options.volum means nothing here; there are at, body, bone, far, loop, near, pitch, seed, volume",
        "it goes from 0 to 10",
        "options.pitch has to be a number above 0 or two of them, the smaller one first",
        "options.at has to be three numbers",
        "the body has no bone the text \"hand\"",
        "options.body and options.bone go together",
        "1000 sounds play already",
    ];
    assert_eq!(log.len(), wanted.len(), "{log:#?}");
    for (line, wanted) in log.iter().zip(wanted) {
        assert!(line.contains(wanted), "{line}\n{wanted}");
    }
    assert_eq!(texts(&play.plugins.problems()), "");
}
