//! The light of an hour, and the view from an entry point.

use crate::{
    place::{sky, towards_sun},
    scene::{Adaptation, LightSource, Place, Scene, SkyMap, ToneCurve, View},
};
use anyhow::{Context, Result};
use glam::Vec3;
use openwarband_assets::{DayTime, Library, ObjectKind};
use std::f32::consts::PI;

/// What the numbers of the table of skies come to, next to a surface that shows its own colour. The
/// table gives no units. Pictures of two villages without bloom show the sun as bright as the table
/// says, on some twenty materials within a tenth, and a little more light in the shade.
const SUN: f32 = 1.0;
const AMBIENT: [f32; 3] = [1.66, 1.47, 1.37];
/// The sky itself, in nine pictures with a high range.
const SKY: f32 = 1.5;
/// Degrees. The sun is painted a quarter of a turn from where the table and the shadows in pictures of
/// the game have it, in every sky.
const SKY_TURN: f32 = -90.0;
/// The light from everywhere in rooms, about which the table says nothing. From six pictures of a tavern
/// and a castle.
const ROOM: [f32; 3] = [0.125; 3];

/// A place in the light of its hour, with a camera that sees near and far enough for it. The camera
/// still has to be put somewhere: see [`stand`] and [`View::look`].
pub fn visit(library: &Library, place: Place, size: [u32; 2]) -> Result<Scene> {
    let mut scene = Scene {
        size,
        place: Some(place),
        camera: View { fov: 60.0, far: 3000.0, near: 0.1, ..Default::default() },
        ..Default::default()
    };
    light(&mut scene, library)?;
    Ok(scene)
}

/// Sets sun, sky, ambient light and fog to those of the scene's place and hour.
///
/// In the unit of the table, a surface that faces a light of 1 shows its own colour.
pub fn light(scene: &mut Scene, library: &Library) -> Result<()> {
    let place = scene.place.as_ref().context("the scene is at no place")?;
    let site = library.scene(&place.scene)?;
    if site.indoors() {
        scene.lights = vec![];
        (scene.sky, scene.ground) = (ROOM, ROOM);
        scene.background = [0.0, 0.0, 0.0, 1.0];
        scene.tone_curve = ToneCurve::None;
        // Rooms lie well between the two. The door to a yard does not.
        scene.adaptation = Some(Adaptation { dark: -7.5, bright: -2.0, ..Default::default() });
        return Ok(());
    }
    let sky = sky(&library.skies, place.hour).context("the table has no sky for this hour")?;
    scene.lights = vec![LightSource::Directional {
        towards: towards_sun(sky).into(),
        color: sky.sun.map(|c| c * PI * SUN),
    }];
    let ambient = [0, 1, 2].map(|i| sky.ambient[i] * AMBIENT[i]);
    (scene.sky, scene.ground) = (ambient, ambient);
    scene.sky_map = Some(SkyMap {
        mesh: sky.mesh.clone(),
        strength: [SKY; 3],
        // The table's ambient light is all that comes from the sky.
        light: Some([0.0; 3]),
        high_range: true,
        turn: SKY_TURN,
        ..Default::default()
    });
    // The game shows light as it is, and cuts off what is brighter than white.
    scene.tone_curve = ToneCurve::None;
    // Open country by day lies between -3.2 and -1.8, and a night may stay dark.
    let dark = if sky.time() == DayTime::Night { -9.0 } else { -5.0 };
    scene.adaptation = Some(Adaptation { dark, bright: -0.5, ..Default::default() });
    Ok(())
}

impl View {
    pub fn look(&mut self, eye: [f32; 3], toward: [f32; 3]) {
        self.eye = eye;
        self.target = (Vec3::from(eye) + Vec3::from(toward)).into();
    }
}

/// Puts the eye above an entry point, looking where people who enter there look.
pub fn stand(scene: &mut Scene, library: &Library, entry: u32, above: f32) -> Result<()> {
    let place = scene.place.as_ref().context("the scene is at no place")?;
    let file = library.scene_file(&place.scene)?;
    let is_entry =
        |o: &&openwarband_assets::Object| o.kind == ObjectKind::Entry && o.entry == entry;
    let object = file.objects.iter().find(is_entry);
    let object = object.with_context(|| format!("{} has no entry {entry}", place.scene))?;
    let [x, y, z] = object.position;
    scene.camera.look([x, y, z + above], object.axes[1]);
    Ok(())
}
