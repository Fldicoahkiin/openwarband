//! The ground around someone as his body feels it: stairs are a slope, and a kerb is a short ramp.

use crate::Ground;
use glam::{Vec2, Vec3, Vec3Swizzles};

/// How far around someone the ground counts, and how far apart it is looked at, in metres for a figure
/// of 1.8 m.
const AROUND: f32 = 0.5;
const APART: f32 = 0.125;
/// Places of the lattice to one side, and in a row of the memory.
const SIDE: i64 = 5;
const ROW: usize = 2 * SIDE as usize + 1;
/// The lattice is turned, so that it lies askew to what people build.
const ASKEW: Vec2 = Vec2::new(0.939_692_6, 0.342_020_1);
/// Up to this much above or below the slope that is there already, ground belongs to it. From the second
/// on it does not at all.
const FITS: [f32; 2] = [0.566, 0.6];
/// How far up it is looked for ground: what is higher than a step may still be too low for a wall.
const UP: f32 = 0.9;
/// The share of the ground around that has to be there to stand on.
const LEAST: f32 = 0.12;

/// How high the ground is at a place, and how much it rises for each metre along X and Y.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Footing {
    pub height: f32,
    pub slope: Vec2,
}

#[derive(Clone, Copy, Debug)]
struct Spot {
    place: [i64; 2],
    height: Option<f32>,
}

/// Remembers the ground, so that somebody who walks looks only at what is new.
#[derive(Clone, Debug, Default)]
pub(crate) struct Around {
    spots: Vec<Option<Spot>>,
    slope: Vec2,
    highest: f32,
    last: Option<Vec3>,
    /// Which spot is looked at again next.
    again: usize,
}

impl Around {
    /// How the ground rises that was last looked at.
    pub fn slope(&self) -> Vec2 {
        self.slope
    }

    /// How high the ground around is where it is highest.
    pub fn highest(&self) -> f32 {
        self.highest
    }

    /// The ground below and around a place. None if there is none within reach of a step.
    pub fn look(&mut self, ground: &dyn Ground, at: Vec3, height: f32) -> Option<Footing> {
        let size = height / 1.8;
        let far = self.last.is_none_or(|last| last.distance(at) > AROUND * size);
        if far || self.spots.is_empty() {
            self.spots = vec![None; ROW * ROW];
            self.slope = Vec2::ZERO;
        }
        self.last = Some(at);
        self.again = (self.again + 1) % self.spots.len();
        self.spots[self.again] = None;
        let mut found = self.fit(ground, at, size);
        if far {
            // What belongs to a steep slope shows once its direction is known.
            for _ in 0..3 {
                self.slope = found.map_or(Vec2::ZERO, |found| found.slope);
                found = self.fit(ground, at, size);
            }
        }
        self.slope = found.map_or(Vec2::ZERO, |found| found.slope);
        if found.is_none() {
            // In the air, what was out of reach a step ago may be within it now.
            self.last = None;
        }
        found
    }

    /// Lays a plane through the ground, for which what is near counts most.
    fn fit(&mut self, ground: &dyn Ground, at: Vec3, size: f32) -> Option<Footing> {
        let apart = APART * size;
        let own = Vec2::new(at.xy().dot(ASKEW), at.xy().dot(ASKEW.perp())) / apart;
        let middle = [own.x.round() as i64, own.y.round() as i64];
        let (mut whole, mut there) = (0.0, 0.0);
        let (mut away, mut high) = (Vec2::ZERO, 0.0);
        self.highest = f32::MIN;
        let (mut xx, mut xy, mut yy, mut rise) = (0.0, 0.0, 0.0, Vec2::ZERO);
        for i in -SIDE..=SIDE {
            for j in -SIDE..=SIDE {
                let place = [middle[0].wrapping_add(i), middle[1].wrapping_add(j)];
                let off = (Vec2::new(place[0] as f32, place[1] as f32) - own) * apart;
                let off = ASKEW * off.x + ASKEW.perp() * off.y;
                let share = 1.0 - off.length_squared() / (AROUND * size).powi(2);
                if share <= 0.0 {
                    continue;
                }
                let share = share * share;
                whole += share;
                let expected = self.slope.dot(off);
                let row = |n: i64| n.rem_euclid(ROW as i64) as usize;
                let spot = &mut self.spots[row(place[0]) * ROW + row(place[1])];
                let known = spot.filter(|spot| spot.place == place).unwrap_or_else(|| {
                    let from = at + off.extend(expected);
                    let floor = ground.under(from, UP * size, FITS[1] * size);
                    Spot { place, height: floor.map(|floor| floor.height) }
                });
                *spot = Some(known);
                let Some(height) = known.height.map(|height| height - at.z) else { continue };
                self.highest = self.highest.max(at.z + height);
                let beyond = ((height - expected).abs() / size - FITS[0]) / (FITS[1] - FITS[0]);
                let share = share * (1.0 - smooth(beyond));
                there += share;
                away += off * share;
                high += height * share;
                xx += off.x * off.x * share;
                xy += off.x * off.y * share;
                yy += off.y * off.y * share;
                rise += off * height * share;
            }
        }
        if there <= whole * LEAST {
            return None;
        }
        let (away, high) = (away / there, high / there);
        // With a little of level ground, for when there is only a narrow strip.
        let least = (0.05 * AROUND * size).powi(2);
        let (xx, yy) = (xx / there - away.x * away.x + least, yy / there - away.y * away.y + least);
        let xy = xy / there - away.x * away.y;
        let rise = rise / there - away * high;
        let slope = Vec2::new(yy * rise.x - xy * rise.y, xx * rise.y - xy * rise.x);
        let slope = slope / (xx * yy - xy * xy);
        Some(Footing { height: at.z + high - slope.dot(away), slope })
    }
}

/// From 0 to 1, without a jump in how fast it changes.
pub(crate) fn smooth(share: f32) -> f32 {
    let share = share.clamp(0.0, 1.0);
    share * share * (3.0 - 2.0 * share)
}
