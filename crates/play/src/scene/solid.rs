//! Triangles that nothing passes through, in a tree of boxes, and places where they stand. The same triangles
//! may stand in many places.

use super::contact::{Capsule, Contact, Lying, Triangle, depth, meet, ray};
use glam::{Affine3A, DAffine3, DMat3, DVec3, Vec3, Vec3A};
use std::{borrow::Cow, cell::Cell, collections::HashSet, sync::Arc};

/// Triangles in one leaf of the tree, at most.
const LEAF: usize = 4;
const BINS: usize = 16;
/// Levels of a tree in which halves may have very different sizes. Below that, both have the same, so that a tree
/// never has more than [`DEEPEST`].
const UNEVEN: usize = 32;
const DEEPEST: usize = 64;

#[derive(Clone, Copy, Debug)]
struct Node {
    low: Vec3A,
    high: Vec3A,
    /// The first triangle of a leaf, or the first of two children that stand side by side.
    first: u32,
    /// Zero for a node with children.
    count: u32,
}

#[derive(Clone, Copy, Debug)]
struct Bounds {
    low: Vec3A,
    high: Vec3A,
}

impl Bounds {
    const NONE: Self = Self { low: Vec3A::INFINITY, high: Vec3A::NEG_INFINITY };

    fn with(self, other: Self) -> Self {
        Self { low: self.low.min(other.low), high: self.high.max(other.high) }
    }

    fn of(corners: &[Vec3; 3]) -> Self {
        let [a, b, c] = corners.map(Vec3A::from);
        Self { low: a.min(b).min(c), high: a.max(b).max(c) }
    }

    /// Half the surface.
    fn area(self) -> f32 {
        let s = (self.high - self.low).max(Vec3A::ZERO);
        s.x * s.y + s.y * s.z + s.z * s.x
    }
}

/// A share of the way, and a little more. Boxes are met in half the digits that triangles are met in,
/// so one is only left out if it is clearly farther away.
fn beyond(limit: f64) -> f32 {
    limit as f32 * (1.0 + 2e-6) + 1e-9
}

/// A straight path among boxes, which have grown by what is around the path.
struct Path {
    /// What the lower and the upper corner of a box have to be compared with.
    low: Vec3A,
    high: Vec3A,
    /// One over each part of the way.
    inverse: Vec3A,
}

impl Path {
    /// `grow` is added to a box below and above.
    fn new(start: DVec3, way: DVec3, grow: [DVec3; 2]) -> Self {
        let largest = [start, way, grow[0], grow[1]].map(|v| v.abs().max_element());
        let slack = DVec3::splat(largest.iter().sum::<f64>() * 4e-7 + 1e-6);
        // Ways that do not go along an axis at all get there after a very long time.
        let slow = |v: f64| if v.abs() < 1e-18 { 1e18 } else { v.recip() as f32 };
        Self {
            low: (start + grow[0] + slack).as_vec3a(),
            high: (start - grow[1] - slack).as_vec3a(),
            inverse: Vec3A::from_array(way.to_array().map(slow)),
        }
    }

    /// The share of the way after which the path gets into a box, if it does before `limit`.
    fn enters(&self, low: Vec3A, high: Vec3A, limit: f32) -> Option<f32> {
        let (a, b) = ((low - self.low) * self.inverse, (high - self.high) * self.inverse);
        let from = a.min(b).max_element().max(0.0);
        let to = a.max(b).min_element().min(limit);
        (from <= to * (1.0 + 2e-6)).then_some(from)
    }
}

/// Triangles of one material each. Which one comes first has no effect on any answer.
#[derive(Clone, Debug)]
pub struct Solid {
    nodes: Vec<Node>,
    corners: Vec<[Vec3; 3]>,
    /// For each triangle, an index that means something to the owner.
    materials: Vec<u32>,
    /// For each triangle, what of the scene it belongs to.
    parts: Vec<u32>,
    floor: Option<f32>,
}

/// What a query has found so far.
#[derive(Clone, Copy, Debug)]
pub struct Found {
    /// Share of the way.
    pub share: f64,
    /// How deep a capsule is in it from the start.
    pub depth: f64,
    pub contact: Contact,
    pub material: u32,
    pub part: u32,
    pub corners: [Vec3; 3],
}

impl Found {
    /// Between two hits at the same distance, the geometry decides, so that the order in which the
    /// triangles came does not. `names` puts materials in an order.
    fn before(&self, other: &Self, names: &dyn Fn(u32, u32) -> std::cmp::Ordering) -> bool {
        let numbers = |f: &Self| [f.contact.normal, f.contact.point].map(|v| v.to_array());
        let corners = |f: &Self| f.corners.map(|v| v.to_array());
        let order =
            |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a.total_cmp(b)).find(|o| o.is_ne());
        let coarse =
            |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(a, b)| a.total_cmp(b)).find(|o| o.is_ne());
        self.share
            .total_cmp(&other.share)
            .then_with(|| other.depth.total_cmp(&self.depth))
            .then_with(|| {
                order(numbers(self).as_flattened(), numbers(other).as_flattened())
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| names(self.material, other.material))
            .then_with(|| {
                coarse(corners(self).as_flattened(), corners(other).as_flattened())
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .is_lt()
    }

    pub fn or(
        best: Option<Self>,
        other: Self,
        names: &dyn Fn(u32, u32) -> std::cmp::Ordering,
    ) -> Option<Self> {
        match best {
            Some(best) if !other.before(&best, names) => Some(best),
            _ => Some(other),
        }
    }
}

impl Solid {
    /// Three corners make a triangle. Triangles without an area are left out.
    pub fn new(corners: &[Vec3], materials: &[u32], parts: &[u32]) -> Self {
        let mut list: Vec<([Vec3; 3], [u32; 2])> = corners
            .as_chunks::<3>()
            .0
            .iter()
            .zip(materials.iter().zip(parts))
            .filter(|([a, b, c], _)| {
                let [a, b, c] = [a, b, c].map(|v| v.as_dvec3());
                (b - a).cross(c - a).length_squared() > 1e-18
            })
            .map(|(&t, (&material, &part))| (from_smallest(t), [material, part]))
            .collect();
        let mut nodes = vec![];
        if !list.is_empty() {
            nodes.push(Node { low: Vec3A::ZERO, high: Vec3A::ZERO, first: 0, count: 0 });
            let length = list.len();
            build(&mut nodes, 0, &mut list, 0, length, 0);
        }
        let materials = list.iter().map(|(_, [material, _])| *material).collect();
        let parts = list.iter().map(|(_, [_, part])| *part).collect();
        let corners: Vec<[Vec3; 3]> = list.into_iter().map(|(corners, _)| corners).collect();
        let flat = |[a, b, c]: &&[Vec3; 3]| (b - a).cross(c - a).normalize_or_zero().z.abs() > 0.1;
        let floors = corners.iter().filter(flat).flatten().map(|corner| corner.z);
        let floor = floors.reduce(f32::min);
        Self { nodes, corners, materials, parts, floor }
    }

    pub fn triangles(&self) -> usize {
        self.corners.len()
    }

    /// The height of its lowest corner that is part of a floor or a slope and not only of upright walls.
    pub fn lowest_floor(&self) -> Option<f32> {
        self.floor
    }
}

/// What `visit` answers in [`walk`] if nothing else is wanted: everything is farther away than this.
const ENOUGH: f64 = -1.0;

/// Calls `visit` for what is in a tree near a path, roughly from near to far, with the share after
/// which the path gets near it and the one beyond which nothing matters any more. It answers
/// with the latter as it is then. `seen` counts the nodes and what is in them.
fn walk(
    nodes: &[Node],
    bounds: impl Fn(usize) -> Bounds,
    path: &Path,
    mut limit: f64,
    seen: &Cell<u64>,
    mut visit: impl FnMut(usize, f32, f64) -> f64,
) {
    let Some(root) = nodes.first() else { return };
    let Some(at) = path.enters(root.low, root.high, beyond(limit)) else { return };
    let mut stack = [(0u32, 0.0f32); DEEPEST + 1];
    stack[0] = (0, at);
    let mut depth = 1;
    while depth > 0 {
        depth -= 1;
        let (index, at) = stack[depth];
        // Something exactly as far away may still win.
        if at > beyond(limit) {
            continue;
        }
        let node = &nodes[index as usize];
        seen.set(seen.get() + 1 + u64::from(node.count));
        if node.count > 0 {
            for i in node.first..node.first + node.count {
                let i = i as usize;
                let Bounds { low, high } = bounds(i);
                if let Some(from) = path.enters(low, high, beyond(limit)) {
                    limit = limit.min(visit(i, from, limit));
                }
            }
            continue;
        }
        let children = [node.first, node.first + 1].map(|i| {
            let child = &nodes[i as usize];
            (i, path.enters(child.low, child.high, beyond(limit)))
        });
        let [(a, near), (b, far)] = children;
        let mut push = |index, at| {
            stack[depth] = (index, at);
            depth += 1;
        };
        match (near, far) {
            (Some(x), Some(y)) if x <= y => {
                push(b, y);
                push(a, x);
            }
            (Some(x), Some(y)) => {
                push(a, x);
                push(b, y);
            }
            (Some(x), None) => push(a, x),
            (None, Some(y)) => push(b, y),
            (None, None) => {}
        }
    }
}

/// Triangles that stand somewhere.
#[derive(Clone, Debug)]
pub struct Shape {
    solid: Arc<Solid>,
    at: Option<Place>,
    /// What all of it belongs to, if it is not what the triangles say.
    part: Option<u32>,
    /// Parts that are passed through.
    hidden: HashSet<u32>,
    bounds: Bounds,
}

/// From the space of the triangles to that of the scene, and back.
#[derive(Clone, Copy, Debug)]
struct Place {
    to: DAffine3,
    from: DAffine3,
}

impl Place {
    fn new(to: Affine3A) -> Self {
        let to = to.as_daffine3();
        Self { to, from: to.inverse() }
    }

    /// What grows a box below and above, as it is in the space of the triangles.
    fn grow(&self, [below, above]: [DVec3; 2]) -> [DVec3; 2] {
        let (middle, half) = ((below - above) / 2.0, (below + above) / 2.0);
        let axes = self.from.matrix3;
        let middle = axes * middle;
        let abs = DMat3::from_cols(axes.x_axis.abs(), axes.y_axis.abs(), axes.z_axis.abs());
        let half = abs * half;
        [half + middle, half - middle]
    }
}

impl Shape {
    pub fn new(solid: Solid) -> Self {
        Self::shared(Arc::new(solid), None, None)
    }

    /// The same triangles in another place, all of which belong to a part.
    pub fn placed(solid: Arc<Solid>, at: Affine3A, part: u32) -> Self {
        Self::shared(solid, Some(Place::new(at)), Some(part))
    }

    fn shared(solid: Arc<Solid>, at: Option<Place>, part: Option<u32>) -> Self {
        let own = solid.nodes.first().map_or(Bounds::NONE, |n| Bounds { low: n.low, high: n.high });
        let bounds = match at {
            Some(place) if !solid.nodes.is_empty() => {
                let corner = |n: u8| {
                    let pick = |axis: usize| if n >> axis & 1 == 0 { own.low } else { own.high };
                    let at = DVec3::new(pick(0).x.into(), pick(1).y.into(), pick(2).z.into());
                    let at = place.to.transform_point3(at).as_vec3a();
                    // As far as rounding goes.
                    let slack = Vec3A::splat(at.abs().max_element() * 1e-6 + 1e-6);
                    Bounds { low: at - slack, high: at + slack }
                };
                (0..8).map(corner).fold(Bounds::NONE, Bounds::with)
            }
            _ => own,
        };
        Self { solid, at, part, hidden: HashSet::new(), bounds }
    }

    pub fn solid(&self) -> &Solid {
        &self.solid
    }

    /// The corners of all triangles where they stand.
    pub fn corners(&self) -> Cow<'_, [[Vec3; 3]]> {
        match self.at {
            None => Cow::Borrowed(&self.solid.corners),
            Some(_) => (0..self.solid.triangles()).map(|i| self.triangle(i)).collect(),
        }
    }

    /// Lets everything pass through a part of it, or not any more.
    pub fn hide(&mut self, part: u32, hidden: bool) {
        match hidden {
            true => self.hidden.insert(part),
            false => self.hidden.remove(&part),
        };
    }

    fn part(&self, triangle: usize) -> u32 {
        self.part.unwrap_or(self.solid.parts[triangle])
    }

    fn is_hidden(&self, triangle: usize) -> bool {
        !self.hidden.is_empty() && self.hidden.contains(&self.part(triangle))
    }

    fn triangle(&self, i: usize) -> [Vec3; 3] {
        let corners = self.solid.corners[i];
        match self.at {
            None => corners,
            Some(place) => {
                corners.map(|corner| place.to.transform_point3(corner.as_dvec3()).as_vec3())
            }
        }
    }

    /// A path of the scene among the boxes of the triangles.
    fn path(&self, start: DVec3, way: DVec3, grow: [DVec3; 2]) -> Path {
        match self.at {
            None => Path::new(start, way, grow),
            Some(place) => {
                let start = place.from.transform_point3(start);
                Path::new(start, place.from.transform_vector3(way), place.grow(grow))
            }
        }
    }

    fn walk(
        &self,
        path: &Path,
        limit: f64,
        seen: &Cell<u64>,
        visit: impl FnMut(usize, f32, f64) -> f64,
    ) {
        let solid = &self.solid;
        walk(&solid.nodes, |i| Bounds::of(&solid.corners[i]), path, limit, seen, visit);
    }

    fn face(&self, i: usize) -> Face {
        let corners = self.triangle(i);
        let triangle = Triangle::new(corners.map(|c| c.as_dvec3()));
        let (material, part) = (self.solid.materials[i], self.part(i));
        Face { bounds: Bounds::of(&self.solid.corners[i]), corners, triangle, material, part }
    }

    /// Finds the triangles in a box and a little around it. It gives up as soon as `faces` has more than `most`.
    pub fn gather(
        &self,
        [low, high]: [DVec3; 2],
        most: usize,
        seen: &Cell<u64>,
        faces: &mut Vec<Face>,
    ) {
        let path = self.path((low + high) * 0.5, DVec3::ZERO, [(high - low) * 0.5; 2]);
        self.walk(&path, 1.0, seen, |i, _, limit| {
            faces.extend((!self.is_hidden(i)).then(|| self.face(i)));
            if faces.len() > most { ENOUGH } else { limit }
        });
    }

    /// The first triangle on the way from `start` to `start + way`, seen from either side.
    pub fn ray(
        &self,
        start: DVec3,
        way: DVec3,
        only: Option<u32>,
        mut best: Option<Found>,
        seen: &Cell<u64>,
        names: &dyn Fn(u32, u32) -> std::cmp::Ordering,
    ) -> Option<Found> {
        let path = self.path(start, way, [DVec3::ZERO; 2]);
        self.walk(&path, best.map_or(1.0, |b| b.share), seen, |i, _, limit| {
            if !self.is_hidden(i) && only.is_none_or(|only| only == self.part(i)) {
                best = self.face(i).ray(start, way, limit, best, names);
            }
            best.map_or(1.0, |b| b.share)
        });
        best
    }

    /// The same among some of its triangles.
    pub fn ray_among<'f>(
        &self,
        faces: impl Iterator<Item = &'f Face>,
        start: DVec3,
        way: DVec3,
        mut best: Option<Found>,
        names: &dyn Fn(u32, u32) -> std::cmp::Ordering,
    ) -> Option<Found> {
        let path = self.path(start, way, [DVec3::ZERO; 2]);
        for face in faces {
            let limit = best.map_or(1.0, |b| b.share);
            if path.enters(face.bounds.low, face.bounds.high, beyond(limit)).is_some() {
                best = face.ray(start, way, limit, best, names);
            }
        }
        best
    }

    /// The first triangle that stops a capsule, or the one that it is in the deepest.
    pub fn sweep(
        &self,
        capsule: &Capsule,
        way: DVec3,
        mut best: Option<Found>,
        seen: &Cell<u64>,
        names: &dyn Fn(u32, u32) -> std::cmp::Ordering,
    ) -> Option<Found> {
        let path = self.path(capsule.low, way, around(capsule));
        self.walk(&path, best.map_or(1.0, |b| b.share), seen, |i, from, limit| {
            if !self.is_hidden(i) {
                best = self.face(i).stop(capsule, way, from, limit, best, names);
            }
            best.map_or(1.0, |b| b.share)
        });
        best
    }

    /// The same among some of its triangles.
    pub fn sweep_among<'f>(
        &self,
        faces: impl Iterator<Item = &'f Face>,
        capsule: &Capsule,
        way: DVec3,
        mut best: Option<Found>,
        names: &dyn Fn(u32, u32) -> std::cmp::Ordering,
    ) -> Option<Found> {
        let path = self.path(capsule.low, way, around(capsule));
        for face in faces {
            let limit = best.map_or(1.0, |b| b.share);
            if let Some(from) = path.enters(face.bounds.low, face.bounds.high, beyond(limit)) {
                best = face.stop(capsule, way, from, limit, best, names);
            }
        }
        best
    }
}

/// A triangle of a shape, where it stands in the scene.
pub struct Face {
    /// Among the triangles of the shape.
    bounds: Bounds,
    corners: [Vec3; 3],
    triangle: Triangle,
    material: u32,
    part: u32,
}

impl Face {
    /// By how much it rises for each metre, if it belongs to the bare ground.
    pub fn rises(&self) -> Option<f64> {
        (self.part == super::GROUND_PART).then(|| self.triangle.rise())
    }

    /// The corners of the box around it in the scene.
    pub fn around(&self) -> [Vec3; 2] {
        let [a, b, c] = self.corners;
        [a.min(b).min(c), a.max(b).max(c)]
    }

    fn found(&self, share: f64, depth: f64, contact: Contact) -> Found {
        let Self { material, part, corners, .. } = *self;
        Found { share, depth, contact, material, part, corners }
    }

    fn ray(
        &self,
        start: DVec3,
        way: DVec3,
        limit: f64,
        best: Option<Found>,
        names: &dyn Fn(u32, u32) -> std::cmp::Ordering,
    ) -> Option<Found> {
        match ray(&self.triangle, start, way) {
            Some((share, contact)) if share <= limit => {
                Found::or(best, self.found(share, 0.0, contact), names)
            }
            _ => best,
        }
    }

    /// Stops a capsule that gets into its box after `from`.
    fn stop(
        &self,
        capsule: &Capsule,
        way: DVec3,
        from: f32,
        limit: f64,
        best: Option<Found>,
        names: &dyn Fn(u32, u32) -> std::cmp::Ordering,
    ) -> Option<Found> {
        // A capsule whose way only comes to the box of a triangle is not near the triangle yet.
        match stops(&self.triangle, capsule, way, from == 0.0, limit) {
            Some((share, depth, contact)) => {
                Found::or(best, self.found(share, depth, contact), names)
            }
            None => best,
        }
    }

    /// Stops a capsule that lies.
    pub fn stop_lying(
        &self,
        body: &Lying,
        way: DVec3,
        best: Option<Found>,
        names: &dyn Fn(u32, u32) -> std::cmp::Ordering,
    ) -> Option<Found> {
        let triangle = body.triangle(self.corners.map(|corner| corner.as_dvec3()));
        let limit = best.map_or(1.0, |best| best.share);
        match stops(&triangle, &body.stands, body.turned(way), true, limit) {
            Some((share, depth, contact)) => {
                let contact = body.moved(DVec3::ZERO).back(contact);
                Found::or(best, self.found(share, depth, contact), names)
            }
            None => best,
        }
    }
}

/// The share of its way after which a capsule touches a triangle, how deep it is in it from the start, and where.
fn stops(
    triangle: &Triangle,
    capsule: &Capsule,
    way: DVec3,
    near: bool,
    limit: f64,
) -> Option<(f64, f64, Contact)> {
    if triangle.is_clear_of(capsule, way) {
        return None;
    }
    if near && let Some((depth, contact)) = depth(triangle, capsule) {
        return Some((0.0, depth, contact));
    }
    let share = meet(triangle, capsule, way, near).filter(|share| *share <= limit)?;
    Some((share, 0.0, triangle.contact(&capsule.moved(way * share))))
}

/// How much a capsule makes a box grow for the path of the lower end of its axis. What is above that, up to
/// the length of the axis, can be hit by another part.
fn around(capsule: &Capsule) -> [DVec3; 2] {
    let around = DVec3::splat(capsule.radius);
    [around + DVec3::Z * capsule.length, around]
}

/// Many shapes in a tree of their own, by the numbers that they were given in.
#[derive(Clone, Debug, Default)]
pub struct Tree {
    nodes: Vec<Node>,
    shapes: Vec<(u32, Bounds)>,
}

impl Tree {
    pub fn new<'s>(shapes: impl Iterator<Item = (u32, &'s Shape)>) -> Self {
        let filled = shapes.filter(|(_, shape)| !shape.solid.nodes.is_empty());
        // A box is as large as a triangle between its lowest and its highest corner.
        let mut list: Vec<([Vec3; 3], [u32; 2])> = filled
            .map(|(id, shape)| {
                let [low, high] = [shape.bounds.low, shape.bounds.high].map(Vec3::from);
                ([low, high, low], [id, 0])
            })
            .collect();
        let mut nodes = vec![];
        if !list.is_empty() {
            nodes.push(Node { low: Vec3A::ZERO, high: Vec3A::ZERO, first: 0, count: 0 });
            let length = list.len();
            build(&mut nodes, 0, &mut list, 0, length, 0);
        }
        let shapes = list.iter().map(|(corners, [id, _])| (*id, Bounds::of(corners))).collect();
        Self { nodes, shapes }
    }

    fn walk(
        &self,
        path: &Path,
        seen: &Cell<u64>,
        mut look: impl FnMut(u32, Option<Found>) -> Option<Found>,
    ) -> Option<Found> {
        let mut best: Option<Found> = None;
        walk(
            &self.nodes,
            |i| self.shapes[i].1,
            path,
            1.0,
            seen,
            |i, _, _| {
                best = look(self.shapes[i].0, best);
                best.map_or(1.0, |best| best.share)
            },
        );
        best
    }

    /// Lets `look` go through the shapes on the way of a ray.
    pub fn ray(
        &self,
        start: DVec3,
        way: DVec3,
        seen: &Cell<u64>,
        look: impl FnMut(u32, Option<Found>) -> Option<Found>,
    ) -> Option<Found> {
        self.walk(&Path::new(start, way, [DVec3::ZERO; 2]), seen, look)
    }

    /// Calls `found` for the shapes in a box as long as it wants more.
    pub fn gather(
        &self,
        [low, high]: [DVec3; 2],
        seen: &Cell<u64>,
        mut found: impl FnMut(u32) -> bool,
    ) {
        let path = Path::new((low + high) * 0.5, DVec3::ZERO, [(high - low) * 0.5; 2]);
        let bounds = |i: usize| self.shapes[i].1;
        walk(&self.nodes, bounds, &path, 1.0, seen, |i, _, limit| {
            if found(self.shapes[i].0) { limit } else { ENOUGH }
        });
    }

    /// The same for a capsule.
    pub fn sweep(
        &self,
        capsule: &Capsule,
        way: DVec3,
        seen: &Cell<u64>,
        look: impl FnMut(u32, Option<Found>) -> Option<Found>,
    ) -> Option<Found> {
        self.walk(&Path::new(capsule.low, way, around(capsule)), seen, look)
    }
}

/// The same triangle, starting at its smallest corner.
fn from_smallest([a, b, c]: [Vec3; 3]) -> [Vec3; 3] {
    let less = |a: Vec3, b: Vec3| a.to_array() < b.to_array();
    if less(b, a) && !less(c, b) {
        [b, c, a]
    } else if less(c, a) && less(c, b) {
        [c, a, b]
    } else {
        [a, b, c]
    }
}

/// Fills node `at` with the triangles from `from` to `to`, splitting them where the boxes of the two
/// halves have the least surface (Wald, "On fast Construction of SAH-based Bounding Volume
/// Hierarchies", 2007).
fn build(
    nodes: &mut Vec<Node>,
    at: usize,
    list: &mut [([Vec3; 3], [u32; 2])],
    from: usize,
    to: usize,
    depth: usize,
) {
    let part = &mut list[from..to];
    let mut bounds = Bounds::NONE;
    let mut centers = Bounds::NONE;
    let center = |t: &[Vec3; 3]| {
        let b = Bounds::of(t);
        (b.low + b.high) * 0.5
    };
    for (corners, _) in part.iter() {
        bounds = bounds.with(Bounds::of(corners));
        let c = center(corners);
        centers = centers.with(Bounds { low: c, high: c });
    }
    nodes[at] =
        Node { low: bounds.low, high: bounds.high, first: from as u32, count: (to - from) as u32 };
    if part.len() <= LEAF {
        return;
    }
    let size = centers.high - centers.low;
    let axis = size.max_position();
    let middle = if depth >= UNEVEN && size[axis] > 0.0 {
        let middle = part.len() / 2;
        let along = |t: &[Vec3; 3]| center(t)[axis];
        part.select_nth_unstable_by(middle, |a, b| along(&a.0).total_cmp(&along(&b.0)));
        middle
    } else if size[axis] > 0.0 {
        let bin = |t: &[Vec3; 3]| {
            let share = (center(t)[axis] - centers.low[axis]) / size[axis];
            ((share * BINS as f32) as usize).min(BINS - 1)
        };
        let mut bins = [(Bounds::NONE, 0usize); BINS];
        for (corners, _) in part.iter() {
            let bin = &mut bins[bin(corners)];
            *bin = (bin.0.with(Bounds::of(corners)), bin.1 + 1);
        }
        // Costs of everything to the right of a split, then of both sides.
        let mut right = [0.0f32; BINS];
        let (mut side, mut count) = (Bounds::NONE, 0);
        for i in (1..BINS).rev() {
            (side, count) = (side.with(bins[i].0), count + bins[i].1);
            right[i] = side.area() * count as f32;
        }
        let (mut side, mut count) = (Bounds::NONE, 0);
        let mut best = (f32::INFINITY, 0);
        for i in 0..BINS - 1 {
            (side, count) = (side.with(bins[i].0), count + bins[i].1);
            let cost = side.area() * count as f32 + right[i + 1];
            if count > 0 && count < part.len() && cost < best.0 {
                best = (cost, i);
            }
        }
        let mut middle = 0;
        for i in 0..part.len() {
            if bin(&part[i].0) <= best.1 {
                part.swap(i, middle);
                middle += 1;
            }
        }
        middle
    } else {
        0
    };
    // Triangles on top of each other cannot be told apart by place.
    let middle = if middle == 0 || middle == part.len() { part.len() / 2 } else { middle };
    let first = nodes.len();
    nodes.extend([nodes[at]; 2]);
    (nodes[at].first, nodes[at].count) = (first as u32, 0);
    build(nodes, first, list, from, from + middle, depth + 1);
    build(nodes, first + 1, list, from + middle, to, depth + 1);
}
