//! The game of a server: its module, its plugins and the scene of its mission. Nothing of it is drawn.

use anyhow::{Context, Result, anyhow};
use openwarband_assets::Library;
use openwarband_mission::Rulebook;
use openwarband_play::{
    Folder, Host, Language, Module, Options, Others, Play, ShapeId, Ticks, Translation, net::Note,
};
use openwarband_site::{Bodies, put_up};
use openwarband_stage::{day, scene::Place, stage::Content};
use std::{net::SocketAddr, path::PathBuf, sync::Arc};

/// What a server runs, and where.
#[derive(Clone, Debug)]
pub struct Setup {
    /// The folder of the game, and the name of the module in it.
    pub game: PathBuf,
    pub module: String,
    /// Where the server keeps its key, its players and its bans, and where scripts keep files.
    pub keeps: PathBuf,
    pub address: Option<SocketAddr>,
    /// Folders with plugins.
    pub plugins: Vec<PathBuf>,
    pub language: Language,
}

pub struct House {
    play: Play,
    game: PathBuf,
    module: String,
    library: Library,
    /// What stops people in the present scene, and at each prop of the module.
    walls: Option<ShapeId>,
    bodies: Option<Bodies>,
}

impl House {
    pub fn open(setup: Setup) -> Result<Self> {
        let folder = Folder::new(setup.game.join("Modules").join(&setup.module));
        let library = Library::open(&setup.game, &setup.module)?;
        let words = Translation::default();
        let mut module = Module::open_translated(folder, words)?;
        module.machine.storage = Some(setup.keeps.join("files"));
        module.shows_scenes = true;
        let opened = module.open_house(&setup.keeps, setup.address, None);
        opened.map_err(|why| anyhow!("{}", why.pick(setup.language)))?;
        let options = Options {
            folders: setup.plugins,
            language: setup.language,
            settings: Some(setup.keeps.join("settings.json")),
            ..Options::default()
        };
        let host = Host::with_world(options, |world| world.enter(module))?;
        Ok(Self {
            play: Play::new(host),
            game: setup.game,
            module: setup.module,
            library,
            walls: None,
            bodies: None,
        })
    }

    /// Where guests come in.
    pub fn address(&self) -> Option<SocketAddr> {
        let world = self.play.plugins.world();
        match &world.module.as_ref()?.others {
            Some(Others::Server(house)) => house.address().ok(),
            _ => None,
        }
    }

    /// Runs a line of the console.
    pub fn command(&mut self, line: &str, language: Language) -> Result<String> {
        let mut world = self.play.plugins.world_mut();
        let module = world.module.as_mut().context("the module is not there")?;
        match module.command(line) {
            Ok(said) => Ok(said.pick(language).to_owned()),
            Err(why) => Err(anyhow!("{}", why.pick(language))),
        }
    }

    /// Whether somebody has told it to end.
    pub fn quits(&self) -> bool {
        let world = self.play.plugins.world();
        let module = world.module.as_ref();
        match module.and_then(|module| module.others.as_ref()) {
            Some(Others::Server(house)) => house.console.quits,
            _ => true,
        }
    }

    /// One step of the game. The answer is what has happened that is worth a line.
    pub fn step(&mut self) -> Vec<String> {
        self.play.frame(Ticks::STEP);
        let mut lines = self.follow_mission();
        let host = &mut self.play.plugins;
        lines.extend(host.log().into_iter().map(|line| format!("[{}] {}", line.plugin, line.text)));
        lines.extend(host.problems().iter().map(ToString::to_string));
        let mut world = host.world_mut();
        let others = world.module.as_mut().and_then(|module| module.others.as_mut());
        if let Some(Others::Server(house)) = others {
            lines.extend(house.server.take_notes().iter().map(line));
        }
        lines
    }

    /// Loads the scene that scripts want, and lets the mission begin there.
    fn follow_mission(&mut self) -> Vec<String> {
        let Some(wanted) = self.play.plugins.world().mission_wanted() else { return vec![] };
        let went = wanted.map_err(|why| anyhow!("{why}")).and_then(|scene| self.go_into(&scene));
        match went {
            Ok(line) => vec![line],
            Err(error) => {
                let why = format!("{error:#}");
                self.play.plugins.refuse_mission(&why);
                vec![]
            }
        }
    }

    fn go_into(&mut self, scene: &str) -> Result<String> {
        if self.play.plugins.world().battle.rules.is_none() {
            let rules = Rulebook::open(&self.game, &self.module, &self.library);
            let rules = rules.map_err(|problem| anyhow!("{problem}"))?;
            self.play.plugins.world_mut().battle.rules = Some(Arc::new(rules));
        }
        let place = Place { scene: scene.to_owned(), ..Place::default() };
        let seen = day::visit(&self.library, place, [16, 16])?;
        let content = Content::new(&self.library, &seen)?;
        let placed = content.place.as_ref().context("the scene is not there")?;
        {
            let mut world = self.play.plugins.world_mut();
            let last = self.walls.take();
            let (walls, _) = put_up(&mut world, &self.library, placed, last, &mut self.bodies)?;
            self.walls = Some(walls);
        }
        self.play.plugins.begin_mission();
        Ok(format!("{scene}: {} triangles in the way", self.play.plugins.world().scene.triangles()))
    }
}

/// A note as a line of the console.
fn line(note: &Note) -> String {
    match note {
        Note::Came { number, name, identity, address } => {
            format!("+ {number} {name} {address} {identity}")
        }
        Note::Lost { number, why } => format!("? {number} {}", why.en),
        Note::Left { number, name } => format!("- {number} {name}"),
        Note::Refused { address, why } => format!("x {address} {}", why.en),
        Note::Said { number, text, is_for_team } => {
            format!("{} {number}: {text}", if *is_for_team { "(team)" } else { "(all)" })
        }
        Note::NotKept(why) => format!("! {why}"),
    }
}
