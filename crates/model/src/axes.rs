//! From the axes and the unit of a file to those of the engine.

use glam::{Affine3A, Mat3A, Quat, Vec3, Vec3A};

/// A change of axes and unit. Every engine axis is one of the file's axes, forwards or backwards,
/// so translations, rotations and scales along the axes stay what they are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Space {
    /// For X, Y and Z of the engine: the file's axis and its sign.
    from: [(usize, f32); 3],
    /// Metres per unit of the file.
    pub scale: f32,
    /// -1 between a left-handed and a right-handed system.
    hand: f32,
}

impl Space {
    /// The engine's own: X to a figure's right, Y ahead of it, Z up, metres.
    pub const ENGINE: Self = Self { from: [(0, 1.0), (1, 1.0), (2, 1.0)], scale: 1.0, hand: 1.0 };
    /// Y up, figures facing +Z, metres.
    pub const GLTF: Self = Self { from: [(0, -1.0), (2, 1.0), (1, 1.0)], scale: 1.0, hand: 1.0 };
    /// Left-handed, Y up, figures facing -Z. One unit is 8 centimetres.
    pub const MMD: Self = Self { from: [(0, -1.0), (2, -1.0), (1, 1.0)], scale: 0.08, hand: -1.0 };

    /// `right`, `front` and `up` are where a figure's right hand, its face and the sky are in the
    /// file: an axis from 0 to 2 and a sign. Nothing if two of them are the same axis.
    pub fn new(
        right: (usize, f32),
        front: (usize, f32),
        up: (usize, f32),
        scale: f32,
    ) -> Option<Self> {
        let from = [right, front, up];
        if from.iter().any(|(axis, _)| *axis > 2)
            || right.0 == front.0
            || front.0 == up.0
            || up.0 == right.0
        {
            return None;
        }
        let row = |(axis, sign): (usize, f32)| Vec3::AXES[axis] * sign;
        let hand = row(right).cross(row(front)).dot(row(up));
        Some(Self { from, scale, hand })
    }

    /// As [`Self::new`] for a right-handed file, where the right side follows from the other two.
    pub fn facing(front: (usize, f32), up: (usize, f32), scale: f32) -> Option<Self> {
        let right = [0, 1, 2].into_iter().find(|axis| *axis != front.0 && *axis != up.0)?;
        let row = |(axis, sign): (usize, f32)| Vec3::AXES[axis] * sign;
        let sign = row(front).cross(row(up))[right];
        Self::new((right, sign), front, up, scale)
    }

    pub fn with_scale(self, scale: f32) -> Self {
        Self { scale, ..self }
    }

    /// From the engine back to the file.
    pub fn inverse(&self) -> Self {
        Self {
            from: [0, 1, 2].map(|file| self.axis(file)),
            scale: 1.0 / self.scale,
            hand: self.hand,
        }
    }

    /// Whether triangles have to be turned round to keep their front.
    pub fn mirrors(&self) -> bool {
        self.hand < 0.0
    }

    pub fn direction(&self, v: Vec3) -> Vec3 {
        let v = v.to_array();
        Vec3::from(self.from.map(|(axis, sign)| v[axis] * sign))
    }

    pub fn point(&self, v: Vec3) -> Vec3 {
        self.direction(v) * self.scale
    }

    /// An axis that things turn around, or a speed of turning.
    pub fn turning(&self, v: Vec3) -> Vec3 {
        self.direction(v) * self.hand
    }

    pub fn rotation(&self, q: Quat) -> Quat {
        let v = self.turning(q.xyz());
        Quat::from_xyzw(v.x, v.y, v.z, q.w)
    }

    /// Factors along the axes, or half the sides of a box.
    pub fn factors(&self, v: Vec3) -> Vec3 {
        let v = v.to_array();
        Vec3::from(self.from.map(|(axis, _)| v[axis]))
    }

    /// Where an axis of the file goes: the engine's axis and the sign.
    pub fn axis(&self, file: usize) -> (usize, f32) {
        let engine = self.from.iter().position(|(axis, _)| *axis == file).unwrap_or(file);
        (engine, self.from[engine].1)
    }

    /// As [`Self::axis`], for an angle around it.
    pub fn turning_axis(&self, file: usize) -> (usize, f32) {
        let (engine, sign) = self.axis(file);
        (engine, sign * self.hand)
    }

    pub fn affine(&self, m: Affine3A) -> Affine3A {
        let columns = m.matrix3.to_cols_array_2d();
        let mut out = [[0.0; 3]; 3];
        for (column, (from_column, column_sign)) in self.from.into_iter().enumerate() {
            for (row, (from_row, row_sign)) in self.from.into_iter().enumerate() {
                out[column][row] = columns[from_column][from_row] * column_sign * row_sign;
            }
        }
        Affine3A {
            matrix3: Mat3A::from_cols_array_2d(&out),
            translation: Vec3A::from(self.point(m.translation.into())),
        }
    }

    /// Limits along the file's axes, or of angles around them. A backward axis swaps the two ends.
    pub fn limits(&self, low: Vec3, high: Vec3, angles: bool) -> [Vec3; 2] {
        let (low, high) = (low.to_array(), high.to_array());
        let mut out = [[0.0; 3]; 2];
        for (file, (l, h)) in low.into_iter().zip(high).enumerate() {
            let (engine, sign) = if angles { self.turning_axis(file) } else { self.axis(file) };
            let scale = if angles { 1.0 } else { self.scale };
            let ends = if sign < 0.0 { [-h, -l] } else { [l, h] };
            out[0][engine] = ends[0] * scale;
            out[1][engine] = ends[1] * scale;
        }
        out.map(Vec3::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RIGHT: Vec3 = Vec3::X;
    const AHEAD: Vec3 = Vec3::Y;
    const UP: Vec3 = Vec3::Z;

    #[test]
    fn a_figure_in_a_gltf_file_faces_ahead() {
        assert_eq!(Space::GLTF.direction(Vec3::Z), AHEAD);
        assert_eq!(Space::GLTF.direction(Vec3::Y), UP);
        assert_eq!(Space::GLTF.direction(Vec3::NEG_X), RIGHT);
    }

    #[test]
    fn a_figure_in_an_mmd_file_faces_ahead() {
        assert_eq!(Space::MMD.direction(Vec3::NEG_Z), AHEAD);
        assert_eq!(Space::MMD.direction(Vec3::Y), UP);
        assert_eq!(Space::MMD.direction(Vec3::NEG_X), RIGHT);
        assert!(Space::MMD.mirrors());
    }

    #[test]
    fn turning_a_point_gives_the_same_place_in_both_systems() {
        let turn = Quat::from_xyzw(0.1, -0.7, 0.3, 0.6).normalize();
        let point = Vec3::new(1.0, 2.0, 3.0);
        for space in [Space::GLTF, Space::MMD] {
            let there = space.point(turn * point);
            let here = space.rotation(turn) * space.point(point);
            assert!((there - here).length() < 1e-5, "{space:?}");
        }
    }

    #[test]
    fn an_affine_transform_gives_the_same_place_in_both_systems() {
        let matrix = Affine3A::from_scale_rotation_translation(
            Vec3::new(1.0, 2.0, 0.5),
            Quat::from_xyzw(0.5, 0.1, -0.3, 0.7).normalize(),
            Vec3::new(4.0, 5.0, 6.0),
        );
        let point = Vec3::new(1.0, -2.0, 3.0);
        for space in [Space::GLTF, Space::MMD] {
            let there = space.point(matrix.transform_point3(point));
            let here = space.affine(matrix).transform_point3(space.point(point));
            assert!((there - here).length() < 1e-4, "{space:?}");
        }
    }

    #[test]
    fn an_angle_around_an_axis_of_the_file_turns_the_same_way() {
        for space in [Space::GLTF, Space::MMD] {
            for file in 0..3 {
                let there = space.rotation(Quat::from_axis_angle(Vec3::AXES[file], 0.4));
                let (engine, sign) = space.turning_axis(file);
                let here = Quat::from_axis_angle(Vec3::AXES[engine], 0.4 * sign);
                assert!(there.abs_diff_eq(here, 1e-6), "{space:?} {file}");
            }
        }
    }

    #[test]
    fn the_way_back_undoes_the_way_there() {
        let turn = Quat::from_xyzw(0.5, 0.1, -0.3, 0.7).normalize();
        for space in [Space::GLTF, Space::MMD] {
            let back = space.inverse();
            assert!(back.rotation(space.rotation(turn)).abs_diff_eq(turn, 1e-6));
            let point = Vec3::new(1.0, 2.0, 3.0);
            assert!((back.point(space.point(point)) - point).length() < 1e-5);
        }
    }

    #[test]
    fn the_right_side_follows_from_front_and_up() {
        assert_eq!(Space::facing((2, 1.0), (1, 1.0), 1.0), Some(Space::GLTF));
        assert_eq!(Space::facing((1, 1.0), (2, 1.0), 1.0), Some(Space::ENGINE));
        assert!(!Space::facing((1, -1.0), (2, 1.0), 1.0).unwrap().mirrors());
    }

    #[test]
    fn two_directions_along_one_axis_are_refused() {
        assert_eq!(Space::new((0, 1.0), (0, -1.0), (2, 1.0), 1.0), None);
    }
}
