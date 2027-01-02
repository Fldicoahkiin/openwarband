//! What the scripts of a module do to the picture of a mission: particles, lamps, the weather, and a colour that covers
//! everything.

use crate::painter::Turn;
use anyhow::Result;
use glam::{Affine3A, Mat3, Quat, Vec2, Vec3};
use openwarband_assets::{Library, PropLight};
use openwarband_play::{Holder, Hung, Position, Weather, World};
use openwarband_render::{Camera, Light, Piece, Run, SheetId, SheetKind};
use openwarband_stage::{
    Added, Flow,
    air::{Air, LowFog, Waves, Wind},
    place::lamp,
    scene::Place,
    stage::Stage,
};

/// The particle systems that the original lets fall from the sky.
const FALLING: [&str; 2] = ["psys_game_rain", "psys_game_snow"];
/// Numbers for them that nothing which a script has added gets.
const FALLING_NUMBERS: [u64; 2] = [u64::MAX, u64::MAX - 1];
/// How far above the eye they begin, as a share of the way that they fall.
const ABOVE: f32 = 0.6;

/// The place in the weather of a mission.
pub(crate) fn place(place: &Place, weather: &Weather) -> Place {
    let part = |color: u32, shift: u32| (color >> shift & 0xff) as f32 / 255.0;
    let color = weather.fog.and_then(|(_, color)| color);
    let [sun_light, ambient_light, ground_light] = weather.light;
    Place {
        hour: weather.hour,
        clouds: weather.clouds.clamp(0, 100) as u32,
        haze: weather.haze.clamp(0, 100) as u32,
        fog_distance: weather.fog.map(|(metres, _)| metres),
        fog_color: color.map(|color| [16, 8, 0].map(|shift| part(color, shift))),
        sky: weather.sky,
        sun_light,
        ambient_light,
        ground_light,
        air: Air {
            toward: weather.toward.map_or(0.0, |degrees| (degrees as f32).to_radians()),
            low_fog: weather.low_fog.map(|[base, depth, more]| LowFog { base, depth, more }),
            waves: weather.waves.map(|[height, length, speed]| Waves { height, length, speed }),
            wind: weather.wind.map(|[strength, gust, speed]| Wind { strength, gust, speed }),
        },
        ..place.clone()
    }
}

/// What has been shown of a mission so far.
#[derive(Default)]
pub(crate) struct Shown {
    /// The last burst.
    burst: u64,
    /// What covers the picture, and its colour there.
    veil: Option<(SheetId, [f32; 4])>,
}

fn frame(position: &Position) -> Affine3A {
    let axes = Mat3::from_cols_array_2d(&position.axes);
    Affine3A::from_mat3_translation(axes, position.place.into())
}

/// How bright a lamp is at a moment that flickers by this share, from one value to the next in so many seconds.
fn flickers(number: u64, share: f32, seconds: f32, time: f32) -> f32 {
    let steps = time / seconds.max(1.0 / 60.0);
    let value = |step: u64| {
        let mixed = (number << 32 ^ step).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        (mixed >> 40) as f32 / (1u64 << 24) as f32
    };
    let (step, part) = (steps as u64, steps.fract());
    1.0 - share * (value(step) * (1.0 - part) + value(step + 1) * part)
}

impl Shown {
    /// Shows the particles and lamps of this moment.
    pub fn follow(&mut self, stage: &mut Stage, world: &World, (camera, time): (&Camera, f32)) {
        let Some(sight) = world.sight() else {
            stage.decorate(&[], &[]);
            return;
        };
        let library = stage.content().catalog.library;
        let (mut added, mut lamps): (Vec<Added>, Vec<Light>) = (vec![], vec![]);
        for hanging in sight.hanging() {
            let holder = match hanging.holder {
                Holder::Place(position) => Some(frame(&position)),
                Holder::Item { agent, kind } => held(stage, world, agent, kind),
                // The stage has read these from the table by itself.
                Holder::Prop(_) if hanging.of_scene => None,
                Holder::Prop(prop) => world.prop_place(prop),
            };
            let Some(holder) = holder else { continue };
            match hanging.what {
                Hung::Particles { system, flow } => {
                    let Ok(system) = u32::try_from(system) else { continue };
                    let flow = match flow {
                        openwarband_play::Flow::Usual => Flow::Usual(1.0),
                        openwarband_play::Flow::Some { count, seconds } => {
                            Flow::Some { count: count as f32, seconds }
                        }
                    };
                    let place = holder * Affine3A::from_translation(hanging.offset.into());
                    let (number, color) = (hanging.number, hanging.color);
                    added.push(Added { number, system, place, color, flow });
                }
                Hung::Lamp { flicker, seconds, range } => {
                    let light = PropLight { color: hanging.color, offset: hanging.offset, flicker };
                    let bright = flickers(hanging.number, flicker, seconds, time);
                    let light = lamp(&holder, &light, bright);
                    lamps.push(Light { range: range.unwrap_or(light.range), ..light });
                }
            }
        }
        if !stage.indoors() {
            for (n, name) in FALLING.iter().enumerate() {
                let strength = sight.weather.falls[n] as f32 / 100.0;
                let system =
                    library.particle_systems.iter().position(|system| system.name == *name);
                let Some(system) = system.filter(|_| strength > 0.0) else { continue };
                let about = &library.particle_systems[system];
                let above = Vec3::NEG_Z * about.velocity[2] * about.life * ABOVE;
                // Wind takes along what falls, if a script has said where it blows.
                let wind = sight.weather.wind.map_or(0.0, |[_, _, speed]| speed);
                let falls = about.velocity[2].abs().max(1.0);
                let lean = sight.weather.toward.map_or(Quat::IDENTITY, |degrees| {
                    let away = Vec2::from_angle((degrees as f32).to_radians()) * (wind / falls);
                    Quat::from_rotation_arc(Vec3::NEG_Z, away.extend(-1.0).normalize())
                });
                let middle = Vec3::from(camera.position) + lean * above;
                added.push(Added {
                    number: FALLING_NUMBERS[n],
                    system: system as u32,
                    place: Affine3A::from_rotation_translation(lean, middle),
                    color: [2.55; 3],
                    flow: Flow::Usual(strength),
                });
            }
        }
        stage.decorate(&added, &lamps);
        for burst in sight.bursts().filter(|burst| burst.number > self.burst) {
            if let Ok(system) = u32::try_from(burst.system) {
                stage.burst(system, &frame(&burst.at), burst.strength);
            }
        }
        self.burst = sight.bursts().last().map_or(self.burst, |burst| burst.number);
    }

    /// The sheet that lies over the picture, if a script covers it with a colour.
    pub fn veil(
        &mut self,
        turn: &mut Turn,
        world: &World,
        size: [u32; 2],
    ) -> Result<Option<SheetId>> {
        let tint = world.sight().map_or([0.0; 4], |sight| sight.tint());
        if tint[3] <= 0.0 {
            return Ok(None);
        }
        let (sheet, shown) =
            self.veil.unwrap_or_else(|| (turn.renderer().create_sheet(), [0.0; 4]));
        if tint != shown {
            let [width, height] = size.map(|edge| edge as f32);
            let color = tint.map(|share| (share * 255.0).round() as u8);
            let piece = Piece::upright([0.0, 0.0, width, height], [0.0; 4], color);
            let run = Run { kind: SheetKind::Picture, picture: None, count: 1 };
            turn.renderer().update_sheet(sheet, &[piece], &[run])?;
        }
        self.veil = Some((sheet, tint));
        Ok(Some(sheet))
    }
}

/// Where an item is that somebody holds or wears, if it is to be seen.
fn held(stage: &Stage, world: &World, agent: i64, kind: u32) -> Option<Affine3A> {
    let agent = usize::try_from(agent).ok()?;
    stage.item(agent, world.shown_item(agent, kind)?)
}

/// The light of the sky over a scene, for scripts that ask for it.
pub(crate) fn skies(library: &Library, wanted: &Place) -> Result<openwarband_play::Skies> {
    let light = openwarband_stage::day::Daylight::new(library, &wanted.site(library)?);
    let wanted = wanted.clone();
    Ok(Box::new(move |weather| light.light(&place(&wanted, weather))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lamp_flickers_by_its_share_and_goes_from_one_value_to_the_next() {
        let bright: Vec<f32> = (0..300).map(|n| flickers(7, 0.4, 0.3, n as f32 / 60.0)).collect();
        assert!(bright.iter().all(|v| (0.6..=1.0).contains(v)));
        let [least, most] = [f32::min as fn(f32, f32) -> f32, f32::max]
            .map(|f| bright.iter().copied().reduce(f).unwrap());
        assert!(most - least > 0.2, "{least} to {most}");
        assert!(bright.windows(2).all(|two| (two[0] - two[1]).abs() < 0.03));
        assert_ne!(bright[40], flickers(8, 0.4, 0.3, 40.0 / 60.0));
        assert_eq!(flickers(7, 0.0, 0.0, 3.0), 1.0);
    }

    #[test]
    fn the_weather_of_a_mission_is_all_that_counts() {
        let before =
            Place { scene: "a".into(), fog_distance: Some(3.0), grass: 0.5, ..Place::default() };
        let weather = Weather {
            hour: 20,
            haze: 300,
            fog: Some((200.0, Some(0xff0080))),
            ..Weather::default()
        };
        let after = place(&before, &weather);
        assert_eq!((after.hour, after.haze, after.fog_distance), (20, 100, Some(200.0)));
        assert_eq!(after.fog_color, Some([1.0, 0.0, 128.0 / 255.0]));
        assert_eq!((after.grass, &*after.scene), (0.5, "a"));
        assert_eq!(place(&after, &Weather::default()).fog_distance, None);
    }
}
