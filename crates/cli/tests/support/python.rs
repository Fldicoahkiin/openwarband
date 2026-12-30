//! Access to the Python reference. `OPENWARBAND_PYTHON` names a Python with numpy and Pillow, `python` by
//! default.

use crate::support::game;
use serde_json::Value;
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

pub fn reference(command: &str, request: &Value) -> Value {
    let python = std::env::var("OPENWARBAND_PYTHON").unwrap_or("python".into());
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
