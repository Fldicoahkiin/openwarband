//! What surfaces look like, for games that can tell.

use crate::MaterialId;
use glam::{DVec2, DVec3};
use std::fmt::Debug;

/// What a surface looks like around a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// The material that is seen, which may have another name than the shape that people walk on.
    pub material: MaterialId,
    /// The average of a metre or so. Linear, from 0 to 1, without any light.
    pub color: [f32; 3],
}

/// The same answer for the same question, whatever is on the screen.
pub trait Looks: Debug {
    /// At a point of a surface that faces this way.
    fn look(&self, point: DVec3, normal: DVec3) -> Option<Look>;

    /// The kind of ground that is painted at a place, whatever stands on it.
    fn soil(&self, place: DVec2) -> Option<MaterialId>;
}
