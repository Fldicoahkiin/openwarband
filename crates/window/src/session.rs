//! One run of the program: plugins, what they draw, and what they report.

use crate::{
    draw::Drawer,
    models::Library,
    place::{Shapes, Wanted},
    yard::Yard,
};
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use wse3_play::{Host, Options, Play, Recording, Status, World};
use wse3_render::DeviceOptions;

pub struct Setup {
    /// Folders that hold plugins.
    pub plugins: Vec<PathBuf>,
    /// The ones to run, or none for all.
    pub only: Vec<String>,
    pub language: wse3_play::Language,
    pub settings: Option<PathBuf>,
    /// A scene of the game to put up.
    pub place: Option<Wanted>,
    pub replay: Option<Recording>,
    pub record: Option<PathBuf>,
    pub device: DeviceOptions,
    pub size: [u32; 2],
}

pub struct Session {
    pub play: Play,
    pub drawer: Drawer,
    record: Option<PathBuf>,
    /// The last line that a plugin's mistake was worth.
    pub trouble: Option<String>,
}

fn read_place(wanted: &Wanted) -> Result<Shapes> {
    let library = wse3_assets::Library::open(&wanted.game, &wanted.module)?;
    let shapes = Shapes::read(&library, wanted)?;
    println!("{}: {} entry points, {:?}", wanted.scene, shapes.entries.len(), shapes.counts);
    if !shapes.missing.is_empty() {
        println!("not in the module: {:?}", shapes.missing);
    }
    Ok(shapes)
}

fn put_into(world: &mut World, shapes: &Shapes) {
    let ids: Vec<_> = shapes.names.iter().map(|name| world.scene.material_id(name)).collect();
    let materials: Vec<_> = shapes.materials.iter().map(|&name| ids[name]).collect();
    world.scene.add_mixed_shape(&shapes.corners, &materials);
    for entry in &shapes.entries {
        let place = (entry.position.as_dvec3(), f64::from(entry.yaw));
        world.entries.entry(entry.number).or_insert(place);
    }
}

impl Session {
    pub fn new(setup: Setup) -> Result<Self> {
        let library = Library::default();
        let reader = library.clone();
        let options = Options {
            folders: setup.plugins,
            only: setup.only,
            language: setup.language,
            settings: setup.settings,
            models: Some(Box::new(move |path: &Path| {
                reader.load(path).map(|loaded| loaded.bones.clone()).map_err(|e| format!("{e:#}"))
            })),
            ..Options::default()
        };
        // Plugins ask for the scene from the start.
        let place = setup.place.as_ref().map(read_place).transpose()?;
        let host = Host::with_world(options, |world| {
            if let Some(shapes) = &place {
                put_into(world, shapes);
            }
        })?;
        let mut play = Play::new(host);
        if let Some(replay) = &setup.replay {
            play.input = replay.input();
        }
        if setup.record.is_some() {
            play.record();
        }
        let mut drawer = Drawer::new(&setup.device, setup.size, library)?;
        println!("{}", drawer.adapter());
        let bare = {
            let world = play.plugins.world();
            world.scene.triangles() == 0 && world.models().next().is_none()
        };
        if let Some(shapes) = &place {
            drawer.put_up(&Yard::plain(&shapes.corners, &shapes.materials), true)?;
        } else if bare {
            let yard = Yard::new();
            play.plugins.world_mut().scene.add_shape(&yard.corners(), "stone");
            drawer.put_up(&yard, false)?;
        }
        let mut session = Self { play, drawer, record: setup.record, trouble: None };
        session.report();
        for plugin in session.play.plugins.plugins() {
            let state = match plugin.status {
                Status::Running => "runs",
                Status::Off => "is switched off",
                Status::Refused(_) => "is not loaded",
                Status::Stopped(_) => "is stopped",
            };
            println!("{} {state}", plugin.id);
        }
        println!("{} triangles in the way", session.play.plugins.world().scene.triangles());
        Ok(session)
    }

    /// Prints what plugins have written and what went wrong with them.
    pub fn report(&mut self) {
        for line in self.play.plugins.log() {
            println!("[{}] {}", line.plugin, line.text);
        }
        for problem in self.play.plugins.problems() {
            let text = problem.to_string();
            eprintln!("{text}");
            self.trouble = text.lines().next().map(str::to_owned);
        }
    }

    pub fn draw(&mut self, part: f64) -> Result<()> {
        let step = self.play.clock().steps();
        self.drawer.draw(&self.play.plugins.world(), step, part)
    }

    /// Writes the recording, if one was asked for.
    pub fn finish(&self) -> Result<()> {
        if let (Some(path), Some(recording)) = (&self.record, self.play.recording()) {
            recording.write(path)?;
            println!("{} events in {}", recording.events.len(), path.display());
        }
        Ok(())
    }

    pub fn save_picture(&mut self, path: &Path) -> Result<()> {
        let mut pixels = self.drawer.pixels()?;
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        let [width, height] = self.drawer.size();
        let file = std::fs::File::create(path).with_context(|| path.display().to_string())?;
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(&pixels)?;
        println!("{}", path.display());
        Ok(())
    }
}
