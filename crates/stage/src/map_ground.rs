//! The ground of the map of a campaign, from the triangles of `map.txt`.
//!
//! Each kind of ground is a layer of its own, and each layer lies over those before it. A triangle has the layer of its
//! own kind and of every kind around its corners, which fade out towards the corners that have nothing of them. The
//! order of the layers, how their textures lie, and the colours of their corners are those of the original.

use crate::resources::MeshContent;
use anyhow::{Result, ensure};
use glam::{Vec2, Vec3};
use openwarband_module::{Row, Table};
use openwarband_render::Vertex;
use openwarband_terrain::layered;
use std::{
    collections::{BTreeMap, HashMap},
    f32::consts::{PI, TAU},
};

/// Materials of the layers, from the lowest to the highest.
const COATS: [&str; 11] = [
    "map_ocean",
    "map_mountain",
    "map_steppe",
    "map_plain",
    "map_snow",
    "map_desert",
    "map_river",
    "map_mountain_forest",
    "map_shore",
    "map_foam",
    "map_reverse_foam",
];
const SEA: usize = 0;
const STEPPE: usize = 2;
const SNOW: usize = 4;
const RIVER: usize = 6;
const SHORE: usize = 8;
const FOAM: usize = 9;
const REVERSE_FOAM: usize = 10;

/// Units along the edge of a piece of ground, which is seen or not seen as a whole.
pub const PIECE: f32 = 50.0;
/// Units by which a layer lies higher than the one that it covers. The renderer shows of two surfaces in the same place
/// the one that came first.
const LIFT: f32 = 0.003;
/// Corners and triangles of a map. That of Viking Conquest has 56,923 and 113,799.
const MOST: usize = 4_000_000;
/// Units from the sea to where its beach ends, and to the last triangles that have some of it.
const BEACH: f32 = 1.5;
const BEACH_BEGINS: f32 = 1.51;
/// How often distances from the coast go on to the next corners. Beyond that the sea is as dark as it gets.
const STEPS_FROM_COAST: usize = 10;
const FAR_FROM_COAST: f32 = 1000.0;
/// Units from the coast to where foam that runs back begins, and how high it lies there and at the coast.
const RUNS_BACK: f32 = 0.25;
const FOAM_LIFTS: [f32; 2] = [0.01, 0.03];

/// What the ground is made of, by the numbers of `header_terrain_types.py`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// One of [`COATS`].
    Land(usize),
    Sea,
    /// Water, also where a bridge leads over it.
    River,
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
    /// them have the usual one.
    fn of(terrain: i64) -> Self {
        match terrain & 0xff {
            // The second one is deep water.
            0 | 15 => Self::Sea,
            1 => Self::Land(1),
            2 | 10 => Self::Land(2),
            4 | 12 => Self::Land(4),
            5 | 13 => Self::Land(5),
            7 | 8 => Self::River,
            9 => Self::Land(7),
            _ => Self::Land(3),
        }
    }

    /// The layer that is there without a hole.
    fn layer(self) -> usize {
        match self {
            Self::Land(layer) => layer,
            Self::Sea => SEA,
            Self::River => RIVER,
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
                11 => Some(Wood::Usual),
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

/// How textures lie on the ground, and how water moves. Angles are in radians.
#[derive(Clone, Copy, Debug)]
pub struct Lay {
    /// Units that a texture reaches.
    pub reach: f32,
    /// By how much waves of the sea, foam and rivers are turned.
    pub sea: f32,
    pub foam: f32,
    pub river: f32,
    /// How far they move in a second, in parts of their texture.
    pub sea_speed: Vec2,
    pub foam_speed: Vec2,
    pub river_speed: Vec2,
}

/// Everything that has one material.
#[derive(Clone, Debug)]
pub struct Coat {
    pub material: &'static str,
    /// It lies over another one, which is seen through it by the alpha of its corners.
    pub over: bool,
    pub is_water: bool,
    /// The colours of its corners are half of what they are, and get darker where they are turned away from the sun.
    pub shaded: bool,
    /// How far its texture moves in a second, in parts of itself.
    pub speed: Vec2,
    pub pieces: Vec<MeshContent>,
}

/// What a corner of the ground is, whichever layer has it.
struct Spot {
    /// The kinds of ground around it, a bit for each layer.
    kinds: u16,
    /// Units to the coast along the edges of triangles.
    from_coast: f32,
    /// Where foam that runs back is.
    back: Vec3,
    /// How the ground differs in colour from place to place, before it is lit.
    color: Vec3,
}

impl Spot {
    fn touches(&self, layer: usize) -> bool {
        self.kinds & 1 << layer != 0
    }
}

/// The places around each corner of a map.
fn spots(relief: &Relief) -> Vec<Spot> {
    let color = |at: Vec3| {
        let noise = |width, z| layered(width, 0.6, 4, [at.x, at.y, z])[0];
        let [red, green, blue] = [noise(9.0, 6810.0), noise(7.0, 2917.0), noise(4.0, -917.0)];
        Vec3::new(0.86 + 0.5 * red, 0.89 + 2.1 * green, 0.87 + 0.6 * blue)
    };
    let spot =
        |at: &Vec3| Spot { kinds: 0, from_coast: FAR_FROM_COAST, back: *at, color: color(*at) };
    let mut spots: Vec<Spot> = relief.corners.iter().map(spot).collect();
    for face in &relief.faces {
        face.corners.iter().for_each(|n| spots[*n as usize].kinds |= 1 << face.kind.layer());
    }
    let water = 1u16 << SEA | 1 << RIVER;
    for spot in &mut spots {
        if spot.touches(SEA) && spot.kinds & !water != 0 {
            spot.from_coast = 0.0;
        }
    }
    let edges = |face: &Face| {
        let [a, b, c] = face.corners.map(|n| n as usize);
        [(a, b), (b, c), (c, a)]
    };
    for _ in 0..STEPS_FROM_COAST {
        for (a, b) in relief.faces.iter().flat_map(edges) {
            let far = relief.corners[a].distance(relief.corners[b]);
            spots[a].from_coast = spots[a].from_coast.min(spots[b].from_coast + far);
            spots[b].from_coast = spots[b].from_coast.min(spots[a].from_coast + far);
        }
    }
    // Foam that runs back is near the coast, in the middle of what each corner of that says.
    let mut sums = vec![(Vec3::ZERO, 0.0f32); spots.len()];
    for (a, b) in relief.faces.iter().filter(|face| face.kind == Kind::Sea).flat_map(edges) {
        for (coast, other) in [(a, b), (b, a)] {
            if spots[coast].from_coast == 0.0 && spots[other].from_coast > 0.0 {
                let [from, to] = [coast, other].map(|n| relief.corners[n]);
                let (sum, count) = &mut sums[other];
                *sum += from + (to - from).normalize_or_zero() * RUNS_BACK;
                *count += 1.0;
            }
        }
    }
    for (spot, (sum, count)) in spots.iter_mut().zip(sums) {
        if count > 0.0 {
            spot.back = sum / count;
        }
        spot.back.z += FOAM_LIFTS[usize::from(spot.from_coast > 0.0)];
    }
    spots
}

/// The layers of a triangle. The first one has no hole.
fn layers(face: &Face, spots: [&Spot; 3]) -> impl Iterator<Item = usize> {
    let own = face.kind.layer();
    let near = move |layer: usize| spots.iter().any(|spot| spot.touches(layer));
    let coast = move |far: f32| spots.iter().any(|spot| spot.from_coast < far);
    let kind = face.kind;
    let more = (own + 1..COATS.len()).filter(move |layer| match (*layer, kind) {
        (RIVER, _) => kind == Kind::Sea && near(RIVER),
        (SHORE, Kind::Land(land)) => land != 1 && coast(BEACH_BEGINS),
        (FOAM | REVERSE_FOAM, _) => kind == Kind::Sea && spots.iter().any(|s| s.from_coast == 0.0),
        (layer, Kind::Land(_)) => near(layer),
        _ => false,
    });
    std::iter::once(own).chain(more)
}

/// How a layer looks at a corner: its colour, and how much of it there is.
fn look(layer: usize, spot: &Spot) -> [f32; 4] {
    let near = |there: bool| if there { 1.0 } else { 0.0 };
    let (color, alpha) = match layer {
        SEA => (spot.color * (6.0 - spot.from_coast.sqrt().min(5.0)) / 6.0, 1.0),
        RIVER => (spot.color * 0.7, near(spot.touches(RIVER))),
        SHORE => {
            let dry = if spot.from_coast > 0.01 { 0.85 } else { 1.0 };
            (spot.color * dry, (1.0 - spot.from_coast / BEACH).max(0.0))
        }
        FOAM | REVERSE_FOAM => (spot.color, near(spot.from_coast == 0.0 && !spot.touches(RIVER))),
        SNOW => (Vec3::splat(0.9), near(spot.touches(SNOW))),
        _ => {
            let wet = if spot.touches(RIVER) { Vec3::new(0.65, 0.85, 0.7) } else { Vec3::ONE };
            (spot.color * wet, near(spot.touches(layer)))
        }
    };
    let color = if layer == SNOW { color } else { color / 2.0 };
    color.extend(alpha).into()
}

/// Where a corner is in the texture of a layer.
fn uv(layer: usize, at: Vec3, lay: &Lay) -> [f32; 2] {
    let turned = |turn: f32, bent: f32, dense: f32| {
        let [x, y, _] = layered(6.0, 0.7, 3, at.into());
        let place = Vec2::from_angle(turn).rotate(at.truncate() / lay.reach);
        (place + Vec2::new(x, y) * bent) * dense
    };
    let place = match layer {
        SEA => {
            let angle = (-at.x).atan2(at.y) + lay.sea;
            let angle = (angle + PI).rem_euclid(TAU) - PI;
            Vec2::new(10.0 * angle, at.truncate().length() / lay.reach)
        }
        RIVER => turned(lay.river, 0.5, 0.4),
        FOAM => turned(lay.foam, 0.7, 2.3),
        REVERSE_FOAM => turned(lay.foam, 0.3, 5.3),
        STEPPE => at.truncate() / lay.reach * 0.6,
        _ => at.truncate() / lay.reach,
    };
    // The first row of a picture is at the top.
    [place.x, 1.0 - place.y]
}

/// A piece in the making, with the place of each corner that it has already.
#[derive(Default)]
struct Piece {
    content: MeshContent,
    known: HashMap<u32, u32>,
}

/// The meshes of the ground.
pub fn coats(relief: &Relief, lay: &Lay) -> Vec<Coat> {
    let spots = spots(relief);
    let mut pieces: BTreeMap<(usize, bool), BTreeMap<[i32; 2], Piece>> = BTreeMap::new();
    for face in &relief.faces {
        let around = face.corners.map(|n| &spots[n as usize]);
        let middle = relief.places(face).iter().sum::<Vec3>() / 3.0;
        let place = [middle.x, middle.y].map(|v| (v / PIECE).floor() as i32);
        for (n, layer) in layers(face, around).enumerate() {
            let over = n > 0;
            let piece = pieces.entry((layer, over)).or_default().entry(place).or_default();
            for corner in face.corners {
                let next = piece.content.vertices.len() as u32;
                let known = *piece.known.entry(corner).or_insert(next);
                if known == next {
                    let spot = &spots[corner as usize];
                    let at = if layer == REVERSE_FOAM {
                        spot.back
                    } else {
                        relief.corners[corner as usize] + Vec3::Z * if over { LIFT } else { 0.0 }
                    };
                    let mut look = look(layer, spot);
                    if !over {
                        look[3] = 1.0;
                    }
                    let up = relief.normals[corner as usize];
                    let uv = uv(layer, relief.corners[corner as usize], lay);
                    piece.content.vertices.push(vertex(at, up, uv, look));
                }
                piece.content.indices.push(known);
            }
        }
    }
    let speed = |layer: usize| match layer {
        SEA => lay.sea_speed,
        RIVER => lay.river_speed,
        FOAM => lay.foam_speed * 3.0,
        REVERSE_FOAM => lay.foam_speed * -2.0,
        _ => Vec2::ZERO,
    };
    let coat = |((layer, over), pieces): ((usize, bool), BTreeMap<_, Piece>)| Coat {
        material: COATS[layer],
        over,
        is_water: [SEA, RIVER, FOAM, REVERSE_FOAM].contains(&layer),
        shaded: layer != SNOW,
        speed: speed(layer),
        pieces: pieces.into_values().map(|piece| piece.content).collect(),
    };
    pieces.into_iter().map(coat).collect()
}

fn vertex(place: Vec3, normal: Vec3, uv: [f32; 2], look: [f32; 4]) -> Vertex {
    let tangent = (Vec3::X - normal * normal.x).normalize_or(Vec3::X);
    Vertex {
        position: place.into(),
        normal: normal.into(),
        // The other axis of the texture runs down the picture, which is towards -Y.
        tangent: tangent.extend(-1.0).into(),
        uv,
        color: look.map(|part| (part.clamp(0.0, 1.0) * 255.0).round() as u8),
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
        Lay {
            reach: 10.0,
            sea: 0.0,
            foam: 0.0,
            river: 0.0,
            sea_speed: Vec2::ZERO,
            foam_speed: Vec2::ZERO,
            river_speed: Vec2::ZERO,
        }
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
        // The later kind goes on into the triangles of the other one until their next corners.
        assert!(share(1.99, "map_snow") > 0.95 && share(2.01, "map_snow") == 1.0);
        assert!((share(1.5, "map_snow") - 0.5).abs() < 0.02);
    }

    #[test]
    fn beaches_and_foam_lie_where_land_and_sea_meet() {
        let coats = coats(&row(&[PLAIN, PLAIN, PLAIN, OCEAN, OCEAN]), &lay());
        let near = |x: f32| seen(&coats, Vec2::new(x, 0.3));
        assert_eq!(near(0.5), BTreeMap::from([("map_plain", 1.0)]));
        assert!(near(2.95)["map_shore"] > 0.9);
        let beach = near(2.01)["map_shore"];
        assert!((beach - 1.0 / 3.0).abs() < 0.02, "{beach}");
        // One kind of foam runs a quarter of a unit out, and the other one to the next corner.
        assert!(near(3.05)["map_reverse_foam"] > 0.7 && near(3.05)["map_ocean"] < 0.1);
        assert!(!near(3.5).contains_key("map_reverse_foam"));
        assert!((near(3.5)["map_foam"] - 0.5).abs() < 0.02);
        assert_eq!(near(4.5), BTreeMap::from([("map_ocean", 1.0)]));
    }

    #[test]
    fn the_sea_is_darker_far_from_the_coast() {
        let mut kinds = vec![OCEAN; 40];
        kinds[0] = PLAIN;
        let relief = row(&kinds);
        let spots = spots(&relief);
        let far: Vec<f32> = spots.iter().step_by(2).map(|spot| spot.from_coast).collect();
        assert_eq!(far[..5], [1.0, 0.0, 1.0, 2.0, 3.0]);
        let dark = |spot: &Spot| look(SEA, spot)[0] / spot.color.x * 2.0;
        assert!((dark(&spots[2]) - 1.0).abs() < 1e-6);
        assert!((dark(&spots[2 * 5]) - 4.0 / 6.0).abs() < 1e-6);
        assert!((dark(&spots[2 * 40]) - 1.0 / 6.0).abs() < 1e-6);
    }

    #[test]
    fn textures_lie_with_their_upper_edge_to_the_north() {
        let at = |x, y| uv(3, Vec3::new(x, y, 0.0), &lay());
        assert_eq!(
            [at(0.0, 0.0), at(5.0, 0.0), at(0.0, 5.0)],
            [[0.0, 1.0], [0.5, 1.0], [0.0, 0.5]]
        );
        let vertex = vertex(Vec3::ZERO, Vec3::Z, [0.0; 2], [1.0; 4]);
        let tangent = Vec3::from_slice(&vertex.tangent[..3]);
        let down = Vec3::Z.cross(tangent) * vertex.tangent[3];
        assert_eq!([tangent, down], [Vec3::X, -Vec3::Y]);
    }
}
