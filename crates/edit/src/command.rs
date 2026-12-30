//! What can be done to a scene.

use crate::{Area, Problem, Result};
use glam::{DMat3, DVec3, Mat3, Vec3};
use openwarband_assets::ObjectKind;
use openwarband_words::say;
use std::fmt;

/// Names an object for as long as a scene is being changed, whatever happens to those before it. An
/// object of the file has the number of its position there, from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ObjectId(pub u32);

impl fmt::Display for ObjectId {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

/// What an object is.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// Something from the tables. With its kind, it need not be there.
    Named(Option<ObjectKind>, String),
    /// An entry point and its number.
    Entry(u32),
    /// A passage and the number of its item in the menu.
    Passage(u32),
}

/// An object that is there already. Whoever says its name as well is told if it is another one.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub id: ObjectId,
    pub name: Option<String>,
}

impl From<ObjectId> for Target {
    fn from(id: ObjectId) -> Self {
        Self { id, name: None }
    }
}

/// How high something is, in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Height {
    At(f32),
    /// Above the ground below it.
    Ground(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub x: f32,
    pub y: f32,
    pub z: Height,
}

/// Degrees: around the upright to the left, then up around the right side, then around the front.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Angles {
    pub yaw: f64,
    pub pitch: f64,
    pub roll: f64,
}

/// Right, front and up, as in the file.
pub type Axes = [[f32; 3]; 3];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Turn {
    To(Angles),
    /// To the last bit.
    Axes(Axes),
}

impl Default for Turn {
    fn default() -> Self {
        Self::To(Angles::default())
    }
}

impl Turn {
    /// Leads to these axes to the last bit, and is short if there are angles for that.
    pub fn exactly(axes: Axes) -> Self {
        let bits = |axes: Axes| axes.map(|axis| axis.map(f32::to_bits));
        let Angles { yaw, pitch, roll } = Angles::of(&axes);
        // As somebody would have written them, in degrees with up to three digits behind the point.
        let short = [1.0, 10.0, 100.0, 1000.0].into_iter().map(|share: f64| {
            let [yaw, pitch, roll] = [yaw, pitch, roll].map(|v| (v * share).round() / share + 0.0);
            Angles { yaw, pitch, roll }
        });
        let same = |angles: &Angles| bits(angles.axes()) == bits(axes);
        short.into_iter().find(same).map_or(Self::Axes(axes), Self::To)
    }
}

impl Angles {
    fn matrix(self) -> DMat3 {
        let [yaw, pitch, roll] = [self.yaw, self.pitch, self.roll].map(f64::to_radians);
        DMat3::from_rotation_z(yaw) * DMat3::from_rotation_x(pitch) * DMat3::from_rotation_y(roll)
    }

    pub fn axes(self) -> Axes {
        self.matrix().to_cols_array_2d().map(|axis| axis.map(|v| v as f32))
    }

    /// The angles of these axes. They give the same axes again but for the last digits.
    pub fn of(axes: &Axes) -> Self {
        let [right, front, up] = axes.map(|axis| Vec3::from(axis).as_dvec3());
        let pitch = front.z.clamp(-1.0, 1.0).asin();
        // Straight up or down, a turn around the front is one around the upright.
        let (yaw, roll) = if front.z.abs() < 0.999_999 {
            ((-front.x).atan2(front.y), (-right.z).atan2(up.z))
        } else {
            (right.y.atan2(right.x), 0.0)
        };
        Self { yaw: yaw.to_degrees(), pitch: pitch.to_degrees(), roll: roll.to_degrees() }
    }

    /// These axes, turned further: the yaw around the upright of the world, and the others around the
    /// object's own sides.
    pub fn turn(self, axes: &Axes) -> Axes {
        let yaw = DMat3::from_rotation_z(self.yaw.to_radians());
        let own = Self { yaw: 0.0, ..self }.matrix();
        let before = Mat3::from_cols_array_2d(axes).as_dmat3();
        let [right, front, _] = (yaw * before * own).to_cols_array_2d().map(DVec3::from);
        // Many small turns must not make them crooked.
        let front = front.normalize();
        let right = (right - front * right.dot(front)).normalize();
        [right, front, right.cross(front)].map(|axis| axis.as_vec3().into())
    }
}

impl Turn {
    pub fn axes(&self) -> Axes {
        match self {
            Self::To(angles) => angles.axes(),
            Self::Axes(axes) => *axes,
        }
    }
}

/// A layer of the ground.
#[derive(Clone, Debug, PartialEq)]
pub enum Ground {
    /// Metres that were added by hand.
    Heights,
    Colors,
    /// How much there is of a kind of ground.
    Kind(String),
}

/// Values for corners of the ground that lie side by side.
#[derive(Clone, Debug, PartialEq)]
pub enum Cells {
    Shares(Vec<u8>),
    Heights(Vec<f32>),
    /// 0xAARRGGBB
    Colors(Vec<u32>),
}

/// One change to a scene.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Place {
        what: What,
        at: Spot,
        turn: Turn,
        /// Along its right, front and up.
        scale: [f32; 3],
        /// The two free numbers of an object. The first one of a plant says how it looks.
        vars: [u32; 2],
        /// The number that it gets, or else the next free one.
        id: Option<ObjectId>,
        /// The object that follows it in the file. Otherwise it is the last one.
        before: Option<ObjectId>,
    },
    Move {
        object: Target,
        to: Spot,
    },
    MoveBy {
        object: Target,
        by: [f32; 3],
    },
    Turn {
        object: Target,
        to: Turn,
    },
    TurnBy {
        object: Target,
        by: Angles,
    },
    Scale {
        object: Target,
        to: [f32; 3],
    },
    ScaleBy {
        object: Target,
        by: [f32; 3],
    },
    /// Something else in the same place.
    Replace {
        object: Target,
        with: What,
    },
    /// The free numbers of an object.
    Set {
        object: Target,
        vars: [Option<u32>; 2],
    },
    Delete {
        object: Target,
    },
    /// Covers the ground with one kind, from 0 for not at all to 255.
    Paint {
        kind: String,
        area: Area,
        share: u8,
    },
    /// Metres up, or down below 0.
    Raise {
        area: Area,
        by: f32,
    },
    /// 0xAARRGGBB, which everything on the ground is multiplied with.
    Color {
        area: Area,
        to: u32,
    },
    /// Exact values, along X from one corner on.
    Cells {
        layer: Ground,
        column: u32,
        row: u32,
        values: Cells,
    },
    /// Brings a file of version 2 or 3 to version 4.
    Upgrade,
}

/// Metres from the middle of the world beyond which nothing is put. The largest grounds have 1000.
const FARTHEST: f32 = 100_000.0;

pub(crate) fn check_place(place: [f32; 3]) -> Result<[f32; 3]> {
    if place.iter().all(|v| v.abs() <= FARTHEST) {
        return Ok(place);
    }
    let [x, y, z] = place;
    Err(Problem::new(
        "too_far",
        say!("{x} {y} {z} is no place in a scene", "{x} {y} {z} 不是场景里的位置"),
        say!("give metres within the ground", "用米来写，不要超出地面"),
    ))
}

pub(crate) fn check_scale(scale: [f32; 3]) -> Result<[f32; 3]> {
    if scale.iter().all(|v| (0.0001..=1000.0).contains(&v.abs())) {
        return Ok(scale);
    }
    let [x, y, z] = scale;
    Err(Problem::new(
        "bad_scale",
        say!("nothing can have the scale {x} {y} {z}", "没有东西能缩放成 {x} {y} {z}"),
        say!("1 is the size as it was made", "1 是原来的大小"),
    ))
}

pub(crate) fn check_turn(turn: &Turn) -> Result<Axes> {
    let axes = turn.axes();
    let matrix = Mat3::from_cols_array_2d(&axes);
    // The files have axes that are off by a ten-thousandth.
    let square = matrix.transpose() * matrix;
    let off = (square - Mat3::IDENTITY).to_cols_array().into_iter().map(f32::abs);
    if off.fold(0.0, f32::max) < 0.01 {
        return Ok(axes);
    }
    Err(Problem::new(
        "bad_axes",
        say!("these are no axes", "这几个数不是三个轴"),
        say!(
            "give angles, or three directions of length 1 that are square to each other",
            "改用角度，或者给出长度为 1、互相垂直的三个方向"
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: &Axes, b: &Axes) -> bool {
        a.as_flattened().iter().zip(b.as_flattened()).all(|(a, b)| (a - b).abs() < 1e-5)
    }

    #[test]
    fn angles_go_to_the_left_and_up() {
        let axes = |yaw, pitch, roll| Angles { yaw, pitch, roll }.axes();
        let left = [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
        let up = [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]];
        let around = [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]];
        assert!(near(&axes(90.0, 0.0, 0.0), &left));
        assert!(near(&axes(0.0, 90.0, 0.0), &up));
        assert!(near(&axes(0.0, 0.0, 90.0), &around));
    }

    #[test]
    fn a_turn_is_written_in_degrees_where_they_lead_to_the_same_bits() {
        let angles = Angles { yaw: -120.0, pitch: 0.0, roll: 2.25 };
        assert_eq!(Turn::exactly(angles.axes()), Turn::To(angles));
        assert_eq!(Turn::exactly(Angles::default().axes()), Turn::default());
        let mut off = angles.axes();
        off[0][0] = f32::from_bits(off[0][0].to_bits() + 1);
        assert_eq!(Turn::exactly(off), Turn::Axes(off));
    }

    #[test]
    fn angles_come_back_from_their_axes() {
        for yaw in [-170.0, -90.0, 0.0, 35.5, 180.0] {
            for pitch in [-90.0, -60.0, 0.0, 12.0, 90.0] {
                for roll in [-150.0, 0.0, 45.0] {
                    let axes = Angles { yaw, pitch, roll }.axes();
                    let again = Angles::of(&axes).axes();
                    assert!(near(&axes, &again), "{yaw} {pitch} {roll}: {axes:?} {again:?}");
                }
            }
        }
    }

    #[test]
    fn a_thousand_small_turns_stay_square() {
        let start = Angles { yaw: 10.0, pitch: 20.0, roll: 30.0 }.axes();
        let step = Angles { yaw: 0.36, pitch: 0.0, roll: 0.0 };
        let axes = (0..1000).fold(start, |axes, _| step.turn(&axes));
        assert!(check_turn(&Turn::Axes(axes)).is_ok());
        // All the way round.
        let off = axes.as_flattened().iter().zip(start.as_flattened()).map(|(a, b)| (a - b).abs());
        assert!(off.fold(0.0, f32::max) < 1e-3, "{axes:?}");
    }

    #[test]
    fn what_is_no_place_no_scale_and_no_direction_is_refused() {
        assert_eq!(check_place([0.0, f32::NAN, 0.0]).unwrap_err().code, "too_far");
        assert_eq!(check_scale([1.0, 0.0, 1.0]).unwrap_err().code, "bad_scale");
        assert!(check_scale([-1.0, 1.0, 1.0]).is_ok());
        assert_eq!(check_turn(&Turn::Axes([[1.0; 3]; 3])).unwrap_err().code, "bad_axes");
    }
}
