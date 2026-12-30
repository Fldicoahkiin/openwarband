//! The light on the map of a campaign, from hour to hour.
//!
//! `skyboxes.txt` has the colours of the day, of dawn and dusk, and of the night. Scenes take one of them for the
//! hour in which they begin. On the map one passes into the next, and the sun goes over the sky from the east to the
//! west, as WSE2 has it. How high it stands at noon is what the table says of the day.

use crate::{
    day::{Air, USUAL_GROUND},
    place::{sky, towards_sun},
    scene::{Develop, LightSource, Scene, ToneCurve},
};
use anyhow::{Context, Result};
use glam::{Vec2, Vec3};
use openwarband_assets::{Library, Sky};
use std::f32::consts::PI;

/// What is done to the finished picture of the map.
const EFFECT: &str = "pfx_map_params";
/// Hours at which the colours are those of the night, of dawn and dusk, and of the day. In between they are mixed.
/// Scenes change from one to the next in the middle.
const HOURS: [(f32, [f32; 3]); 6] = [
    (4.0, [1.0, 0.0, 0.0]),
    (6.0, [0.0, 1.0, 0.0]),
    (8.0, [0.0, 0.0, 1.0]),
    (17.0, [0.0, 0.0, 1.0]),
    (19.0, [0.0, 1.0, 0.0]),
    (21.0, [1.0, 0.0, 0.0]),
];
/// Hours at which the sun rises and sets.
const UP: [f32; 2] = [5.0, 20.0];

/// Hour and weather on the map.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Weather {
    /// From 0 up to below 24.
    pub hour: f32,
    /// From 0 to 100.
    pub clouds: u32,
    pub haze: u32,
}

/// How much there is of the night, of dawn and dusk, and of the day.
fn parts(hour: f32) -> [f32; 3] {
    // Before the first of them and behind the last one it is night.
    let next = HOURS.iter().position(|(at, _)| hour < *at);
    let Some(next @ 1..) = next else { return HOURS[0].1 };
    let ((from, before), (to, after)) = (HOURS[next - 1], HOURS[next]);
    let share = (hour - from) / (to - from);
    std::array::from_fn(|n| before[n] + (after[n] - before[n]) * share)
}

/// Towards the sun, which is never lower than at dawn: shadows would have no end.
fn sun(hour: f32, noon: f32, dawn: f32) -> Vec3 {
    let way = ((hour - UP[0]) / (UP[1] - UP[0])).clamp(0.0, 1.0) * PI;
    let high = (noon * way.sin()).max(dawn).to_radians();
    (Vec2::from_angle(-way) * high.cos()).extend(high.sin())
}

/// Sets the light of a scene to that of the map.
pub fn light(scene: &mut Scene, library: &Library, weather: &Weather) -> Result<()> {
    let find = |hour| sky(&library.skies, hour, weather.clouds);
    // A module that leaves one of them out has another one instead.
    let any = library.skies.first().context("the table of skies is empty")?;
    let [night, dawn, day]: [&Sky; 3] = [0, 18, 12].map(|hour| find(hour).unwrap_or(any));
    let shares = parts(weather.hour);
    let mix = |of: &dyn Fn(&Sky) -> [f32; 3]| {
        let each = [night, dawn, day].map(|sky| Vec3::from(of(sky)));
        each.iter().zip(shares).map(|(color, share)| *color * share).sum::<Vec3>().to_array()
    };
    let fog = |sky: &Sky| [16, 8, 0].map(|shift| (sky.fog_color >> shift & 0xff) as f32 / 255.0);
    let air = Air::new(weather.haze, None, mix(&fog));
    let effect = library.picture_effect(EFFECT);
    let factors = effect.map_or([1.0; 3], |effect| effect.light);
    let colors = [mix(&|sky| sky.sun), mix(&|sky| sky.ambient)];
    let [bright, ambient, ground] = air.light(colors[0], colors[1], USUAL_GROUND);
    let sun = sun(weather.hour, day.sun_altitude, dawn.sun_altitude);
    let towards = towards_sun(night) * shares[0] + sun * (1.0 - shares[0]);
    let light = |towards: Vec3, color: [f32; 3], factor: f32| LightSource::Directional {
        towards: towards.normalize_or(Vec3::Z).into(),
        color: color.map(|color| color * factor * PI),
    };
    scene.lights = vec![light(towards, bright, factors[1])];
    let hemisphere = mix(&|sky| sky.hemisphere);
    if hemisphere != [0.0; 3] {
        scene.lights.push(light(Vec3::Z, hemisphere, 1.0));
    }
    scene.sky = ambient.map(|light| light * factors[0]);
    scene.ground = ground.map(|light| light * factors[0]);
    scene.gloss = factors[2];
    scene.fog_color = air.color.map(|number| number.powf(2.2));
    scene.fog_density = air.density();
    let [r, g, b] = scene.fog_color;
    scene.background = [r, g, b, 1.0];
    scene.tone_curve = ToneCurve::None;
    scene.encoded = true;
    scene.develop = effect.map(Develop::of);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_hour_has_its_share_of_day_and_night() {
        for hour in (0..240).map(|n| n as f32 / 10.0) {
            assert!((parts(hour).iter().sum::<f32>() - 1.0).abs() < 1e-5, "{hour}");
        }
        assert_eq!([parts(0.0), parts(4.0), parts(23.0)], [[1.0, 0.0, 0.0]; 3]);
        assert_eq!([parts(8.0), parts(12.0)], [[0.0, 0.0, 1.0]; 2]);
        assert_eq!(parts(6.0), [0.0, 1.0, 0.0]);
        assert_eq!(parts(18.0), [0.0, 0.5, 0.5]);
    }

    #[test]
    fn the_sun_goes_from_the_east_over_the_south_to_the_west() {
        let [morning, noon, evening] = [6.0, 12.5, 19.0].map(|hour| sun(hour, 60.0, 9.0));
        assert!(morning.x > 0.8 && evening.x < -0.8);
        assert!(noon.y < -0.4 && noon.x.abs() < 1e-3 && noon.z > morning.z);
        assert!((noon.z - 60f32.to_radians().sin()).abs() < 1e-5);
        assert!((sun(2.0, 60.0, 9.0).z - 9f32.to_radians().sin()).abs() < 1e-5);
    }
}
