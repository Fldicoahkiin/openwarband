//! What is left of the movement before, and how it goes away.
//!
//! When a movement gives way to another, the new one starts at once. The body is somewhere else and
//! moves with another speed than the new movement has at its start. Both differences are kept, added
//! to the new movement, and brought to nothing along a curve of fifth degree that starts with exactly
//! this difference and this speed and ends with neither, nor any acceleration. So places and speeds
//! have no jump, and only one movement is played at a time.

use crate::{
    Rigid,
    rigid::{spin_of, turn_of},
};
use glam::Vec3;
use std::f32::consts::TAU;

/// How strongly the curve accelerates at its worst, for a difference in place alone and for one in
/// speed alone: with a difference `x`, a speed `v` and a time `t`, up to `5.77 x / t²` and
/// `3.94 v / t`.
pub const PLACE: f32 = 5.773_503;
pub const SPEED: f32 = 3.94;

/// Metres a second that a bone brings along at most. A curve that jumps in its file is faster.
const FASTEST: f32 = 200.0;

/// A difference that goes away.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fade {
    from: Vec3,
    speed: Vec3,
    /// Seconds until it is gone.
    over: f32,
    /// Seconds since it began.
    since: f32,
}

impl Fade {
    pub fn new(from: Vec3, speed: Vec3, over: f32) -> Self {
        Self { from, speed, over: over.max(0.0), since: 0.0 }
    }

    /// Goes on by some seconds.
    pub fn pass(&mut self, seconds: f32) {
        self.since += seconds;
    }

    /// How many seconds it takes in all.
    pub fn lasts(&self) -> f32 {
        self.over
    }

    pub fn is_over(&self) -> bool {
        self.since >= self.over
    }

    pub fn value(&self) -> Vec3 {
        if self.is_over() {
            return Vec3::ZERO;
        }
        let s = self.since / self.over;
        // 1 - 10 s³ + 15 s⁴ - 6 s⁵ and s - 6 s³ + 8 s⁴ - 3 s⁵, as products that end in exactly 0.
        let rest = (1.0 - s) * (1.0 - s) * (1.0 - s);
        let place = rest * (1.0 + 3.0 * s + 6.0 * s * s);
        let speed = s * rest * (1.0 + 3.0 * s);
        self.from * place + self.speed * (self.over * speed)
    }
}

impl Fade {
    /// How fast the value changes, for one second.
    pub fn speed(&self) -> Vec3 {
        if self.is_over() {
            return Vec3::ZERO;
        }
        let s = self.since / self.over;
        let rest = 1.0 - s;
        let place = -30.0 * s * s * rest * rest / self.over;
        let speed = 1.0 - s * s * (18.0 - s * (32.0 - 15.0 * s));
        self.from * place + self.speed * speed
    }
}

/// What a bone still has of the movements before: added to the place, and applied after the turn, in
/// the space of the parent.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Leftover {
    spin: Fade,
    shift: Fade,
}

impl Leftover {
    /// `was` is where the bone has been one step ago and two steps ago, and `now` where the new
    /// movement would have put it at the same moments. One step is `length` seconds.
    pub fn between(was: [Rigid; 2], now: [Rigid; 2], length: f32, over: f32) -> Self {
        let [spin, before] = spins(was, now);
        let shift = was[0].at - now[0].at;
        let speed = (shift - (was[1].at - now[1].at)) / length;
        Self {
            spin: Fade::new(spin, (spin - before) / length, over),
            shift: Fade::new(shift, speed.clamp_length_max(FASTEST), over),
        }
    }

    /// An extra speed that begins now: radians a second about an axis, in the space of the parent.
    pub fn push(&mut self, spin: Vec3, over: f32) {
        let (left, speed) = (self.spin.value(), self.spin.speed());
        self.spin = Fade::new(left, speed + spin, over.max(self.spin.over - self.spin.since));
    }

    pub fn pass(&mut self, seconds: f32) {
        self.spin.pass(seconds);
        self.shift.pass(seconds);
    }

    pub fn is_over(&self) -> bool {
        self.spin.is_over() && self.shift.is_over()
    }

    pub fn apply(&self, bone: &mut Rigid) {
        if !self.spin.is_over() {
            bone.turn = (turn_of(self.spin.value()) * bone.turn).normalize();
        }
        if !self.shift.is_over() {
            bone.at += self.shift.value();
        }
    }
}

/// How far the turns are apart one step ago and two steps ago. Both are measured the same way round.
fn spins(was: [Rigid; 2], now: [Rigid; 2]) -> [Vec3; 2] {
    let apart = |n: usize| spin_of(was[n].turn * now[n].turn.conjugate());
    let (one, mut two) = (apart(0), apart(1));
    // Near half a turn, the shorter way may be the other one from one step to the next.
    let axis = two.normalize_or_zero();
    if (two - axis * TAU).distance_squared(one) < two.distance_squared(one) {
        two -= axis * TAU;
    }
    [one, two]
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Quat;

    const STEP: f32 = 1.0 / 60.0;

    #[test]
    fn a_fade_starts_with_its_difference_and_speed_and_ends_with_neither() {
        let (from, speed) = (Vec3::new(0.3, -0.1, 0.0), Vec3::new(-2.0, 1.0, 4.0));
        let at = |t: f32| {
            let mut fade = Fade::new(from, speed, 0.4);
            fade.pass(t);
            fade.value()
        };
        let h = 1e-3;
        assert_eq!(at(0.0), from);
        assert!((at(h) - at(0.0) - speed * h).length() < 1e-4);
        assert!(at(0.4 - h).length() < 1e-6 && at(0.5) == Vec3::ZERO);
    }

    #[test]
    fn a_fade_knows_its_speed() {
        let mut fade = Fade::new(Vec3::new(0.3, -0.1, 0.0), Vec3::new(-2.0, 1.0, 4.0), 0.4);
        for _ in 0..38 {
            let (before, speed) = (fade.value(), fade.speed());
            fade.pass(0.01);
            let halfway = (speed + fade.speed()) * 0.5;
            assert!(((fade.value() - before) / 0.01 - halfway).length() < 0.02);
        }
    }

    #[test]
    fn a_fade_accelerates_no_more_than_stated() {
        let most = |from: f32, speed: f32, over: f32| {
            let at = |t: f32| {
                let mut fade = Fade::new(Vec3::X * from, Vec3::X * speed, over);
                fade.pass(t);
                fade.value().x
            };
            let h = over / 200.0;
            (1..200)
                .map(|n| {
                    let t = n as f32 * h;
                    ((at(t + h) - 2.0 * at(t) + at(t - h)) / (h * h)).abs()
                })
                .fold(0.0, f32::max)
        };
        assert!((most(1.0, 0.0, 1.0) - PLACE).abs() < 0.1);
        assert!((most(0.0, 1.0, 1.0) - SPEED).abs() < 0.1);
    }

    #[test]
    fn a_bone_keeps_its_place_and_speed_when_the_movement_changes() {
        let was = |t: f32| Rigid::new(Quat::from_rotation_x(2.0 + 3.0 * t), Vec3::Y * (0.5 * t));
        let now = |t: f32| Rigid::new(Quat::from_rotation_y(-0.4 * t), Vec3::Z * t);
        let left = Leftover::between([was(0.0), was(-STEP)], [now(0.0), now(-STEP)], STEP, 0.3);
        let shown = |n: f32| {
            let (mut left, mut bone) = (left, now(n * STEP));
            left.pass(n * STEP);
            left.apply(&mut bone);
            bone
        };
        assert!(shown(0.0).turn.angle_between(was(0.0).turn) < 1e-3);
        assert!((shown(1.0).at - was(1.0 * STEP).at).length() < 5e-4);
        assert!(shown(1.0).turn.angle_between(was(STEP).turn) < 6e-3);
        assert_eq!(shown(18.0), now(18.0 * STEP));
    }

    #[test]
    fn a_difference_of_half_a_turn_does_not_swing_back() {
        let was = |t: f32| Rigid::new(Quat::from_rotation_z(3.1 + 6.0 * t), Vec3::ZERO);
        let still = [Rigid::IDENTITY; 2];
        for start in [0.0, STEP * 0.5, STEP] {
            let left = Leftover::between([was(start), was(start - STEP)], still, STEP, 0.3);
            assert!((left.spin.speed.length() - 6.0).abs() < 0.05, "{:?}", left.spin);
            let without = turn_of(left.spin.value()).conjugate() * was(start).turn;
            assert!(without.angle_between(Quat::IDENTITY) < 1e-2);
        }
    }
}
