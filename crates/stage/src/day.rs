//! The light of an hour, and the view from an entry point.

use crate::{
    place::{sky, towards_sun},
    scene::{LightSource, Place, Scene, SkyMap, ToneCurve, View},
};
use anyhow::{Context, Result};
use glam::Vec3;
use std::f32::consts::PI;
use wse3_assets::{Library, ObjectKind};

/// What makes a clear day look as in pictures of the game, which sets its exposure by itself.
const EXPOSURE: f32 = 1.6;
/// What the numbers of the table of skies come to. The table gives no units. These were measured on
/// the same surfaces in pictures of the game: ground and roofs for the sun, walls in the shade for
/// the ambient light, and the sky itself.
const SUN: f32 = 0.55;
const AMBIENT: [f32; 3] = [1.05, 0.95, 0.72];
const SKY: [f32; 3] = [5.5, 4.5, 6.3];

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
        // The table of skies says nothing about rooms. This is what pictures of them suggest.
        (scene.sky, scene.ground) = ([0.105; 3], [0.105; 3]);
        scene.background = [0.0, 0.0, 0.0, 1.0];
        scene.tone_curve = ToneCurve::Film;
        scene.exposure = EXPOSURE;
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
        strength: SKY,
        // The table's ambient light is all that comes from the sky.
        light: Some([0.0; 3]),
        high_range: true,
        ..Default::default()
    });
    scene.tone_curve = ToneCurve::Film;
    scene.exposure = EXPOSURE;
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
    let is_entry = |o: &&wse3_assets::Object| o.kind == ObjectKind::Entry && o.entry == entry;
    let object = file.objects.iter().find(is_entry);
    let object = object.with_context(|| format!("{} has no entry {entry}", place.scene))?;
    let [x, y, z] = object.position;
    scene.camera.look([x, y, z + above], object.axes[1]);
    Ok(())
}
