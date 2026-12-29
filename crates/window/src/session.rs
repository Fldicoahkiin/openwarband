//! One run of the program: plugins, what they draw, and what they report.

use crate::{
    costs::Costs,
    draw::Drawer,
    looks, memory,
    place::{self, Visit},
    reach::Reach,
    sound::{Clips, Ears, Listening},
    yard::Yard,
};
use anyhow::{Context, Result};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    rc::Rc,
};
use wse3_agent::{Agent, Engine, Opening, Thing};
use wse3_play::{Host, Options, Play, Recording, Settings, Status, Ticks};
use wse3_render::DeviceOptions;
use wse3_stage::{Looks, day, scene::View, solid::Solid};
use wse3_version::VERSION;
use wse3_words::{Words, say};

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

/// What every game of a session starts with.
struct Start {
    plugins: Vec<PathBuf>,
    only: Vec<String>,
    language: wse3_play::Language,
    settings: Option<PathBuf>,
    solid: Option<Solid>,
    /// What the surfaces of the place look like.
    looks: Rc<Looks>,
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
            looks::show(world, &self.looks, &drawer.library);
        })?;
        let bare = {
            let world = host.world();
            world.scene.triangles() == 0 && world.models().next().is_none()
        };
        if bare {
            let (yard, mut world) = (Yard::new(), host.world_mut());
            world.scene.add_shape(&yard.corners(), "stone");
            let stones = Looks::plain("stone", &yard.vertices);
            looks::show(&mut world, &Rc::new(stones), &drawer.library);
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
    reach: Reach,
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
            looks: Rc::new(drawer.looks().unwrap_or_default()),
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
            reach: Reach::default(),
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
        self.reach.see(&host.world(), step);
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

    /// Names the plugins that were stopped, and how the player starts them again.
    pub fn stopped(&self) -> Option<String> {
        let stopped = |plugin: &wse3_play::Plugin| matches!(plugin.status, Status::Stopped(_));
        let plugins = self.play.plugins.plugins().filter(stopped);
        let names: Vec<String> = plugins.map(|plugin| plugin.id.to_owned()).collect();
        let (en, zh) = (names.join(", "), names.join("、"));
        let names = Words { en, zh };
        let text = say!(
            "stopped: {names} · press F5 to start again",
            "已停下：{names} · 按 F5 重新启动",
            names = names
        );
        (!names.en.is_empty()).then(|| text.pick(self.start.language).to_owned())
    }

    /// Lets agents in. Whoever gets the file with the token can play.
    pub fn open(&mut self, opening: &Opening) -> Result<Agent> {
        let things = self.start.solid.iter().flat_map(|solid| &solid.objects);
        let things = things.map(|object| Thing {
            name: object.name.clone(),
            low: object.low.as_dvec3(),
            high: object.high.as_dvec3(),
        });
        let place = self.drawer.placed().map_or("yard", |placed| placed.report.scene.as_str());
        let mut agent = Agent::open(opening, place.to_owned(), things.collect())?;
        // Before the first call is answered it knows what the plugins said when they were loaded.
        self.report(Some(&mut agent));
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

    fn tell_memory(&self) {
        let host = &self.play.plugins;
        let recording = say!(
            "the recording, and what is left of the one that is played",
            "录制，和还没有重放完的部分"
        );
        memory::print(
            host.memory() as u64,
            vec![
                (recording, self.play.recorded_bytes() as u64),
                (say!("sounds", "声音"), self.clips.bytes()),
                (say!("pictures", "图片"), self.drawer.pictures.bytes() as u64),
            ],
        );
        let (pieces, code) = host.compiled_code();
        let code = code as f64 / f64::from(1 << 20);
        println!(
            "    {}",
            say!(
                "{pieces} pieces of compiled Lua take {code:.1} MB beside that",
                "另外，编译好的 {pieces} 段 Lua 占 {code:.1} MB"
            )
        );
    }

    /// Clears garbage away and says in one line what is left, for runs of many hours.
    pub fn tell_hour(&mut self, hour: u64) -> Result<()> {
        self.play.plugins.clear_garbage()?;
        let when = say!("after {hour} h of play", "玩了 {hour} 小时");
        println!("{}", memory::line(when, self.play.plugins.memory() as u64));
        Ok(())
    }

    /// Prints what the plugins have cost, and writes the recording, if one was asked for.
    pub fn finish(&mut self) -> Result<()> {
        self.costs.print();
        self.reach.lines().iter().for_each(|line| println!("{line}"));
        self.tell_memory();
        self.ears.finish()?;
        if let (Some(path), Some(recording)) = (&self.record, self.play.recording()) {
            let recording = Recording { engine: VERSION.into(), ..recording };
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
