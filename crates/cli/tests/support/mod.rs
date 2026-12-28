//! Access to the game's files and to the Python reference.
//!
//! `WSE3_GAME` names a folder with CommonRes, Textures and Modules. `WSE3_PYTHON` names a Python
//! with numpy and Pillow, `python` by default.

use serde_json::Value;
use std::{
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use wse3_assets::Library;

pub fn game() -> PathBuf {
    std::env::var_os("WSE3_GAME").expect("WSE3_GAME names the game folder").into()
}

pub fn library() -> Library {
    let library = Library::open(&game(), "Native").unwrap();
    assert_eq!(library.warnings, [""; 0]);
    library
}

pub fn reference(command: &str, request: &Value) -> Value {
    let python = std::env::var("WSE3_PYTHON").unwrap_or("python".into());
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/reference/reference.py");
    let mut child = Command::new(python)
        .arg(script)
        .arg(command)
        .arg(game())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("Python runs");
    child.stdin.take().unwrap().write_all(request.to_string().as_bytes()).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "the reference script failed");
    serde_json::from_slice(&output.stdout).unwrap()
}
