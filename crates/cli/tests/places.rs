//! Places of the game on the graphics card.
//!
//! `OPENWARBAND_REFERENCE` names the folder that `scenes.rs` describes, for the heights of the ground.

mod support;

use glam::Vec3;
use openwarband::{
    day,
    picture::Picture,
    place::{sky, towards_sun},
    scene::{Army, Effects, Place, Scene, ToneCurve, View},
    solid::Solid,
    stage::Stage,
    tour::{self, Plan},
};
use openwarband_render::{
    Api, Camera, Culled, DeviceOptions, Fog, Frame, Light, LightKind, Output, Renderer, TargetDesc,
    TargetFormat,
};
use std::{collections::BTreeMap, path::PathBuf};

fn grounds() -> Option<PathBuf> {
    let folder =
        std::env::var_os("OPENWARBAND_REFERENCE").expect("OPENWARBAND_REFERENCE names a folder");
    Some(PathBuf::from(folder).join("ground"))
}

/// Drivers choose the samples of anisotropic filtering, and choose differently for each API. So it is
/// off here.
fn renderer(api: Api) -> Renderer {
    let options =
        DeviceOptions { api, validation: true, anisotropy: 1, steady: true, ..Default::default() };
    let renderer = Renderer::new(&options).unwrap();
    // Without it, having no messages would mean nothing.
    assert!(renderer.adapter().validation, "{api:?} validation is not on, see README.md");
    renderer
}

/// Four frames of a thousand soldiers between the houses of the first village.
fn crowd(api: Api, occlusion_culling: bool) -> (Picture, Option<Culled>) {
    let library = support::library();
    let mut scene = Scene {
        size: [960, 540],
        place: Some(Place {
            scene: "scn_village_1".into(),
            grounds: grounds(),
            ..Default::default()
        }),
        army: Some(Army { soldiers: 1000, position: Some([195.0, 252.0]), ..Default::default() }),
        camera: View { fov: 60.0, far: 3000.0, near: 0.1, ..Default::default() },
        occlusion_culling,
        ..Default::default()
    };
    day::light(&mut scene, &library).unwrap();
    scene.camera.look([164.7, 244.8, 11.8], [0.88, 0.47, 0.0]);
    let mut renderer = renderer(api);
    let mut stage = Stage::new(&mut renderer, &library, &scene).unwrap();
    let desc = TargetDesc { size: scene.size, format: TargetFormat::Rgba8, shared: false };
    let target = renderer.create_target(&desc).unwrap();
    let time = |index: u32| index as f32 / 60.0;
    for index in 0..4u32 {
        let before = index.checked_sub(1).map(time);
        stage.render(&mut renderer, target, index, time(index), before).unwrap();
    }
    let pixels = renderer.read(target).unwrap();
    renderer.wait().unwrap();
    assert_eq!(renderer.messages(), [""; 0]);
    (Picture::new(scene.size, &pixels).unwrap(), renderer.culled())
}

#[test]
#[ignore = "needs OPENWARBAND_GAME, OPENWARBAND_REFERENCE and a graphics card"]
fn a_thousand_soldiers_look_the_same_on_both_backends() {
    let [vulkan, d3d11] = [Api::Vulkan, Api::Direct3d11].map(|api| crowd(api, true).0);
    let (difference, _) = vulkan.compare(&d3d11, [0; 4]).unwrap();
    println!("{difference:?}");
    assert!(difference.covered > 0.99);
    assert!(difference.mean < 0.02 && difference.largest <= 8);
}

fn check_culling(api: Api) {
    let (whole, none) = crowd(api, false);
    let (less, culled) = crowd(api, true);
    let culled = culled.unwrap();
    println!("{culled:?}");
    assert_eq!(none, None);
    let (difference, _) = whole.compare(&less, [0; 4]).unwrap();
    assert!(whole.pixels == less.pixels, "{difference:?}");
    // Most of the crowd stands behind houses and other people.
    assert!(culled.tested > 5000 && culled.drawn * 2 < culled.tested);
}

#[test]
#[ignore = "needs OPENWARBAND_GAME, OPENWARBAND_REFERENCE and a graphics card"]
fn leaving_out_hidden_soldiers_changes_no_pixel_on_vulkan() {
    check_culling(Api::Vulkan);
}

#[test]
#[ignore = "needs OPENWARBAND_GAME, OPENWARBAND_REFERENCE and a graphics card"]
fn leaving_out_hidden_soldiers_changes_no_pixel_on_direct3d() {
    check_culling(Api::Direct3d11);
}

/// The table says where the light comes from, and the sky is an image. High above a village, looking
/// towards the light, the sun of the image is near the middle.
#[test]
#[ignore = "needs OPENWARBAND_GAME and a graphics card"]
fn the_painted_sun_stands_where_the_light_comes_from() {
    let library = support::library();
    let mut renderer = renderer(Api::Vulkan);
    for hour in [6, 12] {
        let place = Place { scene: "scn_village_1".into(), hour, ..Default::default() };
        let mut scene = day::visit(&library, place, [256; 2]).unwrap();
        let sun = towards_sun(sky(&library.skies, hour).unwrap());
        scene.camera.look([200.0, 200.0, 900.0], sun.into());
        // So dark that only the disc of the sun is left.
        (scene.exposure, scene.tone_curve) = (0.01, ToneCurve::None);
        (scene.effects, scene.adaptation) = (Effects::NONE, None);
        let mut stage = Stage::new(&mut renderer, &library, &scene).unwrap();
        let desc = TargetDesc { size: scene.size, format: TargetFormat::Rgba8, shared: false };
        let target = renderer.create_target(&desc).unwrap();
        stage.render(&mut renderer, target, 0, 0.0, None).unwrap();
        let pixels = renderer.read(target).unwrap();
        let bright = (0..256 * 256).filter(|i| pixels[i * 4] > 128);
        let (count, x, y) =
            bright.fold((0, 0, 0), |(n, x, y), i| (n + 1, x + i % 256, y + i / 256));
        assert!(count > 0, "no sun at {hour}");
        // A picture of 60 degrees. Heights in the table differ from the images by up to 8.
        let [x, y] =
            [x, y].map(|sum| (sum as f32 / count as f32 / 128.0 - 1.0) * 30f32.to_radians().tan());
        let away = x.hypot(y).atan().to_degrees();
        println!("{count} pixels, {away:.1} degrees from the middle at {hour}");
        assert!(away < 10.0, "{away} degrees at {hour}");
    }
    assert_eq!(renderer.messages(), [""; 0]);
}

/// Whether a straight way goes through a triangle. Möller and Trumbore, 1997.
fn meets(from: Vec3, way: Vec3, [a, b, c]: [Vec3; 3]) -> bool {
    let (ab, ac, across) = (b - a, c - a, way.cross(c - a));
    let turn = 1.0 / ab.dot(across);
    let u = (from - a).dot(across) * turn;
    let side = (from - a).cross(ab);
    let v = way.dot(side) * turn;
    turn.is_finite()
        && u >= 0.0
        && v >= 0.0
        && u + v <= 1.0
        && (0.0..1.0).contains(&(ac.dot(side) * turn))
}

/// Floors, roofs and slopes from close by, in light that comes evenly from everywhere. So the picture
/// has the colours of the surfaces and nothing else, and comes from the textures on the card.
#[test]
#[ignore = "needs OPENWARBAND_GAME, OPENWARBAND_REFERENCE and a graphics card"]
fn surfaces_have_the_colour_that_scripts_are_told() {
    let library = support::library();
    let mut renderer = renderer(Api::Direct3d11);
    let desc = TargetDesc { size: [64; 2], format: TargetFormat::Rgba8, shared: false };
    let target = renderer.create_target(&desc).unwrap();
    let linear = |byte: u8| {
        let c = f32::from(byte) / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    // Vaults are only there for those who stand below them, so the castle ends under its own.
    let places = [
        ("scn_village_1", f32::INFINITY),
        ("scn_town_1_arena", f32::INFINITY),
        ("scn_town_1_tavern", f32::INFINITY),
        ("scn_castle_1_interior", 7.0),
    ];
    for (name, vault) in places {
        let place =
            Place { scene: name.into(), grounds: grounds(), grass: 0.0, ..Default::default() };
        let scene = day::visit(&library, place, [64; 2]).unwrap();
        let stage = Stage::new(&mut renderer, &library, &scene).unwrap();
        let looks = stage.looks();
        let names: Vec<&str> = looks.names().collect();
        let placed = stage.content().place.as_ref().unwrap();
        let solid = Solid::new(&library, placed, &mut BTreeMap::new()).unwrap();
        let middle = placed.entries[0].position;
        let near = solid.corners.as_chunks::<3>().0.iter().filter_map(|&[a, b, c]| {
            let (point, across) = ((a + b + c) / 3.0, (b - a).cross(c - a) / 2.0);
            // Large enough that the picture shows little else.
            let (area, normal) = (across.length(), across.normalize_or_zero());
            let normal = normal * normal.z.signum();
            let fits = area > 1.5 && normal.z > 0.7 && point.z < vault;
            let fits = fits && point.distance(middle) < 40.0;
            fits.then_some((point, normal))
        });
        // Without furniture that stands in the way of the camera.
        let near = near.filter(|&(point, normal)| {
            let [from, way] = [point + normal * 0.05, normal * 1.5];
            !solid.corners.as_chunks::<3>().0.iter().any(|corners| meets(from, way, *corners))
        });
        let near: Vec<(Vec3, Vec3)> = near.collect();
        let mut away: Vec<(f32, String)> = vec![];
        for &(point, normal) in near.iter().step_by((near.len() / 100).max(1)) {
            let Some(look) = looks.at(point, normal) else { continue };
            // A metre of the surface from top to bottom.
            let camera = Camera::look_at(
                point + normal * 1.5,
                point,
                2.0 * (1f32 / 3.0).atan(),
                1.0,
                0.05,
                50.0,
            );
            let moment = stage.moment(&camera, 0.0, None);
            // A light straight at it that shows its colour as it is.
            let light = Light {
                kind: LightKind::Directional,
                place: normal.into(),
                color: [std::f32::consts::PI; 3],
                range: 0.0,
                casts_shadow: false,
            };
            let frame = Frame {
                lights: &[light],
                sky: [0.0; 3],
                ground: [0.0; 3],
                sky_map: None,
                fog: Fog::default(),
                effects: openwarband_render::Effects::NONE,
                output: Output {
                    tone_curve: openwarband_render::ToneCurve::None,
                    ..Output::default()
                },
                ..stage.frame(camera, &moment, 0, 0.0, None)
            };
            renderer.render(target, &frame).unwrap();
            let pixels = renderer.read(target).unwrap();
            let sum = pixels.as_chunks::<4>().0.iter().fold([0.0; 3], |sum: [f32; 3], pixel| {
                [0, 1, 2].map(|c| sum[c] + linear(pixel[c]) / 4096.0)
            });
            let most = (0..3).map(|c| (sum[c] - look.color[c]).abs()).fold(0.0, f32::max);
            let bright = sum.into_iter().fold(0.02, f32::max);
            let text =
                format!("{} at {point}: {:?}, drawn {sum:?}", names[look.material], look.color);
            away.push((most / bright, text));
        }
        away.sort_by(|a, b| a.0.total_cmp(&b.0));
        let at = |share: f32| away[(away.len() as f32 * share) as usize].0;
        println!(
            "{name}: {} of {}, {:.3} {:.3} {:.3}",
            away.len(),
            near.len(),
            at(0.5),
            at(0.8),
            at(0.95)
        );
        away.iter().rev().take(6).for_each(|(far, text)| println!("  {far:.2} {text}"));
        assert!(away.len() > 20 && at(0.5) < 0.1 && at(0.8) < 0.2, "{name}");
        stage.destroy(&mut renderer).unwrap();
    }
    assert_eq!(renderer.messages(), [""; 0]);
}

/// Two seconds of the first tavern, from the middle of the room towards its fire bowls.
fn tavern(api: Api) -> Picture {
    let library = support::library();
    let place = Place { scene: "scn_town_1_tavern".into(), ..Default::default() };
    let mut scene = day::visit(&library, place, [960, 540]).unwrap();
    day::stand(&mut scene, &library, 0, 1.7).unwrap();
    let mut renderer = renderer(api);
    let mut stage = Stage::new(&mut renderer, &library, &scene).unwrap();
    let desc = TargetDesc { size: scene.size, format: TargetFormat::Rgba8, shared: false };
    let target = renderer.create_target(&desc).unwrap();
    for index in 0..120u32 {
        let time = |index: u32| index as f32 / 60.0;
        let before = index.checked_sub(1).map(time);
        stage.render(&mut renderer, target, index, time(index), before).unwrap();
    }
    let report = &stage.content().place.as_ref().unwrap().report;
    assert_eq!((report.particles, report.particles_drawn), (12, 12));
    let pixels = renderer.read(target).unwrap();
    renderer.wait().unwrap();
    assert_eq!(renderer.messages(), [""; 0]);
    Picture::new(scene.size, &pixels).unwrap()
}

#[test]
#[ignore = "needs OPENWARBAND_GAME and a graphics card"]
fn fires_burn_the_same_on_both_backends() {
    let [vulkan, d3d11] = [Api::Vulkan, Api::Direct3d11].map(tavern);
    // Nothing else in the room is as bright as this.
    let burns = vulkan.pixels.iter().filter(|[r, _, b, _]| *r > 200 && *r > b.saturating_add(60));
    assert!(burns.count() > 100);
    let (difference, _) = vulkan.compare(&d3d11, [0; 4]).unwrap();
    println!("{difference:?}");
    assert!(difference.mean < 0.05 && difference.outliers < 0.001);
}

/// The towns' arenas and taverns, on one renderer after each other.
fn check_tour(api: Api) {
    let library = support::library();
    let mut renderer = renderer(api);
    let mut visit = |only: &str| {
        let size = [320, 180];
        let only = only.into();
        let plan = Plan { grounds: grounds(), only, rounds: 1, size, pictures: None };
        tour::tour(&mut renderer, &library, &plan, |_| ())
    };
    let tours = [visit("_arena"), visit("_tavern")];
    let failed = tours.each_ref().map(|tour| tour.stops.iter().find_map(|s| s.error.clone()));
    assert_eq!(failed, [None, None]);
    assert_eq!(tours.each_ref().map(|tour| tour.stops.len()), [23, 22]);
    let said = tours.each_ref().map(|tour| tour.validation_messages.len());
    assert_eq!(said, [0, 0]);
}

#[test]
#[ignore = "needs OPENWARBAND_GAME, OPENWARBAND_REFERENCE and a graphics card"]
fn places_follow_each_other_on_vulkan() {
    check_tour(Api::Vulkan);
}

#[test]
#[ignore = "needs OPENWARBAND_GAME, OPENWARBAND_REFERENCE and a graphics card"]
fn places_follow_each_other_on_direct3d() {
    check_tour(Api::Direct3d11);
}
