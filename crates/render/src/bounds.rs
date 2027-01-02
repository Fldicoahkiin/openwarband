//! Boxes around what is drawn, to leave out what a pass cannot see.

use crate::{Affine, Vertex};
use glam::{Mat4, Vec3, Vec4, Vec4Swizzles};

/// A box along the axes of the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Bounds {
    pub center: Vec3,
    /// From the centre to the sides.
    pub extent: Vec3,
}

/// Where a mesh can be, without looking at its vertices again.
#[derive(Clone, Debug)]
pub(crate) struct MeshBounds {
    rest: Bounds,
    /// A sphere for each joint around the vertices that it moves.
    joints: Vec<(u32, Vec3, f32)>,
}

impl Bounds {
    fn around(points: impl Iterator<Item = Vec3>) -> Self {
        let (low, high) = points
            .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(low, high), p| (low.min(p), high.max(p)));
        Self { center: (low + high) * 0.5, extent: (high - low) * 0.5 }
    }
}

fn rows(m: &Affine) -> [Vec4; 3] {
    m.0.map(Vec4::from)
}

fn point(m: &[Vec4; 3], p: Vec3) -> Vec3 {
    let p = p.extend(1.0);
    Vec3::new(m[0].dot(p), m[1].dot(p), m[2].dot(p))
}

/// The most that a transform makes anything longer. Exact for turns and scaling along the axes,
/// and too much for anything that skews.
fn growth(m: &[Vec4; 3]) -> f32 {
    // Of the matrix times its transpose, the diagonal and what lies beside it. The largest sum of
    // a row bounds the square of the norm.
    let sum = |[a, b, c]: [Vec4; 3]| a + b + c;
    let diagonal = sum(m.map(|row| row * row));
    let beside = sum(m.map(|row| row * row.yzxw())).abs();
    (diagonal + beside + beside.zxyw()).xyz().max_element().sqrt()
}

impl MeshBounds {
    pub fn new(vertices: &[Vertex]) -> Self {
        let position = |v: &Vertex| Vec3::from(v.position);
        let rest = Bounds::around(vertices.iter().map(position));
        let mut boxes: Vec<Option<(Vec3, Vec3)>> = vec![];
        let moved = |v: &Vertex| {
            let pairs = v.joints.into_iter().zip(v.weights);
            pairs.filter(|(_, weight)| *weight > 0.0).map(|(joint, _)| usize::from(joint))
        };
        for vertex in vertices {
            let p = position(vertex);
            for joint in moved(vertex) {
                boxes.resize(boxes.len().max(joint + 1), None);
                let (low, high) = boxes[joint].unwrap_or((p, p));
                boxes[joint] = Some((low.min(p), high.max(p)));
            }
        }
        let mut radii = vec![0f32; boxes.len()];
        let centers: Vec<_> =
            boxes.iter().map(|b| b.map(|(low, high)| (low + high) * 0.5)).collect();
        for vertex in vertices {
            for joint in moved(vertex) {
                if let Some(center) = centers[joint] {
                    radii[joint] = radii[joint].max(center.distance(position(vertex)));
                }
            }
        }
        let joints = (0..).zip(centers.into_iter().zip(radii));
        let joints = joints.filter_map(|(i, (center, radius))| Some((i, center?, radius)));
        Self { rest, joints: joints.collect() }
    }

    /// For each joint that moves some vertices its number, and the middle and the radius of a sphere around them.
    pub fn reaches(&self) -> impl Iterator<Item = (u32, Vec3, f32)> {
        self.joints.iter().copied()
    }

    /// The box around the mesh at a place, moved by joints if there are any.
    pub fn at(&self, place: &Affine, joints: &[Affine]) -> Bounds {
        let place = rows(place);
        if joints.is_empty() || self.joints.is_empty() {
            let reach = place.map(|row| row.xyz().abs().dot(self.rest.extent));
            return Bounds { center: point(&place, self.rest.center), extent: reach.into() };
        }
        // A blended vertex lies between the places its joints would move it to.
        let growth_here = growth(&place);
        let spheres = self.joints.iter().map(|&(joint, center, radius)| {
            let joint = rows(&joints[joint as usize]);
            (point(&place, point(&joint, center)), radius * growth(&joint) * growth_here)
        });
        let (low, high) = spheres
            .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(low, high), (center, radius)| {
                (low.min(center - radius), high.max(center + radius))
            });
        Bounds { center: (low + high) * 0.5, extent: (high - low) * 0.5 }
    }
}

/// The six planes around what a camera or a light sees, four at a time: X, Y, Z and distance of each,
/// and then the first three without their sign. Two that nothing lies behind fill up the second set.
pub(crate) struct Planes([[Vec4; 7]; 2]);

impl Planes {
    pub fn new(view_projection: &Mat4) -> Self {
        let [x, y, z, w] = view_projection.transpose().to_cols_array_2d().map(Vec4::from);
        let sets = [[w + x, w - x, w + y, w - y], [z, w - z, Vec4::W, Vec4::W]];
        Self(sets.map(|[a, b, c, d]| {
            let [x, y, z, w] =
                Mat4::from_cols(a, b, c, d).transpose().to_cols_array_2d().map(Vec4::from);
            [x, y, z, w, x.abs(), y.abs(), z.abs()]
        }))
    }

    /// False only for a box that is entirely outside.
    pub fn see(&self, bounds: &Bounds) -> bool {
        let Bounds { center, extent } = *bounds;
        // A box with a NaN is in front of no plane and behind none, and stays in.
        !self.0.iter().any(|[x, y, z, w, ax, ay, az]| {
            let middle = x * center.x + y * center.y + z * center.z + w;
            let reach = ax * extent.x + ay * extent.y + az * extent.z;
            (middle + reach).cmplt(Vec4::ZERO).any()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Camera;
    use glam::{Affine3A, Quat};

    fn vertex(position: [f32; 3], joint: u16) -> Vertex {
        let weights = [1.0, 0.0, 0.0, 0.0];
        Vertex { position, joints: [joint; 4], weights, ..bytemuck::Zeroable::zeroed() }
    }

    fn sees(position: Vec3) -> bool {
        let camera = Camera::look_at(Vec3::ZERO, Vec3::Y, 1.0, 1.0, 0.1, 100.0);
        let bounds = MeshBounds::new(&[vertex([-1.0; 3], 0), vertex([1.0; 3], 0)]);
        let place = Affine3A::from_translation(position).into();
        Planes::new(&camera.view_projection().unwrap()).see(&bounds.at(&place, &[]))
    }

    #[test]
    fn only_boxes_that_reach_into_the_view_are_seen() {
        assert!(sees(Vec3::Y * 50.0));
        assert!(sees(Vec3::Y * 100.5), "reaches in over the far plane");
        assert!(!sees(Vec3::Y * 102.0));
        assert!(!sees(Vec3::Y * -5.0));
        assert!(!sees(Vec3::new(40.0, 50.0, 0.0)));
    }

    #[test]
    fn joints_carry_the_box_along() {
        let bounds = MeshBounds::new(&[vertex([0.0, 0.0, 1.0], 1), vertex([0.0, 0.0, 2.0], 1)]);
        let turned = Affine3A::from_quat(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2));
        let at = bounds.at(&Affine::IDENTITY, &[Affine::IDENTITY, turned.into()]);
        // Up becomes backwards.
        assert!(at.center.distance(Vec3::new(0.0, -1.5, 0.0)) < 1e-5);
        assert!((at.extent.y - 0.5).abs() < 1e-5);
    }
}
