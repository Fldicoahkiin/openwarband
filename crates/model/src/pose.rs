//! Where the nodes of a model are at one moment.

use crate::{Constraint, Model};
use glam::{Affine3A, Quat, Vec3};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Default for Transform {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Transform {
    pub const IDENTITY: Self =
        Self { translation: Vec3::ZERO, rotation: Quat::IDENTITY, scale: Vec3::ONE };

    pub fn affine(&self) -> Affine3A {
        Affine3A::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
    }

    pub fn is_finite(&self) -> bool {
        self.translation.is_finite() && self.rotation.is_finite() && self.scale.is_finite()
    }
}

/// What a motion sets and a [`crate::Rig`] works on.
#[derive(Clone, Debug, PartialEq)]
pub struct Pose {
    /// Relative to each node's parent.
    pub nodes: Vec<Transform>,
    pub morphs: Vec<f32>,
    /// For the goal of each IK chain, whether it is on.
    pub constrained: Vec<bool>,
    pub shown: bool,
}

impl Model {
    pub fn rest(&self) -> Pose {
        Pose {
            nodes: self.nodes.iter().map(|node| node.rest).collect(),
            morphs: self.morphs.iter().map(|morph| morph.rest).collect(),
            constrained: vec![true; self.nodes.len()],
            shown: true,
        }
    }

    pub fn has_ik(&self) -> bool {
        self.constraints.iter().any(|c| matches!(c, Constraint::Ik(_)))
    }
}
