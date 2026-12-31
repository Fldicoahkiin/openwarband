//! Where people carry what they do not hold, by `itcf_carry_` in `header_items.py`.
//!
//! The places are fixed in the program of the original. `carry_positions.txt` in OpenBRF, by cmpxchg8b, has them too.

use glam::{Affine3A, Quat, Vec3};
use std::f32::consts::PI;

const WAIST: &str = "abdomen";
const BACK: &str = "thorax";
const THIGH: &str = "thigh.R";

/// How far something is moved along itself in the end.
#[derive(Clone, Copy)]
enum Slides {
    By(f32),
    /// By so many metres less than it is long.
    ByEnd(f32),
}
use Slides::{By, ByEnd};

/// A bone, metres from it, turns around the axes one after the other in radians, and how far it slides then.
type Place = (&'static str, [f32; 3], &'static [(char, f32)], Slides);

const fn degrees(turn: f32) -> f32 {
    turn * PI / 180.0
}

/// By the bits `itcf_carry_mask`, moved down by 28. The second number is a group: of all that belongs to one, only
/// one thing is seen.
#[rustfmt::skip]
const PLACES: [(u8, u8, Place); 23] = [
    (1, 1, (WAIST, [0.24, 0.1, 0.1], &[('y', degrees(88.2)), ('z', -2.2), ('x', 0.12), ('y', -0.2)], By(0.0))),
    (2, 1, (WAIST, [0.21, 0.12, 0.14], &[('y', degrees(82.8)), ('z', 1.0), ('y', PI + 0.2)], ByEnd(0.3))),
    (3, 7, (WAIST, [0.04, 0.25, 0.15], &[('y', degrees(9.0)), ('z', -2.5), ('y', -0.05)], By(0.0))),
    (4, 8, (WAIST, [-0.04, 0.25, 0.15], &[('y', degrees(-189.0)), ('z', -2.5), ('y', 0.05)], By(0.0))),
    (5, 4, (WAIST, [-0.21, 0.15, 0.0], &[('y', degrees(82.8)), ('z', -2.5), ('y', -0.2)], By(0.0))),
    (6, 4, (WAIST, [-0.05, 0.03, -0.19], &[('y', degrees(9.0)), ('z', 1.1), ('y', PI)], By(0.0))),
    (7, 4, (WAIST, [-0.23, 0.05, 0.0], &[('y', degrees(82.8)), ('z', 0.5), ('y', -0.05), ('x', 0.2)], By(0.0))),
    (8, 5, (BACK, [-0.05, 0.02, -0.17], &[('z', degrees(21.6))], By(0.0))),
    (9, 9, (THIGH, [-0.1, 0.0, 0.05], &[('y', degrees(-90.0)), ('z', degrees(54.0)), ('y', -0.1)], By(0.0))),
    (10, 7, (WAIST, [-0.07, 0.25, 0.15], &[('y', degrees(9.0)), ('z', -1.5), ('y', -0.05)], By(0.0))),
    (11, 10, (WAIST, [0.26, 0.03, -0.1], &[('y', degrees(-252.0)), ('x', -0.25), ('z', degrees(-48.6))], By(0.0))),
    (12, 1, (WAIST, [0.21, 0.12, 0.14], &[('y', degrees(82.8)), ('z', 1.0), ('y', PI + 0.2)], ByEnd(0.1))),
    (16, 5, (BACK, [-0.19, 0.29, -0.17], &[('z', degrees(32.4)), ('y', PI)], ByEnd(0.3))),
    (17, 5, (BACK, [-0.19, 0.29, -0.17], &[('z', degrees(-147.6))], By(0.0))),
    (18, 0, (BACK, [-0.19, 0.04, -0.18], &[('y', degrees(189.0)), ('z', degrees(63.0))], By(0.0))),
    (19, 0, (BACK, [-0.22, -0.06, -0.2], &[('y', degrees(-179.82)), ('z', degrees(63.0))], By(0.0))),
    (20, 3, (WAIST, [0.18, -0.1, -0.1], &[('y', degrees(126.0))], By(0.0))),
    (21, 6, (BACK, [0.19, 0.34, -0.155], &[('z', degrees(-32.4)), ('y', degrees(81.0)), ('z', 0.1)], ByEnd(-0.5))),
    (22, 6, (BACK, [-0.05, 0.0, -0.19], &[('z', degrees(-32.4)), ('y', degrees(-90.0))], By(0.0))),
    (23, 5, (BACK, [-0.19, 0.29, -0.17], &[('z', degrees(32.4))], By(-0.67))),
    (24, 0, (BACK, [-0.06, 0.18, -0.2], &[('y', degrees(-189.0)), ('z', degrees(90.0))], By(0.0))),
    (33, 1, (WAIST, [0.23, 0.15, 0.23], &[('y', degrees(-82.8)), ('z', 1.5), ('y', -0.2)], By(0.0))),
    (34, 2, (WAIST, [0.05, 0.19, 0.24], &[('y', degrees(-126.0)), ('z', 1.8), ('y', -0.2)], By(0.0))),
];

/// Where something hangs.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Hangs {
    pub bone: &'static str,
    /// Its place as seen from there.
    pub offset: Affine3A,
    pub group: u8,
}

/// Where something hangs that is so many metres long. Nothing for what cannot be carried.
pub(crate) fn hangs(carries: u8, length: f32) -> Option<Hangs> {
    let &(_, group, (bone, at, turns, slides)) = PLACES.iter().find(|(own, ..)| *own == carries)?;
    let turned = turns.iter().fold(Quat::IDENTITY, |all, &(axis, turn)| {
        all * match axis {
            'x' => Quat::from_rotation_x(turn),
            'y' => Quat::from_rotation_y(turn),
            _ => Quat::from_rotation_z(turn),
        }
    });
    let slides = match slides {
        By(far) => far,
        ByEnd(far) => far - length,
    };
    let at = Vec3::from(at) + turned * Vec3::Y * slides;
    Some(Hangs { bone, offset: Affine3A::from_rotation_translation(turned, at), group })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_weapons_end_where_short_ones_do() {
        // The upper end of an axe on the back is in the same place, however long it is.
        let end = |length: f32| {
            let hangs = hangs(16, length).unwrap();
            (hangs.bone, hangs.offset.transform_point3(Vec3::Y * length))
        };
        assert_eq!((end(0.6).0, end(1.5).0), (BACK, BACK));
        assert!(end(0.6).1.distance(end(1.5).1) < 1e-5);
        assert!(hangs(0, 1.0).is_none() && hangs(99, 1.0).is_none());
    }
}
