//! The ground of the map of a campaign, from `map.txt`.
//!
//! The file has triangles, each with a kind of ground by the numbers of `header_terrain_types.py`. The materials
//! are those that the files of the game have for them, by names such as `map_plain`. Nothing that is published
//! says how one kind passes into the next, or how far a texture reaches. Here a corner has as much of each kind as
//! there are triangles of it around, and beaches and foam reach one triangle far from where land and sea meet.

use crate::resources::MeshContent;
use anyhow::{Result, ensure};
use glam::{Vec2, Vec3};
use openwarband_module::{Row, Table};
use openwarband_render::Vertex;
use std::collections::{BTreeMap, HashMap};

/// Materials in the order in which they are drawn. The first ones are the kinds of land, which pass into each other:
/// one that comes later lies over those before it.
const COATS: [&str; 11] = [
    "map_plain",
    "map_steppe",
    "map_desert",
    "map_snow",
    "map_mountain",
    "map_mountain_forest",
    "map_shore",
    "map_river",
    "map_bridge",
    "map_ocean",
    "map_foam",
];
const LANDS: usize = 6;
const SHORE: usize = LANDS;
const RIVER: usize = LANDS + 1;
const BRIDGE: usize = LANDS + 2;
const SEA: usize = LANDS + 3;
const FOAM: usize = LANDS + 4;

/// Units along the edge of a piece of ground, which is seen or not seen as a whole.
pub const PIECE: f32 = 50.0;
/// Units by which a coat lies higher than the one that it covers. The renderer shows of two surfaces in the same place
/// the one that came first.
const LIFT: f32 = 0.003;
/// Corners and triangles of a map. That of Viking Conquest has 56,923 and 113,799.
const MOST: usize = 4_000_000;

/// What the ground is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A place in [`COATS`].
    Land(usize),
    Sea,
    River,
    /// Water that a bridge leads over.
    Bridge,
}

/// Trees that grow on a kind of ground, by the names that their meshes begin with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wood {
    Usual,
    Snow,
    Steppe,
    Desert,
}

impl Kind {
    /// WSE2 keeps the variant of a texture above the first byte. No name for its materials is published, so all of
    /// them have the usual one. 15 has no name either: Prophesy of Pendor has it in the middle of its seas.
    fn of(terrain: i64) -> Self {
        match terrain & 0xff {
            0 | 15 => Self::Sea,
            1 => Self::Land(4),
            2 | 10 => Self::Land(1),
            4 | 12 => Self::Land(3),
            5 | 13 => Self::Land(2),
            7 => Self::Bridge,
            8 => Self::River,
            9 => Self::Land(5),
            _ => Self::Land(0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    pub kind: Kind,
    pub wood: Option<Wood>,
    /// Counter-clockwise from above.
    pub corners: [u32; 3],
}

/// The ground as the file has it.
#[derive(Clone, Debug, Default)]
pub struct Relief {
    pub corners: Vec<Vec3>,
    /// Up from each corner, smoothed over the triangles around it.
    pub normals: Vec<Vec3>,
    pub faces: Vec<Face>,
}

impl Relief {
    /// Triangles with corners that are not there are left out, as scripts do it.
    pub fn read(table: &Table) -> Result<Self> {
        let rows = [table.rows("vertices").len(), table.rows("faces").len()];
        ensure!(rows.iter().all(|count| *count <= MOST), "{rows:?} corners and triangles");
        let real = |row: &Row, name| row.real(name).unwrap_or(0.0) as f32;
        let corner = |row: &Row| Vec3::from(["x", "y", "z"].map(|name| real(row, name)));
        let corners: Vec<Vec3> = table.rows("vertices").iter().map(corner).collect();
        ensure!(corners.iter().all(|corner| corner.is_finite()), "a corner lies nowhere");
        let face = |row: &Row| {
            let number = |row: &Row| {
                let number = u32::try_from(row.whole("vertex")?).ok()?;
                (corners.len() > number as usize).then_some(number)
            };
            let numbers: Option<Vec<u32>> = row.rows("corners").iter().map(number).collect();
            Some((row.whole("terrain")?, numbers?.try_into().ok()?))
        };
        let faces: Vec<_> = table.rows("faces").iter().filter_map(face).collect();
        Ok(Self::new(corners, &faces))
    }

    fn new(corners: Vec<Vec3>, faces: &[(i64, [u32; 3])]) -> Self {
        let mut normals = vec![Vec3::ZERO; corners.len()];
        let face = |&(terrain, mut numbers): &(i64, [u32; 3])| {
            let [a, b, c] = numbers.map(|n| corners[n as usize]);
            let mut up = (b - a).cross(c - a);
            if up.z < 0.0 {
                numbers.swap(1, 2);
                up = -up;
            }
            numbers.iter().for_each(|n| normals[*n as usize] += up);
            let wood = match terrain & 0xff {
                9 | 11 => Some(Wood::Usual),
                10 => Some(Wood::Steppe),
                12 => Some(Wood::Snow),
                13 => Some(Wood::Desert),
                _ => None,
            };
            Face { kind: Kind::of(terrain), wood, corners: numbers }
        };
        let faces = faces.iter().map(face).collect();
        let normals = normals.into_iter().map(|up| up.normalize_or(Vec3::Z)).collect();
        Self { corners, normals, faces }
    }

    pub fn places(&self, face: &Face) -> [Vec3; 3] {
        face.corners.map(|n| self.corners[n as usize])
    }
}

/// How water lies and moves.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Flow {
    /// Radians by which its texture is turned.
    pub turn: f32,
    /// How far that moves in a second, in parts of itself.
    pub speed: Vec2,
}

/// How textures lie on the ground.
#[derive(Clone, Copy, Debug)]
pub struct Lay {
    /// Units that a texture reaches.
    pub reach: f32,
    pub sea: Flow,
    pub river: Flow,
}

/// Everything that has one material.
#[derive(Clone, Debug)]
pub struct Coat {
    pub material: &'static str,
    /// It lies over another one, which is seen through it by the alpha of its corners.
    pub over: bool,
    pub flow: Flow,
    pub pieces: Vec<MeshContent>,
}

/// How much of a corner a layer covers, over those that lie below it. Where there is nothing below, it is all: what
/// is seen there belongs to a layer above.
fn cover(shares: &[u16; LANDS], layer: usize) -> f32 {
    let so_far: u16 = shares[..=layer].iter().sum();
    if so_far == 0 { 1.0 } else { f32::from(shares[layer]) / f32::from(so_far) }
}

/// A piece in the making, with the place of each corner that it has already.
#[derive(Default)]
struct Piece {
    content: MeshContent,
    known: HashMap<u32, u32>,
}

type Pieces = BTreeMap<(usize, bool), BTreeMap<[i32; 2], Piece>>;

/// The meshes of the ground.
pub fn coats(relief: &Relief, lay: &Lay) -> Vec<Coat> {
    // How many triangles of each kind of land there are around each corner, and whether it touches the sea.
    let mut shares = vec![[0u16; LANDS]; relief.corners.len()];
    let mut sea = vec![false; relief.corners.len()];
    for face in &relief.faces {
        for corner in face.corners.map(|n| n as usize) {
            match face.kind {
                Kind::Land(kind) => shares[corner][kind] = shares[corner][kind].saturating_add(1),
                Kind::Sea => sea[corner] = true,
                Kind::River | Kind::Bridge => {}
            }
        }
    }
    let land = |corner: usize| shares[corner].iter().any(|share| *share > 0);
    let flow = |coat: usize| match coat {
        RIVER | BRIDGE => lay.river,
        SEA | FOAM => lay.sea,
        _ => Flow::default(),
    };
    let mut pieces = Pieces::new();
    let mut put = |coat: usize, over: bool, face: &Face, alpha: [f32; 3]| {
        let middle = relief.places(face).iter().sum::<Vec3>() / 3.0;
        let place = [middle.x, middle.y].map(|v| (v / PIECE).floor() as i32);
        let piece = pieces.entry((coat, over)).or_default().entry(place).or_default();
        for (corner, alpha) in face.corners.into_iter().zip(alpha) {
            let next = piece.content.vertices.len() as u32;
            let n = *piece.known.entry(corner).or_insert(next);
            if n == next {
                let normal = relief.normals[corner as usize];
                let lift = if over { LIFT } else { 0.0 };
                let place = relief.corners[corner as usize] + Vec3::Z * lift;
                piece.content.vertices.push(vertex(
                    place,
                    normal,
                    alpha,
                    flow(coat).turn,
                    lay.reach,
                ));
            }
            piece.content.indices.push(n);
        }
    };
    for face in &relief.faces {
        let corners = face.corners.map(|n| n as usize);
        let own = match face.kind {
            Kind::Land(_) => {
                let there = |layer: &usize| corners.iter().any(|n| shares[*n][*layer] > 0);
                for (n, layer) in (0..LANDS).filter(there).enumerate() {
                    let alpha = corners.map(|corner| cover(&shares[corner], layer));
                    put(layer, n > 0, face, if n > 0 { alpha } else { [1.0; 3] });
                }
                if corners.iter().any(|n| sea[*n]) {
                    put(SHORE, true, face, corners.map(|n| f32::from(u8::from(sea[n]))));
                }
                continue;
            }
            Kind::Sea => SEA,
            Kind::River => RIVER,
            Kind::Bridge => BRIDGE,
        };
        put(own, false, face, [1.0; 3]);
        if own == SEA && corners.iter().any(|n| land(*n)) {
            put(FOAM, true, face, corners.map(|n| f32::from(u8::from(land(n)))));
        }
    }
    let coat = |((coat, over), pieces): ((usize, bool), BTreeMap<_, Piece>)| Coat {
        material: COATS[coat],
        over,
        flow: flow(coat),
        pieces: pieces.into_values().map(|piece| piece.content).collect(),
    };
    pieces.into_iter().map(coat).collect()
}

/// Textures lie flat over the map, with their upper edge towards +Y.
fn vertex(place: Vec3, normal: Vec3, alpha: f32, turn: f32, reach: f32) -> Vertex {
    let turned = Vec2::from_angle(-turn).rotate(place.truncate());
    let along = Vec2::from_angle(turn).extend(0.0);
    let tangent = (along - normal * normal.dot(along)).normalize_or(Vec3::X);
    Vertex {
        position: place.into(),
        normal: normal.into(),
        // The other axis of the texture runs down the picture, which is towards -Y.
        tangent: tangent.extend(-1.0).into(),
        uv: [turned.x / reach, -turned.y / reach],
        color: [255, 255, 255, (alpha * 255.0).round() as u8],
        joints: [0; 4],
        weights: [0.0; 4],
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub const PLAIN: i64 = 3;
    const SNOW: i64 = 4;
    const OCEAN: i64 = 0;

    /// A row of squares of one unit, two triangles each, from the left to the right.
    pub fn row(kinds: &[i64]) -> Relief {
        let corner = |x: usize, y: usize| Vec3::new(x as f32, y as f32, 0.0);
        let corners = (0..=kinds.len()).flat_map(|x| [corner(x, 0), corner(x, 1)]).collect();
        let square = |(x, kind): (usize, &i64)| {
            let [a, b, c, d] = [2 * x, 2 * x + 2, 2 * x + 3, 2 * x + 1].map(|n| n as u32);
            // The second one is the wrong way round, as many are in the files.
            [(*kind, [a, b, c]), (*kind, [a, d, c])]
        };
        let faces: Vec<_> = kinds.iter().enumerate().flat_map(square).collect();
        Relief::new(corners, &faces)
    }

    fn lay() -> Lay {
        Lay { reach: 10.0, sea: Flow::default(), river: Flow::default() }
    }

    /// What is seen at a place on the row, from the lowest coat to the highest: the share of each material.
    fn seen(coats: &[Coat], at: Vec2) -> BTreeMap<&'static str, f32> {
        let mut shares = BTreeMap::new();
        for coat in coats {
            for triangle in coat.pieces.iter().flat_map(|piece| {
                piece.indices.chunks(3).map(|t| [0, 1, 2].map(|n| piece.vertices[t[n] as usize]))
            }) {
                let [a, b, c] = triangle.map(|v| Vec3::from(v.position).truncate());
                let area = (b - a).perp_dot(c - a);
                assert!(area > 0.0, "{} faces down", coat.material);
                let (u, v) = ((at - a).perp_dot(c - a) / area, (b - a).perp_dot(at - a) / area);
                if u < 0.0 || v < 0.0 || u + v > 1.0 {
                    continue;
                }
                let [i, j, k] = triangle.map(|v| f32::from(v.color[3]) / 255.0);
                let alpha = i + (j - i) * u + (k - i) * v;
                assert!(coat.over || alpha == 1.0);
                shares.values_mut().for_each(|share| *share *= 1.0 - alpha);
                *shares.entry(coat.material).or_insert(0.0) += alpha;
            }
        }
        shares
    }

    #[test]
    fn kinds_of_land_pass_into_each_other_without_a_hole() {
        let coats = coats(&row(&[PLAIN, PLAIN, SNOW, SNOW]), &lay());
        let share = |x: f32, material: &str| {
            let seen = seen(&coats, Vec2::new(x, 0.3));
            assert!((seen.values().sum::<f32>() - 1.0).abs() < 0.01, "{seen:?} at {x}");
            seen.get(material).copied().unwrap_or(0.0)
        };
        assert_eq!([share(0.5, "map_plain"), share(3.5, "map_snow")], [1.0; 2]);
        // At the border there is some of both, and the same from both sides.
        let (left, right) = (share(1.999, "map_snow"), share(2.001, "map_snow"));
        assert!((0.3..0.7).contains(&left) && (left - right).abs() < 0.01, "{left} {right}");
        assert!(share(1.5, "map_snow") > 0.05 && share(1.5, "map_snow") < left);
    }

    #[test]
    fn beaches_and_foam_lie_where_land_and_sea_meet() {
        let coats = coats(&row(&[PLAIN, PLAIN, OCEAN, OCEAN]), &lay());
        let near = |x: f32| seen(&coats, Vec2::new(x, 0.3));
        assert_eq!(near(0.5), BTreeMap::from([("map_plain", 1.0)]));
        assert!(near(1.95)["map_shore"] > 0.9);
        assert!(near(2.05)["map_foam"] > 0.9);
        assert_eq!(near(3.5), BTreeMap::from([("map_ocean", 1.0)]));
    }

    #[test]
    fn pictures_on_water_lie_the_way_that_it_moves() {
        let turn = 0.5;
        let up = |place| vertex(place, Vec3::Z, 1.0, turn, 1.0);
        let along = Vec2::from_angle(turn).extend(0.0);
        let [from, to] = [Vec3::ZERO, along].map(|place| Vec2::from(up(place).uv));
        assert!((to - from).abs_diff_eq(Vec2::X, 1e-6));
        let tangent = Vec3::from_slice(&up(Vec3::ZERO).tangent[..3]);
        assert!(tangent.abs_diff_eq(along, 1e-6));
        // The bitangent leads down the picture.
        let down = Vec3::Z.cross(tangent) * up(Vec3::ZERO).tangent[3];
        let lower = up(down).uv[1];
        assert!((lower - 1.0).abs() < 1e-6, "{lower}");
    }
}
