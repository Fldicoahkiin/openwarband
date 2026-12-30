//! Effects: what an author writes into a text file, and what comes of it from step to step.
//!
//! An [`Effect`] is read once from a file and checked, so that nothing is left to go wrong while it
//! runs. A [`Show`] runs effects. It takes steps of a fixed length and asks its surroundings for
//! nothing but rays, so the same start gives the same particles in the same places, bit for bit, at
//! any number of pictures. What it gives are plain numbers for whoever draws and plays them.
//!
//! It knows nothing of Lua, of graphics cards or of the game.

mod amount;
mod cloud;
mod dice;
mod fields;
mod file;
mod image;
mod mark;
mod show;

pub use amount::{Amount, Curve, Span};
pub use cloud::{
    Birth, Blend, Cloud, Corner, Eye, Facing, Look, MOST_PARTICLES, Motion, Pose, Shape, Sprite,
    Throw,
};
pub use dice::Dice;
pub use file::{Effect, Flow, Line, Mark, Needs, Particles, Shake, Sound, Take, Way, What, square};
pub use image::{Picture, puffs};
pub use mark::Lines;
pub use openwarband_table::{MOST_BYTES, Problem};
pub use openwarband_table::{Number, changed};
pub use show::{Batch, BatchKind, EffectId, Heard, MOST_EFFECTS, MOST_MARKS, Show, Start, VoiceId};

use glam::{DVec3, Vec3};

/// Seconds of a step.
pub const STEP: f32 = 1.0 / 60.0;

/// What particles can bump into.
pub trait Around {
    /// The first surface on a straight way: the share of the way that is free, and the direction the
    /// surface faces.
    fn ray(&self, from: DVec3, way: DVec3) -> Option<(f64, Vec3)>;
}

/// Nothing is in the way.
pub struct Nothing;

impl Around for Nothing {
    fn ray(&self, _: DVec3, _: DVec3) -> Option<(f64, Vec3)> {
        None
    }
}
