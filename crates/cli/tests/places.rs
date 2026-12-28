//! Places of the game on the graphics card.
//!
//! `WSE3_REFERENCE` names the folder that `scenes.rs` describes, for the heights of the ground.

mod support;

use std::path::PathBuf;
use wse3::{
    day,
    picture::Picture,
    place::{sky, towards_sun},
    scene::{Army, Effects, Place, Scene, ToneCurve, View},
    stage::Stage,
    tour::{self, Plan},
};
use wse3_render::{Api, Culled, DeviceOptions, Renderer, TargetDesc, TargetFormat};

fn grounds() -> Option<PathBuf> {
    let folder = std::env::var_os("WSE3_REFERENCE").expect("WSE3_REFERENCE names a folder");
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
#[ignore = "needs WSE3_GAME, WSE3_REFERENCE and a graphics card"]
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
#[ignore = "needs WSE3_GAME, WSE3_REFERENCE and a graphics card"]
fn leaving_out_hidden_soldiers_changes_no_pixel_on_vulkan() {
    check_culling(Api::Vulkan);
}

#[test]
#[ignore = "needs WSE3_GAME, WSE3_REFERENCE and a graphics card"]
fn leaving_out_hidden_soldiers_changes_no_pixel_on_direct3d() {
    check_culling(Api::Direct3d11);
}

/// The table says where the light comes from, and the sky is an image. High above a village, looking
/// towards the light, the sun of the image is near the middle.
#[test]
#[ignore = "needs WSE3_GAME and a graphics card"]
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
#[ignore = "needs WSE3_GAME and a graphics card"]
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
#[ignore = "needs WSE3_GAME, WSE3_REFERENCE and a graphics card"]
fn places_follow_each_other_on_vulkan() {
    check_tour(Api::Vulkan);
}

#[test]
#[ignore = "needs WSE3_GAME, WSE3_REFERENCE and a graphics card"]
fn places_follow_each_other_on_direct3d() {
    check_tour(Api::Direct3d11);
}
