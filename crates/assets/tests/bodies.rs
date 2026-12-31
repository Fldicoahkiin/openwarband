//! The collision bodies of the game itself. `OPENWARBAND_GAME` names its folder.

use openwarband_assets::{BodyShape, FaceCode, Library};
use std::path::PathBuf;

#[test]
#[ignore = "needs OPENWARBAND_GAME"]
fn every_body_that_a_table_names_is_there() {
    let game = PathBuf::from(
        std::env::var_os("OPENWARBAND_GAME").expect("OPENWARBAND_GAME names a folder"),
    );
    let library = Library::open(&game, "Native").unwrap();
    let props = library.props.iter().filter_map(|prop| prop.body.as_ref());
    let rooms = library.scenes.iter().filter_map(|scene| scene.body.as_ref());
    let plants = library.plants.iter().flat_map(|plant| plant.bodies.iter().flatten());
    let count = |names: Vec<&String>| {
        let (mut triangles, mut balls, mut capsules) = (0, 0, 0);
        for name in &names {
            for shape in library.body(name).unwrap_or_else(|error| panic!("{name}: {error}")) {
                match shape {
                    BodyShape::Surface { triangles: list, .. } => triangles += list.len(),
                    BodyShape::Sphere { .. } => balls += 1,
                    BodyShape::Capsule { .. } => capsules += 1,
                }
            }
        }
        [names.len(), triangles, balls, capsules]
    };
    let found = [count(props.collect()), count(rooms.collect()), count(plants.collect())];
    println!("bodies, triangles, balls and capsules of props, rooms and plants: {found:?}");
    // Counted by a reader in another language.
    assert_eq!(found, [[717, 185_548, 2, 87], [214, 138_492, 0, 0], [114, 3_637, 0, 174]]);
    // A room without a body would let people fall.
    assert!(library.scenes.iter().all(|scene| scene.mesh.is_none() == scene.body.is_none()));
}

#[test]
#[ignore = "needs OPENWARBAND_GAME"]
fn whoever_wears_armor_without_boots_has_bare_feet() {
    let game = std::env::var_os("OPENWARBAND_GAME").expect("OPENWARBAND_GAME names a folder");
    let library = Library::open(&PathBuf::from(game), "Native").unwrap();
    let feet = |items: &[&str]| {
        let outfit = library.dress("man", items, None).unwrap();
        let parts = outfit.pieces.iter().flat_map(|piece| &piece.levels).flat_map(|level| &level.1);
        parts.filter(|part| part.mesh.mesh.name.starts_with(&outfit.skin.calf)).count()
    };
    assert!(feet(&[]) > 0);
    assert_eq!(feet(&["itm_leather_jerkin"]), feet(&[]));
    assert_eq!(feet(&["itm_leather_jerkin", "itm_nomad_boots"]), 0);
}

#[test]
#[ignore = "needs OPENWARBAND_GAME"]
fn a_face_has_the_hair_and_the_shape_of_its_numbers() {
    let game = std::env::var_os("OPENWARBAND_GAME").expect("OPENWARBAND_GAME names a folder");
    let library = Library::open(&PathBuf::from(game), "Native").unwrap();
    // The first hair and the second beard, and all keys in the middle or at their ends.
    let face = |keys: u64| FaceCode([1 | 2 << 6 | 32 << 24, keys, keys, keys]);
    let dress = |items: &[&str], keys| library.dress("man", items, Some(face(keys))).unwrap();
    let named = |items: &[&str]| -> Vec<String> {
        let pieces = dress(items, 0).pieces;
        let head = pieces.iter().filter(|piece| piece.head && piece.item.is_none());
        head.map(|piece| piece.levels[0].1[0].mesh.mesh.name.clone()).collect()
    };
    assert_eq!(named(&[]), ["male_head", "man_hair_s", "beard_d"]);
    // A helmet covers the hair, and leaves the beard.
    assert_eq!(named(&["itm_leather_cap"]), ["male_head", "beard_d"]);
    let points = |keys| -> Vec<[f32; 3]> {
        let outfit = dress(&[], keys);
        let head = outfit.pieces.iter().find(|piece| piece.head).unwrap();
        let part = &head.levels[0].1[0];
        let shape = part.shape.clone().unwrap();
        let geometry = part.mesh.archive.shaped(part.mesh.mesh, None, &shape).unwrap();
        geometry.vertices.iter().map(|vertex| vertex.position).collect()
    };
    let moved = points(0).into_iter().zip(points(u64::MAX));
    let moved = moved.map(|(a, b)| (0..3).map(|n| (a[n] - b[n]).abs()).fold(0.0, f32::max));
    // Some of the face goes centimetres, and the neck stays where the body is.
    let farthest = moved.fold(0.0, f32::max);
    assert!((0.01..0.1).contains(&farthest), "{farthest}");
}

#[test]
#[ignore = "needs OPENWARBAND_GAME"]
fn a_quiver_shows_how_many_arrows_are_in_it_and_a_scabbard_whether_the_sword_is() {
    let game = std::env::var_os("OPENWARBAND_GAME").expect("OPENWARBAND_GAME");
    let library = Library::open(game.as_ref(), "Native").unwrap();
    let items = ["itm_arrows", "itm_sword_medieval_a"];
    let outfit = library.dress("man", &items, None).unwrap();
    // The frame of what hangs on the body, for an item that is held or not and of which so many are left.
    let seen = |item: usize, held: bool, left: i32| -> Vec<(Option<&str>, Option<i32>)> {
        let own = outfit.pieces.iter().filter(|piece| piece.item == Some(item));
        let shown = own.filter(|piece| piece.when.is_now(held, left));
        shown.map(|piece| &piece.levels[0].1[0]).map(|part| (part.bone, part.frame)).collect()
    };
    let quiver = |left: i32| seen(0, false, left);
    assert_eq!(quiver(0), [(Some("thorax"), Some(10))]);
    assert_eq!(quiver(2), [(Some("thorax"), Some(30))]);
    assert_eq!(quiver(30), [(Some("thorax"), None)]);
    assert_eq!(seen(1, false, 0), [(Some("abdomen"), None)]);
    assert_eq!(seen(1, true, 0), [(Some("item.R"), None), (Some("abdomen"), Some(10))]);
}
