//! Lines that run through the ground from one place: rays that fork, and broken arcs between them.

use crate::{Around, Corner, Dice, Pose};
use glam::{DVec3, Vec2, Vec3};
use std::f32::consts::TAU;

/// What the lines look like. Lengths are shares of the radius unless they say otherwise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lines {
    /// Lines from the middle to the edge.
    pub rays: [u32; 2],
    /// How many times each of them forks, on average.
    pub forks: f32,
    /// How many of the gaps between two neighbours are bridged at each of the distances at which
    /// arcs run, from none to all.
    pub arcs: f32,
    /// How much they wander, in radians.
    pub rough: f32,
    /// Metres across at the middle: this much, and this much more for each metre of the radius.
    pub width: [f32; 2],
}

/// Points of a line, from its start on.
#[derive(Clone, Debug)]
struct Line {
    points: Vec<Vec2>,
    /// How far the lines have opened, from 0 to 1, when they get to the first point and to the last.
    opens: [f32; 2],
    /// Share of the full width at both ends.
    width: [f32; 2],
}

/// Where the ground is around a place, as far as one plane can say it.
pub(crate) fn plane(around: &dyn Around, at: DVec3, up: Vec3, radius: f32, reach: f32) -> Pose {
    let look = |from: DVec3| {
        let reach = f64::from(reach);
        let up = up.as_dvec3();
        let (share, normal) = around.ray(from + up * reach, up * (-2.0 * reach))?;
        Some((from + up * (reach * (1.0 - 2.0 * share)), normal))
    };
    let Some((foot, normal)) = look(at) else { return Pose::on(at, up) };
    let near = Pose::on(foot, normal);
    // The ground around it, from the foot.
    let base = Pose::on(at, up);
    let ring: Vec<Vec3> = (0..12)
        .filter_map(|n| {
            let angle = n as f32 * TAU / 12.0;
            let out = Vec3::new(libm::cosf(angle), libm::sinf(angle), 0.0) * (radius * 0.75);
            let (place, _) = look(at + (base.turn * out).as_dvec3())?;
            Some((place - foot).as_vec3())
        })
        .collect();
    // The plane through the foot that comes closest to all of them.
    let (mut xx, mut xy, mut yy, mut xz, mut yz) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for place in &ring {
        let [x, y, z] =
            [base.turn.x_axis, base.turn.y_axis, base.turn.z_axis].map(|a| a.dot(*place));
        (xx, xy, yy, xz, yz) = (xx + x * x, xy + x * y, yy + y * y, xz + x * z, yz + y * z);
    }
    let det = xx * yy - xy * xy;
    if ring.len() < 5 || det <= 1e-9 {
        return near;
    }
    let slope = [(xz * yy - yz * xy) / det, (yz * xx - xz * xy) / det];
    let fitted = base.turn * Vec3::new(-slope[0], -slope[1], 1.0).normalize();
    let farthest = |normal: Vec3| ring.iter().map(|p| p.dot(normal).abs()).fold(0.0, f32::max);
    if farthest(fitted) < farthest(near.turn.z_axis) { Pose::on(foot, fitted) } else { near }
}

/// Runs from a point on, and wanders about the direction it started with.
fn run(from: Vec2, heading: f32, length: f32, rough: f32, dice: &mut Dice) -> Vec<Vec2> {
    // Short pieces near the middle, where people look.
    let count = ((length / 0.085).ceil() as usize).clamp(2, 24);
    let (mut points, mut at, mut turn) = (vec![from], from, 0.0f32);
    for _ in 0..count {
        turn = turn * 0.45 + dice.between(-rough, rough);
        let step = length / count as f32 * dice.between(0.7, 1.3);
        let angle = heading + turn;
        at += Vec2::new(libm::cosf(angle), libm::sinf(angle)) * step;
        points.push(at);
    }
    points
}

/// The lines for a radius of 1.
fn lines(look: &Lines, dice: &mut Dice) -> Vec<Line> {
    let [least, most] = look.rays;
    let count = least + (dice.share() * (most - least + 1) as f32) as u32;
    let first = dice.between(0.0, TAU);
    // One of them gets to the edge, whatever the dice say.
    let longest = (dice.share() * count as f32) as u32;
    let mut rays = vec![];
    let mut forks = vec![];
    for n in 0..count {
        let heading = first + (n as f32 + dice.between(-0.33, 0.33)) * TAU / count as f32;
        let length = if n == longest { 1.0 } else { dice.between(0.42, 0.98) };
        let start = Vec2::new(libm::cosf(heading), libm::sinf(heading)) * 0.015;
        let points = run(start, heading, length, look.rough, dice);
        let strong = dice.between(0.65, 1.0);
        let mut left = look.forks;
        while left > 0.0 {
            if dice.share() < left {
                fork(&points, heading, (length, strong), look, dice, &mut forks);
            }
            left -= 1.0;
        }
        rays.push((heading, Line { points, opens: [0.0, length], width: [strong, 0.2] }));
    }
    let mut arcs = vec![];
    for out in [0.24, 0.45, 0.7] {
        for n in 0..rays.len() {
            let (one, other) = (&rays[n].1, &rays[(n + 1) % rays.len()].1);
            if dice.share() < look.arcs * (1.15 - out) {
                arcs.extend(arc(&one.points, &other.points, out, look, dice));
            }
        }
    }
    let rays = rays.into_iter().map(|(_, line)| line);
    rays.chain(forks).chain(arcs).collect()
}

fn fork(
    points: &[Vec2],
    heading: f32,
    (length, strong): (f32, f32),
    look: &Lines,
    dice: &mut Dice,
    out: &mut Vec<Line>,
) {
    let at = dice.between(0.22, 0.8);
    let start = points[((points.len() - 1) as f32 * at) as usize];
    let side = if dice.share() < 0.5 { -1.0 } else { 1.0 };
    let heading = heading + side * dice.between(0.45, 1.0);
    let long = (length * (1.0 - at) * dice.between(0.45, 1.0)).max(0.07);
    let points = run(start, heading, long, look.rough, dice);
    let begins = length * at;
    let width = strong * (1.0 - 0.8 * at) * 0.75;
    if long > 0.25 && dice.share() < 0.5 {
        let from = points[points.len() / 2];
        let heading = heading - side * dice.between(0.4, 0.9);
        let points = run(from, heading, long * 0.45, look.rough, dice);
        let opens = [begins + long * 0.5, begins + long * 0.95];
        out.push(Line { points, opens, width: [width * 0.5, 0.12] });
    }
    out.push(Line { points, opens: [begins, begins + long], width: [width, 0.14] });
}

/// A jagged line between two rays, or a part of it.
fn arc(one: &[Vec2], other: &[Vec2], out: f32, look: &Lines, dice: &mut Dice) -> Option<Line> {
    let out = out * dice.between(0.85, 1.15);
    let find = |points: &[Vec2]| points.iter().copied().find(|p| p.length() >= out);
    let (from, to) = (find(one)?, find(other)?);
    // Most of them break off somewhere.
    let [begin, end] = match dice.share() {
        share if share < 0.35 => [0.0, dice.between(0.35, 0.75)],
        share if share < 0.6 => [dice.between(0.3, 0.6), 1.0],
        _ => [0.0, 1.0],
    };
    const PIECES: usize = 6;
    let points: Vec<Vec2> = (0..=PIECES)
        .map(|n| {
            let share = begin + (end - begin) * n as f32 / PIECES as f32;
            let straight = from.lerp(to, share);
            // It bulges like a circle, but only partly.
            let round = straight.normalize_or_zero() * (from.length().lerp_to(to.length(), share));
            let at = straight.lerp(round, 0.6);
            let loose = if share == 0.0 || share == 1.0 { 0.0 } else { 0.05 * out.sqrt() };
            let shift = look.rough * 2.0 * loose;
            at + Vec2::new(dice.between(-shift, shift), dice.between(-shift, shift))
        })
        .collect();
    let width = dice.between(0.22, 0.42);
    Some(Line { points, opens: [out, (out + 0.15).min(1.0)], width: [width, width * 0.5] })
}

trait Lerp {
    fn lerp_to(self, other: f32, share: f32) -> f32;
}

impl Lerp for f32 {
    fn lerp_to(self, other: f32, share: f32) -> f32 {
        self + (other - self) * share
    }
}

/// Lines in the ground at one place.
#[derive(Clone, Debug)]
pub(crate) struct Drawn {
    lines: Vec<Line>,
    pose: Pose,
    radius: f32,
    width: f32,
}

impl Drawn {
    pub fn new(look: &Lines, radius: f32, pose: Pose, mut dice: Dice) -> Self {
        let width = look.width[0] + look.width[1] * radius;
        Self { lines: lines(look, &mut dice), pose, radius, width }
    }

    /// Corners of all triangles once it is open.
    pub fn corners(&self) -> usize {
        self.lines.iter().map(|line| (line.points.len() - 1) * 6).sum()
    }

    pub fn place(&self) -> DVec3 {
        self.pose.place
    }

    /// Triangles of what is open, from 0 to 1. `wider` is how many times as wide the lines are, and
    /// `aside` how far they lie to one side, in metres.
    pub fn draw(&self, open: f32, wider: f32, aside: f32, color: [f32; 4], out: &mut Vec<Corner>) {
        let origin = self.pose.place.as_vec3();
        let turn = self.pose.turn;
        let mut corner = |at: Vec2| {
            let place = turn * Vec3::new(at.x + aside, at.y + aside, 0.0);
            Corner { position: (origin + place).to_array(), color, uv: [0.0; 2] }
        };
        for line in &self.lines {
            let [begins, ends] = line.opens;
            let share = (open - begins) / (ends - begins).max(1e-3);
            if open < 1.0 && share <= 0.0 {
                continue;
            }
            let pieces = line.points.len() - 1;
            let shown = if open < 1.0 { share.min(1.0) * pieces as f32 } else { pieces as f32 };
            let place = |n: usize| line.points[n] * self.radius;
            // Across the line at a point: between the pieces on both sides, so that they join.
            let across = |n: usize| {
                let way = |a: usize, b: usize| (place(b) - place(a)).normalize_or_zero();
                let before = if n > 0 { way(n - 1, n) } else { Vec2::ZERO };
                let after = if n < pieces { way(n, n + 1) } else { Vec2::ZERO };
                (before + after).normalize_or(Vec2::X).perp()
            };
            let half = |at: f32| {
                let share = at / pieces as f32;
                let width = line.width[0].lerp_to(line.width[1], share);
                self.width * wider * width * 0.5
            };
            for n in 0..shown.ceil() as usize {
                // The last piece is there as far as the line has come.
                let part = (shown - n as f32).min(1.0);
                let (a, b) = (place(n), place(n).lerp(place(n + 1), part));
                let (u, v) = (across(n), across(n).lerp(across(n + 1), part));
                let tip = if part < 1.0 { 0.0 } else { 1.0 };
                let (wide, narrow) = (half(n as f32), half(n as f32 + part) * tip);
                let [c1, c2] = [a - u * wide, a + u * wide].map(&mut corner);
                let [c3, c4] = [b + v * narrow, b - v * narrow].map(&mut corner);
                // Seen from above they turn the way that the surface faces.
                out.extend([c1, c3, c2, c1, c4, c3]);
            }
        }
    }
}
