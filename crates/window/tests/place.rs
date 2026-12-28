//! Shapes from the files of the game.
//!
//! `WSE3_GAME` names the folder of the game. `WSE3_REFERENCE` has heights in `ground` and, in
//! `props/props_<scene>.txt`, what the running game answers when it is asked for its entry points.

use glam::{DVec3, Vec3};
use std::path::PathBuf;
use wse3_assets::Library;
use wse3_play::Scene;
use wse3_window::place::{Shapes, Wanted};

fn folder(name: &str) -> PathBuf {
    std::env::var_os(name).unwrap_or_else(|| panic!("{name} names a folder")).into()
}

fn wanted(scene: &str) -> Wanted {
    Wanted {
        game: folder("WSE3_GAME"),
        module: "Native".into(),
        scene: scene.into(),
        grounds: Some(folder("WSE3_REFERENCE").join("ground")),
    }
}

fn solid(shapes: &Shapes) -> Scene {
    let mut scene = Scene::default();
    let ids: Vec<_> = shapes.names.iter().map(|name| scene.material_id(name)).collect();
    let materials: Vec<_> = shapes.materials.iter().map(|&m| ids[m]).collect();
    scene.add_mixed_shape(&shapes.corners, &materials);
    scene
}

#[test]
#[ignore = "needs WSE3_GAME and WSE3_REFERENCE"]
fn every_entry_point_is_over_a_floor() {
    let library = Library::open(&folder("WSE3_GAME"), "Native").unwrap();
    for name in [
        "scn_town_1_arena",
        "scn_quick_battle_scene_1",
        "scn_village_1",
        "scn_town_1_tavern",
        "scn_castle_1_interior",
    ] {
        let shapes = Shapes::read(&library, &wanted(name)).unwrap();
        let scene = solid(&shapes);
        let text = folder("WSE3_REFERENCE").join(format!("props/props_{name}.txt"));
        let text = std::fs::read_to_string(text).unwrap();
        let measured: Vec<(u32, Vec3)> = text
            .lines()
            .filter_map(|line| line.trim_start_matches('\u{feff}').strip_prefix("ENTRY "))
            .map(|line| {
                let mut words = line.split_whitespace();
                let number = words.next().unwrap().parse().unwrap();
                (
                    number,
                    Vec3::from_array(std::array::from_fn(|_| {
                        words.next().unwrap().parse().unwrap()
                    })),
                )
            })
            .collect();
        let mut above = vec![];
        for entry in &shapes.entries {
            let (_, there) = measured.iter().find(|(number, _)| *number == entry.number).unwrap();
            assert!(entry.position.distance(*there) < 0.002, "{name} {entry:?} {there}");
            // The editor leaves some of them hanging in the air, and none in the floor.
            let from = entry.position.as_dvec3() + DVec3::Z * 0.5;
            let ground = scene.ground(from, 3.0);
            let ground = ground.unwrap_or_else(|| panic!("{name} {entry:?} is above nothing"));
            above.push(f64::from(entry.position.z) - ground.height);
        }
        above.sort_by(f64::total_cmp);
        let count = above.len();
        println!(
            "{name}: {} triangles, {:?}, missing {:?}\n    {count} entry points, {:.3} to {:.3} metres above the floor, {:.3} in the middle",
            scene.triangles(),
            shapes.counts,
            shapes.missing,
            above[0],
            above[count - 1],
            above[count / 2],
        );
        assert!(above[0] > -0.05 && above[count - 1] < 1.0, "{name}");
    }
}

#[test]
#[ignore = "needs WSE3_GAME and WSE3_REFERENCE"]
fn every_scene_of_the_module_can_be_read() {
    let library = Library::open(&folder("WSE3_GAME"), "Native").unwrap();
    let (mut triangles, mut most, mut slowest) = (0, (0, String::new()), (0.0f64, String::new()));
    let mut missing = std::collections::BTreeMap::new();
    for scene in &library.scenes {
        let start = std::time::Instant::now();
        let shapes = Shapes::read(&library, &wanted(&scene.name)).unwrap();
        let count = solid(&shapes).triangles();
        let time = start.elapsed().as_secs_f64();
        triangles += count;
        most = most.max((count, scene.name.clone()));
        if time > slowest.0 {
            slowest = (time, scene.name.clone());
        }
        for (name, times) in shapes.missing {
            *missing.entry(name).or_insert(0) += times;
        }
    }
    println!(
        "{} scenes, {triangles} triangles, most {most:?}, slowest {slowest:.2?}",
        library.scenes.len()
    );
    println!("not in the module: {missing:?}");
}
