//! Loads the places of a module one after the other on one device, and says what they lack.

use crate::{
    day,
    picture::Picture,
    scene::{Place, Scene, View},
    stage::Stage,
};
use anyhow::{Context, Result};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    time::Instant,
};
use wse3_assets::Library;
use wse3_render::{Renderer, TargetDesc, TargetFormat};

pub struct Plan {
    /// Folder with the heights of generated grounds.
    pub grounds: Option<PathBuf>,
    /// Only places whose name contains this.
    pub only: String,
    /// How often to go through them all.
    pub rounds: u32,
    pub size: [u32; 2],
    /// Where to put a picture of each place, seen from its first entry point.
    pub pictures: Option<PathBuf>,
}

/// One place.
#[derive(Debug, Default, Serialize)]
pub struct Stop {
    pub scene: String,
    pub indoors: bool,
    pub error: Option<String>,
    pub props: u32,
    pub plants: u32,
    pub grass: u32,
    pub draws: usize,
    pub ground: String,
    pub notes: Vec<String>,
    pub missing: BTreeMap<String, u32>,
    /// Milliseconds to load it, and to draw it for the first time.
    pub load: f64,
    pub frame: f64,
}

#[derive(Debug, Default, Serialize)]
pub struct Tour {
    pub adapter: String,
    /// Whether the validation layer was there to say anything.
    pub validation: bool,
    pub stops: Vec<Stop>,
    /// What some place asks for and the game does not have, with the places.
    pub missing: BTreeMap<String, BTreeSet<String>>,
    pub validation_messages: Vec<String>,
}

fn milliseconds(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

fn stop(renderer: &mut Renderer, library: &Library, plan: &Plan, name: &str) -> Result<Stop> {
    let mut scene = Scene {
        size: plan.size,
        place: Some(Place {
            scene: name.into(),
            grounds: plan.grounds.clone(),
            ..Default::default()
        }),
        camera: View { fov: 60.0, far: 3000.0, near: 0.1, ..Default::default() },
        ..Default::default()
    };
    day::light(&mut scene, library)?;
    // Some places have no entry point, and some no file at all.
    let first = library.scene_file(name).ok().and_then(|file| {
        let entries = file.objects.iter().filter(|o| o.kind == wse3_assets::ObjectKind::Entry);
        entries.map(|o| o.entry).min()
    });
    match first {
        Some(entry) => day::stand(&mut scene, library, entry, 2.2)?,
        None => scene.camera.look([0.0, 0.0, 30.0], [1.0, 1.0, -0.4]),
    }

    let start = Instant::now();
    let stage = Stage::new(renderer, library, &scene)?;
    renderer.wait()?;
    let load = milliseconds(start);
    let desc = TargetDesc { size: scene.size, format: TargetFormat::Rgba8, shared: false };
    let target = renderer.create_target(&desc)?;
    let start = Instant::now();
    let report = stage.render(renderer, target, 0, 0.0, None)?;
    renderer.wait()?;
    let frame = milliseconds(start);
    if let Some(folder) = &plan.pictures {
        let pixels = renderer.read(target)?;
        Picture::new(scene.size, &pixels)?.save(&folder.join(format!("{name}.png")))?;
    }

    let content = stage.content();
    let place = content.place.as_ref().map(|place| &place.report);
    let place = place.context("nothing was put up")?;
    let stop = Stop {
        scene: name.into(),
        indoors: place.indoors,
        error: None,
        props: place.props,
        plants: place.plants,
        grass: place.grass,
        draws: report.draws,
        ground: place.ground.clone(),
        notes: place.notes.clone(),
        missing: content.catalog.missing.clone(),
        load,
        frame,
    };
    renderer.destroy_target(target)?;
    stage.destroy(renderer)?;
    Ok(stop)
}

/// A place that fails does not end the tour. `done` hears about each of them.
pub fn tour(
    renderer: &mut Renderer,
    library: &Library,
    plan: &Plan,
    mut done: impl FnMut(&Stop),
) -> Tour {
    let adapter = renderer.adapter();
    let mut tour = Tour {
        adapter: format!("{} {}, {:?}", adapter.name, adapter.version, adapter.api),
        validation: adapter.validation,
        ..Default::default()
    };
    let chosen = |_| library.scenes.iter().filter(|scene| scene.name.contains(&plan.only));
    for scene in (0..plan.rounds).flat_map(chosen) {
        let name = &scene.name;
        let stop = stop(renderer, library, plan, name).unwrap_or_else(|error| Stop {
            scene: name.clone(),
            error: Some(format!("{error:#}")),
            ..Default::default()
        });
        for thing in stop.missing.keys() {
            tour.missing.entry(thing.clone()).or_default().insert(name.clone());
        }
        done(&stop);
        tour.stops.push(stop);
        tour.validation_messages.extend(renderer.messages());
    }
    tour
}
