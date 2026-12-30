//! The ground of the map that parties move on.

use openwarband_module::{Row, Table};

/// The map is divided into so many squares each way, and each one knows the triangles that reach into it.
const SQUARES: usize = 128;

/// A triangle that reaches into more squares than this is looked at everywhere. There are few.
const WIDE: usize = 64;

#[derive(Clone, Copy, Debug)]
struct Face {
    terrain: i64,
    corners: [[f32; 3]; 3],
}

/// What the ground is at a place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    /// By the numbers of `header_terrain_types.py`.
    pub terrain: i64,
    pub height: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Map {
    faces: Vec<Face>,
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
        within.then_some(Ground { terrain: self.terrain, height })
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
        Self::new(table.rows("faces").iter().filter_map(face).collect())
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
    pub fn ground(&self, [x, y]: [f32; 2]) -> Option<Ground> {
        let [across, along] = self.square(x, y);
        let near = self.squares.get(along * SQUARES + across)?;
        let find = |faces: &[u32]| {
            let ground = |at: &u32| Some((*at, self.faces[*at as usize].ground(x, y)?));
            faces.iter().find_map(ground)
        };
        // Where two lie above each other, the first one of the file counts.
        let found = find(near).into_iter().chain(find(&self.wide)).min_by_key(|(at, _)| *at);
        found.map(|(_, ground)| ground)
    }

    /// A place on the map with its height, which is 0 beyond it.
    pub fn stand(&self, [x, y]: [f32; 2]) -> [f32; 3] {
        [x, y, self.ground([x, y]).map_or(0.0, |ground| ground.height)]
    }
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
}
