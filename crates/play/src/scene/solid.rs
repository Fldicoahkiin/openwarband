//! Triangles that nothing passes through, in a tree of boxes.

use super::contact::{Capsule, Contact, Triangle, depth, meet, ray};
use glam::{DVec3, Vec3, Vec3A};

/// Triangles in one leaf of the tree, at most.
const LEAF: usize = 4;
const BINS: usize = 16;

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
    corners: [Vec3; 3],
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
    pub fn new(corners: &[Vec3], materials: &[u32]) -> Self {
        let mut list: Vec<([Vec3; 3], u32)> = corners
            .as_chunks::<3>()
            .0
            .iter()
            .zip(materials)
            .filter(|([a, b, c], _)| {
                let [a, b, c] = [a, b, c].map(|v| v.as_dvec3());
                (b - a).cross(c - a).length_squared() > 1e-18
            })
            .map(|(&t, &material)| (from_smallest(t), material))
            .collect();
        let mut nodes = vec![];
        if !list.is_empty() {
            nodes.push(Node { low: Vec3A::ZERO, high: Vec3A::ZERO, first: 0, count: 0 });
            let length = list.len();
            build(&mut nodes, 0, &mut list, 0, length);
        }
        let (corners, materials): (Vec<[Vec3; 3]>, _) = list.into_iter().unzip();
        let flat = |[a, b, c]: &&[Vec3; 3]| (b - a).cross(c - a).normalize_or_zero().z.abs() > 0.1;
        let floors = corners.iter().filter(flat).flatten().map(|corner| corner.z);
        let floor = floors.reduce(f32::min);
        Self { nodes, corners, materials, floor }
    }

    pub fn corners(&self) -> &[[Vec3; 3]] {
        &self.corners
    }

    pub fn triangles(&self) -> usize {
        self.corners.len()
    }

    /// The height of its lowest corner that is part of a floor or a slope and not only of upright walls.
    pub fn lowest_floor(&self) -> Option<f32> {
        self.floor
    }

    /// Calls `visit` for the triangles near a path, roughly from near to far, with the share after
    /// which the path gets near them and the one beyond which nothing matters any more. It answers
    /// with the latter as it is then.
    fn walk(&self, path: &Path, mut limit: f64, mut visit: impl FnMut(usize, f32, f64) -> f64) {
        let Some(root) = self.nodes.first() else { return };
        let Some(at) = path.enters(root.low, root.high, beyond(limit)) else { return };
        let mut stack = [(0u32, 0.0f32); 64];
        stack[0] = (0, at);
        let mut depth = 1;
        while depth > 0 {
            depth -= 1;
            let (index, at) = stack[depth];
            // Something exactly as far away may still win.
            if at > beyond(limit) {
                continue;
            }
            let node = &self.nodes[index as usize];
            if node.count > 0 {
                for i in node.first..node.first + node.count {
                    let i = i as usize;
                    let Bounds { low, high } = Bounds::of(&self.corners[i]);
                    if let Some(from) = path.enters(low, high, beyond(limit)) {
                        limit = limit.min(visit(i, from, limit));
                    }
                }
                continue;
            }
            let children = [node.first, node.first + 1].map(|i| {
                let child = &self.nodes[i as usize];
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

    fn triangle(&self, i: usize) -> Triangle {
        Triangle::new(self.corners[i].map(|c| c.as_dvec3()))
    }

    /// The first triangle on the way from `start` to `start + way`, seen from either side.
    pub fn ray(
        &self,
        start: DVec3,
        way: DVec3,
        mut best: Option<Found>,
        names: &dyn Fn(u32, u32) -> std::cmp::Ordering,
    ) -> Option<Found> {
        let path = Path::new(start, way, [DVec3::ZERO; 2]);
        self.walk(&path, best.map_or(1.0, |b| b.share), |i, _, limit| {
            if let Some((share, contact)) = ray(&self.triangle(i), start, way)
                && share <= limit
            {
                let (material, corners) = (self.materials[i], self.corners[i]);
                let found = Found { share, depth: 0.0, contact, material, corners };
                best = Found::or(best, found, names);
            }
            best.map_or(1.0, |b| b.share)
        });
        best
    }

    /// The first triangle that stops a capsule, or the one that it is in the deepest.
    pub fn sweep(
        &self,
        capsule: &Capsule,
        way: DVec3,
        mut best: Option<Found>,
        names: &dyn Fn(u32, u32) -> std::cmp::Ordering,
    ) -> Option<Found> {
        // The path of the lower end of the capsule's axis. What is above it, up to the length of
        // the axis, can be hit by another part.
        let around = DVec3::splat(capsule.radius);
        let grow = [around + DVec3::Z * capsule.length, around];
        let path = Path::new(capsule.low, way, grow);
        self.walk(&path, best.map_or(1.0, |b| b.share), |i, from, limit| {
            let triangle = self.triangle(i);
            let (material, corners) = (self.materials[i], self.corners[i]);
            // A capsule whose way only comes to the box of a triangle is not near the triangle yet.
            let near = from == 0.0;
            if near && let Some((depth, contact)) = depth(&triangle, capsule) {
                let found = Found { share: 0.0, depth, contact, material, corners };
                best = Found::or(best, found, names);
            } else if let Some(share) = meet(&triangle, capsule, way, near)
                && share <= limit
            {
                let contact = triangle.contact(&capsule.moved(way * share));
                let found = Found { share, depth: 0.0, contact, material, corners };
                best = Found::or(best, found, names);
            }
            best.map_or(1.0, |b| b.share)
        });
        best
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
fn build(nodes: &mut Vec<Node>, at: usize, list: &mut [([Vec3; 3], u32)], from: usize, to: usize) {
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
    let middle = if size[axis] > 0.0 {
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
    build(nodes, first, list, from, from + middle);
    build(nodes, first + 1, list, from + middle, to);
}
