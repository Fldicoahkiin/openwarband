//! What is near somebody, looked up once for all that is asked about it while he makes a step.

use super::{
    Ground, Hit, Scene, ShapeId,
    contact::Capsule,
    solid::{Face, Found, Shape},
};
use glam::DVec3;
use std::{cell::Cell, ops::Range, sync::atomic::Ordering};

/// The triangles in a box of a scene. It gives the same answers as the whole scene: whoever asks about something
/// outside the box is answered by the scene itself, and so is everybody if there are too many in it.
pub(super) struct Near<'s> {
    scene: &'s Scene,
    low: DVec3,
    high: DVec3,
    faces: Vec<Face>,
    /// Which of them belong to which shape.
    shapes: Vec<(&'s Shape, Range<usize>)>,
    seen: Cell<u64>,
}

/// Metres around the box within which triangles are known as well, so that nothing is lost in the numbers.
const SLACK: f64 = 0.02;
/// So many triangles are gone through one by one. Among more, the tree of the scene is faster, and a box may be as
/// large as a plugin likes.
const MOST: usize = 96;

impl<'s> Near<'s> {
    pub fn new(scene: &'s Scene, low: DVec3, high: DVec3) -> Self {
        let (mut faces, mut shapes, seen) = (vec![], vec![], Cell::new(0));
        let wide = [low - SLACK, high + SLACK];
        scene.tree().gather(wide, &seen, |id| {
            let (shape, first) = (&scene.shapes[&ShapeId(id)], faces.len());
            shape.gather(wide, MOST, &seen, &mut faces);
            if faces.len() > first {
                shapes.push((shape, first..faces.len()));
            }
            faces.len() <= MOST
        });
        // Nothing is in a box whose corners are the wrong way around.
        let (low, high) =
            if faces.len() > MOST { (DVec3::INFINITY, DVec3::NEG_INFINITY) } else { (low, high) };
        Self { scene, low, high, faces, shapes, seen }
    }

    /// Whether there is nothing but bare ground in the box that rises by no more than this for each metre.
    pub fn is_bare(&self, steepest: f64) -> bool {
        self.low.x <= self.high.x && self.faces.iter().all(|face| face.is_ground(steepest))
    }

    fn holds(&self, low: DVec3, high: DVec3) -> bool {
        low.cmpge(self.low).all() && high.cmple(self.high).all()
    }

    fn count(&self, faces: &[Face]) {
        self.seen.set(self.seen.get() + faces.len() as u64);
    }

    /// See [`Scene::sweep`].
    pub fn sweep(&self, foot: DVec3, radius: f64, height: f64, way: DVec3) -> Option<Hit> {
        Scene::stopped(&Capsule::new(foot, radius, height), way, |capsule, way| {
            let (from, to) = (capsule.low, capsule.low + way);
            let high = DVec3::splat(radius) + DVec3::Z * capsule.length;
            if !self.holds(from.min(to) - radius, from.max(to) + high) {
                return self.scene.find_by_sweep(capsule, way, &self.seen);
            }
            let names = |a: u32, b: u32| self.scene.order(a, b);
            self.shapes.iter().fold(None, |best: Option<Found>, (shape, own)| {
                let faces = &self.faces[own.clone()];
                self.count(faces);
                shape.sweep_among(faces, capsule, way, best, &names)
            })
        })
    }

    /// See [`Scene::ground`].
    pub fn ground(&self, place: DVec3, reach: f64) -> Option<Ground> {
        let (start, way) = Scene::down(place, reach);
        let found = if self.holds(start + way, start) {
            let names = |a: u32, b: u32| self.scene.order(a, b);
            self.shapes.iter().fold(None, |best: Option<Found>, (shape, own)| {
                let faces = &self.faces[own.clone()];
                self.count(faces);
                shape.ray_among(faces, start, way, best, &names)
            })
        } else {
            self.scene.find_by_ray(None, start, way, &self.seen)
        };
        found.map(|found| Scene::hit(found).ground())
    }
}

impl Drop for Near<'_> {
    fn drop(&mut self) {
        self.scene.looked.fetch_add(self.seen.get(), Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{Affine3A, EulerRot, Quat, Vec3};

    /// Numbers from -1 to 1 that are the same each time.
    struct Draw(u64);

    impl Draw {
        fn one(&mut self) -> f64 {
            self.0 = self.0.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f);
            (self.0 >> 40) as f64 / f64::from(1 << 23) - 1.0
        }

        fn place(&mut self, wide: DVec3) -> DVec3 {
            DVec3::new(self.one(), self.one(), self.one()) * wide
        }
    }

    /// Hills, and many pieces that stand on them every which way.
    fn scene(draw: &mut Draw) -> Scene {
        let mut scene = Scene::default();
        let height = |x: i32, y: i32| (x as f32 * 0.9).sin() + (y as f32 * 0.7).cos();
        let corner = |x: i32, y: i32| Vec3::new(x as f32 * 2.0, y as f32 * 2.0, height(x, y));
        let cells = (-8..8).flat_map(|x| (-8..8).map(move |y| (x, y)));
        let cell = |(x, y)| {
            let [a, b] = [corner(x, y), corner(x + 1, y)];
            let [c, d] = [corner(x + 1, y + 1), corner(x, y + 1)];
            [a, b, c, a, c, d]
        };
        scene.add_shape(&cells.flat_map(cell).collect::<Vec<_>>(), "earth");
        let wood = scene.material_id("wood");
        let all: Vec<Vec3> = (0..36).map(|_| draw.place(DVec3::ONE).as_vec3()).collect();
        let body = super::super::Body::new(&all, wood);
        for part in 0..40 {
            let turn = draw.place(DVec3::splat(3.0)).as_vec3();
            let turn = Quat::from_euler(EulerRot::XYZ, turn.x, turn.y, turn.z);
            let size = Vec3::splat(1.0 + 0.5 * draw.one() as f32);
            let at = draw.place(DVec3::new(15.0, 15.0, 2.0)).as_vec3();
            let at = Affine3A::from_scale_rotation_translation(size, turn, at);
            scene.place(&body, at, part + 2);
        }
        scene
    }

    #[test]
    fn it_says_what_the_whole_scene_says() {
        let mut draw = Draw(7);
        let scene = scene(&mut draw);
        let (mut hits, mut inside) = (0, 0);
        for _ in 0..3000 {
            let middle = draw.place(DVec3::new(15.0, 15.0, 2.0));
            let near = Near::new(&scene, middle - 1.5, middle + 1.5);
            // Some of these questions reach out of the box.
            let foot = middle + draw.place(DVec3::splat(1.0));
            let (radius, way) = (0.3 + 0.1 * draw.one(), draw.place(DVec3::splat(0.8)));
            for way in [way, DVec3::ZERO, DVec3::Z * way.z] {
                let hit = scene.sweep(foot, radius, 1.2, way);
                assert_eq!(near.sweep(foot, radius, 1.2, way), hit);
                hits += usize::from(hit.is_some());
                inside += usize::from(hit.is_some_and(|hit| hit.out.is_some()));
            }
            assert_eq!(near.ground(foot, 2.0), scene.ground(foot, 2.0));
        }
        assert!(hits > 1000 && inside > 300, "{hits} hits, {inside} from inside");
    }

    #[test]
    fn it_does_not_take_in_more_than_it_can_go_through() {
        let scene = scene(&mut Draw(7));
        let all = Near::new(&scene, DVec3::splat(-1e6), DVec3::splat(1e6));
        assert!(all.faces.len() <= MOST + 1);
        let foot = DVec3::new(3.0, 3.0, 5.0);
        assert_eq!(all.ground(foot, 9.0), scene.ground(foot, 9.0));
        assert!(all.ground(foot, 9.0).is_some());
    }
}
