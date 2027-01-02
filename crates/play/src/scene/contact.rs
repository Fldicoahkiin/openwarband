//! One triangle against a ray and against an upright capsule on its way.
//!
//! A capsule that moves is a point that moves among triangles that have grown: each is drawn out
//! downwards by the length of the capsule's axis, which makes a prism, and then rounded by the
//! capsule's radius. The path of the point meets the rounded prism at one of its faces, at a
//! cylinder around one of its edges or at a ball around one of its corners. All of these have a
//! closed answer, so nothing is stepped over however fast the capsule is.

use glam::{DQuat, DVec3};

/// How deep a capsule may graze a surface without being stopped by it. Without this, a capsule that
/// stands on the ground would be caught by the edges of the ground's own triangles.
pub const GRAZE: f64 = 1e-4;

/// What is this near is touched.
const TOUCH: f64 = 1e-9;

/// Upright. The axis starts at `low` and goes up by `length`.
#[derive(Clone, Copy, Debug)]
pub struct Capsule {
    pub low: DVec3,
    pub length: f64,
    pub radius: f64,
}

impl Capsule {
    /// `foot` is its lowest point.
    pub fn new(foot: DVec3, radius: f64, height: f64) -> Self {
        Self { low: foot + DVec3::Z * radius, length: (height - 2.0 * radius).max(0.0), radius }
    }

    pub fn moved(&self, by: DVec3) -> Self {
        Self { low: self.low + by, ..*self }
    }

    fn high(&self) -> DVec3 {
        self.low + DVec3::Z * self.length
    }
}

/// A capsule that lies: its axis may point anywhere. It is turned until it stands, and everything around it with it.
#[derive(Clone, Copy, Debug)]
pub struct Lying {
    from: DVec3,
    turn: DQuat,
    pub stands: Capsule,
}

impl Lying {
    /// The ends of its axis.
    pub fn new([from, to]: [DVec3; 2], radius: f64) -> Self {
        let (way, length) = ((to - from).normalize_or(DVec3::Z), from.distance(to));
        let turn = DQuat::from_rotation_arc(way, DVec3::Z);
        Self { from, turn, stands: Capsule { low: DVec3::ZERO, length, radius } }
    }

    pub fn moved(&self, by: DVec3) -> Self {
        Self { from: self.from + by, ..*self }
    }

    /// A direction as it is for the capsule that stands.
    pub fn turned(&self, way: DVec3) -> DVec3 {
        self.turn * way
    }

    pub fn triangle(&self, corners: [DVec3; 3]) -> Triangle {
        Triangle::new(corners.map(|corner| self.turned(corner - self.from)))
    }

    /// A contact as it is in the scene again.
    pub fn back(&self, contact: Contact) -> Contact {
        let back = self.turn.conjugate();
        Contact { point: self.from + back * contact.point, normal: back * contact.normal }
    }
}

/// Where something is touched.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    pub point: DVec3,
    /// Away from the surface, towards whatever touches it.
    pub normal: DVec3,
}

#[derive(Clone, Copy, Debug)]
pub struct Triangle {
    corners: [DVec3; 3],
    normal: DVec3,
    /// So narrow that its normal is no measure for a distance.
    is_thin: bool,
}

/// An edge has the same numbers in both triangles that share it, whichever way it runs in them.
fn sorted(a: DVec3, b: DVec3) -> (DVec3, DVec3) {
    if a.to_array() <= b.to_array() { (a, b) } else { (b, a) }
}

impl Triangle {
    pub fn new(corners: [DVec3; 3]) -> Self {
        let [a, b, c] = corners;
        let across = (b - a).cross(c - a);
        let long = (b - a).length_squared().max((c - a).length_squared());
        let is_thin = across.length_squared() < 1e-12 * long * long;
        Self { corners, normal: across.normalize_or_zero(), is_thin }
    }

    /// By how much it rises at most for each metre.
    pub fn rise(&self) -> f64 {
        let level = self.normal.truncate().length();
        if self.is_thin { f64::INFINITY } else { level / self.normal.z.abs() }
    }

    /// Whether a capsule stays so far on one side on its whole way that nothing else need be asked.
    pub fn is_clear_of(&self, capsule: &Capsule, way: DVec3) -> bool {
        // More than what gets lost in the numbers.
        const SLACK: f64 = 1e-6;
        let low = (capsule.low - self.corners[0]).dot(self.normal);
        let (up, on) = (self.normal.z * capsule.length, way.dot(self.normal));
        let (least, most) = (low + up.min(0.0) + on.min(0.0), low + up.max(0.0) + on.max(0.0));
        let reach = capsule.radius + TOUCH + SLACK;
        !self.is_thin && (least > reach || most < -reach)
    }

    fn edges(&self) -> [(DVec3, DVec3); 3] {
        let [a, b, c] = self.corners;
        [sorted(a, b), sorted(b, c), sorted(c, a)]
    }

    /// Whether a point of the triangle's plane is inside it.
    fn holds(&self, point: DVec3) -> bool {
        let [a, b, c] = self.corners;
        [(a, b), (b, c), (c, a)]
            .iter()
            .all(|(from, to)| (*to - *from).cross(point - *from).dot(self.normal) >= 0.0)
    }

    /// The nearest place on the triangle to a point.
    fn nearest(&self, point: DVec3) -> DVec3 {
        let flat = point - self.normal * (point - self.corners[0]).dot(self.normal);
        if self.holds(flat) {
            return flat;
        }
        let on = |(a, b): (DVec3, DVec3)| on_segment(a, b, point);
        let [first, rest @ ..] = self.edges().map(on);
        rest.into_iter().fold(first, |best, p| {
            if p.distance_squared(point) < best.distance_squared(point) { p } else { best }
        })
    }

    /// The nearest place to the axis of a capsule, and the direction from there to the axis.
    pub fn contact(&self, capsule: &Capsule) -> Contact {
        let (low, high) = (capsule.low, capsule.high());
        let mut best = (f64::INFINITY, DVec3::ZERO, DVec3::ZERO);
        let mut offer = |on: DVec3, axis: DVec3| {
            let far = on.distance_squared(axis);
            if far < best.0 {
                best = (far, on, axis);
            }
        };
        offer(self.nearest(low), low);
        if capsule.length > 0.0 {
            offer(self.nearest(high), high);
            for (a, b) in self.edges() {
                let (on, axis) = between(a, b, low, high);
                offer(on, axis);
            }
            // The axis goes through the triangle.
            let rise = self.normal.z * capsule.length;
            let share = (self.corners[0] - low).dot(self.normal) / rise;
            if rise != 0.0 && (0.0..=1.0).contains(&share) {
                let point = low + DVec3::Z * capsule.length * share;
                if self.holds(point) {
                    offer(point, point);
                }
            }
        }
        let (far, point, axis) = best;
        let normal = if far > 1e-18 {
            (axis - point) / far.sqrt()
        } else {
            // Out on the side where most of the capsule is.
            let middle = (low + high) * 0.5 - self.corners[0];
            if middle.dot(self.normal) < 0.0 { -self.normal } else { self.normal }
        };
        Contact { point, normal }
    }

    fn distance(&self, capsule: &Capsule) -> (f64, Contact) {
        let contact = self.contact(capsule);
        let low = capsule.low;
        let on_axis = (contact.point.z - low.z).clamp(0.0, capsule.length);
        (contact.point.distance(low + DVec3::Z * on_axis), contact)
    }
}

fn on_segment(a: DVec3, b: DVec3, point: DVec3) -> DVec3 {
    let way = b - a;
    a + way * ((point - a).dot(way) / way.length_squared()).clamp(0.0, 1.0)
}

/// The nearest places of two segments, by the method of Ericson, "Real-Time Collision Detection",
/// 5.1.9.
fn between(a: DVec3, b: DVec3, c: DVec3, d: DVec3) -> (DVec3, DVec3) {
    let (u, v, w) = (b - a, d - c, a - c);
    let (uu, vv, uv) = (u.length_squared(), v.length_squared(), u.dot(v));
    let (uw, vw) = (u.dot(w), v.dot(w));
    let across = uu * vv - uv * uv;
    let mut s =
        if across > 1e-12 * uu * vv { ((uv * vw - uw * vv) / across).clamp(0.0, 1.0) } else { 0.0 };
    let mut t = (uv * s + vw) / vv;
    if !(0.0..=1.0).contains(&t) {
        t = t.clamp(0.0, 1.0);
        s = ((uv * t - uw) / uu).clamp(0.0, 1.0);
    }
    (a + u * s, c + v * t)
}

/// Share of the way at which a ray meets a triangle.
///
/// The ray is turned until it runs along an axis, so that both triangles at an edge see the same
/// numbers there and none lets it through (Woop, Benthin and Wald, "Watertight Ray/Triangle
/// Intersection", 2013).
pub fn ray(triangle: &Triangle, start: DVec3, way: DVec3) -> Option<(f64, Contact)> {
    let z = way.abs().max_position();
    let (x, y) = ((z + 1) % 3, (z + 2) % 3);
    let lean = DVec3::new(way[x] / way[z], way[y] / way[z], 1.0 / way[z]);
    let corners = triangle.corners;
    let [a, b, c] = corners.map(|corner| {
        let v = corner - start;
        DVec3::new(v[x] - lean.x * v[z], v[y] - lean.y * v[z], v[z])
    });
    let u = c.x * b.y - c.y * b.x;
    let v = a.x * c.y - a.y * c.x;
    let w = b.x * a.y - b.y * a.x;
    if (u < 0.0 || v < 0.0 || w < 0.0) && (u > 0.0 || v > 0.0 || w > 0.0) {
        return None;
    }
    let sum = u + v + w;
    if sum == 0.0 {
        return None;
    }
    let share = (u * a.z + v * b.z + w * c.z) / sum * lean.z;
    if !(0.0..=1.0).contains(&share) {
        return None;
    }
    let normal = triangle.normal;
    let normal = if normal.dot(way) > 0.0 { -normal } else { normal };
    // Summed up from one corner, so that every place on a level triangle has exactly its height.
    let point = corners[0] + ((corners[1] - corners[0]) * v + (corners[2] - corners[0]) * w) / sum;
    Some((share, Contact { point, normal }))
}

/// How deep a capsule is in a triangle, if it is.
pub fn depth(triangle: &Triangle, capsule: &Capsule) -> Option<(f64, Contact)> {
    let (far, contact) = triangle.distance(capsule);
    (far < capsule.radius - GRAZE).then_some((capsule.radius - far, contact))
}

/// The share of the way that a capsule can go before it touches a triangle, if it would get into it.
/// It is not in it now, but it may touch it if it is `near`.
pub fn meet(triangle: &Triangle, capsule: &Capsule, way: DVec3, near: bool) -> Option<f64> {
    let inside = capsule.radius - GRAZE;
    entry(triangle, capsule, way, inside)?;
    if near && triangle.distance(capsule).0 <= capsule.radius + TOUCH {
        return Some(0.0);
    }
    // A path that gets deeper than this has passed through the full radius. Rounding could only
    // hide that for a graze.
    Some(entry(triangle, capsule, way, capsule.radius).unwrap_or(0.0))
}

/// Share of the way at which the distance to the triangle falls to `radius`, from outside.
fn entry(triangle: &Triangle, capsule: &Capsule, way: DVec3, radius: f64) -> Option<f64> {
    let start = capsule.low;
    let down = DVec3::Z * -capsule.length;
    let mut first = f64::INFINITY;
    let mut offer = |share: f64| {
        if (0.0..=1.0).contains(&share) && share < first {
            first = share;
        }
    };
    // When a plane with this normal is `radius` away, on the side where the capsule is.
    let towards = |on: DVec3, normal: DVec3| {
        let (from, speed) = ((start - on).dot(normal), way.dot(normal));
        let side = if from < 0.0 { -radius } else { radius };
        let share = (side - from) / speed;
        (from.abs() >= radius && from * speed < 0.0)
            .then(|| (share, start + way * share - normal * side))
    };

    // The triangle itself, for the lower end of the axis, and for the upper end.
    let flat = triangle.normal;
    for shift in [DVec3::ZERO, down] {
        if let Some((share, point)) = towards(triangle.corners[0] + shift, flat)
            && triangle.holds(point - shift)
        {
            offer(share);
        }
        if capsule.length == 0.0 {
            break;
        }
    }
    let edges = triangle.edges();
    if capsule.length > 0.0 {
        // The walls between them.
        for (a, b) in edges {
            let along = b - a;
            let across = DVec3::new(along.y, -along.x, 0.0);
            let wide = across.length();
            if wide < 1e-9 {
                continue;
            }
            if let Some((share, point)) = towards(a, across / wide) {
                let part = (point - a).truncate().dot(along.truncate()) / (wide * wide);
                let top = a.z + along.z * part;
                if (0.0..=1.0).contains(&part) && (top - capsule.length..=top).contains(&point.z) {
                    offer(share);
                }
            }
        }
        for corner in triangle.corners {
            if let Some(share) = cylinder(start - corner - down, way, -down, radius) {
                offer(share);
            }
        }
    }
    for shift in [DVec3::ZERO, down] {
        for (a, b) in edges {
            if let Some(share) = cylinder(start - a - shift, way, b - a, radius) {
                offer(share);
            }
        }
        for corner in triangle.corners {
            if let Some(share) = ball(start - corner - shift, way, radius) {
                offer(share);
            }
        }
        if capsule.length == 0.0 {
            break;
        }
    }
    first.is_finite().then_some(first)
}

/// The smaller root of `a t² + 2 b t + c`, for a start outside, where `c` is not negative.
fn root(a: f64, b: f64, c: f64) -> Option<f64> {
    let inside = b * b - a * c;
    if b >= 0.0 || inside < 0.0 {
        return None;
    }
    // This form does not take the difference of two numbers that are nearly the same.
    Some(c.max(0.0) / (-b + inside.sqrt()))
}

fn ball(from: DVec3, way: DVec3, radius: f64) -> Option<f64> {
    root(way.length_squared(), from.dot(way), from.length_squared() - radius * radius)
}

/// Around the segment from the origin to `axis`, without its round ends.
fn cylinder(from: DVec3, way: DVec3, axis: DVec3, radius: f64) -> Option<f64> {
    let long = axis.length_squared();
    let (along, rise) = (from.dot(axis), way.dot(axis));
    let a = way.length_squared() - rise * rise / long;
    let b = from.dot(way) - along * rise / long;
    let c = from.length_squared() - along * along / long - radius * radius;
    if a < 1e-12 * way.length_squared() {
        return None;
    }
    let share = root(a, b, c)?;
    (0.0..=long).contains(&(along + rise * share)).then_some(share)
}
