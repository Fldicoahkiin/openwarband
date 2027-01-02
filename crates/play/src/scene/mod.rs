//! What stands in the way: ground, walls and whatever a script adds.
//!
//! Answers depend on the triangles alone. The order in which triangles and shapes came in changes
//! no bit of them.

mod contact;
mod near;
mod route;
mod solid;
mod walk;

use contact::Capsule;
use glam::{Affine3A, DVec3, Vec3};
pub use route::{NoRoute, Route};
use solid::{Found, Shape, Solid, Tree};
use std::{
    borrow::Cow,
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};
pub use walk::{Pace, Walk, Walker};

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
    /// What of the scene it belongs to, by the numbers of [`Scene::add_parted_shape`].
    pub part: u32,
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
    /// What of the scene it belongs to, by the numbers of [`Scene::add_parted_shape`].
    pub part: u32,
    /// The way out, for a capsule that is inside something from the start.
    pub out: Option<DVec3>,
    /// It has been touched from behind, where nobody is meant to be.
    pub back: bool,
}

impl Hit {
    fn ground(self) -> Ground {
        let Self { point, normal, material, part, .. } = self;
        Ground { height: point.z, normal, material, part }
    }
}

/// The part of what belongs to nothing in particular.
pub const NO_PART: u32 = 0;
/// The part of the bare ground. The things of a scene have the numbers behind it, in the order of its file.
pub const GROUND_PART: u32 = 1;

/// The ground may be this far above the place that is asked about. Heights that went through
/// smaller numbers and back do not lose the ground they came from.
const GROUND_SLACK: f64 = 1e-3;

/// Surfaces that a capsule is moved off, one after the other, to get it out of a corner.
const MOST_PUSHES: usize = 16;

/// Triangles of one material that can stand in many places.
#[derive(Clone, Debug)]
pub struct Body(Arc<Solid>);

impl Body {
    /// Three corners make a triangle.
    pub fn new(corners: &[Vec3], material: MaterialId) -> Self {
        let count = corners.len() / 3;
        Self(Arc::new(Solid::new(corners, &vec![material.0; count], &vec![NO_PART; count])))
    }

    pub fn triangles(&self) -> usize {
        self.0.triangles()
    }
}

#[derive(Debug, Default)]
pub struct Scene {
    shapes: BTreeMap<ShapeId, Shape>,
    /// Where they are, made as soon as somebody looks after a change.
    tree: OnceLock<Tree>,
    /// Boxes and triangles that all queries together have looked at.
    looked: AtomicU64,
    next: u32,
    materials: Vec<String>,
    /// Those that nobody sees.
    clear: BTreeSet<MaterialId>,
    changes: u64,
    /// What is near whoever walks in it.
    patches: near::Patches,
}

impl Scene {
    /// Another number as soon as a shape has come or gone.
    pub fn changes(&self) -> u64 {
        self.changes
    }

    /// Boxes and triangles that all queries have looked at so far. The difference says what one has cost.
    pub fn looked(&self) -> u64 {
        self.looked.load(Ordering::Relaxed)
    }

    pub fn has_shape(&self, id: ShapeId) -> bool {
        self.shapes.contains_key(&id)
    }

    pub fn shapes(&self) -> impl Iterator<Item = ShapeId> {
        self.shapes.keys().copied()
    }

    /// The corners of all triangles of a shape. Those of a body that stands in many places are made for this.
    pub fn corners(&self, id: ShapeId) -> Cow<'_, [[Vec3; 3]]> {
        self.shapes.get(&id).map_or(Cow::Borrowed(&[]), Shape::corners)
    }

    /// Three corners make a triangle. Both of its sides count.
    pub fn add_shape(&mut self, corners: &[Vec3], material: &str) -> ShapeId {
        let material = self.material_id(material);
        let triangles = corners.len() / 3;
        self.add(corners, &vec![material.0; triangles], &vec![NO_PART; triangles])
    }

    /// With a material for each triangle.
    pub fn add_mixed_shape(&mut self, corners: &[Vec3], materials: &[MaterialId]) -> ShapeId {
        self.add_parted_shape(corners, materials, &vec![NO_PART; materials.len()])
    }

    /// With a material for each triangle, and a number for what of the scene it belongs to.
    pub fn add_parted_shape(
        &mut self,
        corners: &[Vec3],
        materials: &[MaterialId],
        parts: &[u32],
    ) -> ShapeId {
        let materials: Vec<u32> = materials.iter().map(|m| m.0).collect();
        self.add(corners, &materials, parts)
    }

    /// Lets everything pass through a part of a shape, or not any more.
    pub fn hide_part(&mut self, id: ShapeId, part: u32, hidden: bool) {
        self.changes += 1;
        self.patches = near::Patches::default();
        if let Some(shape) = self.shapes.get_mut(&id) {
            shape.hide(part, hidden);
        }
    }

    /// Puts a body somewhere, all of which belongs to one part. Many places can have the same body.
    pub fn place(&mut self, body: &Body, at: Affine3A, part: u32) -> ShapeId {
        self.insert(Shape::placed(body.0.clone(), at, part))
    }

    fn add(&mut self, corners: &[Vec3], materials: &[u32], parts: &[u32]) -> ShapeId {
        self.insert(Shape::new(Solid::new(corners, materials, parts)))
    }

    fn insert(&mut self, shape: Shape) -> ShapeId {
        let id = ShapeId(self.next);
        self.next += 1;
        self.changed();
        self.shapes.insert(id, shape);
        id
    }

    fn changed(&mut self) {
        self.changes += 1;
        self.tree = OnceLock::new();
        self.patches = near::Patches::default();
    }

    pub fn remove_shape(&mut self, id: ShapeId) -> bool {
        self.changed();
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
        self.shapes.values().map(|shape| shape.solid().triangles()).sum()
    }

    /// The height of the lowest floor or slope, if there is any. Walls may reach deeper.
    pub fn lowest_floor(&self) -> Option<f64> {
        self.shapes
            .values()
            .filter_map(|shape| shape.solid().lowest_floor())
            .reduce(f32::min)
            .map(f64::from)
    }

    fn tree(&self) -> &Tree {
        self.tree.get_or_init(|| Tree::new(self.shapes.iter().map(|(id, shape)| (id.0, shape))))
    }

    /// Two materials in the order of their names.
    fn order(&self, a: u32, b: u32) -> std::cmp::Ordering {
        self.materials[a as usize].cmp(&self.materials[b as usize])
    }

    fn hit(found: Found) -> Hit {
        let [a, b, c] = found.corners.map(|corner| corner.as_dvec3());
        let front = (b - a).cross(c - a);
        Hit {
            back: front.dot(found.contact.normal) < 0.0,
            share: found.share,
            point: found.contact.point,
            normal: found.contact.normal,
            material: MaterialId(found.material),
            part: found.part,
            out: (found.depth > 0.0).then_some(found.contact.normal * found.depth),
        }
    }

    /// The highest surface below a place, at most `reach` down.
    pub fn ground(&self, place: DVec3, reach: f64) -> Option<Ground> {
        let (start, way) = Self::down(place, reach);
        self.ray(start, way).map(Hit::ground)
    }

    /// The ray that finds the ground below a place.
    fn down(place: DVec3, reach: f64) -> (DVec3, DVec3) {
        (place + DVec3::Z * GROUND_SLACK, DVec3::Z * -(reach.max(0.0) + GROUND_SLACK))
    }

    /// The first surface on the way from `start` to `start + way`.
    pub fn ray(&self, start: DVec3, way: DVec3) -> Option<Hit> {
        self.ray_among(None, start, way)
    }

    /// The first surface that hides what is behind it, looked at from its front. The bare ground does not count, and
    /// neither does what nobody sees.
    pub fn ray_that_hides(&self, start: DVec3, way: DVec3) -> Option<Hit> {
        /// Surfaces that it goes through at most, and metres behind one where it goes on.
        const MOST: usize = 32;
        const BEHIND: f64 = 1e-3;
        let long = way.length();
        let mut gone = 0.0;
        for _ in 0..MOST {
            let left = 1.0 - gone;
            if left <= 0.0 {
                return None;
            }
            let hit = self.ray(start + way * gone, way * left)?;
            let share = gone + hit.share * left;
            let hides = hit.part != GROUND_PART && !self.clear.contains(&hit.material);
            if hides && !hit.back {
                return Some(Hit { share, ..hit });
            }
            gone = share + BEHIND / long;
        }
        None
    }

    /// Lets the camera look through everything that is made of this.
    pub fn make_clear(&mut self, material: MaterialId) {
        self.clear.insert(material);
    }

    /// The first surface of one part.
    pub fn ray_at(&self, part: u32, start: DVec3, way: DVec3) -> Option<Hit> {
        self.ray_among(Some(part), start, way)
    }

    fn ray_among(&self, only: Option<u32>, start: DVec3, way: DVec3) -> Option<Hit> {
        let seen = Cell::new(0);
        let found = self.find_by_ray(only, start, way, &seen);
        self.looked.fetch_add(seen.get(), Ordering::Relaxed);
        found.map(Self::hit)
    }

    fn find_by_ray(
        &self,
        only: Option<u32>,
        start: DVec3,
        way: DVec3,
        seen: &Cell<u64>,
    ) -> Option<Found> {
        if way == DVec3::ZERO {
            return None;
        }
        let names = |a: u32, b: u32| self.order(a, b);
        let look = |id: u32, best: Option<Found>| {
            self.shapes[&ShapeId(id)].ray(start, way, only, best, seen, &names)
        };
        self.tree().ray(start, way, seen, look)
    }

    /// What stops an upright capsule on a straight way. `foot` is its lowest point and `height` its
    /// whole height, which is at least twice the radius.
    ///
    /// After `share` of the way it touches the surface. It may then go along the surface, or away
    /// from it, but not into it. A capsule that starts inside something goes nowhere until it has
    /// been moved `out`.
    pub fn sweep(&self, foot: DVec3, radius: f64, height: f64, way: DVec3) -> Option<Hit> {
        let seen = Cell::new(0);
        let find = |capsule: &Capsule, way: DVec3| self.find_by_sweep(capsule, way, &seen);
        let hit = Self::stopped(&Capsule::new(foot, radius, height), way, find);
        self.looked.fetch_add(seen.get(), Ordering::Relaxed);
        hit
    }

    fn find_by_sweep(&self, capsule: &Capsule, way: DVec3, seen: &Cell<u64>) -> Option<Found> {
        let names = |a: u32, b: u32| self.order(a, b);
        let look = |id: u32, best: Option<Found>| {
            self.shapes[&ShapeId(id)].sweep(capsule, way, best, seen, &names)
        };
        self.tree().sweep(capsule, way, seen, look)
    }

    /// What stops a capsule, with the whole way out if it is inside something.
    fn stopped(
        capsule: &Capsule,
        way: DVec3,
        find: impl Fn(&Capsule, DVec3) -> Option<Found>,
    ) -> Option<Hit> {
        let mut hit = Self::hit(find(capsule, way)?);
        // Off the surface that it is in the deepest, and again if that has put it into another.
        if let Some(mut out) = hit.out {
            for _ in 1..MOST_PUSHES {
                let next = find(&capsule.moved(out), DVec3::ZERO).map(Self::hit);
                let Some(more) = next.and_then(|hit| hit.out) else { break };
                out += more;
            }
            hit.out = Some(out);
        }
        Some(hit)
    }
}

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
    fn a_hidden_part_stops_nothing_and_the_others_do() {
        let mut scene = Scene::default();
        let corners: Vec<Vec3> = [wall(3.0), wall(5.0)].concat();
        let wood = scene.material_id("wood");
        let id = scene.add_parted_shape(&corners, &[wood; 4], &[7, 7, 8, 8]);
        let first = |scene: &Scene| {
            let ray = scene.ray(DVec3::ZERO, DVec3::X * 10.0).map(|hit| (hit.part, hit.point.x));
            let walks = scene.sweep(DVec3::ZERO, 0.35, 1.8, DVec3::X * 10.0).map(|hit| hit.part);
            (ray, walks)
        };
        assert_eq!(first(&scene), (Some((7, 3.0)), Some(7)));
        assert_eq!(scene.ray_at(8, DVec3::ZERO, DVec3::X * 10.0).unwrap().part, 8);
        scene.hide_part(id, 7, true);
        assert_eq!(first(&scene), (Some((8, 5.0)), Some(8)));
        scene.hide_part(id, 7, false);
        assert_eq!(first(&scene), (Some((7, 3.0)), Some(7)));
    }

    #[test]
    fn a_body_in_a_place_is_as_good_as_a_shape_of_its_own() {
        // A bent roof, turned, stretched and mirrored in many places, and between them rays and capsules.
        let roof: Vec<Vec3> = [square(-1.0, -1.0, 1.0, 0.0, 0.0), square(-1.0, 0.0, 1.0, 1.0, 0.0)]
            .concat()
            .into_iter()
            .map(|c| c.with_z(1.0 - c.y.abs()))
            .collect();
        let (mut one, mut other) = (Scene::default(), Scene::default());
        let materials = [&mut one, &mut other].map(|scene| scene.material_id("straw"));
        let body = Body::new(&roof, materials[0]);
        let count = 60;
        let place = |n: usize| {
            let n = n as f32;
            let scale = Vec3::new(1.0 + n * 0.02, if n % 2.0 == 0.0 { 1.0 } else { -1.5 }, 0.7);
            let turn = glam::Quat::from_euler(glam::EulerRot::ZXY, n, n * 0.3, 0.2);
            let at = Vec3::new((n * 7.3) % 20.0, (n * 3.1) % 17.0, (n * 1.7) % 4.0);
            Affine3A::from_scale_rotation_translation(scale, turn, at)
        };
        for n in 0..count {
            let at = place(n);
            one.place(&body, at, n as u32);
            let turned = at.matrix3.determinant() < 0.0;
            let corners: Vec<Vec3> = roof.iter().map(|c| at.transform_point3(*c)).collect();
            let corners: Vec<Vec3> = (corners.as_chunks::<3>().0.iter())
                .flat_map(|&[a, b, c]| if turned { [a, c, b] } else { [a, b, c] })
                .collect();
            other.add_parted_shape(&corners, &[materials[1]; 4], &[n as u32; 4]);
        }
        let mut found = 0;
        for n in 0..400 {
            let n = f64::from(n);
            let start = DVec3::new((n * 1.37) % 20.0, (n * 2.71) % 17.0, (n * 0.77) % 5.0);
            let way = DVec3::new((n * 0.9).sin(), (n * 1.3).cos(), (n * 0.4).sin()) * 9.0;
            let ray = [&one, &other].map(|scene| scene.ray(start, way));
            let sweep = [&one, &other].map(|scene| scene.sweep(start, 0.35, 1.8, way));
            for [a, b] in [ray, sweep] {
                assert_eq!(a.map(|hit| hit.part), b.map(|hit| hit.part), "{n}");
                if let Some((a, b)) = a.zip(b) {
                    assert!((a.share - b.share).abs() < 1e-5, "{n}: {a:?} {b:?}");
                    found += 1;
                }
            }
        }
        assert!(found > 300, "{found}");
        // What is taken away is not in the tree any more.
        let all: Vec<ShapeId> = one.shapes().collect();
        all.into_iter().for_each(|id| assert!(one.remove_shape(id)));
        assert_eq!(one.ray(DVec3::new(10.0, 8.0, 50.0), DVec3::Z * -100.0), None);
    }

    #[test]
    fn a_tree_is_never_too_deep_however_shapes_stand() {
        let mut scene = Scene::default();
        let body = Body::new(&square(-0.5, -0.5, 0.5, 0.5, 0.0), MaterialId(0));
        scene.material_id("wood");
        // Each is twice as far away as the one before, so that by costs every split takes off only one.
        for n in 0..3000 {
            let far = 1e-4 * 1.01f32.powi(n);
            scene.place(&body, Affine3A::from_translation(Vec3::new(far, 0.0, 0.0)), n as u32);
        }
        let before = scene.looked();
        let hit = scene.ray(DVec3::new(1e6, 0.0, 1.0), DVec3::Z * -2.0);
        let near = scene.ray(DVec3::new(0.3, 0.0, 1.0), DVec3::Z * -2.0);
        assert!(near.is_some() && scene.looked() > before, "{hit:?}");
        // All of them in one place cost as many looks as there are.
        let mut heap = Scene::default();
        heap.material_id("wood");
        for n in 0..3000 {
            heap.place(&body, Affine3A::IDENTITY, n);
        }
        let before = heap.looked();
        assert!(heap.ray(DVec3::Z, DVec3::Z * -2.0).is_some());
        assert!(heap.looked() - before > 3000);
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
