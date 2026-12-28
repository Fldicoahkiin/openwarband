//! Files and answers for the tests. `WSE3_MODELS` and `WSE3_MMD` name folders with models, and
//! `WSE3_PYTHON` a Python with numpy, `python` by default. None of the files are in the repository.
#![allow(dead_code, reason = "each test uses some of it")]

pub mod gltf;

use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    process::Command,
};
use wse3_model::{Model, Readers};

pub fn folder(variable: &str) -> PathBuf {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .unwrap_or_else(|| panic!("{variable} names no folder"))
}

pub fn model(name: &str) -> PathBuf {
    folder("WSE3_MODELS").join(name)
}

/// Files of a folder with one of the extensions, in order.
pub fn files(folder: &Path, extensions: &[&str]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in
            std::fs::read_dir(&folder).unwrap_or_else(|e| panic!("{}: {e}", folder.display()))
        {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path
                .extension()
                .is_some_and(|e| extensions.contains(&e.to_string_lossy().to_lowercase().as_str()))
            {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

pub fn open(path: &Path) -> Model {
    Readers::default().open(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// What a script in `tests/reference` worked out: a line of JSON, then numbers.
pub struct Answer {
    pub json: Value,
    numbers: Vec<f32>,
}

impl Answer {
    /// The numbers that the JSON part names by where they start and how many they are.
    pub fn numbers(&self, place: &Value) -> &[f32] {
        let at = |n: usize| place[n].as_u64().unwrap() as usize;
        &self.numbers[at(0)..at(0) + at(1)]
    }
}

pub fn reference(script: &str, arguments: &[&str]) -> Answer {
    let output = run(script, arguments);
    let end = output.iter().position(|b| *b == b'\n').expect("a line of JSON");
    Answer {
        json: serde_json::from_slice(&output[..end]).unwrap(),
        numbers: output[end + 1..]
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect(),
    }
}

/// What a script in `tests/reference` writes.
pub fn run(script: &str, arguments: &[&str]) -> Vec<u8> {
    let python = std::env::var("WSE3_PYTHON").unwrap_or("python".into());
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/reference").join(script);
    let output =
        Command::new(python).arg("-I").arg(script).args(arguments).output().expect("Python runs");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    output.stdout
}

/// The largest difference between two lists of numbers.
pub fn difference(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len(), "the lists have different lengths");
    a.iter()
        .zip(b)
        .map(|(a, b)| if a == b { 0.0 } else { (a - b).abs() })
        .fold(0.0, |m, d| if d.is_nan() { f32::INFINITY } else { m.max(d) })
}

/// Rows of the matrices, each with its translation last.
pub fn rows(matrices: &[glam::Affine3A]) -> Vec<f32> {
    matrices
        .iter()
        .flat_map(|m| {
            let columns = m.to_cols_array_2d();
            (0..3).flat_map(move |row| columns.map(|column| column[row]))
        })
        .collect()
}

/// The same motion with one key that turns the IK of the legs off.
pub fn without_ik(vmd: &[u8]) -> Vec<u8> {
    let count = |at: usize| u32::from_le_bytes(vmd[at..at + 4].try_into().unwrap()) as usize;
    let mut at = 50;
    for size in [111, 23, 61, 28, 9] {
        at += 4 + count(at) * size;
    }
    let mut out = vmd[..at].to_vec();
    out.extend(1u32.to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.push(1);
    let goals = ["左足ＩＫ", "右足ＩＫ", "左つま先ＩＫ", "右つま先ＩＫ"];
    out.extend((goals.len() as u32).to_le_bytes());
    for goal in goals {
        let mut name = encoding_rs::SHIFT_JIS.encode(goal).0.into_owned();
        name.resize(20, 0);
        out.extend(name);
        out.push(0);
    }
    out
}
