//! Makes the ground of a scene from its terrain code, as the original does.
//!
//! ```
//! use openwarband_terrain::{Code, Recipe};
//!
//! let code: Code = "0x0000000030081763000589620000338e00004f2c00005cfb".parse().unwrap();
//! let ground = Recipe::original().make(code, None);
//! assert_eq!((ground.columns, ground.rows), (178, 178));
//! ```
//!
//! The rules are those that cmpxchg8b found and published in 2012 as `warband-terraingen`, written anew. What
//! comes out is compared with the running original in `tests/original.rs`.
//!
//! A [`Recipe`] is a list of steps with names. Each can be left out, replaced, or followed by another one.
//! Nothing here needs a graphics card.

mod code;
mod dice;
mod finish;
mod hills;
mod noise;
mod paint;
mod recipe;
mod river;

pub use code::{Code, Grid, NoCode, region};
pub use dice::Dice;
pub use finish::{Country, level};
pub use noise::{layered, noise};
pub use paint::Paint;
pub use recipe::{Recipe, Step};

/// Kinds of ground that can lie over each other. Those from 4 on are for what is painted in a scene.
pub const LAYERS: usize = 15;
/// Layers that the generator fills.
pub const ROCK: usize = 0;
pub const EARTH: usize = 1;
pub const GREEN: usize = 2;
pub const RIVER_BED: usize = 3;

/// Squares along one side of the ground.
pub const FEWEST_SQUARES: usize = 40;
pub const MOST_SQUARES: usize = 250;

/// Kinds of ground, by their place in `ground_specs.txt`.
pub mod kind {
    pub const GRAY_STONE: u16 = 0;
    pub const BROWN_STONE: u16 = 1;
    pub const TURF: u16 = 2;
    pub const STEPPE: u16 = 3;
    pub const SNOW: u16 = 4;
    pub const EARTH: u16 = 5;
    pub const DESERT: u16 = 6;
    pub const FOREST: u16 = 7;
    pub const PEBBLES: u16 = 8;
}

/// The point where four squares meet.
#[derive(Clone, Debug, PartialEq)]
pub struct Corner {
    pub height: f32,
    pub normal: [f32; 3],
    /// Red, green, blue and alpha that somebody has painted.
    pub color: [u8; 4],
    /// How much of a hill rises here, from 0.1 in a valley to 1.
    pub rises: f32,
    /// How much there is of each layer. A higher layer covers those below it.
    pub shares: [f32; LAYERS],
    /// The river flows here, or it is on its bank.
    pub river: bool,
    pub bank: bool,
    /// Where the river flows to.
    pub flows: [f32; 2],
    /// After how many steps the river came here. -1 where it did not.
    course: i32,
}

/// A square of ground, which is two triangles.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Square {
    /// It is folded from its first corner to the opposite one, and not between the other two.
    pub fold: bool,
    /// How it is folded unless its corners lie almost in a plane, see [`level`].
    pub bends: bool,
    /// The layer of each triangle, for whoever walks on it.
    pub layers: [u8; 2],
    pub normals: [[f32; 3]; 2],
    /// How much is seen of each layer.
    pub shares: [f32; LAYERS],
}

/// The ground of a scene. Its first corner lies at 0, 0.
#[derive(Clone, Debug, PartialEq)]
pub struct Terrain {
    pub code: Code,
    /// Metres along the side of a square.
    pub cell: f32,
    /// Corners along X and Y.
    pub columns: usize,
    pub rows: usize,
    /// The kind of ground of each layer.
    pub layers: [Option<u16>; LAYERS],
    /// The kind whose second material shows earth and green at once.
    pub both: Option<u16>,
    /// How steep it has to be for bare rock, as one minus the height of the normal.
    pub barrenness: f32,
    /// Along X first.
    pub corners: Vec<Corner>,
    pub squares: Vec<Square>,
    /// Width of the largest hills.
    pub hill_width: f32,
    /// Width of the noise that valleys and rivers follow, and how far noise is moved.
    pub noise_width: f32,
    pub noise_from: [f32; 3],
    /// What is to be painted on it.
    pub paint: Option<Paint>,
}

/// The eight corners around one, clockwise from the one ahead.
const AROUND: [[i32; 2]; 8] =
    [[0, 1], [1, 1], [1, 0], [1, -1], [0, -1], [-1, -1], [-1, 0], [-1, 1]];

impl Terrain {
    /// Level ground of rock, as large as the code says.
    pub fn level(code: Code) -> Self {
        let Grid { cell, columns, rows } = code.grid();
        let mut shares = [0.0; LAYERS];
        shares[ROCK] = 1.0;
        let corner = Corner {
            height: 0.0,
            normal: [0.0, 0.0, 1.0],
            color: [255; 4],
            rises: 1.0,
            shares,
            river: false,
            bank: false,
            flows: [0.0, 1.0],
            course: -1,
        };
        Self {
            code,
            cell,
            columns,
            rows,
            layers: [None; LAYERS],
            both: None,
            barrenness: 0.0,
            corners: vec![corner; columns * rows],
            squares: vec![Square::default(); (columns - 1) * (rows - 1)],
            hill_width: 0.0,
            noise_width: 0.0,
            noise_from: [0.0; 3],
            paint: None,
        }
    }

    /// Metres along X and Y.
    pub fn size(&self) -> [f32; 2] {
        [self.columns - 1, self.rows - 1].map(|squares| squares as f32 * self.cell)
    }

    pub fn corner(&self, x: usize, y: usize) -> &Corner {
        &self.corners[y * self.columns + x]
    }

    pub fn corner_mut(&mut self, x: usize, y: usize) -> &mut Corner {
        &mut self.corners[y * self.columns + x]
    }

    /// Where a corner lies.
    pub fn place(&self, x: usize, y: usize) -> [f32; 3] {
        [x as f32 * self.cell, y as f32 * self.cell, self.corner(x, y).height]
    }

    /// The place of a corner in the noise of this ground.
    fn in_noise(&self, x: usize, y: usize) -> [f32; 3] {
        let place = self.place(x, y);
        [0, 1, 2].map(|n| place[n] + self.noise_from[n])
    }

    /// Every corner, along X first.
    fn grid(&self) -> impl Iterator<Item = (usize, usize)> + use<> {
        let (columns, rows) = (self.columns, self.rows);
        (0..rows).flat_map(move |y| (0..columns).map(move |x| (x, y)))
    }

    /// Those of the eight corners around one that there are, with their number in `AROUND`.
    fn around(&self, x: usize, y: usize) -> impl Iterator<Item = (usize, usize, usize)> + use<> {
        let (columns, rows) = (self.columns, self.rows);
        AROUND.iter().enumerate().filter_map(move |(n, [dx, dy])| {
            let x = x.checked_add_signed(*dx as isize).filter(|x| *x < columns)?;
            let y = y.checked_add_signed(*dy as isize).filter(|y| *y < rows)?;
            Some((n, x, y))
        })
    }
}
