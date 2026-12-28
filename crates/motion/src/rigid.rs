//! Places and turns without scale.

use glam::{Affine3A, Quat, Vec3};
use std::ops::Mul;

/// Where something is and how it is turned, relative to something else.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rigid {
    pub turn: Quat,
    pub at: Vec3,
}

impl Default for Rigid {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Rigid {
    pub const IDENTITY: Self = Self { turn: Quat::IDENTITY, at: Vec3::ZERO };

    pub fn new(turn: Quat, at: Vec3) -> Self {
        Self { turn, at }
    }

    /// Standing at a place, turned to the left by an angle.
    pub fn standing(at: Vec3, yaw: f32) -> Self {
        Self { turn: Quat::from_rotation_z(yaw), at }
    }

    pub fn point(&self, p: Vec3) -> Vec3 {
        self.turn * p + self.at
    }

    pub fn inverse(&self) -> Self {
        let turn = self.turn.conjugate();
        Self { turn, at: -(turn * self.at) }
    }

    pub fn is_finite(&self) -> bool {
        self.turn.is_finite() && self.at.is_finite()
    }

    pub fn affine(&self) -> Affine3A {
        Affine3A::from_rotation_translation(self.turn, self.at)
    }

    /// The angle by which it faces to the left of +Y, whatever way it leans.
    pub fn yaw(&self) -> f32 {
        yaw_of(self.turn)
    }
}

impl Mul for Rigid {
    type Output = Self;

    fn mul(self, inner: Self) -> Self {
        Self { turn: (self.turn * inner.turn).normalize(), at: self.point(inner.at) }
    }
}

/// The part of a turn that goes around the vertical.
pub fn yaw_of(turn: Quat) -> f32 {
    let (z, w) = (turn.z, turn.w);
    if z * z + w * w < 1e-12 { 0.0 } else { wrap(2.0 * z.atan2(w)) }
}

/// The same angle between minus half a turn and half a turn.
pub fn wrap(angle: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    let a = (angle + PI).rem_euclid(TAU) - PI;
    if a.is_finite() { a } else { 0.0 }
}

/// A turn as an axis times its angle, by the shorter way round.
pub fn spin_of(turn: Quat) -> Vec3 {
    let q = if turn.w < 0.0 { -turn } else { turn };
    let v = q.xyz();
    let length = v.length();
    if length < 1e-7 { v * 2.0 } else { v * (2.0 * length.atan2(q.w) / length) }
}

/// The turn around an axis whose length is the angle.
pub fn turn_of(spin: Vec3) -> Quat {
    let angle = spin.length();
    if angle < 1e-7 {
        return Quat::from_vec4((spin * 0.5).extend(1.0)).normalize();
    }
    let (sin, cos) = (angle * 0.5).sin_cos();
    Quat::from_vec4((spin * (sin / angle)).extend(cos))
}

/// Part of the way from one turn to another, by the shorter way round.
pub fn between(a: Quat, b: Quat, share: f32) -> Quat {
    a * turn_of(spin_of(a.conjugate() * b) * share)
}
