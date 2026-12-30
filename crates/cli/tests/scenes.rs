//! Scene files against what the running game says about the same scenes.
//!
//! `OPENWARBAND_REFERENCE` names a folder that a player makes with their own game. `props` in it holds the
//! place of every prop and entry point, read with the operations of the module system. `ground` in it
//! holds the heights of generated grounds, measured the same way.

mod support;

use glam::Vec2;
use openwarband::ground::Heights;
use openwarband_assets::{Error, ObjectKind};
use std::path::PathBuf;

struct Placed {
    /// Position of the object in its file, or number of the entry point.
    number: usize,
    name: String,
    position: [f32; 3],
    axes: [f32; 9],
}

fn reference() -> PathBuf {
    std::env::var_os("OPENWARBAND_REFERENCE")
        .expect("OPENWARBAND_REFERENCE names the reference folder")
        .into()
}

/// Lines of one kind from the game's list of a scene.
fn placed(scene: &str, kind: &str) -> Vec<Placed> {
    let path = reference().join(format!("props/props_{scene}.txt"));
    let text = std::fs::read_to_string(&path).expect("a list of the scene's props");
    let line = |line: &str| {
        let mut words = line.split_whitespace();
        words.next().filter(|&w| w == kind)?;
        let number = words.next()?.parse().ok()?;
        let name = if kind == "PROP" { words.next()?.into() } else { String::new() };
        let numbers: Vec<f32> = words.map_while(|w| w.parse().ok()).collect();
        let (position, axes) = numbers.split_first_chunk()?;
        Some(Placed { number, name, position: *position, axes: *axes.first_chunk()? })
    };
    text.trim_start_matches('\u{feff}').lines().filter_map(line).collect()
}

fn gap<const N: usize>(a: &[f32], b: [f32; N]) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
}

/// Compares a scene's file with the game, and returns how many props and entries it compared.
fn compare(scene: &str) -> [usize; 2] {
    let library = support::library();
    let file = library.scene_file(scene).unwrap();
    let props = placed(scene, "PROP");
    let count = file.objects.iter().filter(|o| o.kind == ObjectKind::Prop).count();
    assert_eq!(props.len(), count, "props in {scene}");
    let mut worst = (0f32, 0f32);
    for prop in &props {
        // The game numbers props by their position in the file.
        let object = &file.objects[prop.number];
        assert_eq!((object.kind, &object.name), (ObjectKind::Prop, &prop.name));
        worst.0 = worst.0.max(gap(&object.position, prop.position));
        worst.1 = worst.1.max(gap(object.axes.as_flattened(), prop.axes));
    }
    let entries = file.objects.iter().filter(|o| o.kind == ObjectKind::Entry);
    let games = placed(scene, "ENTRY");
    let mut compared = 0;
    for object in entries {
        let entry = games.iter().find(|e| e.number == object.entry as usize).unwrap();
        worst.0 = worst.0.max(gap(&object.position, entry.position));
        worst.1 = worst.1.max(gap(object.axes.as_flattened(), entry.axes));
        compared += 1;
    }
    println!("{scene}: {} props, {compared} entries, {worst:?}", props.len());
    // The list has four decimals for places and five for directions.
    assert!(worst.0 < 0.0001 && worst.1 < 0.00001, "{worst:?}");
    [props.len(), compared]
}

#[test]
#[ignore = "needs OPENWARBAND_GAME and OPENWARBAND_REFERENCE"]
fn objects_of_the_arena_are_where_the_game_has_them() {
    assert_eq!(compare("scn_town_1_arena"), [43, 47]);
}

#[test]
#[ignore = "needs OPENWARBAND_GAME and OPENWARBAND_REFERENCE"]
fn objects_of_the_battlefield_are_where_the_game_has_them() {
    assert_eq!(compare("scn_quick_battle_scene_1"), [122, 14]);
}

#[test]
#[ignore = "needs OPENWARBAND_GAME and OPENWARBAND_REFERENCE"]
fn objects_of_the_village_are_where_the_game_has_them() {
    assert_eq!(compare("scn_village_1"), [210, 18]);
}

#[test]
#[ignore = "needs OPENWARBAND_GAME and OPENWARBAND_REFERENCE"]
fn objects_of_the_tavern_are_where_the_game_has_them() {
    assert_eq!(compare("scn_town_1_tavern"), [108, 11]);
}

#[test]
#[ignore = "needs OPENWARBAND_GAME and OPENWARBAND_REFERENCE"]
fn objects_of_the_castle_are_where_the_game_has_them() {
    assert_eq!(compare("scn_castle_1_interior"), [20, 20]);
}

/// The game puts entry points that a scene does not have on the ground. Returns how many of them there
/// are, and by how many metres the ground here is off at worst.
fn ground(scene: &str) -> (usize, f32) {
    let file = support::library().scene_file(scene).unwrap();
    let heights = Heights::read(&reference().join("ground"), scene).unwrap().unwrap();
    let own = |number| {
        file.objects.iter().any(|o| o.kind == ObjectKind::Entry && o.entry as usize == number)
    };
    let gaps = placed(scene, "ENTRY").into_iter().filter(|entry| !own(entry.number)).map(|entry| {
        let [x, y, z] = entry.position;
        (heights.at(Vec2::new(x, y)) - z).abs()
    });
    let gaps: Vec<_> = gaps.collect();
    let worst = gaps.iter().copied().fold(0.0, f32::max);
    println!("{scene}: {} entry points, {worst} m", gaps.len());
    (gaps.len(), worst)
}

#[test]
#[ignore = "needs OPENWARBAND_GAME and OPENWARBAND_REFERENCE"]
fn the_ground_is_as_high_as_in_the_game() {
    let [arena, field] = ["scn_town_1_arena", "scn_quick_battle_scene_1"].map(ground);
    assert_eq!([arena.0, field.0], [17, 50]);
    assert!(arena.1 < 0.001 && field.1 < 0.001, "{arena:?} {field:?}");
}

/// Here the two parts of the reference disagree with each other: some corners of the measured ground
/// are lower than entry points right above them, and some squares are folded the other way.
#[test]
#[ignore = "needs OPENWARBAND_GAME and OPENWARBAND_REFERENCE"]
fn the_ground_of_the_village_is_within_seven_centimetres() {
    let (count, worst) = ground("scn_village_1");
    assert_eq!(count, 46);
    assert!(worst < 0.07, "{worst}");
}

#[test]
#[ignore = "needs OPENWARBAND_GAME"]
fn every_scene_file_can_be_read_to_its_end() {
    let library = support::library();
    let read = |name: &str| library.scene_file(name);
    let (files, failures): (Vec<_>, Vec<_>) =
        library.scenes.iter().map(|scene| read(&scene.name)).partition(Result::is_ok);
    let errors: Vec<_> = failures.into_iter().filter_map(Result::err).collect();
    let (absent, damaged): (Vec<_>, Vec<_>) =
        errors.iter().partition(|e| matches!(e, Error::Missing { .. }));
    println!("{} read, {} without a file", files.len(), absent.len());
    assert!(damaged.is_empty(), "{damaged:?}");
    assert_eq!([files.len(), absent.len()], [535, 19]);
}
