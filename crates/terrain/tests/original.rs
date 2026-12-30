//! Compares grounds with those of the running original.
//!
//! `OPENWARBAND_GROUNDS` names a folder with heights that were measured there with public script operations, a
//! metre apart, and turned back into corners: `index.json` lists the scenes, `<scene>.f32` has the height of
//! every corner and `<scene>.u8` how every square is folded. `OPENWARBAND_GAME` has the codes.

use openwarband_assets::SceneFile;
use openwarband_terrain::{Code, Paint, Recipe, Terrain};
use std::{collections::HashMap, fs, path::PathBuf};

fn folder(name: &str) -> PathBuf {
    std::env::var_os(name).unwrap_or_else(|| panic!("{name}")).into()
}

struct Measured {
    scene: String,
    columns: usize,
    rows: usize,
    heights: Vec<f32>,
    folds: Vec<u8>,
}

/// The value behind a name in a line of the index.
fn value<'t>(line: &'t str, name: &str) -> Option<&'t str> {
    let rest = line.split_once(&format!("\"{name}\": "))?.1;
    Some(rest.split([',', '}']).next()?.trim_matches('"'))
}

fn measured() -> Vec<Measured> {
    let folder = folder("OPENWARBAND_GROUNDS");
    let index = fs::read_to_string(folder.join("index.json")).unwrap();
    let entries = index.split("\"scene\"").skip(1).map(|entry| format!("\"scene\"{entry}"));
    let read = |entry: String| {
        let scene = value(&entry, "scene")?.to_owned();
        let count = |name| value(&entry, name)?.parse().ok();
        let (columns, rows) = (count("columns")?, count("rows")?);
        let heights = fs::read(folder.join(format!("{scene}.f32"))).unwrap();
        let heights = heights.as_chunks().0.iter().map(|bytes| f32::from_le_bytes(*bytes));
        let folds = fs::read(folder.join(format!("{scene}.u8"))).unwrap();
        Some(Measured { columns, rows, heights: heights.collect(), folds, scene })
    };
    entries.filter_map(read).collect()
}

fn codes() -> HashMap<String, Code> {
    let table = folder("OPENWARBAND_GAME").join("Modules/Native/scenes.txt");
    let text = String::from_utf8_lossy(&fs::read(table).unwrap()).into_owned();
    let code = |line: &str| {
        let words: Vec<_> = line.split_whitespace().collect();
        let code = words.iter().find(|word| word.starts_with("0x"))?.parse().ok()?;
        Some((words[0].to_ascii_lowercase(), code))
    };
    text.lines().filter_map(code).collect()
}

/// Heights that were painted by hand.
fn paint(scene: &str) -> Option<Paint> {
    let folder = folder("OPENWARBAND_GAME").join("Modules/Native/SceneObj");
    let bytes = fs::read(folder.join(format!("{scene}.sco"))).ok()?;
    let paint = SceneFile::parse(&bytes).unwrap().paint?;
    let heights = paint.heights.unwrap_or_default();
    Some(Paint { columns: paint.columns, rows: paint.rows, heights, ..Paint::default() })
}

#[derive(Default)]
struct Differences {
    /// Corners that are more than a millimetre off, and by how much the furthest is.
    corners: usize,
    furthest: f32,
    /// Squares with another fold, but for those that lie almost on the line between the two.
    folds: usize,
}

/// The outer row could not be measured, only worked out from those within. Three grounds were measured with
/// 29 by 29 corners, and are larger.
fn differences(ground: &Terrain, measured: &Measured) -> Differences {
    let (columns, rows) = (measured.columns, measured.rows);
    assert!(columns <= ground.columns && rows <= ground.rows, "{}", measured.scene);
    let mut out = Differences::default();
    let height = |x: usize, y: usize| measured.heights[y * columns + x];
    for (x, y) in (1..rows - 1).flat_map(|y| (1..columns - 1).map(move |x| (x, y))) {
        let off = (ground.corner(x, y).height - height(x, y)).abs();
        out.corners += usize::from(off > 0.001);
        out.furthest = out.furthest.max(off);
        if x + 2 < columns && y + 2 < rows {
            let square = &ground.squares[y * (ground.columns - 1) + x];
            let bend = height(x, y) + height(x + 1, y + 1) - height(x + 1, y) - height(x, y + 1);
            // Both are the same where the corners lie in a plane.
            let line = 0.032 * ground.cell;
            let clear = bend.abs() > 0.05 && (bend.abs() - line).abs() > 0.3 * line;
            let other = square.fold != (measured.folds[y * (columns - 1) + x] != 0);
            out.folds += usize::from(clear && other);
        }
    }
    out
}

/// Without the scenes that are named `random`. Those get another code every time.
#[test]
#[ignore = "needs OPENWARBAND_GAME and OPENWARBAND_GROUNDS"]
fn grounds_are_those_of_the_original() {
    let codes = codes();
    let recipe = Recipe::original();
    let all: Vec<_> =
        measured().into_iter().filter(|ground| !ground.scene.contains("random")).collect();
    let mut wrong = 0;
    for measured in &all {
        let ground =
            recipe.make(codes[&measured.scene.to_ascii_lowercase()], paint(&measured.scene));
        let Differences { corners, furthest, folds } = differences(&ground, measured);
        // Rounding turns a few folds, whose heights the measuring gives to half a millimetre.
        if corners > 0 || folds > 3 {
            println!("{}: {corners} corners, up to {furthest} m, {folds} folds", measured.scene);
            wrong += 1;
        }
    }
    println!("{wrong} of {} grounds are different", all.len());
    assert!(wrong == 0 && all.len() > 300);
}
