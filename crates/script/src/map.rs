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

/// Units between two looks at the ground along a straight way.
const LOOK: f32 = 0.25;

/// Units over ground where nobody can go that a way may have, such as out of a town that stands on a mountain.
const MOST_BLOCKED: f32 = 3.0;

/// How much longer a way over such ground counts.
const BLOCKED: f32 = 1000.0;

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

    /// A way from one place to another, as the places where it turns. `pace` says how fast somebody is on a
    /// kind of ground, and 0 where he cannot go. Nothing if there is no way.
    pub(crate) fn way(
        &self,
        from: [f32; 2],
        to: [f32; 2],
        pace: &impl Fn(i64) -> f32,
    ) -> Option<Vec<[f32; 2]>> {
        let cost =
            |face: u32| 1.0 / pace(self.faces[face as usize].terrain & 0xff).max(1.0 / BLOCKED);
        let ((start, _), (end, _)) = (self.face(from)?, self.face(to)?);
        let far = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        // Whole numbers, so that the order never hangs on the last digit.
        let whole = |cost: f32| (cost * 1024.0) as u64;
        let mut known = vec![(u64::MAX, NOBODY); self.faces.len()];
        let mut entered = vec![from; self.faces.len()];
        let mut next = BinaryHeap::from([Reverse((whole(far(from, to)), start))]);
        known[start as usize] = (0, NOBODY);
        while let Some(Reverse((_, face))) = next.pop() {
            if face == end {
                break;
            }
            let (so_far, _) = known[face as usize];
            let place = entered[face as usize];
            for (edge, other) in self.neighbours.get(face as usize)?.iter().enumerate() {
                if *other == NOBODY {
                    continue;
                }
                let corners = self.faces[face as usize].corners;
                let (a, b) = (corners[edge], corners[(edge + 1) % 3]);
                let middle = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
                let total = so_far + whole(far(place, middle) * cost(face)) + 1;
                if total < known[*other as usize].0 {
                    known[*other as usize] = (total, face);
                    entered[*other as usize] = middle;
                    // Nobody is faster than on good ground, so this is never too much.
                    next.push(Reverse((total + whole(far(middle, to)), *other)));
                }
            }
        }
        if known[end as usize].0 == u64::MAX {
            return None;
        }
        let mut places = vec![to];
        let mut face = end;
        while face != start {
            places.push(entered[face as usize]);
            face = known[face as usize].1;
        }
        places.push(from);
        places.reverse();
        let places = self.straightened(&places, pace);
        let blocked: f32 = places.windows(2).map(|two| self.blocked(two[0], two[1], pace)).sum();
        (blocked <= MOST_BLOCKED).then(|| places[1..].to_vec())
    }

    /// Goes straight on wherever that takes no longer than the places in between.
    fn straightened(&self, places: &[[f32; 2]], pace: &impl Fn(i64) -> f32) -> Vec<[f32; 2]> {
        let costs: Vec<_> = places.windows(2).map(|two| self.cost(two[0], two[1], pace)).collect();
        let mut out = vec![places[0]];
        let mut at = 0;
        while at + 1 < places.len() {
            let mut turn = at + 1;
            let mut around = costs[at];
            for later in at + 2..places.len().min(at + 64) {
                around += costs[later - 1];
                if self.cost(places[at], places[later], pace) <= around * 1.001 {
                    turn = later;
                }
            }
            out.push(places[turn]);
            at = turn;
        }
        out
    }

    /// Looks at the ground along a straight way: gives each kind of it to a function, with how long it is.
    fn along(&self, from: [f32; 2], to: [f32; 2], mut each: impl FnMut(Option<Ground>, f32)) {
        let way = [to[0] - from[0], to[1] - from[1]];
        let far = way[0].hypot(way[1]);
        let looks = (far / LOOK).ceil().max(1.0);
        for look in 0..looks as u32 {
            let share = (look as f32 + 0.5) / looks;
            let place = [from[0] + way[0] * share, from[1] + way[1] * share];
            each(self.ground(place), far / looks);
        }
    }

    fn cost(&self, from: [f32; 2], to: [f32; 2], pace: &impl Fn(i64) -> f32) -> f32 {
        let mut cost = 0.0;
        self.along(from, to, |ground, far| {
            let pace = ground.map_or(0.0, |ground| pace(ground.terrain));
            cost += far / pace.max(1.0 / BLOCKED);
        });
        cost
    }

    fn blocked(&self, from: [f32; 2], to: [f32; 2], pace: &impl Fn(i64) -> f32) -> f32 {
        let mut blocked = 0.0;
        self.along(from, to, |ground, far| {
            if ground.is_none_or(|ground| pace(ground.terrain) <= 0.0) {
                blocked += far;
            }
        });
        blocked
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

    fn on_foot(terrain: i64) -> f32 {
        match terrain {
            0 | 1 => 0.0,
            11 => 0.5,
            _ => 1.0,
        }
    }

    fn length(from: [f32; 2], way: &[[f32; 2]]) -> f32 {
        let places: Vec<_> = [from].iter().chain(way).copied().collect();
        places.windows(2).map(|two| (two[0][0] - two[1][0]).hypot(two[0][1] - two[1][1])).sum()
    }

    #[test]
    fn a_way_leads_around_what_nobody_can_cross() {
        let (from, to) = ([5.0, 15.0], [5.0, 35.0]);
        // Straight on, if nothing is there.
        let way = wall(3).way(from, to, &on_foot).unwrap();
        assert_eq!(way, [to]);
        // Through the gap that begins at 40. A way turns in the middle of edges, which are ten units long here,
        // so it is a little longer than it has to be.
        let way = wall(0).way(from, to, &on_foot).unwrap();
        let (found, shortest) = (length(from, &way), 2.0 * 35f32.hypot(5.0) + 10.0);
        assert!((shortest..shortest * 1.15).contains(&found), "{found} {shortest} {way:?}");
        assert!(way.iter().all(|place| on_foot(wall(0).ground(*place).unwrap().terrain) > 0.0));
        assert_eq!(way.last(), Some(&to));
        // A wood takes twice as long, which is still less than going around it.
        assert_eq!(wall(11).way(from, to, &on_foot).unwrap(), [to]);
    }

    #[test]
    fn there_is_no_way_into_water_or_off_the_map() {
        let water = wall(0);
        assert_eq!(water.way([5.0, 15.0], [15.0, 25.0], &on_foot), None);
        assert_eq!(water.way([5.0, 15.0], [500.0, 25.0], &on_foot), None);
        // From a place just within, there is one out of it.
        assert!(water.way([5.0, 21.0], [5.0, 15.0], &on_foot).is_some());
    }
}
