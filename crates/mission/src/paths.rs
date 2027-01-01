//! Ways through a scene, along the mesh that its file has for soldiers.
//!
//! The original keeps a way of faces and points for everybody, see `agent_ai.h` in the published headers of
//! WSE. How it chooses among the faces is not known. Here it is the shortest way, and whoever can go straight
//! does so.

use glam::{Vec2, Vec3, Vec3Swizzles};
use openwarband_table::{Words, say};
use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap, HashSet},
};

/// Metres that a way keeps from the ends of the sides that it goes through.
const ROOM: f32 = 0.45;
/// Metres on each side of the squares that faces are found by.
const WIDE: f32 = 8.0;
/// Entries in all squares together. The largest mesh of the original has 10,000 faces, most of them as wide as
/// one square.
const MOST_ENTRIES: i64 = 1 << 20;

#[derive(Clone, Debug, PartialEq)]
struct Face {
    corners: Vec<Vec3>,
    /// The numbers of the corners in the mesh. Faces beside each other share them.
    numbers: Vec<u32>,
    middle: Vec3,
    /// Scripts move and close faces of one group together, such as those in a gate.
    group: Option<i32>,
    closed: bool,
    /// The face behind each side, from one corner to the next.
    beside: Vec<Option<usize>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Paths {
    faces: Vec<Face>,
    squares: HashMap<[i32; 2], Vec<u32>>,
}

fn cross(a: Vec2, b: Vec2, c: Vec2) -> f32 {
    (b - a).perp_dot(c - a)
}

fn middle(corners: &[Vec3]) -> Vec3 {
    corners.iter().sum::<Vec3>() / corners.len() as f32
}

fn square(at: Vec2) -> [i32; 2] {
    [at.x, at.y].map(|v| (v / WIDE).floor() as i32)
}

/// Costs in the order of whole numbers, so that every search goes the same way.
fn whole(cost: f32) -> u64 {
    (f64::from(cost.max(0.0)) * 1e4) as u64
}

impl Face {
    fn sides(&self) -> impl Iterator<Item = (usize, Vec2, Vec2)> {
        let count = self.corners.len();
        (0..count).map(move |n| (n, self.corners[n].xy(), self.corners[(n + 1) % count].xy()))
    }

    fn has(&self, at: Vec2) -> bool {
        self.sides().all(|(_, a, b)| cross(a, b, at) >= -1e-3)
    }
}

impl Paths {
    /// From corners, and faces with the numbers of theirs in turn and with their groups. The error says what is wrong
    /// with them.
    pub fn new(corners: &[[f32; 3]], faces: &[(Vec<u32>, Option<i32>)]) -> Result<Self, Words> {
        let mut sides: HashMap<(u32, u32), Vec<(usize, usize)>> = HashMap::new();
        let mut out = Self::default();
        for (own, group) in faces {
            let mut own = own.clone();
            let at = |corner: &u32| corners.get(*corner as usize).map(|at| Vec3::from(*at));
            let Some(places) = own.iter().map(at).collect::<Option<Vec<_>>>() else { continue };
            if places.len() < 3 {
                continue;
            }
            let area = |p: &[Vec3]| -> f32 {
                (0..p.len()).map(|n| p[n].xy().perp_dot(p[(n + 1) % p.len()].xy())).sum()
            };
            let (mut places, turns) = (places.clone(), area(&places));
            // All go around to the left.
            if turns < 0.0 {
                places.reverse();
                own.reverse();
            }
            let number = out.faces.len();
            for n in 0..own.len() {
                let (a, b) = (own[n], own[(n + 1) % own.len()]);
                sides.entry((a.min(b), a.max(b))).or_default().push((number, n));
            }
            out.faces.push(Face {
                middle: middle(&places),
                beside: vec![None; places.len()],
                corners: places,
                numbers: own,
                group: *group,
                closed: false,
            });
        }
        for both in sides.values().filter(|both| both.len() == 2) {
            let [(one, n), (other, m)] = both[..] else { continue };
            out.faces[one].beside[n] = Some(other);
            out.faces[other].beside[m] = Some(one);
        }
        out.find_squares()?;
        Ok(out)
    }

    /// Finds out which faces are in which squares.
    fn find_squares(&mut self) -> Result<(), Words> {
        self.squares.clear();
        let mut entries = 0i64;
        for (number, face) in self.faces.iter().enumerate() {
            let low = face.corners.iter().fold(Vec2::INFINITY, |low, at| low.min(at.xy()));
            let high = face.corners.iter().fold(Vec2::NEG_INFINITY, |high, at| high.max(at.xy()));
            let ([x0, y0], [x1, y1]) = (square(low), square(high));
            // A module may claim that its faces are as wide as the world.
            let wide = |low: i32, high: i32| i64::from(high) - i64::from(low) + 1;
            entries = entries.saturating_add(wide(x0, x1).saturating_mul(wide(y0, y1)));
            if entries > MOST_ENTRIES {
                return Err(say!(
                    "the faces of the walkable mesh are too wide, up to number {number}",
                    "可行走网格的面太大，数到第 {number} 个就放不下了"
                ));
            }
            for (x, y) in (x0..=x1).flat_map(|x| (y0..=y1).map(move |y| (x, y))) {
                self.squares.entry([x, y]).or_default().push(number as u32);
            }
        }
        Ok(())
    }

    /// How many faces there are.
    pub fn faces(&self) -> usize {
        self.faces.len()
    }

    /// The group of the face that somebody stands on, if it has one.
    pub fn group(&self, at: Vec3) -> Option<i32> {
        self.faces[self.at(at)?].group
    }

    /// Opens or closes the faces of a group. Nobody goes onto one that is closed.
    pub fn close(&mut self, group: i32, closed: bool) {
        let own = self.faces.iter_mut().filter(|face| face.group == Some(group));
        own.for_each(|face| face.closed = closed);
    }

    /// Moves the faces of a group. Those beside them are stretched, since they share corners.
    pub fn shift(&mut self, group: i32, by: Vec3) -> Result<(), Words> {
        let own = self.faces.iter().filter(|face| face.group == Some(group));
        let moved: HashSet<u32> = own.flat_map(|face| face.numbers.iter().copied()).collect();
        if moved.is_empty() || !by.is_finite() {
            return Ok(());
        }
        for face in &mut self.faces {
            let corners = face.corners.iter_mut().zip(&face.numbers);
            corners.filter(|(_, number)| moved.contains(number)).for_each(|(at, _)| *at += by);
            face.middle = middle(&face.corners);
        }
        self.find_squares()
    }

    pub fn is_empty(&self) -> bool {
        self.faces.is_empty()
    }

    /// The face that somebody stands on: of several above each other, the one at his height.
    fn at(&self, at: Vec3) -> Option<usize> {
        let near = self.squares.get(&square(at.xy()))?;
        let good = near.iter().map(|n| *n as usize).filter(|n| self.faces[*n].has(at.xy()));
        let off = |n: &usize| (self.faces[*n].middle.z - at.z).abs();
        good.min_by(|a, b| off(a).total_cmp(&off(b)))
    }

    /// The same, or the nearest one if he stands beside the mesh.
    fn near(&self, at: Vec3) -> Option<usize> {
        self.at(at).or_else(|| {
            let [x, y] = square(at.xy());
            let around = (-1..=1).flat_map(|i| (-1..=1).map(move |j| [x + i, y + j]));
            let all = around.filter_map(|square| self.squares.get(&square)).flatten();
            let far = |n: &u32| self.faces[*n as usize].middle.distance_squared(at);
            all.min_by(|a, b| far(a).total_cmp(&far(b)).then(a.cmp(b))).map(|n| *n as usize)
        })
    }

    /// Whether the straight line stays on the mesh.
    fn is_straight(&self, from: Vec3, begin: usize, to: Vec3, end: usize) -> bool {
        let (a, b) = (from.xy(), to.xy());
        let (mut face, mut before) = (begin, None);
        for _ in 0..self.faces.len() {
            if face == end {
                return true;
            }
            // The side through which the line leaves.
            let leaves = |(n, p, q): &(usize, Vec2, Vec2)| {
                let next = self.faces[face].beside[*n];
                (next.is_none() || next != before)
                    && cross(*p, *q, b) < 0.0
                    && cross(a, b, *p) <= 0.0
                    && cross(a, b, *q) >= 0.0
            };
            let Some((side, ..)) = self.faces[face].sides().find(leaves) else { return false };
            let next = self.faces[face].beside[side].filter(|next| !self.faces[*next].closed);
            let Some(next) = next else { return false };
            (before, face) = (Some(face), next);
        }
        false
    }

    /// A point so far beside another one, or as far as the mesh goes.
    pub fn beside(&self, at: Vec3, by: Vec3) -> Vec3 {
        if by == Vec3::ZERO || self.is_empty() {
            return at + by;
        }
        let Some(begin) = self.at(at) else { return at };
        let shares = [1.0, 0.75, 0.5, 0.25].map(|share| at + by * share);
        let good =
            |to: &Vec3| self.at(*to).is_some_and(|end| self.is_straight(at, begin, *to, end));
        shares.into_iter().find(good).unwrap_or(at)
    }

    /// The points to go to one after the other, the last of which is the goal. None if he can go straight there,
    /// or if the mesh does not say how to get there.
    pub fn way(&self, from: Vec3, to: Vec3) -> Vec<Vec3> {
        let (Some(begin), Some(end)) = (self.near(from), self.near(to)) else { return vec![] };
        if self.is_straight(from, begin, to, end) {
            return vec![];
        }
        // Face by face, through the middle of each side.
        let mut came: HashMap<usize, (f32, usize, usize, Vec3)> = HashMap::new();
        let mut done: Vec<bool> = vec![false; self.faces.len()];
        let mut open = BinaryHeap::from([(Reverse(0), begin)]);
        came.insert(begin, (0.0, begin, 0, from));
        while let Some((_, face)) = open.pop() {
            if std::mem::replace(&mut done[face], true) {
                continue;
            }
            if face == end {
                break;
            }
            let (cost, .., at) = came[&face];
            let own = &self.faces[face];
            for (side, next) in own.beside.iter().enumerate() {
                let is_new = |next: &usize| !done[*next] && !self.faces[*next].closed;
                let Some(next) = next.filter(is_new) else { continue };
                let corners = [own.corners[side], own.corners[(side + 1) % own.corners.len()]];
                let through = (corners[0] + corners[1]) / 2.0;
                let cost = cost + at.distance(through);
                if came.get(&next).is_none_or(|(known, ..)| cost < *known) {
                    came.insert(next, (cost, face, side, through));
                    open.push((Reverse(whole(cost + through.distance(to))), next));
                }
            }
        }
        if !came.contains_key(&end) {
            return vec![];
        }
        // The sides that it goes through, left end and right end each.
        let mut doors = vec![];
        let mut face = end;
        while face != begin {
            let (_, before, side, _) = came[&face];
            let own = &self.faces[before].corners;
            let (right, left) = (own[side], own[(side + 1) % own.len()]);
            let room = (left - right).normalize_or_zero() * ROOM.min(left.distance(right) * 0.45);
            doors.push([left - room, right + room]);
            face = before;
        }
        doors.reverse();
        doors.push([to, to]);
        pull(from, &doors)
    }
}

/// The shortest way through doors, as a string that is pulled tight.
fn pull(from: Vec3, doors: &[[Vec3; 2]]) -> Vec<Vec3> {
    let mut out: Vec<Vec3> = vec![];
    let mut corner = from;
    let mut begin = 0;
    // Each corner of the way is one end of a door, so there are no more of them.
    while begin < doors.len() && out.len() <= doors.len() {
        let [mut left, mut right] = doors[begin];
        let (mut at_left, mut at_right) = (begin, begin);
        let mut turns = None;
        for (n, [l, r]) in doors.iter().enumerate().skip(begin) {
            if cross(corner.xy(), right.xy(), r.xy()) >= 0.0 {
                if cross(corner.xy(), left.xy(), r.xy()) > 0.0 {
                    turns = Some((left, at_left));
                    break;
                }
                (right, at_right) = (*r, n);
            }
            if cross(corner.xy(), left.xy(), l.xy()) <= 0.0 {
                if cross(corner.xy(), right.xy(), l.xy()) < 0.0 {
                    turns = Some((right, at_right));
                    break;
                }
                (left, at_left) = (*l, n);
            }
        }
        let Some((at, door)) = turns else { break };
        out.push(at);
        corner = at;
        begin = door + 1;
    }
    out.extend(doors.last().map(|[to, _]| *to));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Squares of eight metres where there is no `#`. A digit is the group of its square.
    fn field(rows: &[&str]) -> Paths {
        let wide = rows[0].len() + 1;
        let corner = |x: usize, y: usize| (y * wide + x) as u32;
        let corners: Vec<[f32; 3]> = (0..=rows.len())
            .flat_map(|y| (0..wide).map(move |x| [x as f32 * 8.0, y as f32 * 8.0, 0.0]))
            .collect();
        let mut faces = vec![];
        for (y, row) in rows.iter().enumerate() {
            for (x, mark) in row.bytes().enumerate().filter(|(_, mark)| *mark != b'#') {
                let around = [(0, 0), (1, 0), (1, 1), (0, 1)];
                let mut face: Vec<_> = around.iter().map(|(i, j)| corner(x + i, y + j)).collect();
                // Files have both turns.
                if (x + y) % 2 == 0 {
                    face.reverse();
                }
                let group = char::from(mark).to_digit(10).map(|group| group as i32);
                faces.push((face, group));
            }
        }
        Paths::new(&corners, &faces).unwrap()
    }

    fn length(from: Vec3, way: &[Vec3]) -> f32 {
        let all = std::iter::once(&from).chain(way);
        all.clone().zip(way).map(|(a, b)| a.distance(*b)).sum()
    }

    #[test]
    fn whoever_can_go_straight_has_no_way() {
        let open = field(&["....", "....", "...."]);
        assert!(open.way(Vec3::new(1.0, 1.0, 0.0), Vec3::new(30.0, 22.0, 0.0)).is_empty());
        assert!(open.way(Vec3::new(1.0, 1.0, 0.0), Vec3::new(2.0, 3.0, 0.0)).is_empty());
        assert!(Paths::default().way(Vec3::ZERO, Vec3::ONE).is_empty());
    }

    #[test]
    fn a_way_leads_around_a_wall_by_its_nearer_end() {
        // The wall is from 8 to 32 metres along X.
        let walled = field(&["......", ".###..", "......"]);
        let (from, to) = (Vec3::new(14.0, 4.0, 0.0), Vec3::new(14.0, 20.0, 0.0));
        let way = walled.way(from, to);
        assert_eq!(way.last(), Some(&to));
        // Around the left end, at 8 metres, and close to it.
        assert!(way.iter().rev().skip(1).all(|at| at.x <= 8.0 && at.x > 7.0), "{way:?}");
        assert!((length(from, &way) - 22.8).abs() < 1.5, "{} m: {way:?}", length(from, &way));
        // The other way round if that is shorter.
        let (from, to) = (Vec3::new(28.0, 4.0, 0.0), Vec3::new(28.0, 20.0, 0.0));
        let way = walled.way(from, to);
        assert!(way.iter().rev().skip(1).all(|at| at.x >= 32.0 && at.x < 33.0), "{way:?}");
    }

    #[test]
    fn a_point_beside_another_stays_on_the_mesh() {
        let walled = field(&["......", ".###..", "......"]);
        let at = Vec3::new(4.0, 12.0, 0.0);
        assert_eq!(walled.beside(at, Vec3::NEG_X * 3.0), at - Vec3::X * 3.0);
        // The wall begins 4 m to the right.
        assert_eq!(walled.beside(at, Vec3::X * 6.0), at + Vec3::X * 3.0);
        assert_eq!(walled.beside(at, Vec3::ZERO), at);
        assert_eq!(Paths::default().beside(at, Vec3::X), at + Vec3::X);
    }

    #[test]
    fn many_wide_faces_are_refused_before_they_take_any_room() {
        let square = |wide: f32| [[0.0, 0.0], [wide, 0.0], [wide, wide], [0.0, wide]];
        let mesh = |wide: f32, count: usize| {
            let corners = square(wide).map(|[x, y]| [x, y, 0.0]);
            Paths::new(&corners, &vec![(vec![0, 1, 2, 3], None); count])
        };
        // Each of these is in 64 x 64 squares.
        assert!(mesh(511.0, 200).is_ok());
        assert!(mesh(511.0, 60_000).unwrap_err().en.contains("too wide, up to number 256"));
        assert!(mesh(1e30, 1).is_err());
    }

    #[test]
    fn faces_of_a_group_are_closed_and_moved_together() {
        let mut gate = field(&["..1..", "##1##", "..1.."]);
        let (here, there) = (Vec3::new(4.0, 4.0, 0.0), Vec3::new(36.0, 20.0, 0.0));
        assert_eq!(gate.group(Vec3::new(20.0, 12.0, 0.0)), Some(1));
        assert_eq!((gate.group(here), gate.group(Vec3::splat(-9.0))), (None, None));
        assert!(!gate.way(here, there).is_empty());
        gate.close(1, true);
        assert!(gate.way(here, there).is_empty());
        gate.close(1, false);
        assert!(!gate.way(here, there).is_empty());
        // The face beside it goes up with the corners that they share.
        gate.shift(1, Vec3::Z * 4.0).unwrap();
        let heights = |face: &Face| face.corners.iter().map(|at| at.z).collect::<Vec<_>>();
        assert_eq!(heights(&gate.faces[2]), [4.0; 4]);
        assert_eq!(heights(&gate.faces[1]).iter().sum::<f32>(), 8.0);
        gate.shift(7, Vec3::X).unwrap();
        assert_eq!(gate.faces[0].corners[0].x, 0.0);
    }

    #[test]
    fn where_no_way_leads_there_is_none() {
        let split = field(&["..#..", "..#..", "..#.."]);
        assert!(split.way(Vec3::new(4.0, 4.0, 0.0), Vec3::new(36.0, 4.0, 0.0)).is_empty());
        // Somebody beside the mesh begins with the nearest face.
        let walled = field(&["......", ".###..", "......"]);
        let way = walled.way(Vec3::new(14.0, -2.0, 0.0), Vec3::new(14.0, 20.0, 0.0));
        assert!(!way.is_empty());
    }

    #[test]
    fn no_way_ever_crosses_a_wall() {
        let rows = ["........", ".##.###.", "....#...", ".####.#.", "......#."];
        let maze = field(&rows);
        let is_open = |at: Vec2| {
            let [x, y] = [at.x, at.y].map(|v| (v / 8.0) as usize);
            rows.get(y).and_then(|row| row.as_bytes().get(x)) == Some(&b'.')
        };
        // A way may touch the corner of a wall, but does not go into it.
        let near = [[1.0, 1.0], [1.0, -1.0], [-1.0, 1.0], [-1.0, -1.0]];
        let free = |at: Vec2| near.iter().any(|off| is_open(at + Vec2::from(*off) * 0.01));
        let places: Vec<Vec3> = (0..40)
            .map(|n| Vec3::new((n % 8) as f32 * 8.0 + 3.0, (n / 8) as f32 * 8.0 + 5.0, 0.0))
            .filter(|at| free(at.xy()))
            .collect();
        for from in &places {
            for to in &places {
                let way = maze.way(*from, *to);
                let way = if way.is_empty() { vec![*to] } else { way };
                let all = std::iter::once(from).chain(&way);
                for (a, b) in all.zip(&way) {
                    for n in 0..=200 {
                        let at = a.lerp(*b, n as f32 / 200.0).xy();
                        assert!(free(at), "from {from} to {to} by {way:?}: {at}");
                    }
                }
            }
        }
    }
}
