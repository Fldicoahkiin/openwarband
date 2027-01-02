//! What is near somebody, looked up once for all that is asked about it while he makes a step.

use super::{
    Ground, Hit, Scene, ShapeId,
    contact::Capsule,
    solid::{Face, Found, Shape},
};
use glam::{DVec3, Vec3};
use smallvec::SmallVec;
use std::{
    cell::Cell,
    ops::Range,
    sync::{
        OnceLock,
        atomic::{AtomicU32, AtomicUsize, Ordering},
    },
};

/// The triangles in a box of a scene. It gives the same answers as the whole scene: whoever asks about something
/// outside the box is answered by the scene itself, and so is everybody if there are too many in it.
pub(super) struct Near<'s> {
    scene: &'s Scene,
    low: DVec3,
    high: DVec3,
    found: Faces<'s>,
    /// Which of them belong to which shape.
    shapes: SmallVec<[(&'s Shape, Range<usize>); 4]>,
    seen: Cell<u64>,
}

enum Faces<'s> {
    /// Looked up for this box alone.
    Own(Vec<Face>),
    /// Everything in a patch where there is nothing but gentle ground.
    Bare(&'s [Face]),
    /// Some of a patch.
    Some(&'s [Face], SmallVec<[u16; MOST]>),
}

impl Faces<'_> {
    fn len(&self) -> usize {
        match self {
            Self::Own(faces) => faces.len(),
            Self::Bare(faces) => faces.len(),
            Self::Some(_, picked) => picked.len(),
        }
    }

    fn at(&self, at: usize) -> &Face {
        match self {
            Self::Own(faces) => &faces[at],
            Self::Bare(faces) => &faces[at],
            Self::Some(faces, picked) => &faces[usize::from(picked[at])],
        }
    }
}

/// Metres around the box within which triangles are known as well, so that nothing is lost in the numbers.
const SLACK: f64 = 0.02;
/// So many triangles are gone through one by one. Among more, the tree of the scene is faster, and a box may be as
/// large as a plugin likes.
const MOST: usize = 96;

/// The edge of a patch in metres, and how far around it its triangles are known: to the sides, down and up. That is
/// enough for somebody of the usual size who stands anywhere in it and makes a step.
const EDGE: f64 = 2.0;
const AROUND: f64 = 0.9;
const BELOW: f64 = 1.8;
const ABOVE: f64 = 2.4;
/// Where there are more triangles than this in a patch, each walk looks for its own.
const MOST_IN_PATCH: usize = 512;

/// A place in a scene with everything that is near it.
struct Patch {
    at: [i32; 3],
    faces: Vec<Face>,
    /// Around each of them.
    boxes: Vec<[Vec3; 2]>,
    shapes: Vec<(ShapeId, Range<usize>)>,
    /// There is nothing but gentle ground.
    is_bare: bool,
    /// There are too many triangles for a patch, and it has none of them.
    is_full: bool,
}

impl Patch {
    /// The one in which a foot is.
    fn of(foot: DVec3) -> [i32; 3] {
        (foot / EDGE).floor().as_ivec3().to_array()
    }

    fn reach(at: [i32; 3]) -> [DVec3; 2] {
        let low = DVec3::from(at.map(f64::from)) * EDGE;
        let below = DVec3::new(AROUND, AROUND, BELOW);
        let above = DVec3::new(AROUND, AROUND, ABOVE);
        [low - below, low + EDGE + above]
    }

    fn new(scene: &Scene, at: [i32; 3]) -> Self {
        let [low, high] = Self::reach(at);
        let (mut faces, mut shapes, seen) = (vec![], vec![], Cell::new(0));
        let wide = [low - SLACK, high + SLACK];
        scene.tree().gather(wide, &seen, |id| {
            let first = faces.len();
            scene.shapes[&ShapeId(id)].gather(wide, MOST_IN_PATCH, &seen, &mut faces);
            if faces.len() > first {
                shapes.push((ShapeId(id), first..faces.len()));
            }
            faces.len() <= MOST_IN_PATCH
        });
        scene.looked.fetch_add(seen.get(), Ordering::Relaxed);
        let is_full = faces.len() > MOST_IN_PATCH;
        if is_full {
            (faces, shapes) = (vec![], vec![]);
        }
        faces.shrink_to_fit();
        let is_bare =
            !is_full && faces.len() <= MOST && faces.iter().all(|face| face.is_ground(GENTLE));
        let boxes = faces.iter().map(Face::around).collect();
        Self { at, faces, boxes, shapes, is_bare, is_full }
    }
}

/// The patches of a scene in which somebody has walked, for whoever comes there next. They go when the scene changes.
pub(super) struct Patches {
    /// How many have walked since the scene has changed.
    walks: AtomicU32,
    /// Triangles in all patches together.
    faces: AtomicUsize,
    all: OnceLock<Box<[OnceLock<Box<Patch>>]>>,
}

/// So many walks in a scene that stays as it is are worth it to keep patches.
const WORTH: u32 = 4096;
/// As many triangles are kept in all patches of a scene, some hundred megabytes. Beyond that, no more patches are made.
const MOST_KEPT: usize = 400_000;
/// Places for patches. Where two of them fall together, the first one stays.
const PLACES: usize = 1 << 16;

impl Default for Patches {
    fn default() -> Self {
        Self { walks: AtomicU32::new(0), faces: AtomicUsize::new(0), all: OnceLock::new() }
    }
}

impl std::fmt::Debug for Patches {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Patches after {} walks", self.walks.load(Ordering::Relaxed))
    }
}

impl Patches {
    /// The patch around a foot, if it has all that is in this box.
    fn find<'s>(&'s self, scene: &Scene, foot: DVec3, box_: [DVec3; 2]) -> Option<&'s Patch> {
        let all = match self.all.get() {
            Some(all) => all,
            None if self.walks.fetch_add(1, Ordering::Relaxed) < WORTH => return None,
            None => self.all.get_or_init(|| (0..PLACES).map(|_| OnceLock::new()).collect()),
        };
        let at = Patch::of(foot);
        let [low, high] = Patch::reach(at);
        if !(box_[0].cmpge(low).all() && box_[1].cmple(high).all()) {
            return None;
        }
        let mixed = at.iter().fold(0u64, |mixed, part| {
            (mixed ^ u64::from(*part as u32)).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(29)
        });
        let place = &all[(mixed >> 20) as usize % PLACES];
        if place.get().is_none() && self.faces.load(Ordering::Relaxed) >= MOST_KEPT {
            return None;
        }
        let patch = place.get_or_init(|| {
            let patch = Patch::new(scene, at);
            self.faces.fetch_add(patch.faces.len(), Ordering::Relaxed);
            Box::new(patch)
        });
        (patch.at == at && !patch.is_full).then_some(patch)
    }
}

/// Ground that rises by less than this for each metre is gentle: an angle of about 35 degrees.
pub(super) const GENTLE: f64 = 0.7;

impl<'s> Near<'s> {
    /// What is around a foot, in this box.
    pub fn around(scene: &'s Scene, foot: DVec3, low: DVec3, high: DVec3) -> Self {
        match scene.patches.find(scene, foot, [low, high]) {
            Some(patch) => Self::among(scene, patch, low, high),
            None => Self::new(scene, low, high),
        }
    }

    fn among(scene: &'s Scene, patch: &'s Patch, low: DVec3, high: DVec3) -> Self {
        let shape = |id: &ShapeId| &scene.shapes[id];
        let seen = Cell::new(0);
        if patch.is_bare {
            let shapes = patch.shapes.iter().map(|(id, own)| (shape(id), own.clone())).collect();
            return Self { scene, low, high, found: Faces::Bare(&patch.faces), shapes, seen };
        }
        let wide = [(low - SLACK).as_vec3(), (high + SLACK).as_vec3()];
        let (mut picked, mut shapes) = (SmallVec::new(), SmallVec::new());
        for (id, own) in &patch.shapes {
            let first = picked.len();
            let boxes = patch.boxes[own.clone()].iter().zip(own.clone());
            picked.extend(boxes.filter_map(|([from, to], at)| {
                (from.cmple(wide[1]) & to.cmpge(wide[0])).all().then_some(at as u16)
            }));
            if picked.len() > first {
                shapes.push((shape(id), first..picked.len()));
            }
        }
        seen.set(patch.boxes.len() as u64);
        let (low, high) = match picked.len() > MOST {
            true => (DVec3::INFINITY, DVec3::NEG_INFINITY),
            false => (low, high),
        };
        Self { scene, low, high, found: Faces::Some(&patch.faces, picked), shapes, seen }
    }

    pub fn new(scene: &'s Scene, low: DVec3, high: DVec3) -> Self {
        let (mut faces, mut shapes, seen) = (vec![], SmallVec::new(), Cell::new(0));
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
        Self { scene, low, high, found: Faces::Own(faces), shapes, seen }
    }

    /// Whether there is nothing but bare ground in the box that is [`GENTLE`].
    pub fn is_bare(&self) -> bool {
        let is_known = matches!(self.found, Faces::Bare(_));
        let mut all = (0..self.found.len()).map(|at| self.found.at(at));
        self.low.x <= self.high.x && (is_known || all.all(|face| face.is_ground(GENTLE)))
    }

    fn holds(&self, low: DVec3, high: DVec3) -> bool {
        low.cmpge(self.low).all() && high.cmple(self.high).all()
    }

    fn faces(&self, own: &Range<usize>) -> impl Iterator<Item = &Face> {
        self.seen.set(self.seen.get() + own.len() as u64);
        own.clone().map(|at| self.found.at(at))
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
                shape.sweep_among(self.faces(own), capsule, way, best, &names)
            })
        })
    }

    /// See [`Scene::ground`].
    pub fn ground(&self, place: DVec3, reach: f64) -> Option<Ground> {
        let (start, way) = Scene::down(place, reach);
        let found = if self.holds(start + way, start) {
            let names = |a: u32, b: u32| self.scene.order(a, b);
            self.shapes.iter().fold(None, |best: Option<Found>, (shape, own)| {
                shape.ray_among(self.faces(own), start, way, best, &names)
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
    fn a_patch_says_what_the_whole_scene_says_until_the_scene_changes() {
        let mut draw = Draw(11);
        let mut scene = scene(&mut draw);
        let mut ask = |scene: &Scene| {
            let (mut kept, mut hits) = (0, 0);
            for _ in 0..3000 {
                let foot = draw.place(DVec3::new(13.0, 13.0, 1.5));
                let wide = DVec3::new(0.5, 0.5, 1.6);
                let near = Near::around(scene, foot, foot - wide, foot + wide);
                kept += usize::from(!matches!(near.found, Faces::Own(_)));
                let way = draw.place(DVec3::splat(0.1));
                for way in [way, DVec3::ZERO, DVec3::Z * way.z] {
                    let hit = scene.sweep(foot, 0.3, 1.2, way);
                    assert_eq!(near.sweep(foot, 0.3, 1.2, way), hit);
                    hits += usize::from(hit.is_some());
                }
                assert_eq!(near.ground(foot, 1.5), scene.ground(foot, 1.5));
            }
            (kept, hits)
        };
        scene.patches.walks.store(WORTH, Ordering::Relaxed);
        let (kept, hits) = ask(&scene);
        // Some patches fall together, and only the first of them stays.
        assert!(kept > 2900 && hits > 1000, "{kept} in patches, {hits} hits");
        // What was there is not there any more, and something else is.
        scene.hide_part(ShapeId(5), 6, true);
        scene.add_shape(&[Vec3::NEG_ONE, Vec3::X * 4.0, Vec3::Y * 4.0], "stone");
        scene.patches.walks.store(WORTH, Ordering::Relaxed);
        assert!(ask(&scene).0 > 2900);
    }

    #[test]
    fn patches_never_keep_more_than_there_is_room_for() {
        // A wall of triangles so small that each patch has more than it can take, over bare ground.
        let mut scene = Scene::default();
        let corner = |x: i32, z: i32| Vec3::new(x as f32 * 0.05, 1.0, z as f32 * 0.05);
        let cells = (0..80).flat_map(|x| (0..40).map(move |z| (x, z)));
        let cell = |(x, z)| [corner(x, z), corner(x + 1, z), corner(x, z + 1)];
        scene.add_shape(&cells.flat_map(cell).collect::<Vec<_>>(), "stone");
        scene.add_shape(&[Vec3::splat(-90.0).with_z(0.0), Vec3::X * 90.0, Vec3::Y * 90.0], "earth");
        let ask = |foot: DVec3| {
            let near = Near::around(&scene, foot, foot - 0.5, foot + 0.5);
            assert_eq!(
                near.ground(foot + DVec3::Z * 0.2, 0.4),
                scene.ground(foot + DVec3::Z * 0.2, 0.4)
            );
            matches!(near.found, Faces::Own(_))
        };
        scene.patches.walks.store(WORTH, Ordering::Relaxed);
        assert!(ask(DVec3::new(2.0, 1.0, 0.0)), "the wall is looked up by each one");
        assert_eq!(scene.patches.faces.load(Ordering::Relaxed), 0);
        assert!(!ask(DVec3::new(-9.0, -9.0, 0.0)), "the ground is kept");
        scene.patches.faces.store(MOST_KEPT, Ordering::Relaxed);
        assert!(ask(DVec3::new(-19.0, -19.0, 0.0)), "there is no more room");
        assert!(!ask(DVec3::new(-9.0, -9.0, 0.0)), "what is there stays");
    }

    #[test]
    fn it_does_not_take_in_more_than_it_can_go_through() {
        let scene = scene(&mut Draw(7));
        let all = Near::new(&scene, DVec3::splat(-1e6), DVec3::splat(1e6));
        assert!(all.found.len() <= MOST + 1);
        let foot = DVec3::new(3.0, 3.0, 5.0);
        assert_eq!(all.ground(foot, 9.0), scene.ground(foot, 9.0));
        assert!(all.ground(foot, 9.0).is_some());
    }
}
