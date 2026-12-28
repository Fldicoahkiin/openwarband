//! Triangles that nothing passes through, in a tree of boxes.

use super::contact::{Capsule, Contact, Triangle, depth, meet, ray};
use glam::{DVec3, Vec3};

/// Triangles in one leaf of the tree, at most.
const LEAF: usize = 4;
const BINS: usize = 16;

#[derive(Clone, Copy, Debug)]
struct Node {
    low: Vec3,
    /// The first triangle of a leaf, or the first of two children that stand side by side.
    first: u32,
    high: Vec3,
    /// Zero for a node with children.
    count: u32,
}

#[derive(Clone, Copy, Debug)]
struct Bounds {
    low: Vec3,
    high: Vec3,
}

impl Bounds {
    const NONE: Self = Self { low: Vec3::INFINITY, high: Vec3::NEG_INFINITY };

    fn with(self, other: Self) -> Self {
        Self { low: self.low.min(other.low), high: self.high.max(other.high) }
    }

    fn of(corners: &[Vec3; 3]) -> Self {
        corners.iter().fold(Self::NONE, |b, &c| b.with(Self { low: c, high: c }))
    }

    /// Half the surface.
    fn area(self) -> f32 {
        let s = (self.high - self.low).max(Vec3::ZERO);
        s.x * s.y + s.y * s.z + s.z * s.x
    }
}

/// A straight path, and how far around it something may be and still count.
struct Path {
    start: DVec3,
    /// One over each part of the way.
    inverse: DVec3,
    /// Added to a box below and above.
    grow: [DVec3; 2],
}

impl Path {
    fn new(start: DVec3, way: DVec3, grow: [DVec3; 2]) -> Self {
        Self { start, inverse: way.recip(), grow }
    }

    /// The share of the way after which the path gets into a box, if it does before `limit`.
    fn enters(&self, low: Vec3, high: Vec3, limit: f64) -> Option<f64> {
        let low = low.as_dvec3() - self.grow[0] - self.start;
        let high = high.as_dvec3() + self.grow[1] - self.start;
        let (mut from, mut to) = (0.0f64, limit);
        for axis in 0..3 {
            let (a, b) = (low[axis] * self.inverse[axis], high[axis] * self.inverse[axis]);
            if self.inverse[axis].is_infinite() {
                if low[axis] > 0.0 || high[axis] < 0.0 {
                    return None;
                }
                continue;
            }
            from = from.max(a.min(b));
            to = to.min(a.max(b));
        }
        (from <= to).then_some(from)
    }
}

/// Triangles of one material each. Which one comes first has no effect on any answer.
#[derive(Clone, Debug)]
pub struct Solid {
    nodes: Vec<Node>,
    corners: Vec<[Vec3; 3]>,
    /// For each triangle, an index that means something to the owner.
    materials: Vec<u32>,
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
            nodes.push(Node { low: Vec3::ZERO, high: Vec3::ZERO, first: 0, count: 0 });
            let length = list.len();
            build(&mut nodes, 0, &mut list, 0, length);
        }
        let (corners, materials) = list.into_iter().unzip();
        Self { nodes, corners, materials }
    }

    pub fn triangles(&self) -> usize {
        self.corners.len()
    }

    /// Calls `visit` for the triangles near a path, roughly from near to far. It answers with the
    /// share of the way beyond which nothing matters any more.
    fn walk(&self, path: &Path, mut limit: f64, mut visit: impl FnMut(usize, f64) -> f64) {
        let Some(root) = self.nodes.first() else { return };
        let Some(at) = path.enters(root.low, root.high, limit) else { return };
        let mut stack = [(0u32, 0.0f64); 64];
        stack[0] = (0, at);
        let mut depth = 1;
        while depth > 0 {
            depth -= 1;
            let (index, at) = stack[depth];
            // Something exactly as far away may still win.
            if at > limit {
                continue;
            }
            let node = &self.nodes[index as usize];
            if node.count > 0 {
                for i in node.first..node.first + node.count {
                    let i = i as usize;
                    let Bounds { low, high } = Bounds::of(&self.corners[i]);
                    if path.enters(low, high, limit).is_some() {
                        limit = limit.min(visit(i, limit));
                    }
                }
                continue;
            }
            let children = [node.first, node.first + 1].map(|i| {
                let child = &self.nodes[i as usize];
                (i, path.enters(child.low, child.high, limit))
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
        self.walk(&path, best.map_or(1.0, |b| b.share), |i, limit| {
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
        self.walk(&path, best.map_or(1.0, |b| b.share), |i, limit| {
            let triangle = self.triangle(i);
            let (material, corners) = (self.materials[i], self.corners[i]);
            if let Some((depth, contact)) = depth(&triangle, capsule) {
                let found = Found { share: 0.0, depth, contact, material, corners };
                best = Found::or(best, found, names);
            } else if let Some(share) = meet(&triangle, capsule, way)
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
