//! Numbers in the files of plugins that are tried out while the game runs.

#[allow(dead_code)]
mod support;

use glam::{DVec3, Vec3};
use openwarband_effects::Eye;
use openwarband_play::{Choice, Host, Options, Play, Wearer};
use support::{Folder, no_problems, steps};

const DUST: &str = r#"return {
	takes = { drop = { from = 0, to = 100, start = 8 } }, -- metres
	{ particles = "dust", count = { by = "drop", { 0, 5 }, { 40, 60 } }, throw = "ring", speed = { 2, 5.5 }, life = 0.4, size = 0.3 },
	{ particles = "dust", count = 3, life = 60 / 100, size = 0.1 }, -- the rest
}"#;

const SKIN: &str = "//! charge = 0, 0 .. 1   how far it is wound up | 蓄力到什么程度
//! ember = 1.0, 0.5, 0.1
fn surface(p: Point) -> Surface { var s = p.material; s.emission = ember * charge; return s; }
";

const MAIN: &str = r#"
    local side = { 0, 0, 0,  0, 0, 1,  1, 1, 1,   1, 0, 0,  0, 0, 1,  1, 1, 1,   0, 1, 0,  0, 0, 1,  1, 1, 1 }
    local body = plugin.body({ bones = { { name = "root" } }, parts = { { corners = side } } })
    body:set_surface("skin")
    plugin.effect("fx/dust")
    plugin.on_step(function(step)
        body:set("charge", 0.5)
        if step.number == 3 then plugin.effect("fx/dust", { at = { 0, 0, 0 }, drop = 40, seed = 7 }) end
    end)
"#;

fn folder(name: &str) -> Folder {
    let folder = Folder::new(name);
    folder.write("a/fx/dust.lua", DUST).write("a/skin.wgsl", SKIN).write("a/main.lua", MAIN);
    folder
}

const EYE: Eye =
    Eye { place: DVec3::new(0.0, -5.0, 2.0), right: Vec3::X, up: Vec3::Z, forward: Vec3::Y };

/// Every bit of the particles, and the numbers of the surface.
fn seen(play: &Play) -> (Vec<u32>, Vec<[f32; 4]>) {
    let world = play.plugins.world();
    let corners = world.effects(&EYE).into_iter().flat_map(|batch| batch.corners);
    let (id, _) = world.bodies().next().unwrap();
    let numbers = world.worn(Wearer::Body(id))[0].numbers(play.clock().steps(), 1.0);
    (corners.flat_map(|corner| corner.position.map(f32::to_bits)).collect(), numbers)
}

fn number(value: f64) -> Choice {
    Choice::Number(value)
}

#[test]
fn numbers_have_names_limits_and_a_place() {
    let folder = folder("tuned-names");
    let host = folder.host();
    let found = host.numbers("a");
    let told: Vec<_> = found.iter().map(|n| (&*n.name, n.value, n.limits, n.line)).collect();
    let wanted = [
        ("fx/dust.takes.drop.start", 8.0, [0.0, 100.0], 2),
        ("fx/dust.dust.count@0", 5.0, [0.0, 2000.0], 3),
        ("fx/dust.dust.count@40", 60.0, [0.0, 2000.0], 3),
        ("fx/dust.dust.speed[1]", 2.0, [0.0, 200.0], 3),
        ("fx/dust.dust.speed[2]", 5.5, [0.0, 200.0], 3),
        ("fx/dust.dust.life", 0.4, [0.02, 60.0], 3),
        ("fx/dust.dust.size", 0.3, [0.0, 50.0], 3),
        ("fx/dust.dust2.count", 3.0, [0.0, 2000.0], 4),
        ("fx/dust.dust2.life", 0.6, [0.02, 60.0], 4),
        ("fx/dust.dust2.size", 0.1, [0.0, 50.0], 4),
        ("skin.charge", 0.0, [0.0, 1.0], 1),
        ("skin.ember[1]", 1.0, [0.0, 1.0], 2),
        ("skin.ember[2]", 0.5, [0.0, 1.0], 2),
        ("skin.ember[3]", 0.1, [0.0, 1.0], 2),
    ];
    assert_eq!(told, wanted);
    let charge = &found[10];
    assert_eq!((&*charge.file, &*charge.text.zh), ("skin.wgsl", "蓄力到什么程度"));
}

/// Plays ten steps, with these numbers tried before the first.
fn tried(folder: &Folder, numbers: &[(&str, f64)]) -> Play {
    let mut play = folder.play();
    play.record();
    for (name, value) in numbers {
        play.set("a", name, number(*value)).unwrap();
    }
    steps(&mut play, 10);
    no_problems(&mut play);
    play
}

#[test]
fn a_number_that_is_tried_works_as_if_it_were_in_the_file() {
    let (first, second) = (folder("tuned-tried"), folder("tuned-written"));
    let plain = seen(&tried(&first, &[]));
    let numbers =
        [("fx/dust.dust.speed[2]", 3.5), ("skin.ember[2]", 0.25), ("fx/dust.dust2.life", 1.0)];
    let play = tried(&first, &numbers);
    let dust = DUST.replace("5.5", "3.5").replace("60 / 100", "1");
    second.write("a/fx/dust.lua", &dust).write("a/skin.wgsl", &SKIN.replace("0.5,", "0.25,"));
    let written = seen(&tried(&second, &[]));
    assert!(seen(&play) == written && written.0 != plain.0 && written.1 != plain.1);

    // A recording knows what was tried.
    let recording = play.recording().unwrap();
    let mut again = first.play();
    again.replay(&recording);
    steps(&mut again, 10);
    assert!(seen(&again) == written);
    // So does another game that starts with these values.
    let values = Some(play.plugins.settings().clone());
    let host = Host::new(Options { values, ..first.options() }).unwrap();
    let mut other = Play::new(host);
    steps(&mut other, 10);
    assert!(seen(&other) == written);
}

#[test]
fn what_cannot_be_is_refused_and_changes_nothing() {
    let folder = folder("tuned-refused");
    let mut host = folder.host();
    let before = host.numbers("a");
    for (name, value, wanted) in [
        ("fx/dust.dust.sped", number(1.0), "no setting and no number named fx/dust.dust.sped"),
        ("skin.charge", Choice::Text("much".into()), "skin.charge is a number"),
        ("fx/dust.dust.speed[1]", number(9.0), "speed goes from 9 to 5.5"),
    ] {
        let told = host.change("a", name, value).unwrap_err().to_string();
        assert!(told.contains(wanted), "{name}: {told}");
    }
    assert_eq!(host.numbers("a"), before);
    // Beyond the limits, the nearest counts. The number of the file is no change.
    assert_eq!(host.change("a", "skin.charge", number(7.0)).unwrap(), number(1.0));
    assert_eq!(host.settings()["a"].len(), 1);
    host.change("a", "skin.charge", number(0.0)).unwrap();
    assert_eq!(host.settings()["a"].len(), 0);
}

#[test]
fn numbers_go_back_into_the_files_with_everything_around_them() {
    let folder = folder("tuned-written-back");
    let mut host = folder.host();
    for (name, value) in
        [("fx/dust.dust2.life", 0.75), ("fx/dust.dust.count@40", 80.0), ("skin.ember[3]", 0.05)]
    {
        host.change("a", name, number(value)).unwrap();
    }
    let written = host.write_numbers("a").unwrap();
    assert_eq!(
        written.into_iter().collect::<Vec<_>>(),
        [("fx/dust.lua".to_owned(), 2), ("skin.wgsl".to_owned(), 1)]
    );
    let read = |path: &str| std::fs::read_to_string(folder.0.join(path)).unwrap();
    assert_eq!(read("a/fx/dust.lua"), DUST.replace("60 / 100", "0.75").replace("60 }", "80 }"));
    assert_eq!(read("a/skin.wgsl"), SKIN.replace("0.1\n", "0.05\n"));
    let now = host.numbers("a");
    assert!(now.iter().all(|number| number.value == number.written));
    assert_eq!(host.settings()["a"].len(), 0);
    assert!(host.problems().is_empty());
}

#[test]
fn a_file_that_is_saved_keeps_what_is_tried() {
    let folder = folder("tuned-saved");
    let mut host = folder.host();
    host.change("a", "fx/dust.dust.size", number(0.9)).unwrap();
    let path = folder.0.join("a/fx/dust.lua");
    std::fs::write(&path, DUST.replace("count = 3", "count = 4")).unwrap();
    let file = std::fs::File::options().write(true).open(&path).unwrap();
    file.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(10)).unwrap();
    host.refresh();
    let numbers = host.numbers("a");
    let of = |name: &str| numbers.iter().find(|n| n.name == name).map(|n| (n.value, n.written));
    assert_eq!(of("fx/dust.dust.size"), Some((0.9, 0.3)));
    assert_eq!(of("fx/dust.dust2.count"), Some((4.0, 4.0)));
}
