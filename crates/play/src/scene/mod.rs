//! What stands in the way: ground, walls and whatever a script adds.
//!
//! Answers depend on the triangles alone. The order in which triangles and shapes came in changes
//! no bit of them.

mod contact;
mod route;
mod solid;
mod walk;

use contact::Capsule;
use glam::{DVec3, Vec3};
pub use route::{NoRoute, Route};
use solid::{Found, Solid};
use std::collections::BTreeMap;
pub use walk::{Walk, Walker};

/// A shape that has been added, until it is removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ShapeId(pub u32);

/// An index into [`Scene::material`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MaterialId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    pub height: f64,
    /// Upwards.
    pub normal: DVec3,
    pub material: MaterialId,
}

/// Where a ray or a capsule meets something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// From 0 to 1, how much of the way is free.
    pub share: f64,
    /// Where the surface is touched.
    pub point: DVec3,
    /// Away from the surface.
    pub normal: DVec3,
    pub material: MaterialId,
    /// The way out, for a capsule that is inside something from the start.
    pub out: Option<DVec3>,
}

/// The ground may be this far above the place that is asked about. Heights that went through
/// smaller numbers and back do not lose the ground they came from.
const GROUND_SLACK: f64 = 1e-3;

/// Surfaces that a capsule is moved off, one after the other, to get it out of a corner.
const MOST_PUSHES: usize = 16;

#[derive(Debug, Default)]
pub struct Scene {
    shapes: BTreeMap<ShapeId, Solid>,
    next: u32,
    materials: Vec<String>,
    changes: u64,
}

impl Scene {
    /// Another number as soon as a shape has come or gone.
    pub fn changes(&self) -> u64 {
        self.changes
    }

    pub fn has_shape(&self, id: ShapeId) -> bool {
        self.shapes.contains_key(&id)
    }

    /// The corners of all triangles of every shape.
    pub fn shapes(&self) -> impl Iterator<Item = (ShapeId, &[[Vec3; 3]])> {
        self.shapes.iter().map(|(id, solid)| (*id, solid.corners()))
    }

    /// Three corners make a triangle. Both of its sides count.
    pub fn add_shape(&mut self, corners: &[Vec3], material: &str) -> ShapeId {
        let material = self.material_id(material);
        self.add(corners, &vec![material.0; corners.len() / 3])
    }

    /// With a material for each triangle.
    pub fn add_mixed_shape(&mut self, corners: &[Vec3], materials: &[MaterialId]) -> ShapeId {
        let materials: Vec<u32> = materials.iter().map(|m| m.0).collect();
        self.add(corners, &materials)
    }

    fn add(&mut self, corners: &[Vec3], materials: &[u32]) -> ShapeId {
        let id = ShapeId(self.next);
        self.next += 1;
        self.changes += 1;
        self.shapes.insert(id, Solid::new(corners, materials));
        id
    }

    pub fn remove_shape(&mut self, id: ShapeId) -> bool {
        self.changes += 1;
        self.shapes.remove(&id).is_some()
    }

    pub fn material_id(&mut self, name: &str) -> MaterialId {
        let at = self.materials.iter().position(|m| m == name).unwrap_or_else(|| {
            self.materials.push(name.to_owned());
            self.materials.len() - 1
        });
        MaterialId(at as u32)
    }

    pub fn material(&self, id: MaterialId) -> &str {
        &self.materials[id.0 as usize]
    }

    pub fn materials(&self) -> &[String] {
        &self.materials
    }

    pub fn triangles(&self) -> usize {
        self.shapes.values().map(Solid::triangles).sum()
    }

    /// The height of the lowest floor or slope, if there is any. Walls may reach deeper.
    pub fn lowest_floor(&self) -> Option<f64> {
        self.shapes.values().filter_map(Solid::lowest_floor).reduce(f32::min).map(f64::from)
    }

    fn first(&self, look: impl Fn(&Solid, Option<Found>, &Names) -> Option<Found>) -> Option<Hit> {
        let names = |a: u32, b: u32| self.materials[a as usize].cmp(&self.materials[b as usize]);
        let found = self.shapes.values().fold(None, |best, solid| look(solid, best, &names))?;
        Some(Hit {
            share: found.share,
            point: found.contact.point,
            normal: found.contact.normal,
            material: MaterialId(found.material),
            out: (found.depth > 0.0).then_some(found.contact.normal * found.depth),
        })
    }

    /// The highest surface below a place, at most `reach` down.
    pub fn ground(&self, place: DVec3, reach: f64) -> Option<Ground> {
        let start = place + DVec3::Z * GROUND_SLACK;
        let hit = self.ray(start, DVec3::Z * -(reach.max(0.0) + GROUND_SLACK))?;
        Some(Ground { height: hit.point.z, normal: hit.normal, material: hit.material })
    }

    /// The first surface on the way from `start` to `start + way`.
    pub fn ray(&self, start: DVec3, way: DVec3) -> Option<Hit> {
        if way == DVec3::ZERO {
            return None;
        }
        self.first(|solid, best, names| solid.ray(start, way, best, names))
    }

    /// What stops an upright capsule on a straight way. `foot` is its lowest point and `height` its
    /// whole height, which is at least twice the radius.
    ///
    /// After `share` of the way it touches the surface. It may then go along the surface, or away
    /// from it, but not into it. A capsule that starts inside something goes nowhere until it has
    /// been moved `out`.
    pub fn sweep(&self, foot: DVec3, radius: f64, height: f64, way: DVec3) -> Option<Hit> {
        let capsule = Capsule::new(foot, radius, height);
        let find = |capsule: &Capsule, way: DVec3| {
            self.first(|solid, best, names| solid.sweep(capsule, way, best, names))
        };
        let mut hit = find(&capsule, way)?;
        // Off the surface that it is in the deepest, and again if that has put it into another.
        if let Some(mut out) = hit.out {
            for _ in 1..MOST_PUSHES {
                let next = find(&capsule.moved(out), DVec3::ZERO).and_then(|hit| hit.out);
                let Some(more) = next else { break };
                out += more;
            }
            hit.out = Some(out);
        }
        Some(hit)
    }
}

type Names<'a> = dyn Fn(u32, u32) -> std::cmp::Ordering + 'a;

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x0: f32, y0: f32, x1: f32, y1: f32, z: f32) -> Vec<Vec3> {
        let c = [[x0, y0], [x1, y0], [x1, y1], [x0, y0], [x1, y1], [x0, y1]];
        c.map(|[x, y]| Vec3::new(x, y, z)).to_vec()
    }

    /// A face of a wall in the plane x = `at`.
    fn wall(at: f32) -> Vec<Vec3> {
        square(-10.0, -10.0, 10.0, 10.0, at).iter().map(|c| Vec3::new(c.z, c.x, c.y)).collect()
    }

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} is not {b}");
    }

    #[test]
    fn the_ground_is_the_highest_surface_below() {
        let mut scene = Scene::default();
        scene.add_shape(&square(-5.0, -5.0, 5.0, 5.0, 0.0), "grass");
        scene.add_shape(&square(-1.0, -1.0, 1.0, 1.0, 2.0), "wood");
        let ground = scene.ground(DVec3::new(0.5, 0.0, 3.0), 10.0).unwrap();
        assert_eq!((ground.height, ground.normal), (2.0, DVec3::Z));
        assert_eq!(scene.material(ground.material), "wood");
        let below = scene.ground(DVec3::new(0.5, 0.0, 1.5), 10.0).unwrap();
        assert_eq!((below.height, scene.material(below.material)), (0.0, "grass"));
        assert_eq!(scene.ground(DVec3::new(0.5, 0.0, 1.5), 1.0), None);
        assert_eq!(scene.ground(DVec3::new(8.0, 0.0, 1.0), 10.0), None);
    }

    #[test]
    fn ground_is_found_from_its_own_height() {
        let mut scene = Scene::default();
        scene.add_shape(&square(-5.0, -5.0, 5.0, 5.0, 1.1), "stone");
        let place = DVec3::new(0.0, 0.0, 1.1);
        assert!(scene.ground(place, 0.0).is_some(), "1.1 is less than the nearest smaller number");
    }

    #[test]
    fn rays_find_no_gap_between_triangles() {
        let mut scene = Scene::default();
        let corners: Vec<Vec3> = (0..40)
            .flat_map(|i| {
                let turn = |i: i32| (i as f32 * 0.157_079_63).sin_cos();
                let ((s0, c0), (s1, c1)) = (turn(i), turn(i + 1));
                [Vec3::ZERO, Vec3::new(c0 * 3.0, s0 * 3.0, 0.1), Vec3::new(c1 * 3.0, s1 * 3.0, 0.1)]
            })
            .collect();
        scene.add_shape(&corners, "stone");
        // Along the edges and through the middle, where forty triangles meet.
        for i in 0..40 {
            let (s, c) = (i as f32 * 0.157_079_63).sin_cos();
            for far in [0.0, 0.3, 1.0, 2.9] {
                let at = Vec3::new(c * far, s * far, 0.0).as_dvec3() + DVec3::Z;
                assert!(scene.ray(at, DVec3::Z * -2.0).is_some(), "edge {i} at {far}");
            }
        }
    }

    #[test]
    fn a_capsule_stops_where_it_touches_a_wall() {
        let mut scene = Scene::default();
        scene.add_shape(&wall(3.0), "stone");
        let hit = scene.sweep(DVec3::ZERO, 0.35, 1.8, DVec3::X * 10.0).unwrap();
        close(hit.share, 0.265);
        close(hit.point.x, 3.0);
        assert_eq!(hit.normal, -DVec3::X);
    }

    #[test]
    fn a_capsule_that_touches_a_wall_moves_along_it_and_away_from_it() {
        let mut scene = Scene::default();
        scene.add_shape(&wall(3.0), "stone");
        let mut foot = DVec3::ZERO;
        foot += DVec3::X * 10.0 * scene.sweep(foot, 0.35, 1.8, DVec3::X * 10.0).unwrap().share;
        assert_eq!(scene.sweep(foot, 0.35, 1.8, DVec3::Y * 5.0), None);
        assert_eq!(scene.sweep(foot, 0.35, 1.8, DVec3::X * -5.0), None);
        assert_eq!(scene.sweep(foot, 0.35, 1.8, DVec3::X).unwrap().share, 0.0);
    }

    #[test]
    fn a_capsule_that_stands_on_tiles_walks_over_their_edges() {
        let mut scene = Scene::default();
        for i in 0..30 {
            let x = i as f32 * 0.37;
            scene.add_shape(&square(x, -1.0, x + 0.37, 1.0, 1.1), "stone");
        }
        let foot =
            DVec3::new(0.5, 0.013, scene.ground(DVec3::new(0.5, 0.0, 2.0), 5.0).unwrap().height);
        assert_eq!(scene.sweep(foot, 0.35, 1.8, DVec3::new(9.0, 0.1, 0.0)), None);
        assert_eq!(scene.sweep(foot, 0.35, 1.8, DVec3::new(9.0, 0.1, -0.5)).unwrap().share, 0.0);
    }

    #[test]
    fn a_capsule_inside_something_is_told_the_way_out() {
        let mut scene = Scene::default();
        scene.add_shape(&wall(0.2), "stone");
        for way in [DVec3::X * -3.0, DVec3::X * 3.0, DVec3::Y, DVec3::ZERO] {
            let hit = scene.sweep(DVec3::ZERO, 0.35, 1.8, way).unwrap();
            assert_eq!(hit.share, 0.0);
            assert!(hit.out.unwrap().distance(DVec3::X * -0.15) < 1e-7, "{hit:?}");
        }
        // In a corner, sunk into the floor as well.
        scene.add_shape(&square(-10.0, -10.0, 10.0, 10.0, 0.3), "stone");
        let out = scene.sweep(DVec3::ZERO, 0.35, 1.8, DVec3::X).unwrap().out.unwrap();
        assert!(out.distance(DVec3::new(-0.15, 0.0, 0.3)) < 1e-6, "{out}");
        assert_eq!(scene.sweep(out, 0.35, 1.8, DVec3::X * -3.0), None);
    }

    #[test]
    fn a_capsule_lands_on_the_corner_of_a_box_and_on_the_end_of_a_pole() {
        let mut scene = Scene::default();
        scene.add_shape(&square(0.0, 0.0, 2.0, 2.0, 1.0), "wood");
        // Straight above a corner, a little to its side.
        let hit = scene.sweep(DVec3::new(-0.21, 0.0, 3.0), 0.35, 1.8, DVec3::Z * -5.0).unwrap();
        close(hit.point.distance(DVec3::Z), 0.0);
        // The lower ball's centre is at the height of a right triangle with 0.21 and 0.35: 0.28.
        close(hit.share, (3.35 - 1.28) / 5.0);
        // From below, with its upper end.
        let hit = scene.sweep(DVec3::new(1.0, 1.0, -3.0), 0.35, 1.8, DVec3::Z * 5.0).unwrap();
        close(hit.share, (3.0 + 1.0 - 1.8) / 5.0);
        assert_eq!(hit.normal, -DVec3::Z);
    }

    #[test]
    fn a_ball_is_a_capsule_twice_as_high_as_its_radius_and_goes_every_way() {
        let mut scene = Scene::default();
        // A room of 4 by 4 by 4 metres around the origin.
        for at in [-2.0, 2.0] {
            let floor = square(-2.0, -2.0, 2.0, 2.0, at);
            for turn in 0..3 {
                let corners: Vec<Vec3> = floor
                    .iter()
                    .map(|c| Vec3::from_array(std::array::from_fn(|i| c[(i + turn) % 3])))
                    .collect();
                scene.add_shape(&corners, "stone");
            }
        }
        let (radius, height) = (0.2, 0.4);
        for (axis, way) in [DVec3::X, DVec3::Y, DVec3::Z].into_iter().enumerate() {
            for way in [way * 7.0, way * -7.0] {
                let hit = scene.sweep(DVec3::Z * -radius, radius, height, way).unwrap();
                close(hit.share, 1.8 / 7.0);
                close(hit.point[axis], 2.0 * way[axis].signum());
                assert!(hit.normal.dot(way) < -6.999, "{hit:?}");
            }
        }
        // Into a corner, all three walls at once.
        let hit = scene.sweep(DVec3::Z * -radius, radius, height, DVec3::splat(3.0)).unwrap();
        close(hit.share, 0.6);
    }

    #[test]
    fn a_removed_shape_stops_nothing() {
        let mut scene = Scene::default();
        let id = scene.add_shape(&wall(3.0), "stone");
        assert!(scene.remove_shape(id));
        assert!(!scene.remove_shape(id));
        assert_eq!(scene.sweep(DVec3::ZERO, 0.35, 1.8, DVec3::X * 10.0), None);
    }
}
