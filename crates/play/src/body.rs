//! Figures whose bones a script gives, step by step, and what they look like in between.

use glam::{Affine3A, Quat, Vec3, Vec3A};
use std::{path::PathBuf, sync::Arc};

/// A bone as a script gives it, in the world. `turn` and `size` are those since the pose the model
/// was made in, whatever axes its file gives the bones.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bone {
    pub place: Vec3A,
    pub turn: Quat,
    pub size: Vec3A,
}

/// Numbers that a script gives for each bone: place, turn as x y z w, size.
pub const NUMBERS: usize = 10;

impl Bone {
    /// How everything on the bone has moved since the model stood at rest, with the bone at `rest`.
    fn movement(&self, rest: Vec3) -> Affine3A {
        Affine3A::from_scale_rotation_translation(self.size.into(), self.turn, self.place.into())
            * Affine3A::from_translation(-rest)
    }

    /// Part of the way to another bone. Place and size go in a straight line. So do the four numbers
    /// of the turn, from whichever sign of it is nearer, and are then brought back to length 1.
    ///
    /// Scripts do the same sum to put things on a body, so it is part of the interface.
    fn towards(&self, other: &Self, part: f32) -> Self {
        let near = if self.turn.dot(other.turn) < 0.0 { -self.turn } else { self.turn };
        Self {
            place: self.place.lerp(other.place, part),
            turn: Quat::from_vec4(glam::Vec4::from(near).lerp(other.turn.into(), part)).normalize(),
            size: self.size.lerp(other.size, part),
        }
    }
}

/// What a kind of body is made of.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Figure {
    pub names: Vec<String>,
    /// Where each bone starts in the pose the model was made in: at the origin, facing +Y.
    pub rest: Vec<Vec3>,
    pub parts: Vec<Part>,
    /// The model file it comes from, if a script did not give the parts itself.
    pub file: Option<PathBuf>,
}

/// Triangles of one material.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// What its material is called, for a surface that a plugin puts on it.
    pub material: String,
    pub corners: Vec<Corner>,
    /// Linear, multiplied with the corners' colours. May exceed 1 for something that glows.
    pub color: [f32; 3],
    pub roughness: f32,
    pub reflectance: f32,
    /// Shows its colour without light or shadow.
    pub glows: bool,
    pub two_sided: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corner {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    /// sRGB.
    pub color: [u8; 3],
    pub bones: [u16; 4],
    pub weights: [f32; 4],
}

#[derive(Clone, Debug)]
pub struct Body {
    pub figure: Arc<Figure>,
    before: Vec<Bone>,
    now: Vec<Bone>,
    /// The step that `now` belongs to.
    step: u64,
    /// Nothing leads from `before` to `now`.
    cut: bool,
    cuts: u64,
}

impl Body {
    pub fn new(figure: Arc<Figure>) -> Self {
        Self { figure, before: vec![], now: vec![], step: 0, cut: true, cuts: 0 }
    }

    /// Takes the bones at the end of a step. `cut` says that they did not get there by moving.
    pub fn pose(&mut self, step: u64, bones: impl Iterator<Item = Bone>, cut: bool) {
        // The last pose within a step counts.
        if self.step != step || self.now.is_empty() {
            std::mem::swap(&mut self.before, &mut self.now);
            self.cut = self.before.is_empty();
            self.cuts += u64::from(self.cut);
        }
        if cut && !self.cut {
            self.cut = true;
            self.cuts += 1;
        }
        self.now.clear();
        self.now.extend(bones);
        self.step = step;
    }

    /// A body is drawn once it has a pose.
    pub fn posed(&self) -> bool {
        !self.now.is_empty()
    }

    /// Goes up whenever the body gets somewhere without moving there. What compares two pictures
    /// must not see a movement then.
    pub fn cuts(&self) -> u64 {
        self.cuts
    }

    pub fn bones(&self) -> &[Bone] {
        &self.now
    }

    /// The bones in a picture that lies `part` of the way from the step before `step` to `step`.
    pub fn between(&self, step: u64, part: f64) -> impl Iterator<Item = Bone> {
        let still = self.cut || self.step != step;
        self.now.iter().enumerate().map(move |(i, now)| {
            if still { *now } else { self.before[i].towards(now, part as f32) }
        })
    }

    /// The same as matrices from the model at rest to the world, as drawing needs them.
    pub fn joints(&self, step: u64, part: f64) -> impl Iterator<Item = Affine3A> {
        self.between(step, part).zip(&self.figure.rest).map(|(bone, rest)| bone.movement(*rest))
    }
}

/// Reads the numbers of [`Body::pose`]. The error is the index of a number that cannot be used.
pub fn read_bones(values: &[f64], bones: &mut Vec<Bone>) -> Result<(), usize> {
    bones.clear();
    if let Some(bad) = values.iter().position(|v| !v.is_finite() || v.abs() > 1e30) {
        return Err(bad);
    }
    for (i, v) in values.as_chunks::<NUMBERS>().0.iter().enumerate() {
        let v3 = |at: usize| Vec3::new(v[at] as f32, v[at + 1] as f32, v[at + 2] as f32);
        let turn = glam::DQuat::from_xyzw(v[3], v[4], v[5], v[6]);
        let length = turn.length();
        if length < 1e-6 {
            return Err(i * NUMBERS + 3);
        }
        let turn = (turn / length).as_quat();
        bones.push(Bone { place: v3(0).into(), turn, size: v3(7).into() });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::{FRAC_PI_2, PI};

    fn bone(x: f32, angle: f32) -> Bone {
        Bone { place: Vec3A::X * x, turn: Quat::from_rotation_z(angle), size: Vec3A::ONE }
    }

    fn body() -> Body {
        Body::new(Arc::new(Figure { rest: vec![Vec3::Z], ..Figure::default() }))
    }

    fn at(body: &Body, step: u64, part: f64) -> Bone {
        body.between(step, part).next().unwrap()
    }

    #[test]
    fn a_picture_between_two_steps_shows_bones_between_them() {
        let mut body = body();
        body.pose(1, [bone(0.0, 0.0)].into_iter(), false);
        body.pose(2, [bone(1.0, FRAC_PI_2)].into_iter(), false);
        let half = at(&body, 2, 0.5);
        assert!((half.place.x - 0.5).abs() < 1e-6);
        assert!(half.turn.angle_between(Quat::from_rotation_z(FRAC_PI_2 / 2.0)) < 1e-3);
        assert_eq!((at(&body, 2, 0.0), at(&body, 2, 1.0).place.x), (bone(0.0, 0.0), 1.0));
    }

    #[test]
    fn a_turn_goes_the_shorter_way() {
        let mut body = body();
        // From 170 to 190 degrees, the second given with all its signs the other way round.
        let (a, b) = (bone(0.0, PI * 17.0 / 18.0), bone(0.0, PI * 19.0 / 18.0));
        for b in [b, Bone { turn: -b.turn, ..b }] {
            body.pose(1, [a].into_iter(), true);
            body.pose(2, [b].into_iter(), false);
            assert!(at(&body, 2, 0.5).turn.angle_between(Quat::from_rotation_z(PI)) < 1e-3);
        }
    }

    #[test]
    fn a_bone_at_rest_moves_nothing_and_a_turned_one_turns_around_its_start() {
        let mut body = body();
        let rest = Bone { place: Vec3A::Z, ..bone(0.0, 0.0) };
        body.pose(1, [rest].into_iter(), true);
        assert_eq!(body.joints(1, 1.0).next(), Some(Affine3A::IDENTITY));
        body.pose(2, [Bone { turn: Quat::from_rotation_x(PI), ..rest }].into_iter(), true);
        let head = body.joints(2, 1.0).next().unwrap().transform_point3(Vec3::Z * 3.0);
        assert!(head.distance(-Vec3::Z) < 1e-6, "{head}");
    }

    #[test]
    fn a_cut_shows_nothing_in_between() {
        let mut body = body();
        body.pose(1, [bone(0.0, 0.0)].into_iter(), false);
        body.pose(2, [bone(1.0, 0.0)].into_iter(), false);
        let cuts = body.cuts();
        body.pose(3, [bone(50.0, 0.0)].into_iter(), true);
        assert_eq!((at(&body, 3, 0.1).place.x, body.cuts()), (50.0, cuts + 1));
        body.pose(4, [bone(51.0, 0.0)].into_iter(), false);
        assert_eq!((at(&body, 4, 0.5).place.x, body.cuts()), (50.5, cuts + 1));
    }

    #[test]
    fn a_body_that_gets_no_pose_stands_still() {
        let mut body = body();
        body.pose(1, [bone(0.0, 0.0)].into_iter(), false);
        body.pose(2, [bone(1.0, 0.0)].into_iter(), false);
        assert_eq!(at(&body, 3, 0.5).place.x, 1.0);
        body.pose(5, [bone(2.0, 0.0)].into_iter(), false);
        assert_eq!(at(&body, 5, 0.5).place.x, 1.5);
    }

    #[test]
    fn numbers_that_are_no_bone_are_found() {
        let good = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
        let mut bones = vec![];
        let mut read = |at: usize, value: f64| {
            let mut values = [good, good].concat();
            values[at] = value;
            read_bones(&values, &mut bones)
        };
        assert_eq!(read(0, 2.0), Ok(()));
        assert_eq!(read(17, f64::NAN), Err(17));
        assert_eq!(read(4, f64::INFINITY), Err(4));
        assert_eq!(read(16, 0.0), Err(13));
    }
}
