//! The ground of the map that parties move on.

use openwarband_module::{Row, Table};
use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap},
};

/// The map is divided into so many squares each way, and each one knows the triangles that reach into it.
const SQUARES: usize = 128;

/// A triangle that reaches into more squares than this is looked at everywhere. There are few.
const WIDE: usize = 64;

#[derive(Clone, Copy, Debug)]
struct Face {
    terrain: i64,
    corners: [[f32; 3]; 3],
}

const NOBODY: u32 = u32::MAX;

/// Units over ground where nobody can go that a way may begin with.
const MOST_BLOCKED: f32 = 3.0;

/// What the ground is at a place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    /// By the numbers of `header_terrain_types.py`.
    pub terrain: i64,
    pub height: f32,
    /// Which of the pictures for this terrain it has. WSE2 keeps it above the first byte in the file.
    pub variant: i64,
}

#[derive(Clone, Debug, Default)]
pub struct Map {
    faces: Vec<Face>,
    /// The face on the other side of each edge, or [`NOBODY`]. The first edge lies between the first two corners.
    neighbours: Vec<[u32; 3]>,
    /// Where the squares begin, and how many there are for each unit.
    start: [f32; 2],
    scale: [f32; 2],
    squares: Vec<Vec<u32>>,
    wide: Vec<u32>,
}

impl Face {
    fn ground(&self, x: f32, y: f32) -> Option<Ground> {
        let [a, b, c] = self.corners.map(|corner| corner.map(f64::from));
        let (x, y) = (f64::from(x) - a[0], f64::from(y) - a[1]);
        let (b, c) = ([0, 1, 2].map(|i| b[i] - a[i]), [0, 1, 2].map(|i| c[i] - a[i]));
        let area = b[0] * c[1] - c[0] * b[1];
        let (u, v) = ((x * c[1] - c[0] * y) / area, (b[0] * y - x * b[1]) / area);
        // One without an area gives no number, and lies nowhere.
        let near = -1e-9;
        let within = u >= near && v >= near && u + v <= 1.0 - near;
        let height = (a[2] + u * b[2] + v * c[2]) as f32;
        let (terrain, variant) = (self.terrain & 0xff, self.terrain >> 8);
        within.then_some(Ground { terrain, height, variant })
    }
}

impl Map {
    pub(crate) fn read(table: &Table) -> Self {
        let real = |row: &Row, name| row.real(name).unwrap_or(0.0) as f32;
        let corners: Vec<[f32; 3]> = (table.rows("vertices").iter())
            .map(|row| ["x", "y", "z"].map(|name| real(row, name)))
            .collect();
        let face = |row: &Row| {
            let corner =
                |row: &Row| corners.get(usize::try_from(row.whole("vertex")?).ok()?).copied();
            let corners: Option<Vec<_>> = row.rows("corners").iter().map(corner).collect();
            Some(Face { terrain: row.whole("terrain")?, corners: corners?.try_into().ok()? })
        };
        let numbers = |row: &Row| -> Option<[u32; 3]> {
            let corner = |row: &Row| u32::try_from(row.whole("vertex")?).ok();
            let corners: Option<Vec<_>> = row.rows("corners").iter().map(corner).collect();
            corners?.try_into().ok()
        };
        let rows = table.rows("faces").iter();
        let (faces, numbers): (Vec<_>, Vec<_>) =
            rows.filter_map(|row| Some((face(row)?, numbers(row)?))).unzip();
        Self { neighbours: neighbours(&numbers), ..Self::new(faces) }
    }

    fn new(faces: Vec<Face>) -> Self {
        let all = || faces.iter().flat_map(|face| face.corners);
        let start = [0, 1].map(|i| all().map(|corner| corner[i]).fold(f32::MAX, f32::min));
        let end = [0, 1].map(|i| all().map(|corner| corner[i]).fold(f32::MIN, f32::max));
        let scale = [0, 1].map(|i| SQUARES as f32 / (end[i] - start[i]).max(1e-3));
        let mut map = Self {
            start,
            scale,
            squares: vec![vec![]; SQUARES * SQUARES],
            wide: vec![],
            faces: vec![],
            neighbours: vec![],
        };
        for (at, face) in faces.iter().enumerate() {
            let square = |pick: fn(f32, f32) -> f32| {
                let [a, b, c] = face.corners;
                map.square(pick(pick(a[0], b[0]), c[0]), pick(pick(a[1], b[1]), c[1]))
            };
            let ([left, low], [right, high]) = (square(f32::min), square(f32::max));
            if (right - left + 1) * (high - low + 1) > WIDE {
                map.wide.push(at as u32);
                continue;
            }
            for y in low..=high {
                for x in left..=right {
                    map.squares[y * SQUARES + x].push(at as u32);
                }
            }
        }
        map.faces = faces;
        map
    }

    /// Places beyond the map belong to a square at its edge.
    fn square(&self, x: f32, y: f32) -> [usize; 2] {
        let at = |i: usize, value: f32| (value - self.start[i]) * self.scale[i];
        [at(0, x), at(1, y)].map(|at| (at as usize).min(SQUARES - 1))
    }

    /// The ground at a place. There is none beyond the map.
    pub fn ground(&self, place: [f32; 2]) -> Option<Ground> {
        self.face(place).map(|(_, ground)| ground)
    }

    fn face(&self, [x, y]: [f32; 2]) -> Option<(u32, Ground)> {
        let [across, along] = self.square(x, y);
        let near = self.squares.get(along * SQUARES + across)?;
        let find = |faces: &[u32]| {
            let ground = |at: &u32| Some((*at, self.faces[*at as usize].ground(x, y)?));
            faces.iter().find_map(ground)
        };
        // Where two lie above each other, the first one of the file counts.
        find(near).into_iter().chain(find(&self.wide)).min_by_key(|(at, _)| *at)
    }

    /// The number of the triangle that a place lies in.
    pub(crate) fn triangle(&self, place: [f32; 2]) -> Option<u32> {
        self.face(place).map(|(at, _)| at)
    }

    /// Which triangles somebody can go between, as a number for each. `goes` says on which kinds of ground he can go.
    pub(crate) fn regions(&self, goes: &impl Fn(i64) -> bool) -> Vec<u32> {
        let mut regions = vec![NOBODY; self.faces.len()];
        let is_free = |face: u32| goes(self.faces[face as usize].terrain & 0xff);
        for first in 0..self.faces.len() as u32 {
            if regions[first as usize] != NOBODY || !is_free(first) {
                continue;
            }
            let mut next = vec![first];
            regions[first as usize] = first;
            while let Some(face) = next.pop() {
                let others = self.neighbours.get(face as usize).into_iter().flatten();
                for other in others.copied().filter(|other| *other != NOBODY && is_free(*other)) {
                    if regions[other as usize] == NOBODY {
                        regions[other as usize] = first;
                        next.push(other);
                    }
                }
            }
        }
        regions
    }

    /// Which of these a place belongs to. None where nobody can go.
    pub(crate) fn region(&self, regions: &[u32], place: [f32; 2]) -> Option<u32> {
        let at = self.triangle(place)?;
        regions.get(at as usize).copied().filter(|region| *region != NOBODY)
    }

    /// Whether a straight way leads over so many triangles at most, and all of them somewhere where one can go.
    pub(crate) fn is_clear(
        &self,
        from: [f32; 2],
        to: [f32; 2],
        most: usize,
        goes: &impl Fn(i64) -> bool,
    ) -> bool {
        let (Some(mut face), Some(end)) = (self.triangle(from), self.triangle(to)) else {
            return false;
        };
        let side = |a: [f32; 2], b: [f32; 2], c: [f32; 2]| {
            let of = |i: usize| (f64::from(b[i] - a[i]), f64::from(c[i] - a[i]));
            let ((bx, cx), (by, cy)) = (of(0), of(1));
            bx * cy - by * cx
        };
        let mut came = NOBODY;
        for _ in 0..most {
            if face == end {
                return true;
            }
            let corners = self.faces[face as usize].corners.map(|[x, y, _]| [x, y]);
            let whole = side(corners[0], corners[1], corners[2]).signum();
            let Some(others) = self.neighbours.get(face as usize) else { return false };
            let leaves = |at: &usize| {
                let (a, b) = (corners[*at], corners[(at + 1) % 3]);
                // The end lies beyond this edge, and the way goes between its corners.
                others[*at] != came
                    && side(a, b, to) * whole < 0.0
                    && side(from, to, a) * whole <= 0.0
                    && side(from, to, b) * whole >= 0.0
            };
            let Some(next) = (0..3).find(leaves).map(|at| others[at]) else { return false };
            if next == NOBODY || !goes(self.faces[next as usize].terrain & 0xff) {
                return false;
            }
            (came, face) = (face, next);
        }
        false
    }

    /// A way from one place to another, as the places where it turns: the middles of the edges between triangles.
    /// `goes` says on which kinds of ground somebody can go. How fast he is there does not count. Nothing if there is
    /// no way.
    pub(crate) fn way(
        &self,
        from: [f32; 2],
        to: [f32; 2],
        goes: &impl Fn(i64) -> bool,
    ) -> Option<Vec<[f32; 2]>> {
        let ((start, _), (end, _)) = (self.face(from)?, self.face(to)?);
        let far = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        let is_free = |face: u32| goes(self.faces[face as usize].terrain & 0xff);
        let middle = |face: u32| {
            let corners = self.faces[face as usize].corners;
            [0, 1].map(|i| (corners[0][i] + corners[1][i] + corners[2][i]) / 3.0)
        };
        if !is_free(end) {
            return None;
        }
        // Whole numbers, so that the order never hangs on the last digit.
        let whole = |cost: f32| (cost * 1024.0) as u64;
        let mut known = vec![(u64::MAX, NOBODY); self.faces.len()];
        let mut next = BinaryHeap::from([Reverse((whole(far(middle(start), to)), start))]);
        known[start as usize] = (0, NOBODY);
        while let Some(Reverse((_, face))) = next.pop() {
            if face == end {
                break;
            }
            let (so_far, _) = known[face as usize];
            for other in self.neighbours.get(face as usize)?.iter().copied() {
                if other == NOBODY {
                    continue;
                }
                let step = far(middle(face), middle(other));
                // Out of where nobody can go, such as a town that stands on a mountain, there is a short way.
                let is_blocked = !is_free(other);
                if is_blocked && (is_free(face) || far(from, middle(other)) > MOST_BLOCKED) {
                    continue;
                }
                let total = so_far + whole(step) + 1;
                if total < known[other as usize].0 {
                    known[other as usize] = (total, face);
                    next.push(Reverse((total + whole(far(middle(other), to)), other)));
                }
            }
        }
        if known[end as usize].0 == u64::MAX {
            return None;
        }
        let mut places = vec![to];
        let mut face = end;
        while face != start {
            let before = known[face as usize].1;
            let edge = self.neighbours[before as usize].iter().position(|other| *other == face)?;
            let corners = self.faces[before as usize].corners;
            let (a, b) = (corners[edge], corners[(edge + 1) % 3]);
            places.push([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]);
            face = before;
        }
        places.reverse();
        Some(places)
    }

    /// A place on the map with its height, which is 0 beyond it.
    pub fn stand(&self, [x, y]: [f32; 2]) -> [f32; 3] {
        [x, y, self.ground([x, y]).map_or(0.0, |ground| ground.height)]
    }
}

/// Finds the face on the other side of each edge.
fn neighbours(faces: &[[u32; 3]]) -> Vec<[u32; 3]> {
    let mut edges = HashMap::<_, [u32; 2]>::new();
    let edge = |corners: &[u32; 3], at: usize| {
        let (a, b) = (corners[at], corners[(at + 1) % 3]);
        (a.min(b), a.max(b))
    };
    for (face, corners) in faces.iter().enumerate() {
        for at in 0..3 {
            let two = edges.entry(edge(corners, at)).or_insert([NOBODY; 2]);
            // Three at one edge are a mistake of the map, and the third one stands alone.
            if let Some(free) = two.iter_mut().find(|side| **side == NOBODY) {
                *free = face as u32;
            }
        }
    }
    let other = |face: usize, two: [u32; 2]| match two {
        [a, b] if a == face as u32 => b,
        [a, b] if b == face as u32 => a,
        _ => NOBODY,
    };
    let of_face = |(face, corners): (usize, &[u32; 3])| {
        [0, 1, 2].map(|at| other(face, edges[&edge(corners, at)]))
    };
    faces.iter().enumerate().map(of_face).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(terrain: i64, corners: [[f32; 3]; 3]) -> Face {
        Face { terrain, corners }
    }

    #[test]
    fn a_place_has_the_ground_of_the_triangle_it_lies_in() {
        // A slope over the whole map, in two halves, and a small hill in one corner that comes later.
        let [a, b, c, d] =
            [[0.0, 0.0, 0.0], [100.0, 0.0, 10.0], [0.0, 100.0, 0.0], [100.0, 100.0, 10.0]];
        let map = Map::new(vec![
            face(3, [a, b, c]),
            face(4, [d, c, b]),
            face(5, [[1.0, 1.0, 9.0], [2.0, 1.0, 9.0], [1.0, 2.0, 9.0]]),
            face(6, [a, a, b]),
        ]);
        let ground = |x, y| map.ground([x, y]).map(|ground| (ground.terrain, ground.height));
        assert_eq!(ground(25.0, 25.0), Some((3, 2.5)));
        assert_eq!(ground(90.0, 90.0), Some((4, 9.0)));
        assert_eq!(ground(1.2, 1.2).map(|(terrain, _)| terrain), Some(3));
        assert_eq!(ground(100.0, 100.0), Some((4, 10.0)));
        for (x, y) in [(-1.0, 5.0), (5.0, 101.0), (f32::NAN, 0.0), (f32::INFINITY, 0.0)] {
            assert_eq!(ground(x, y), None, "{x} {y}");
        }
        assert_eq!(map.stand([50.0, 0.0]), [50.0, 0.0, 5.0]);
        assert_eq!(Map::default().stand([1.0, 2.0]), [1.0, 2.0, 0.0]);
    }

    /// Squares of ten units, two triangles each, with this terrain in the second and third row but for a gap
    /// at the right.
    fn wall(terrain: i64) -> Map {
        let corner = |x: u32, y: u32| [x as f32 * 10.0, y as f32 * 10.0, 0.0];
        let (mut faces, mut numbers) = (vec![], vec![]);
        for y in 0..5 {
            for x in 0..5 {
                let kind = if y == 2 && x < 4 { terrain } else { 3 };
                let four = [(x, y), (x + 1, y), (x + 1, y + 1), (x, y + 1)];
                for three in [[0, 1, 2], [0, 2, 3]] {
                    faces.push(face(kind, three.map(|at: usize| corner(four[at].0, four[at].1))));
                    numbers.push(three.map(|at: usize| four[at].1 * 6 + four[at].0));
                }
            }
        }
        Map { neighbours: neighbours(&numbers), ..Map::new(faces) }
    }

    fn on_foot(terrain: i64) -> bool {
        terrain > 1
    }

    fn length(from: [f32; 2], way: &[[f32; 2]]) -> f32 {
        let places: Vec<_> = [from].iter().chain(way).copied().collect();
        places.windows(2).map(|two| (two[0][0] - two[1][0]).hypot(two[0][1] - two[1][1])).sum()
    }

    #[test]
    fn a_way_leads_around_what_nobody_can_cross() {
        let (from, to) = ([5.0, 15.0], [5.0, 35.0]);
        // Straight on, if nothing is there.
        let map = wall(3);
        let way = map.way(from, to, &on_foot).unwrap();
        assert_eq!(way.last(), Some(&to));
        assert!(length(from, &way) < 30.0, "{way:?}");
        assert!(map.is_clear(from, to, 10, &on_foot) && !map.is_clear(from, to, 2, &on_foot));
        // Through the gap that begins at 40.
        let map = wall(0);
        let way = map.way(from, to, &on_foot).unwrap();
        let shortest = 2.0 * 35f32.hypot(5.0) + 10.0;
        assert!((shortest..shortest * 1.4).contains(&length(from, &way)), "{way:?}");
        assert!(way.iter().all(|place| on_foot(map.ground(*place).unwrap().terrain)));
        assert!(!map.is_clear(from, to, 10, &on_foot));
        assert!(map.is_clear([5.0, 14.0], [44.0, 18.0], 20, &on_foot));
        // A wood is no detour, however slow it is.
        assert_eq!(wall(11).way(from, to, &on_foot), wall(3).way(from, to, &on_foot));
    }

    #[test]
    fn there_is_no_way_into_water_or_off_the_map() {
        let water = wall(0);
        assert_eq!(water.way([5.0, 15.0], [15.0, 25.0], &on_foot), None);
        assert_eq!(water.way([5.0, 15.0], [500.0, 25.0], &on_foot), None);
        // From a place just within, there is one out of it.
        assert!(water.way([5.0, 21.0], [5.0, 15.0], &on_foot).is_some());
        let regions = water.regions(&on_foot);
        let of = |x, y| water.region(&regions, [x, y]);
        assert_eq!(of(5.0, 15.0), of(5.0, 35.0));
        assert!(of(5.0, 15.0).is_some() && of(15.0, 25.0).is_none());
    }
}
