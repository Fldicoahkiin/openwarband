//! Access to the game's files. `WSE3_GAME` names a folder with CommonRes, Textures and Modules.

use std::path::PathBuf;
use wse3_assets::Library;

pub fn game() -> PathBuf {
    std::env::var_os("WSE3_GAME").expect("WSE3_GAME names the game folder").into()
}

pub fn library() -> Library {
    let library = Library::open(&game(), "Native").unwrap();
    assert_eq!(library.warnings, [""; 0]);
    library
}
