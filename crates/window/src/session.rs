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
use wse3_agent::{Agent, Engine, Opening, Thing};
use wse3_play::{Compiler, Host, Options, Play, Recording, Settings, Spent, Status, Ticks};
use wse3_render::DeviceOptions;
use wse3_stage::{day, scene::View, solid::Solid};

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
    /// Lets agents play.
    pub agent: Option<Opening>,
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

/// What every game of a session starts with.
struct Start {
    plugins: Vec<PathBuf>,
    only: Vec<String>,
    language: wse3_play::Language,
    settings: Option<PathBuf>,
    solid: Option<Solid>,
    listening: Listening,
}

impl Start {
    /// A game before its first step. True if there is no place and no plugin has made one either,
    /// and it has got the yard.
    fn play(
        &self,
        drawer: &Drawer,
        clips: &Clips,
        values: Option<Settings>,
    ) -> Result<(Play, bool)> {
        let (reader, clips) = (drawer.library.clone(), clips.clone());
        let pictures = drawer.pictures.clone();
        let options = Options {
            folders: self.plugins.clone(),
            only: self.only.clone(),
            language: self.language,
            settings: self.settings.clone(),
            values,
            models: Some(Box::new(move |path: &Path| {
                reader.load(path).map(|loaded| loaded.bones.clone()).map_err(|e| format!("{e:#}"))
            })),
            sounds: Some(Box::new(move |path: &Path| clips.load(path).map(|clip| clip.seconds()))),
            images: Some(Box::new(move |path: &Path| pictures.load(path))),
            ..Options::default()
        };
        // Plugins ask for the scene from the start.
        let host = Host::with_world(options, |world| {
            if let (Some(solid), Some(placed)) = (&self.solid, drawer.placed()) {
                place::fill(world, placed, solid);
            }
        })?;
        let bare = {
            let world = host.world();
            world.scene.triangles() == 0 && world.models().next().is_none()
        };
        if bare {
            host.world_mut().scene.add_shape(&Yard::new().corners(), "stone");
        }
        Ok((Play::new(host), bare))
    }
}

pub struct Session<'a> {
    pub play: Play,
    pub drawer: Drawer<'a>,
    start: Start,
    ears: Ears,
    clips: Clips,
    record: Option<PathBuf>,
    /// Where the last frame was between two steps.
    pub part: f64,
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
        let mut missing = BTreeMap::new();
        let solid = match (game, drawer.placed()) {
            (Some(game), Some(placed)) => Some(Solid::new(game, placed, &mut missing)?),
            _ => None,
        };
        let start = Start {
            plugins: setup.plugins,
            only: setup.only,
            language: setup.language,
            settings: setup.settings,
            solid,
            listening: setup.listening,
        };
        // A recording knows the values that it was made with if it knows what came of it.
        let values = setup.replay.as_ref().filter(|replay| !replay.results.is_empty());
        let values = values.map(|replay| replay.settings.clone());
        let (mut play, bare) = start.play(&drawer, &clips, values)?;
        if let Some(replay) = &setup.replay {
            play.replay(replay);
        }
        if setup.record.is_some() || setup.agent.is_some() {
            play.record();
        }
        if let Some(solid) = &start.solid {
            println!("in the way: {:?}", solid.counts);
            if !missing.is_empty() {
                println!("not in the game: {missing:?}");
            }
            if setup.solid {
                drawer.leave()?;
                drawer.put_up(&Yard::plain(&solid.corners, &solid.owners), true)?;
            }
        } else if bare {
            drawer.put_up(&Yard::new(), false)?;
        }
        let mut session = Self {
            play,
            drawer,
            start,
            ears,
            clips,
            record: setup.record,
            part: 0.0,
            trouble: None,
            costs: Costs::default(),
        };
        session.report(None);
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

    /// Prints what plugins have written and what went wrong with them, and tells it to the agent.
    pub fn report(&mut self, agent: Option<&mut Agent>) {
        let step = self.play.clock().steps();
        let host = &mut self.play.plugins;
        self.costs.add(host.spent(), step);
        let (lines, problems) = (host.log(), host.problems());
        for line in &lines {
            println!("[{}] {}", line.plugin, line.text);
        }
        self.clips.complaints().iter().for_each(|complaint| eprintln!("{complaint}"));
        for problem in &problems {
            let text = problem.to_string();
            eprintln!("{text}");
            self.trouble = text.lines().next().map(str::to_owned);
        }
        if let Some(agent) = agent {
            agent.hear(step, host, &lines, &problems);
        }
    }

    /// Lets agents in. Whoever gets the file with the token can play.
    pub fn open(&self, opening: &Opening) -> Result<Agent> {
        let things = self.start.solid.iter().flat_map(|solid| &solid.objects);
        let things = things.map(|object| Thing {
            name: object.name.clone(),
            low: object.low.as_dvec3(),
            high: object.high.as_dvec3(),
        });
        let place = self.drawer.placed().map_or("yard", |placed| placed.report.scene.as_str());
        let agent = Agent::open(opening, place.to_owned(), things.collect())?;
        let (access, file) = (opening.access.name(), agent.key_file().display());
        println!("an agent can play with the access of a {access}; the key is in {file}");
        Ok(agent)
    }

    /// One step of the game for an agent.
    pub fn step(&mut self, agent: &mut Agent) -> Result<()> {
        self.part = self.play.frame(Ticks::STEP).part;
        self.hear(Ticks::STEP.seconds())?;
        self.report(Some(agent));
        Ok(())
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
        let pixels = self.drawer.pixels()?;
        let png = png(pixels, self.drawer.size())?;
        std::fs::write(path, png).with_context(|| path.display().to_string())?;
        println!("{}", path.display());
        Ok(())
    }
}

/// Pictures that are drawn before one is kept, so that its edges are smooth.
const PICTURES: u32 = 16;

impl Engine for Session<'_> {
    fn play(&mut self) -> &mut Play {
        &mut self.play
    }

    fn fresh(&mut self, values: Settings) -> Result<Play> {
        let (mut play, _) = self.start.play(&self.drawer, &self.clips, Some(values))?;
        play.record();
        Ok(play)
    }

    fn adopt(&mut self, play: Play) -> Result<()> {
        // What was heard meanwhile is over, and so is what the game before has started.
        play.plugins.world_mut().take_sounds();
        if self.start.listening == Listening::Speakers {
            self.ears = Ears::new(&self.start.listening, self.clips.clone())?;
        }
        self.play = play;
        self.drawer.begin_again();
        Ok(())
    }

    fn picture(
        &mut self,
        width: u32,
        from: Option<wse3_play::View>,
    ) -> Result<(Vec<u8>, [u32; 2])> {
        let from = from.map(|from| {
            let fov = from.fov.to_degrees() as f32;
            let mut view = View { fov, near: 0.1, far: 3000.0, ..View::default() };
            view.look(from.place.as_vec3().into(), from.forward().as_vec3().into());
            view
        });
        let elsewhere = from.is_some();
        let before = elsewhere.then(|| self.drawer.look_from(from));
        self.drawer.begin_again();
        let drawn = (0..PICTURES).try_for_each(|_| self.draw(self.part));
        let pixels = drawn.and_then(|()| self.drawer.pixels());
        if let Some(before) = before {
            self.drawer.look_from(before);
            self.drawer.begin_again();
        }
        let (pixels, size) = smaller(&pixels?, self.drawer.size(), width);
        Ok((png(pixels, size)?, size))
    }
}

/// A PNG file. The pixels come with blue first.
fn png(mut pixels: Vec<u8>, [width, height]: [u32; 2]) -> Result<Vec<u8>> {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        pixel[3] = 255;
    }
    let mut out = vec![];
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(&pixels)?;
    Ok(out)
}

/// The same picture with at most this width. Each pixel is the middle of those that it stands for.
fn smaller(pixels: &[u8], [w, h]: [u32; 2], width: u32) -> (Vec<u8>, [u32; 2]) {
    if width >= w {
        return (pixels.to_vec(), [w, h]);
    }
    let height = (h * width).div_ceil(w).max(1);
    let mut out = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        let rows = y * h / height..((y + 1) * h / height).max(y * h / height + 1);
        for x in 0..width {
            let columns = x * w / width..((x + 1) * w / width).max(x * w / width + 1);
            let count = (rows.len() * columns.len()) as u32;
            for channel in 0..4 {
                let sum: u32 = rows
                    .clone()
                    .flat_map(|row| columns.clone().map(move |column| (row * w + column) * 4))
                    .map(|at| u32::from(pixels[at as usize + channel]))
                    .sum();
                out.push(((sum + count / 2) / count) as u8);
            }
        }
    }
    (out, [width, height])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_smaller_picture_has_the_middle_of_the_pixels() {
        // Two rows of four pixels, dark on the left and bright on the right.
        let pixels: Vec<u8> = [0, 20, 100, 200, 40, 60, 100, 200]
            .into_iter()
            .flat_map(|grey| [grey, grey, grey, 255])
            .collect();
        let (small, size) = smaller(&pixels, [4, 2], 2);
        assert_eq!(size, [2, 1]);
        assert_eq!(small, [30, 30, 30, 255, 150, 150, 150, 255]);
        assert_eq!(smaller(&pixels, [4, 2], 9), (pixels, [4, 2]));
    }
}
