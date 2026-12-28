//! One run of the program: plugins, what they draw, and what they report.

use crate::{
    draw::Drawer,
    place::{self, Visit},
    sound::{Clips, Ears, Listening},
    yard::Yard,
};
use anyhow::{Context, Result};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};
use wse3_play::{Compiler, Host, Options, Play, Recording, Spent, Status};
use wse3_render::DeviceOptions;
use wse3_stage::{day, scene::View};

pub struct Setup {
    /// Folders that hold plugins.
    pub plugins: Vec<PathBuf>,
    /// The ones to run, or none for all.
    pub only: Vec<String>,
    pub language: wse3_play::Language,
    pub settings: Option<PathBuf>,
    /// A place of the game to put up.
    pub visit: Option<Visit>,
    /// Shows what stops people in that place instead of the place itself, each thing in a plain
    /// colour.
    pub solid: bool,
    /// Takes the pictures from here instead of from where the plugins want to.
    pub still: Option<View>,
    pub replay: Option<Recording>,
    pub record: Option<PathBuf>,
    pub device: DeviceOptions,
    pub size: [u32; 2],
    pub listening: Listening,
}

/// A time, the number of the step in which it was spent, and what the compiler did meanwhile.
type Cost = (Duration, u64, Compiler);

/// What each plugin has cost in steps, and before pictures.
#[derive(Default)]
struct Costs(BTreeMap<(Rc<str>, bool), Vec<Cost>>);

impl Costs {
    fn add(&mut self, spent: Vec<Spent>, now: u64) {
        for Spent { plugin, step, time, compiler } in spent {
            let list = self.0.entry((plugin, step.is_none())).or_default();
            list.push((time, step.unwrap_or(now), compiler));
        }
    }

    fn print(&self) {
        let told = |c: &Compiler| {
            let at = c.at.as_ref().map(|at| format!(" at {at}")).unwrap_or_default();
            let Compiler { compiled, given_up, thrown_away, .. } = c;
            format!("compiled {compiled}, gave up {given_up}{at}, threw all away {thrown_away}")
        };
        for ((plugin, picture), list) in &self.0 {
            let mut all = Compiler::default();
            for (_, _, c) in list {
                all.compiled += c.compiled;
                all.given_up += c.given_up;
                all.thrown_away += c.thrown_away;
            }
            let mut list: Vec<&Cost> = list.iter().collect();
            list.sort_by_key(|cost| cost.0);
            let last = list.len() - 1;
            let ms = |time: Duration| time.as_secs_f64() * 1e3;
            let at = |share: f64| ms(list[(last as f64 * share) as usize].0);
            let what = if *picture { "before a picture" } else { "in a step" };
            println!("{plugin} {what}: {:.3} ms, 99 of 100 within {:.3}", at(0.5), at(0.99));
            println!("    in all: {}", told(&all));
            for (time, step, compiler) in list.iter().rev().take(5) {
                println!("    {:.2} ms in step {step}: {}", ms(*time), told(compiler));
            }
        }
    }
}

pub struct Session<'a> {
    pub play: Play,
    pub drawer: Drawer<'a>,
    ears: Ears,
    clips: Clips,
    record: Option<PathBuf>,
    /// The last line that a plugin's mistake was worth.
    pub trouble: Option<String>,
    costs: Costs,
}

impl<'a> Session<'a> {
    /// `game` is the library of `setup.visit`, if there is one.
    pub fn new(setup: Setup, game: Option<&'a wse3_assets::Library>) -> Result<Self> {
        let mut drawer = Drawer::new(&setup.device, setup.size, setup.still)?;
        println!("{}", drawer.adapter());
        // The place comes first: which of two surfaces in the same spot is seen depends on that.
        if let (Some(visit), Some(game)) = (&setup.visit, game) {
            let scene = day::visit(game, visit.place.clone(), setup.size)?;
            drawer.enter(game, &scene)?;
        }
        let clips = Clips::default();
        let ears = Ears::new(&setup.listening, clips.clone())?;
        let reader = drawer.library.clone();
        let options = Options {
            folders: setup.plugins,
            only: setup.only,
            language: setup.language,
            settings: setup.settings,
            models: Some(Box::new(move |path: &Path| {
                reader.load(path).map(|loaded| loaded.bones.clone()).map_err(|e| format!("{e:#}"))
            })),
            sounds: Some(Box::new({
                let clips = clips.clone();
                move |path: &Path| clips.load(path).map(|clip| clip.seconds())
            })),
            ..Options::default()
        };
        // Plugins ask for the scene from the start.
        let (mut solid, mut missing) = (None, BTreeMap::new());
        let host = Host::with_world(options, |world| {
            if let (Some(game), Some(placed)) = (game, drawer.placed()) {
                solid = Some(place::fill(world, game, placed, &mut missing));
            }
        })?;
        let solid = solid.transpose()?;
        let mut play = Play::new(host);
        if let Some(replay) = &setup.replay {
            play.input = replay.input();
        }
        if setup.record.is_some() {
            play.record();
        }
        let bare = {
            let world = play.plugins.world();
            world.scene.triangles() == 0 && world.models().next().is_none()
        };
        if let Some(solid) = solid {
            println!("in the way: {:?}", solid.counts);
            if !missing.is_empty() {
                println!("not in the game: {missing:?}");
            }
            if setup.solid {
                drawer.leave()?;
                drawer.put_up(&Yard::plain(&solid.corners, &solid.owners), true)?;
            }
        } else if bare {
            let yard = Yard::new();
            play.plugins.world_mut().scene.add_shape(&yard.corners(), "stone");
            drawer.put_up(&yard, false)?;
        }
        let mut session = Self {
            play,
            drawer,
            ears,
            clips,
            record: setup.record,
            trouble: None,
            costs: Costs::default(),
        };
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
        let step = self.play.clock().steps();
        self.costs.add(self.play.plugins.spent(), step);
        for line in self.play.plugins.log() {
            println!("[{}] {}", line.plugin, line.text);
        }
        self.clips.complaints().iter().for_each(|complaint| eprintln!("{complaint}"));
        for problem in self.play.plugins.problems() {
            let text = problem.to_string();
            eprintln!("{text}");
            self.trouble = text.lines().next().map(str::to_owned);
        }
    }

    /// Lets the sounds be heard that belong to the picture which is drawn next. `seconds` go by until
    /// the one after it.
    pub fn hear(&mut self, seconds: f64) -> Result<()> {
        self.ears.hear(&mut self.play.plugins.world_mut(), seconds)
    }

    pub fn draw(&mut self, part: f64) -> Result<()> {
        let step = self.play.clock().steps();
        self.drawer.draw(&self.play.plugins.world(), step, part)
    }

    /// Prints what the plugins have cost, and writes the recording, if one was asked for.
    pub fn finish(&mut self) -> Result<()> {
        self.costs.print();
        self.ears.finish()?;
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
