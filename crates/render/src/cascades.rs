//! Fits the depth maps of a directional light to the part of the scene that the camera sees.

use crate::{Camera, Shadows};
use glam::{DVec3, Mat4, Vec3, Vec4};

/// Metres towards the light, beyond what the camera sees, in which things still cast shadows.
const CASTERS: f64 = 200.0;
/// Texels around the edge of a map for the filter of the shadow's edge to reach into.
const MARGIN: f64 = 8.0;

/// One depth map and the distances from the camera that it serves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cascade {
    /// Distance along the camera's forward axis.
    pub start: f32,
    pub end: f32,
    /// Width of a texel in metres.
    pub texel: f32,
    /// World to the clip space of the map, by columns. Depth is 1 towards the light.
    pub view_projection: [[f32; 4]; 4],
}

impl Cascade {
    /// World to positions on the map from the top left, 0 to 1, with depth unchanged.
    pub(crate) fn to_map(self) -> Mat4 {
        Mat4::from_cols(
            Vec4::new(0.5, 0.0, 0.0, 0.0),
            Vec4::new(0.0, -0.5, 0.0, 0.0),
            Vec4::new(0.0, 0.0, 1.0, 0.0),
            Vec4::new(0.5, 0.5, 0.0, 1.0),
        ) * Mat4::from_cols_array_2d(&self.view_projection)
    }
}

/// Distances at which the cascades end: between even steps and steps of a constant ratio.
fn ends(near: f32, far: f32, count: u32, split: f32) -> impl Iterator<Item = f32> {
    (1..=count).map(move |i| {
        let share = i as f32 / count as f32;
        let ratio = near * (far / near).powf(share);
        let even = near + (far - near) * share;
        if i == count { far } else { even + (ratio - even) * split }
    })
}

/// `towards` points at the light.
///
/// Each map covers a sphere around its part of the view. The size of the sphere does not change
/// when the camera moves or turns, and its centre moves by whole texels. So a point in the world
/// keeps its place between the texels, and shadows do not crawl.
pub(crate) fn fit(camera: &Camera, shadows: &Shadows, towards: Vec3) -> Vec<Cascade> {
    let towards = towards.as_dvec3().normalize_or(DVec3::Z);
    let pole = if towards.z.abs() < 0.99 { DVec3::Z } else { DVec3::X };
    let across = pole.cross(towards).normalize();
    let up = towards.cross(across);
    let axis = |axis: [f32; 3]| Vec3::from(axis).as_dvec3();
    let far = shadows.distance.clamp(camera.near * 1.001, camera.far);
    let near = f64::from(camera.near);
    let mut start = camera.near;
    let mut cascades = vec![];
    for end in ends(camera.near, far, shadows.cascades, shadows.split) {
        // In the camera's own axes: right, up and forward.
        let corner = |x: f32, y: f32, depth: f32| {
            DVec3::new(f64::from(x) / near, f64::from(y) / near, 1.0) * f64::from(depth)
        };
        let corners = [start, end].map(|depth| {
            [
                corner(camera.left_edge, camera.bottom_edge, depth),
                corner(camera.right_edge, camera.bottom_edge, depth),
                corner(camera.left_edge, camera.top_edge, depth),
                corner(camera.right_edge, camera.top_edge, depth),
            ]
        });
        let middle = corners.map(|c| c.iter().sum::<DVec3>() / 4.0);
        // The point between the two middles that is as far from the near corners as from the far
        // ones, or the far middle if there is none.
        let line = middle[1] - middle[0];
        let gap =
            |c: [DVec3; 4], m: DVec3| c.iter().map(|c| c.distance_squared(m)).fold(0.0, f64::max);
        let length = line.length_squared();
        let t = 0.5 + (gap(corners[1], middle[1]) - gap(corners[0], middle[0])) / (2.0 * length);
        let center = middle[0] + line * t.clamp(0.0, 1.0);
        let radius = corners.as_flattened().iter().map(|c| c.distance(center)).fold(0.0, f64::max);

        let resolution = f64::from(shadows.resolution);
        let half = radius * resolution / (resolution - 2.0 * MARGIN);
        let texel = 2.0 * half / resolution;
        let world = axis(camera.position)
            + axis(camera.right) * center.x
            + axis(camera.up) * center.y
            + axis(camera.forward) * center.z;
        let snapped = |axis: DVec3| (axis.dot(world) / texel).floor() * texel;
        let lowest = towards.dot(world) - radius;
        let depth = 2.0 * radius + CASTERS;
        let row =
            |axis: DVec3, offset: f64, scale: f64| (axis * scale).extend(-offset * scale).as_vec4();
        let rows = Mat4::from_cols(
            row(across, snapped(across), 1.0 / half),
            row(up, snapped(up), 1.0 / half),
            row(towards, lowest, 1.0 / depth),
            Vec4::W,
        );
        cascades.push(Cascade {
            start,
            end,
            texel: texel as f32,
            view_projection: rows.transpose().to_cols_array_2d(),
        });
        start = end;
    }
    cascades
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_cascade_ends_at_the_shadow_distance() {
        assert_eq!(ends(0.1, 80.0, 4, 0.8).last(), Some(80.0));
        assert_eq!(ends(1.0, 5.0, 4, 0.0).collect::<Vec<_>>(), [2.0, 3.0, 4.0, 5.0]);
        assert_eq!(ends(1.0, 16.0, 2, 1.0).collect::<Vec<_>>(), [4.0, 16.0]);
    }
}
