//! Access to the game's files. `OPENWARBAND_GAME` names a folder with CommonRes, Textures and Modules.

use openwarband_assets::Library;
use std::path::PathBuf;

pub fn game() -> PathBuf {
    std::env::var_os("OPENWARBAND_GAME").expect("OPENWARBAND_GAME names the game folder").into()
}

pub fn library() -> Library {
    let library = Library::open(&game(), "Native").unwrap();
    assert_eq!(library.warnings, [""; 0]);
    library
}
