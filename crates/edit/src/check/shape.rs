//! Triangles of one thing, and how close two such things are.

use glam::{Affine3A, Vec3};

/// A box along the axes of the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub low: Vec3,
    pub high: Vec3,
}

impl Bounds {
    pub fn of(points: impl IntoIterator<Item = Vec3>) -> Self {
        let empty = Self { low: Vec3::INFINITY, high: Vec3::NEG_INFINITY };
        let grow = |b: Self, p: Vec3| Self { low: b.low.min(p), high: b.high.max(p) };
        points.into_iter().fold(empty, grow)
    }

    pub fn size(&self) -> Vec3 {
        self.high - self.low
    }

    pub fn middle(&self) -> Vec3 {
        (self.low + self.high) * 0.5
    }

    /// Whether both have a point that is no farther from the other than this along any axis.
    pub fn near(&self, other: &Self, gap: f32) -> bool {
        self.low.cmple(other.high + gap).all() && other.low.cmple(self.high + gap).all()
    }

    pub fn moved(self, by: Vec3) -> Self {
        Self { low: self.low + by, high: self.high + by }
    }
}

pub type Triangle = [Vec3; 3];

/// The point of a segment that is closest to another point.
fn on_segment(point: Vec3, from: Vec3, to: Vec3) -> Vec3 {
    let way = to - from;
    from + way * ((point - from).dot(way) / way.length_squared().max(1e-12)).clamp(0.0, 1.0)
}

/// Square of the distance between two segments, after Ericson, Real-Time Collision Detection, 5.1.9.
fn segments(p1: Vec3, q1: Vec3, p2: Vec3, q2: Vec3) -> f32 {
    let (d1, d2, r) = (q1 - p1, q2 - p2, p1 - p2);
    let (a, e, f) = (d1.length_squared(), d2.length_squared(), d2.dot(r));
    if a < 1e-12 || e < 1e-12 {
        let point = if a < 1e-12 { p1 } else { p2 };
        let near = if a < 1e-12 { on_segment(p1, p2, q2) } else { on_segment(p2, p1, q1) };
        return point.distance_squared(near);
    }
    let (b, c) = (d1.dot(d2), d1.dot(r));
    let below = a * e - b * b;
    let mut s = if below > 1e-12 { ((b * f - c * e) / below).clamp(0.0, 1.0) } else { 0.0 };
    let mut t = (b * s + f) / e;
    if !(0.0..=1.0).contains(&t) {
        t = t.clamp(0.0, 1.0);
        s = ((b * t - c) / a).clamp(0.0, 1.0);
    }
    (p1 + d1 * s).distance_squared(p2 + d2 * t)
}

/// Metres on both sides of a triangle that something has to reach to go through it. What stands on
/// something, or beside it, only touches it.
const THROUGH: f32 = 0.003;

/// Whether a segment goes through a triangle.
fn pierces(from: Vec3, to: Vec3, [a, b, c]: &Triangle) -> bool {
    let normal = (*b - *a).cross(*c - *a).normalize_or_zero();
    let (start, end) = ((from - *a).dot(normal), (to - *a).dot(normal));
    if start.abs() < THROUGH || end.abs() < THROUGH || (start > 0.0) == (end > 0.0) {
        return false;
    }
    let point = from + (to - from) * (start / (start - end));
    let inside = |from: Vec3, to: Vec3| (to - from).cross(point - from).dot(normal) >= 0.0;
    inside(*a, *b) && inside(*b, *c) && inside(*c, *a)
}

fn edges([a, b, c]: &Triangle) -> [(Vec3, Vec3); 3] {
    [(*a, *b), (*b, *c), (*c, *a)]
}

/// Whether two triangles cut each other.
fn cut(one: &Triangle, other: &Triangle) -> bool {
    edges(one).iter().any(|&(from, to)| pierces(from, to, other))
        || edges(other).iter().any(|&(from, to)| pierces(from, to, one))
}

/// Square of the distance from a point to a triangle, if it is closest to the inside of it. The edges
/// are looked at by themselves.
fn above(point: Vec3, [a, b, c]: &Triangle) -> Option<f32> {
    let normal = (*b - *a).cross(*c - *a);
    let square = normal.length_squared();
    if square < 1e-12 {
        return None;
    }
    let inside = |from: Vec3, to: Vec3| (to - from).cross(point - from).dot(normal) >= 0.0;
    (inside(*a, *b) && inside(*b, *c) && inside(*c, *a))
        .then(|| (point - *a).dot(normal).powi(2) / square)
}

/// Whether two triangles are no farther apart than this.
fn touch(one: &Triangle, other: &Triangle, gap: f32) -> bool {
    let near = gap * gap;
    edges(one).iter().any(|&(a, b)| edges(other).iter().any(|&(c, d)| segments(a, b, c, d) <= near))
        || one.iter().any(|&point| above(point, other).is_some_and(|d| d <= near))
        || other.iter().any(|&point| above(point, one).is_some_and(|d| d <= near))
        || cut(one, other)
}

/// Triangles below one node of a tree.
#[derive(Clone, Debug)]
struct Node {
    bounds: Bounds,
    /// The first of two children, or the first triangle.
    first: u32,
    /// Triangles, or 0 for a node with children.
    count: u32,
}

/// Some triangles, sorted into a tree of boxes.
#[derive(Clone, Debug, Default)]
pub struct Shape {
    nodes: Vec<Node>,
    triangles: Vec<Triangle>,
}

/// Triangles in one leaf.
const LEAF: usize = 4;

impl Shape {
    pub fn new(mut triangles: Vec<Triangle>) -> Self {
        triangles.retain(|t| t.iter().all(|corner| corner.is_finite()));
        let mut nodes = vec![];
        if !triangles.is_empty() {
            let bounds = Bounds::of(triangles.iter().flatten().copied());
            nodes.push(Node { bounds, first: 0, count: triangles.len() as u32 });
            let mut open = vec![0];
            while let Some(at) = open.pop() {
                let (first, count) = (nodes[at].first as usize, nodes[at].count as usize);
                if count <= LEAF {
                    continue;
                }
                let size = nodes[at].bounds.size();
                let axis = size.to_array().iter().position(|v| *v == size.max_element());
                let axis = axis.unwrap_or(0);
                let part = &mut triangles[first..first + count];
                let middle = |t: &Triangle| t[0][axis] + t[1][axis] + t[2][axis];
                part.select_nth_unstable_by(count / 2, |a, b| middle(a).total_cmp(&middle(b)));
                let children = nodes.len();
                for (first, count) in [(first, count / 2), (first + count / 2, count - count / 2)] {
                    let corners = triangles[first..first + count].iter().flatten().copied();
                    let bounds = Bounds::of(corners);
                    nodes.push(Node { bounds, first: first as u32, count: count as u32 });
                }
                (nodes[at].first, nodes[at].count) = (children as u32, 0);
                open.extend([children, children + 1]);
            }
        }
        Self { nodes, triangles }
    }

    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    pub fn triangles(&self) -> &[Triangle] {
        &self.triangles
    }

    /// Nothing for a shape without triangles.
    pub fn bounds(&self) -> Option<Bounds> {
        self.nodes.first().map(|node| node.bounds)
    }

    /// Whether any pair of triangles fits, of this shape and another one that is moved by so much.
    /// Pairs whose boxes are farther apart than `gap` are left out.
    fn any(
        &self,
        other: &Self,
        by: Vec3,
        gap: f32,
        fits: impl Fn(&Triangle, &Triangle) -> bool,
    ) -> bool {
        if self.is_empty() || other.is_empty() {
            return false;
        }
        let mut open = vec![(0, 0)];
        while let Some((a, b)) = open.pop() {
            let (one, two) = (&self.nodes[a], &other.nodes[b]);
            if !one.bounds.near(&two.bounds.moved(by), gap) {
                continue;
            }
            match (one.count, two.count) {
                (0, _)
                    if two.count > 0
                        || one.bounds.size().length_squared()
                            >= two.bounds.size().length_squared() =>
                {
                    let first = one.first as usize;
                    open.extend([(first, b), (first + 1, b)]);
                }
                (_, 0) => {
                    let first = two.first as usize;
                    open.extend([(a, first), (a, first + 1)]);
                }
                _ => {
                    let part = |shape: &'_ Self, node: &Node| {
                        let first = node.first as usize;
                        shape.triangles[first..first + node.count as usize].to_vec()
                    };
                    let theirs = part(other, two);
                    let theirs = theirs.iter().map(|t| t.map(|corner| corner + by));
                    let mine = part(self, one);
                    if theirs.into_iter().any(|t| mine.iter().any(|m| fits(m, &t))) {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Whether it comes this close to another one somewhere.
    pub fn touches(&self, other: &Self, gap: f32) -> bool {
        self.any(other, Vec3::ZERO, gap, |a, b| touch(a, b, gap))
    }

    /// Whether it cuts another one that is moved by so much.
    pub fn cuts(&self, other: &Self, by: Vec3) -> bool {
        self.any(other, by, 0.0, cut)
    }

    /// Where a ray meets it first, as metres along a direction of length 1.
    pub fn ray(&self, from: Vec3, way: Vec3, most: f32) -> Option<f32> {
        self.hit(from, way, most).map(|(far, _)| far)
    }

    /// The same, with the direction that the surface has there, on either side of it.
    pub fn hit(&self, from: Vec3, way: Vec3, most: f32) -> Option<(f32, Vec3)> {
        let mut best: Option<(f32, Triangle)> = None;
        self.each_hit(from, way, most, |far, triangle| {
            if best.is_none_or(|(best, _)| far < best) {
                best = Some((far, *triangle));
            }
        });
        best.map(|(far, [a, b, c])| (far, (b - a).cross(c - a).normalize_or_zero()))
    }

    fn each_hit(&self, from: Vec3, way: Vec3, most: f32, mut visit: impl FnMut(f32, &Triangle)) {
        if self.is_empty() {
            return;
        }
        let end = from + way * most;
        let path = Bounds::of([from, end]);
        let mut open = vec![0];
        while let Some(at) = open.pop() {
            let node = &self.nodes[at];
            if !node.bounds.near(&path, 1e-4) {
                continue;
            }
            let first = node.first as usize;
            if node.count == 0 {
                open.extend([first, first + 1]);
                continue;
            }
            for triangle in &self.triangles[first..first + node.count as usize] {
                if let Some(far) =
                    meets(from, way, triangle).filter(|far| (0.0..=most).contains(far))
                {
                    visit(far, triangle);
                }
            }
        }
    }

    /// Whether a point is inside of it. That is so if a ray leaves it more often than it enters, in
    /// each of three directions. Open shapes, such as a flag, have no inside.
    pub fn has_inside(&self, point: Vec3) -> bool {
        let Some(bounds) = self.bounds() else { return false };
        if !bounds.near(&Bounds { low: point, high: point }, 0.0) {
            return false;
        }
        let most = bounds.size().length() + 1.0;
        // Not along the axes, where many edges lie.
        let ways =
            [Vec3::new(0.13, 0.07, 1.0), Vec3::new(1.0, 0.11, 0.05), Vec3::new(-0.09, 1.0, 0.12)];
        ways.iter().all(|way| {
            let mut count = 0;
            // A surface that the point lies on is not above it.
            self.each_hit(point, way.normalize(), most, |far, _| count += u32::from(far > THROUGH));
            count % 2 == 1
        })
    }
}

/// How far along a direction of length 1 a triangle is met.
fn meets(from: Vec3, way: Vec3, [a, b, c]: &Triangle) -> Option<f32> {
    let (ab, ac) = (*b - *a, *c - *a);
    let across = way.cross(ac);
    let det = ab.dot(across);
    if det.abs() < 1e-12 {
        return None;
    }
    let start = from - *a;
    let u = start.dot(across) / det;
    let along = start.cross(ab);
    let v = way.dot(along) / det;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0).then(|| ac.dot(along) / det)
}

/// Triangles in another place.
pub fn placed(triangles: &[Triangle], place: Affine3A) -> Vec<Triangle> {
    triangles.iter().map(|t| t.map(|corner| place.transform_point3(corner))).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Both sides of a box.
    pub fn cube(low: [f32; 3], high: [f32; 3]) -> Vec<Triangle> {
        let corner = |i: usize| {
            Vec3::new([low, high][i & 1][0], [low, high][i >> 1 & 1][1], [low, high][i >> 2][2])
        };
        let sides =
            [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]];
        sides
            .iter()
            .flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]])
            .map(|t| t.map(corner))
            .collect()
    }

    fn shape(low: [f32; 3], high: [f32; 3]) -> Shape {
        Shape::new(cube(low, high))
    }

    #[test]
    fn boxes_touch_when_the_gap_is_small_enough() {
        let one = shape([0.0; 3], [1.0; 3]);
        let above = shape([0.2, 0.2, 1.05], [0.8, 0.8, 2.0]);
        assert!(one.touches(&above, 0.1) && !one.touches(&above, 0.04));
        assert!(!one.cuts(&above, Vec3::ZERO) && one.cuts(&above, Vec3::Z * -0.1));
    }

    #[test]
    fn beams_that_cross_far_from_their_corners_are_found() {
        let one = shape([-10.0, -0.1, 0.0], [10.0, 0.1, 0.2]);
        let across = shape([-0.1, -10.0, 0.1], [0.1, 10.0, 0.3]);
        let higher = shape([-0.1, -10.0, 0.25], [0.1, 10.0, 0.4]);
        assert!(one.cuts(&across, Vec3::ZERO));
        assert!(!one.cuts(&higher, Vec3::ZERO) && one.touches(&higher, 0.06));
    }

    #[test]
    fn only_a_closed_shape_has_an_inside() {
        let one = shape([0.0; 3], [2.0; 3]);
        assert!(one.has_inside(Vec3::splat(0.7)) && !one.has_inside(Vec3::splat(2.5)));
        // A house: the room in it is not inside of its walls.
        let mut house = cube([0.0; 3], [10.0; 3]);
        house.extend(cube([0.5; 3], [9.5; 3]));
        let house = Shape::new(house);
        assert!(!house.has_inside(Vec3::splat(4.3)) && house.has_inside(Vec3::new(0.2, 4.3, 4.1)));
        let flag = Shape::new(vec![[Vec3::ZERO, Vec3::X * 4.0, Vec3::Z * 4.0]]);
        assert!(!flag.has_inside(Vec3::new(1.0, 0.0, 1.0)));
    }

    #[test]
    fn rays_find_the_nearest_of_many_triangles() {
        let stairs = (0..200).flat_map(|i| {
            let x = i as f32;
            cube([x, 0.0, 0.0], [x + 1.0, 1.0, x * 0.1 + 0.1])
        });
        let stairs = Shape::new(stairs.collect());
        let down = |x: f32| stairs.ray(Vec3::new(x, 0.4, 100.0), Vec3::NEG_Z, 200.0).unwrap();
        for i in [0, 57, 199] {
            assert!((down(i as f32 + 0.3) - (99.9 - i as f32 * 0.1)).abs() < 1e-3, "{i}");
        }
        assert_eq!(stairs.ray(Vec3::new(500.0, 0.0, 10.0), Vec3::NEG_Z, 100.0), None);
    }
}
