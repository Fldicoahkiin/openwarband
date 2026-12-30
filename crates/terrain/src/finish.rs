//! What the ground consists of, and what is done to it at the end.

use crate::{
    Code, Dice, EARTH, GREEN, LAYERS, RIVER_BED, ROCK, Terrain, kind, layered,
    region::{DESERT, DESERT_FOREST, FOREST, SNOW, SNOW_FOREST, STEPPE, STEPPE_FOREST},
};

/// A layer is seen at a corner if there is more of it than this.
const SEEN: f32 = 0.4;

/// The kinds of ground of a kind of country.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Country {
    pub earth: u16,
    /// What grows on the earth in patches.
    pub green: Option<u16>,
    /// The kind whose second material shows both of them at once.
    pub both: Option<u16>,
}

impl Country {
    pub fn of(code: Code) -> Self {
        let (earth, green, both) = match code.region() {
            STEPPE => (kind::EARTH, Some(kind::STEPPE), Some(kind::STEPPE)),
            SNOW | SNOW_FOREST => (kind::SNOW, None, None),
            DESERT | DESERT_FOREST => (kind::DESERT, None, None),
            FOREST => (kind::FOREST, Some(kind::TURF), Some(kind::FOREST)),
            STEPPE_FOREST => (kind::FOREST, Some(kind::STEPPE), None),
            _ => (kind::EARTH, Some(kind::TURF), Some(kind::TURF)),
        };
        Self { earth, green, both }
    }

    /// The kind whose colour the light has that comes back from the ground.
    pub fn usual(&self) -> u16 {
        self.both.unwrap_or(self.earth)
    }
}

/// Chooses the kind of ground of each layer by the kind of country.
pub fn kinds(ground: &mut Terrain, dice: &mut Dice) {
    let rock = if dice.number() % 2 == 1 { kind::BROWN_STONE } else { kind::GRAY_STONE };
    dice.number();
    let region = ground.code.region();
    if region == STEPPE {
        dice.number();
    }
    ground.barrenness = if matches!(region, DESERT | DESERT_FOREST) { 0.26 } else { 0.19 };
    let Country { earth, green, both } = Country::of(ground.code);
    ground.layers[ROCK] = Some(rock);
    ground.layers[EARTH] = Some(earth);
    ground.layers[GREEN] = green;
    ground.layers[RIVER_BED] = Some(kind::PEBBLES);
    ground.both = both;
}

/// Moves every corner towards the mean of those around it, by a random part of the way.
pub fn smooth(ground: &mut Terrain, dice: &mut Dice) {
    for (x, y) in ground.grid() {
        let height = ground.corner(x, y).height;
        let (mut sum, mut count) = (height, 1.0);
        for (_, x, y) in ground.around(x, y) {
            sum += ground.corner(x, y).height;
            count += 1.0;
        }
        let way = (sum / count - height).clamp(-10.0, 2.0);
        ground.corner_mut(x, y).height += dice.between(0.2, 0.6) * way;
    }
}

/// The corners of a square, around it.
fn corners(x: usize, y: usize) -> [(usize, usize); 4] {
    [(x, y), (x + 1, y), (x + 1, y + 1), (x, y + 1)]
}

/// Which three of its corners each triangle of a square has.
fn triangles(fold: bool) -> [[usize; 3]; 2] {
    if fold { [[0, 1, 2], [0, 2, 3]] } else { [[1, 3, 0], [1, 2, 3]] }
}

fn minus(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn unit(v: [f32; 3]) -> [f32; 3] {
    let length = dot(v, v).sqrt();
    if length <= 1e-10 { [0.0, 1.0, 0.0] } else { v.map(|along| along / length) }
}

/// Where a triangle faces.
fn facing([a, b, c]: [[f32; 3]; 3]) -> [f32; 3] {
    unit(cross(minus(b, a), minus(c, a)))
}

/// Works out where each triangle and each corner faces.
pub fn normals(ground: &mut Terrain, _: &mut Dice) {
    let across = ground.columns - 1;
    let mut sums = vec![[0.0; 3]; ground.corners.len()];
    for n in 0..ground.squares.len() {
        let corners = corners(n % across, n / across);
        let places = corners.map(|(x, y)| ground.place(x, y));
        let square = &mut ground.squares[n];
        for (side, triangle) in triangles(square.fold).into_iter().enumerate() {
            let normal = facing(triangle.map(|n| places[n]));
            square.normals[side] = normal;
            for (x, y) in triangle.map(|n| corners[n]) {
                let sum = &mut sums[y * ground.columns + x];
                *sum = [0, 1, 2].map(|n| sum[n] + normal[n]);
            }
        }
    }
    for (corner, sum) in ground.corners.iter_mut().zip(sums) {
        corner.normal = unit(sum);
    }
}

/// How much of each layer there is: rock where it is steep, green in patches on earth, and pebbles below
/// the water.
pub fn shares(ground: &mut Terrain, _: &mut Dice) {
    let barrenness = ground.barrenness;
    let (green, river) = (ground.layers[GREEN].is_some(), ground.code.river() != 0);
    for (x, y) in ground.grid() {
        let corner = ground.corner_mut(x, y);
        if corner.height <= 10_000.0 {
            let steep = ((1.0 - corner.normal[2]) - barrenness) * 12.0;
            corner.shares[EARTH] = 1.0 - steep.clamp(0.0, 1.0);
        }
        if green {
            // By the number of the corner. So the patches are the same on every ground.
            let [a, b, c] = layered(15.0, 0.6, 3, [x as f32, y as f32, 0.0]);
            let share = ((a + b + c) * 4.5 + 0.7).clamp(0.0, 1.0);
            corner.shares[GREEN] = corner.shares[EARTH] * share;
            if share > 0.99 {
                corner.shares[EARTH] = 0.0;
            }
        }
        if river && corner.height < 0.0 {
            corner.shares[RIVER_BED] = 1.0;
        }
    }
}

/// Chooses how each square is folded: so that a corner of another kind stands alone, or else outwards. Then
/// each triangle gets the layer that it has for whoever walks on it.
pub fn folds(ground: &mut Terrain, _: &mut Dice) {
    let across = ground.columns - 1;
    for n in 0..ground.squares.len() {
        let corners = corners(n % across, n / across);
        // The highest layer that is seen at each corner.
        let seen = corners.map(|(x, y)| {
            let shares = &ground.corner(x, y).shares;
            (1..LAYERS).rev().find(|n| shares[*n] > SEEN).unwrap_or(ROCK)
        });
        let differs = |n: usize| seen[n] != seen[(n + 1) % 4] && seen[n] != seen[(n + 3) % 4];
        let fold = if differs(3) {
            true
        } else if let Some(alone) = (0..3).rev().find(|n| differs(*n)) {
            alone == 1
        } else {
            let [here, right, opposite, up] = corners.map(|(x, y)| ground.place(x, y));
            let over = cross(minus(right, here), minus(up, here));
            dot(minus(opposite, here), over) <= 0.0
        };
        let square = &mut ground.squares[n];
        (square.fold, square.bends) = (fold, fold);
        square.layers = triangles(fold).map(|[a, b, c]| {
            [a, b].into_iter().map(|n| seen[n]).find(|layer| *layer > 0).unwrap_or(seen[c]) as u8
        });
    }
}

/// Whether four corners, around a square, lie almost in a plane. Such a square has the plain fold, between its
/// second and its last corner.
///
/// This is not in the published code. It was found in the heights and folds of 320 grounds of the running
/// original, where it decides every square but those on the very line.
pub fn level(corners: [[f32; 3]; 4]) -> bool {
    let [a, b] = triangles(true).map(|triangle| facing(triangle.map(|n| corners[n])));
    dot(a, b) >= 0.999
}

/// Gives the plain fold to the squares that are almost level.
pub fn planes(ground: &mut Terrain, _: &mut Dice) {
    let across = ground.columns - 1;
    for n in 0..ground.squares.len() {
        let places = corners(n % across, n / across).map(|(x, y)| ground.place(x, y));
        let square = &mut ground.squares[n];
        square.fold = square.bends && !level(places);
    }
}

/// Moves corners of bare rock up or down.
pub fn rough_rock(ground: &mut Terrain, dice: &mut Dice) {
    let cell = ground.cell;
    for corner in &mut ground.corners {
        if corner.shares[GREEN] + corner.shares[EARTH] < 0.5 {
            corner.height += dice.between(-0.5, 0.5) * (1.0 - corner.shares[EARTH]) * cell * 0.7;
        }
    }
    *dice = Dice::new(ground.code.plant_seed());
}

/// How much is seen of each layer on each square: the higher ones cover the lower ones.
pub fn squares(ground: &mut Terrain, _: &mut Dice) {
    let across = ground.columns - 1;
    for n in 0..ground.squares.len() {
        let mut sum = [0.0; LAYERS];
        for (x, y) in corners(n % across, n / across) {
            let mut left = 1.0;
            for layer in (0..LAYERS).rev() {
                let share = ground.corner(x, y).shares[layer] * left;
                sum[layer] += share * 0.25;
                left -= share;
            }
        }
        ground.squares[n].shares = sum;
    }
}

/// Metres that the tint of the ground is wide.
const TINT: f32 = 15.0;
/// How far its noise mostly goes to either side.
const TINT_SPREAD: f32 = 0.04;

/// Tints green country a little: some places greener, some yellow or violet. Painted ground stays as it is.
///
/// The original has such a noise too, and keeps its random numbers apart from those of the code. How wide it is, and
/// how strong, was read from pictures of 2,800 corners on white ground.
pub fn tint(ground: &mut Terrain, _: &mut Dice) {
    if ground.layers[GREEN].is_none() {
        return;
    }
    let mut dice = Dice::new(ground.code.seed() ^ ground.code.plant_seed());
    let from = [0; 3].map(|_| dice.share() * 10_000.0);
    for n in 0..ground.corners.len() {
        let (x, y) = (n % ground.columns, n / ground.columns);
        let place = ground.place(x, y);
        let [warm, green, _] =
            layered(TINT, 0.6, 2, [0, 1, 2].map(|n| place[n] + from[n])).map(|n| n / TINT_SPREAD);
        let blue = 0.76 * green + 0.65 * warm;
        let tint = [
            0.991 - 0.0265 * green - 0.0065 * green * green,
            1.0,
            0.998 - 0.0285 * blue - 0.006 * blue * blue,
        ];
        let bare = ground.paint.as_ref().map_or(1.0, |paint| paint.leaves(x, y));
        let color = &mut ground.corners[n].color;
        for (number, tint) in color.iter_mut().zip(tint) {
            let tint = 1.0 + (tint.clamp(0.8, 1.0) - 1.0) * bare;
            *number = (f32::from(*number) * tint).round() as u8;
        }
    }
}
