//! What models of a module in `OPENWARBAND_GAME` are made of.

use openwarband_assets::Library;
use std::path::PathBuf;

fn names(library: &Library, model: &str) -> Vec<String> {
    let parts = library.meshes(model).unwrap();
    parts.iter().map(|part| part.mesh.name.to_lowercase()).collect()
}

#[test]
#[ignore = "needs OPENWARBAND_GAME"]
fn shoes_come_with_what_is_wrapped_around_the_legs_and_quivers_with_their_arrows() {
    let game = PathBuf::from(std::env::var_os("OPENWARBAND_GAME").expect("OPENWARBAND_GAME"));
    let library = Library::open(&game, "Viking Conquest").unwrap();
    assert_eq!(names(&library, "Legs01"), ["legs01", "legs01.wrapping"]);
    assert_eq!(names(&library, "quiver1"), ["quiver1", "quiver1.barbed_arrow"]);
    // Nothing has the name of this one alone.
    assert_eq!(
        names(&library, "GaelicTrouser01"),
        ["gaelictrouser01.shoe1", "gaelictrouser01.legs"]
    );
    let coarse: Vec<usize> =
        library.levels("Legs01").unwrap().iter().map(|(_, parts)| parts.len()).collect();
    assert_eq!(coarse, [2, 2, 2]);
}
