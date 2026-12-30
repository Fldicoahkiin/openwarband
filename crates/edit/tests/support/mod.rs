//! A small scene that nobody has to have the game for.

use openwarband_assets::Grid;
use openwarband_edit::{Draft, Names, Site};
use openwarband_stage::ground::Heights;

/// Corners of its ground along both sides, and the side of a square in metres.
pub const CORNERS: usize = 21;
pub const CELL: f32 = 2.0;
/// How high its ground is before anybody raises it.
pub const LEVEL: f32 = 5.0;

/// A file of version 4 with an empty ground.
pub fn empty() -> Vec<u8> {
    let corners = CORNERS as u32;
    let words = [0xffff_fd33, 4, 0, 0, 0xff4a_d1a6, 12, 0, corners, corners];
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

pub fn site() -> Site {
    let list = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
    Site {
        names: Names {
            props: list(&["invalid_object", "spr_tent", "spr_barrel", "spr_wall"]),
            items: list(&["itm_sword"]),
            plants: list(&["grass", "pine"]),
            grounds: list(&["gray_stone", "turf", "path"]),
        },
        grid: Some(Grid { cell: CELL, columns: CORNERS, rows: CORNERS }),
        heights: Some(Heights::flat(CELL, CORNERS, CORNERS, LEVEL)),
    }
}

pub fn draft() -> Draft {
    Draft::open(&empty(), site()).unwrap()
}
