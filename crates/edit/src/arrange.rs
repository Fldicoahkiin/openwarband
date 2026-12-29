//! Lines that stand for many commands: a ring of tents, a fence along a road, a wood.
//!
//! Such a line is worked out once, where it stands in the script, and what is done and kept are ordinary
//! commands with exact numbers. The same line with the same seed gives the same ones.

use crate::{What, command::Target};
use std::fmt;

/// Something to put many of.
#[derive(Clone, Debug, PartialEq)]
pub struct Arrange {
    /// One after the other in a ring or a row, and by chance in an area.
    pub what: Vec<What>,
    pub how: How,
    pub count: Count,
    /// Where nothing is put: a place and how wide it is there, in metres.
    pub open: Vec<([f32; 2], f32)>,
    pub facing: Option<Facing>,
    /// Degrees that are added to that.
    pub turned: f64,
    /// Metres above the ground.
    pub above: f32,
    /// Where floors of a room are looked for, from this height downwards.
    pub level: Option<f32>,
    pub scale: f32,
    pub vary: Vary,
    /// Leans with the ground.
    pub tilted: bool,
    /// Also where something stands already.
    pub crowded: bool,
    pub seed: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum How {
    Ring {
        middle: [f32; 2],
        radius: f32,
    },
    /// Along a line from point to point, or beside it. Metres to the left of it are above 0.
    Row {
        points: Vec<[f32; 2]>,
        beside: Vec<f32>,
    },
    Disc {
        middle: [f32; 2],
        radius: f32,
    },
    Inside {
        points: Vec<[f32; 2]>,
    },
    /// With its back to an object, or to whatever is nearest, seen from a place.
    Against {
        what: Option<Target>,
        from: [f32; 2],
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Count {
    /// One beside the other, as large as they are.
    #[default]
    Close,
    Every(f32),
    Of(u32),
}

/// Where the front of a thing points, which is its Y axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Facing {
    In,
    Out,
    /// The way that a row goes.
    Along,
    To([f32; 2]),
}

/// What differs from one to the next, by chance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vary {
    /// Degrees to either side.
    pub turn: f64,
    /// Metres in any direction.
    pub shift: f32,
    pub scale: [f32; 2],
}

impl Default for Vary {
    fn default() -> Self {
        Self { turn: 0.0, shift: 0.0, scale: [1.0; 2] }
    }
}

impl Arrange {
    pub fn new(what: Vec<What>, how: How) -> Self {
        Self {
            what,
            how,
            count: Count::Close,
            open: vec![],
            facing: None,
            turned: 0.0,
            above: 0.0,
            level: None,
            scale: 1.0,
            vary: Vary::default(),
            tilted: false,
            crowded: false,
            seed: 1,
        }
    }
}

fn numbers(f: &mut fmt::Formatter, points: &[[f32; 2]]) -> fmt::Result {
    points.iter().flatten().try_for_each(|v| write!(f, " {v}"))
}

impl fmt::Display for Arrange {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let names: Vec<String> = self.what.iter().map(What::to_string).collect();
        let names = names.join(",");
        match &self.how {
            How::Ring { middle: [x, y], radius } => {
                write!(f, "ring {names} at {x} {y} radius {radius}")?;
            }
            How::Disc { middle: [x, y], radius } => {
                write!(f, "fill {names} at {x} {y} radius {radius}")?;
            }
            How::Inside { points } => {
                write!(f, "fill {names} inside")?;
                numbers(f, points)?;
            }
            How::Row { points, beside } => {
                write!(f, "row {names} along")?;
                numbers(f, points)?;
                beside.iter().try_for_each(|metres| write!(f, " beside {metres}"))?;
            }
            How::Against { what, from: [x, y] } => {
                write!(f, "place {names} against ")?;
                match what {
                    Some(target) => write!(f, "{target}")?,
                    None => f.write_str("any")?,
                }
                write!(f, " from {x} {y}")?;
            }
        }
        match self.count {
            Count::Close => {}
            Count::Every(metres) => write!(f, " every {metres}")?,
            Count::Of(count) => write!(f, " count {count}")?,
        }
        self.open.iter().try_for_each(|([x, y], wide)| write!(f, " open {x} {y} {wide}"))?;
        match self.facing {
            None => {}
            Some(Facing::In) => f.write_str(" facing in")?,
            Some(Facing::Out) => f.write_str(" facing out")?,
            Some(Facing::Along) => f.write_str(" facing along")?,
            Some(Facing::To([x, y])) => write!(f, " facing {x} {y}")?,
        }
        if self.turned != 0.0 {
            write!(f, " turned {}", self.turned)?;
        }
        if self.above != 0.0 {
            write!(f, " ground{:+}", self.above)?;
        }
        if let Some(level) = self.level {
            write!(f, " level {level}")?;
        }
        if self.scale != 1.0 {
            write!(f, " scaled {}", self.scale)?;
        }
        let Vary { turn, shift, scale: [low, high] } = self.vary;
        if turn != 0.0 {
            write!(f, " vary turn {turn}")?;
        }
        if shift != 0.0 {
            write!(f, " vary shift {shift}")?;
        }
        if [low, high] != [1.0; 2] {
            write!(f, " vary scale {low} {high}")?;
        }
        for (word, is) in [(" tilted", self.tilted), (" crowded", self.crowded)] {
            f.write_str(if is { word } else { "" })?;
        }
        if self.seed != 1 { write!(f, " seed {}", self.seed) } else { Ok(()) }
    }
}
