//! The collision bodies of the game itself. `OPENWARBAND_GAME` names its folder.

use openwarband_assets::{BodyShape, Library};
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
        let outfit = library.dress("man", items).unwrap();
        let parts = outfit.pieces.iter().flat_map(|piece| &piece.levels).flat_map(|level| &level.1);
        parts.filter(|part| part.mesh.mesh.name.starts_with(&outfit.skin.calf)).count()
    };
    assert!(feet(&[]) > 0);
    assert_eq!(feet(&["itm_leather_jerkin"]), feet(&[]));
    assert_eq!(feet(&["itm_leather_jerkin", "itm_nomad_boots"]), 0);
}
