//! What a script plays, as it comes out of the speakers. Needs neither a window nor speakers.

use openwarband_play::{Host, Options, Play, Ticks};
use openwarband_sound::{Clip, Limits};
use openwarband_window::sound::{Clips, Ears, Listening};
use std::path::{Path, PathBuf};

/// Ten milliseconds of a tone, as a file.
fn click(path: &Path) {
    let mut out =
        b"RIFF\0\0\0\x01WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\xbb\0\0\0\x77\x01\0\x02\0\x10\0data"
            .to_vec();
    out.extend(960u32.to_le_bytes());
    out.extend((0..480i32).flat_map(|n| ((n * 1237 % 8000 + 4000) as i16).to_le_bytes()));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, out).unwrap();
}

/// Runs a script for a second, and gives what the ears have heard.
fn listen(name: &str, script: &str, pictures: u64) -> Clip {
    let folder: PathBuf =
        std::env::temp_dir().join(format!("openwarband-{name}-{pictures}-{}", std::process::id()));
    click(&folder.join("a/click.wav"));
    std::fs::write(folder.join("a/main.lua"), script).unwrap();
    let (clips, tape) = (Clips::default(), folder.join("tape.wav"));
    let reader = clips.clone();
    let options = Options {
        folders: vec![folder],
        sounds: Some(Box::new(move |path| reader.load(path).map(|clip| clip.seconds()))),
        ..Options::default()
    };
    let mut play = Play::new(Host::new(options).unwrap());
    let mut ears = Ears::new(&Listening::File(tape.clone()), clips).unwrap();
    let frame = Ticks(Ticks::PER_SECOND / pictures);
    for _ in 0..pictures {
        play.frame(frame);
        ears.hear(&mut play.plugins.world_mut(), frame.seconds()).unwrap();
    }
    assert_eq!(play.plugins.problems(), []);
    ears.finish().unwrap();
    Clip::read("tape", &std::fs::read(tape).unwrap(), &Limits::default()).unwrap()
}

/// When each sound begins, in seconds: after five milliseconds of silence.
fn starts(clip: &Clip) -> Vec<f64> {
    let samples: Vec<i16> = clip.samples().collect();
    let (mut starts, mut silent) = (vec![], usize::MAX);
    for (n, frame) in samples.as_chunks::<2>().0.iter().enumerate() {
        if *frame == [0, 0] {
            silent = silent.saturating_add(1);
            continue;
        }
        if silent > 240 {
            starts.push(n as f64 / f64::from(clip.rate()));
        }
        silent = 0;
    }
    starts
}

#[test]
fn a_landing_is_heard_once_and_with_the_picture_that_shows_it() {
    let script = r#"
        local land = plugin.sound({ "click.wav", "click.wav", "click.wav" })
        plugin.on_step(function(step)
            if step.number == 31 then land:play({ at = { 0, 3, 0 }, pitch = { 0.94, 1.06 } }) end
        end)
    "#;
    for pictures in [15, 60, 144] {
        let starts = starts(&listen("landing", script, pictures));
        assert_eq!(starts.len(), 1, "{starts:?} at {pictures}");
        // The step ends after 31/60 of a second. It is heard from the picture on that comes next.
        let late = starts[0] + 1.0 / pictures as f64 - 31.0 / 60.0;
        assert!((-0.001..=1.0 / pictures as f64 + 0.001).contains(&late), "{late} at {pictures}");
    }
}

#[test]
fn a_sound_on_a_hand_goes_from_one_ear_to_the_other() {
    let script = r#"
        local body = plugin.body({ bones = { { name = "hips" }, { name = "hand" } } })
        plugin.set_view({ x = 0, y = 0, z = 0, yaw = 0, pitch = 0, fov = 1 })
        local hum
        plugin.on_step(function(step)
            local x = -6 + 12 * step.time
            body:pose({ 0, 0, 0, 0, 0, 0, 1, 1, 1, 1,  x, 1, 0, 0, 0, 0, 1, 1, 1, 1 })
            if step.number == 1 then hum = plugin.sound("click.wav"):play({ body = body, bone = "hand", loop = true }) end
            if step.number == 55 then hum:stop(0.01) end
        end)
    "#;
    let clip = listen("hand", script, 60);
    let samples: Vec<i16> = clip.samples().collect();
    // How loud each ear hears a tenth of a second.
    let loud = |from: f64| {
        let part = &samples.as_chunks::<2>().0[(from * 48_000.0) as usize..][..4800];
        [0, 1].map(|ear| part.iter().map(|frame| f64::from(frame[ear]).abs()).sum::<f64>())
    };
    let (first, middle, last) = (loud(0.05), loud(0.45), loud(0.8));
    assert!(first[0] > 2.0 * first[1] && last[1] > 2.0 * last[0], "{first:?} {last:?}");
    assert!(middle[0] > first[0] && middle[1] > last[1], "{middle:?}");
    // Nothing is left after it was stopped.
    assert!(samples[samples.len() - 2000..].iter().all(|sample| *sample == 0));
}
