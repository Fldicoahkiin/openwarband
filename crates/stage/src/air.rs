//! What moving air does to a scene: waves on its water, plants that sway, and fog in low places. Scripts ask for it with
//! the operations of WSE2. A scene of the game has none of it.

use glam::{Affine3A, Mat3, Vec2, Vec3};
use openwarband_render as render;
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

/// Metres a second by which things fall faster each second. Long waves run faster than short ones by it.
const GRAVITY: f32 = 9.81;
/// Strips of water from one wave to the next, at least.
const STRIPS_A_WAVE: f32 = 12.0;
/// How wide strips can be, as powers of two metres.
pub(crate) const WIDTHS: std::ops::RangeInclusive<i32> = -4..=3;
/// Strips on each side of the eye. Beyond them, the water is level.
const STRIPS: i32 = 256;
/// The share of them in which the waves die away.
const DIES: f32 = 0.3;
/// The share of a gust that is different for each plant, and how many radians of that pass in a second.
const FLUTTER: f32 = 0.15;
const FLUTTERS: f32 = 2.3;

/// The air of a place, as scripts have set it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Air {
    /// Where waves and gusts go, in radians from +X towards +Y.
    pub toward: f32,
    pub low_fog: Option<LowFog>,
    pub waves: Option<Waves>,
    pub wind: Option<Wind>,
}

/// Fog that gets thicker below a height, over so many metres, until it is thicker by so many times.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LowFog {
    pub base: f32,
    pub depth: f32,
    pub more: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Waves {
    /// Metres from the lowest to the highest point, and from one crest to the next.
    pub height: f32,
    pub length: f32,
    /// How fast they run, compared with water of the world.
    pub speed: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Wind {
    /// Metres by which the tip of a plant moves at most.
    pub strength: f32,
    /// Metres from one gust to the next, and how many it goes in a second.
    pub gust: f32,
    pub speed: f32,
}

/// Where something stands that sways, and how high it is there.
#[derive(Clone, Copy, Debug)]
pub struct Sways {
    pub foot: Vec3,
    /// Away from the ground.
    pub up: Vec3,
    /// Without it, that of its mesh.
    pub height: Option<f32>,
}

/// A piece of level water, and by how much its texture goes on there.
pub(crate) struct Strip {
    pub place: Affine3A,
    pub uv_offset: [f32; 2],
    /// It is one of the two wide ones beyond the waves.
    pub is_rest: bool,
}

impl Waves {
    /// Radians of a wave in a metre, and how many of them have passed.
    fn runs(&self, time: f32) -> (f32, f32) {
        let number = TAU / self.length.max(0.1);
        let passes = self.speed * (GRAVITY * number).sqrt();
        (number, (f64::from(passes) * f64::from(time) % f64::from(TAU)) as f32)
    }

    /// How wide a strip of them is, as a power of two metres.
    pub(crate) fn width(&self) -> i32 {
        let widest = (self.length / STRIPS_A_WAVE).max(f32::MIN_POSITIVE).log2().floor() as i32;
        widest.clamp(*WIDTHS.start(), *WIDTHS.end())
    }

    pub(crate) fn swell(&self, toward: f32, time: f32) -> render::Swell {
        let (number, gone) = self.runs(time);
        let runs = Vec2::from_angle(toward) * number;
        render::Swell { runs: runs.into(), gone, slope: 0.5 * self.height * number }
    }

    /// The water around an eye. `reach` is how far the two wide pieces go, and the texture repeats once on `repeats`
    /// metres.
    pub(crate) fn strips(
        &self,
        (level, middle, reach): (f32, Vec2, f32),
        (eye, toward): (Vec3, f32),
        time: f32,
        repeats: f32,
    ) -> Vec<Strip> {
        let (number, gone) = self.runs(time);
        let width = (self.width() as f32).exp2();
        let along = Vec2::from_angle(toward);
        let across = along.perp();
        let here = (eye.truncate().dot(along) / width).floor() as i32;
        // Places on the line along which the waves run, and how high the water stands there.
        let at = |n: i32| n as f32 * width;
        let high = |n: i32| {
            let far = (n - here).abs() as f32 / STRIPS as f32;
            let left = ((1.0 - far) / DIES).clamp(0.0, 1.0);
            0.5 * self.height * left * (number * at(n) - gone).sin()
        };
        let side = across * middle.dot(across);
        let strip = |from: f32, [low, other]: [f32; 2], is_rest: bool| {
            let rises = if is_rest { 0.0 } else { (other - low) / width };
            let axes = Mat3::from_cols(along.extend(rises), across.extend(0.0), Vec3::Z);
            let place = (along * from + side).extend(level + low);
            Strip {
                place: Affine3A::from_mat3_translation(axes, place),
                uv_offset: [from / repeats, 0.0],
                is_rest,
            }
        };
        let waves =
            (here - STRIPS..here + STRIPS).map(|n| strip(at(n), [high(n), high(n + 1)], false));
        let ends = [at(here + STRIPS), at(here - STRIPS) - reach];
        waves.chain(ends.map(|from| strip(from, [0.0; 2], true))).collect()
    }
}

impl Wind {
    /// Where something is that stands there, pushed aside at this moment. `height` is that of its mesh.
    pub(crate) fn push(&self, sways: &Sways, toward: f32, time: f32, height: f32) -> Affine3A {
        let Sways { foot, up, height: own } = *sways;
        let along = Vec2::from_angle(toward);
        let gust = (foot.truncate().dot(along) - self.speed * time) / self.gust.max(0.1);
        let own_way = time * FLUTTERS + foot.x * 1.7 + foot.y * 2.9;
        let share =
            0.5 + 0.5 * ((1.0 - FLUTTER) * (gust.fract() * TAU).sin() + FLUTTER * own_way.sin());
        let push = (along * self.strength * share).extend(0.0) / own.unwrap_or(height).max(0.1);
        // Each point goes as far as it is high above the ground.
        let axes =
            Mat3::from_cols(Vec3::X + push * up.x, Vec3::Y + push * up.y, Vec3::Z + push * up.z);
        Affine3A::from_mat3_translation(axes, -push * up.dot(foot))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WAVES: Waves = Waves { height: 2.0, length: 30.0, speed: 1.0 };

    fn strips(waves: Waves, toward: f32, time: f32) -> Vec<Strip> {
        waves.strips(
            (3.0, Vec2::splat(50.0), 900.0),
            (Vec3::new(40.0, 7.0, 5.0), toward),
            time,
            20.0,
        )
    }

    #[test]
    fn strips_of_water_join_and_are_as_high_as_the_waves() {
        for toward in [0.0, 1.2, -2.5] {
            let all = strips(WAVES, toward, 1.7);
            let (rest, waves): (Vec<_>, Vec<_>) = all.iter().partition(|strip| strip.is_rest);
            assert_eq!((waves.len(), rest.len()), (512, 2));
            let end = |strip: &Strip, width: f32| strip.place.transform_point3(Vec3::X * width);
            for two in waves.windows(2) {
                assert!(end(two[0], 2.0).distance(end(two[1], 0.0)) < 1e-2);
            }
            // The wide ones go on where the waves have died away.
            assert!(end(waves[511], 2.0).distance(end(rest[0], 0.0)) < 1e-2);
            assert!(end(rest[1], 900.0).distance(end(waves[0], 0.0)) < 1e-2);
            let heights = waves.iter().map(|strip| strip.place.translation.z);
            let [low, high] = [f32::min as fn(f32, f32) -> f32, f32::max]
                .map(|least| heights.clone().reduce(least).unwrap());
            assert!((low - 2.0).abs() < 0.05 && (high - 4.0).abs() < 0.05, "{low} to {high}");
        }
    }

    #[test]
    fn long_waves_run_faster_and_the_light_on_them_goes_with_them() {
        // A wave of 30 metres goes 6.84 metres in a second.
        let (number, gone) = WAVES.runs(1.0);
        assert!((gone / number - 6.844).abs() < 1e-2);
        let other = Waves { length: 7.5, ..WAVES };
        assert!((other.runs(1.0).1 / other.runs(1.0).0 - 3.422).abs() < 1e-2);
        let swell = WAVES.swell(0.0, 1.0);
        assert_eq!((swell.runs, swell.gone), ([number, 0.0], gone));
        assert!((swell.slope - number).abs() < 1e-6);
    }

    #[test]
    fn a_plant_moves_at_its_tip_and_not_where_it_stands() {
        let wind = Wind { strength: 0.4, gust: 12.0, speed: 3.0 };
        let sways = Sways { foot: Vec3::new(5.0, 9.0, 2.0), up: Vec3::Z, height: None };
        let far = |time: f32, up: f32| {
            let at = sways.foot + Vec3::Z * up;
            wind.push(&sways, 0.0, time, 8.0).transform_point3(at) - at
        };
        for step in 0..200 {
            let time = step as f32 * 0.05;
            assert!(far(time, 0.0).length() < 1e-5);
            let tip = far(time, 8.0);
            assert!((-1e-4..=0.4001).contains(&tip.x) && tip.y == 0.0 && tip.z.abs() < 1e-5);
            assert!((far(time, 4.0).x - tip.x / 2.0).abs() < 1e-4);
        }
        let most = (0..200).map(|step| far(step as f32 * 0.05, 8.0).x).fold(0.0, f32::max);
        assert!(most > 0.35, "{most}");
    }

    #[test]
    fn strips_are_as_narrow_as_the_waves_ask_for() {
        let width = |length: f32| Waves { length, ..WAVES }.width();
        assert_eq!([1.0, 8.0, 30.0, 100.0, 0.0].map(width), [-4, -1, 1, 3, -4]);
    }
}
