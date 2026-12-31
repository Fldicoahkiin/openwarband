//! A game without a window: its module, its plugins and the scene of its mission. Nothing of it is drawn. It is a
//! server, or a guest on one.

use anyhow::{Context, Result, anyhow};
use openwarband_assets::Library;
use openwarband_mission::Rulebook;
use openwarband_play::{
    Desk, Folder, Host, Key, Language, Module, Online, Options, Others, Places, Play, ShapeId,
    Ticks, Translation,
    net::{Going, Note},
};
use openwarband_screens::{Act, Kind, Spot, draw};
use openwarband_script::Machine;
use openwarband_site::{Bodies, put_up};
use openwarband_stage::{day, scene::Place, shelf::GameShelf, stage::Content};
use std::{net::SocketAddr, path::PathBuf, rc::Rc, sync::Arc};

/// What is played, and where its files are.
#[derive(Clone, Debug)]
pub struct Setup {
    /// The game, the module, and the setup with the plugins that lie over it.
    pub places: Places,
    /// Where a server keeps its key, its players and its bans, and a guest his key and the servers that he knows.
    /// Scripts keep files there, too.
    pub keeps: PathBuf,
    pub language: Language,
}

/// What a game without a window is.
#[derive(Clone, Debug)]
pub enum Part {
    /// Others come here, at this address.
    Server(SocketAddr),
    /// It goes to a server.
    Guest { address: String, name: String, password: String },
}

pub struct Game {
    play: Play,
    game: PathBuf,
    /// The module with everything that lies over it.
    folder: Folder,
    library: Library,
    /// What the screens of a guest are made of.
    shelf: Option<Rc<GameShelf>>,
    /// What stops people in the present scene, and at each prop of the module.
    walls: Option<ShapeId>,
    bodies: Option<Bodies>,
}

/// The size that screens are laid out for. Nobody sees them, but buttons lie somewhere.
const WINDOW: [f32; 2] = [1000.0, 750.0];

impl Game {
    pub fn open(setup: Setup, part: Part) -> Result<Self> {
        let Setup { places, keeps, language } = setup;
        let (game, folders, only) =
            (places.game.clone(), places.plugins.clone(), places.only.clone());
        let mut desk = Desk::open(places).map_err(anyhow::Error::msg)?;
        let laid = desk.laid().map_err(anyhow::Error::msg)?;
        for (plugin, problem) in &laid.refused {
            println!("{plugin}: {problem}");
        }
        if !laid.order.is_empty() {
            println!("{}", laid.order.join(", "));
        }
        let folder = laid.folder.clone();
        let library = Library::open_module(&game, &folder)?;
        let mut module = Module::open_translated(folder.clone(), Translation::default())?;
        module.machine.storage = Some(keeps.join("files"));
        module.shows_scenes = true;
        let mut shelf = None;
        match part {
            Part::Server(address) => {
                let opened = module.open_house(&keeps, Some(address), None);
                opened.map_err(|why| anyhow!("{}", why.pick(language)))?;
            }
            Part::Guest { address, name, password } => {
                let mut online = Online::open(&keeps)?;
                online.name = name;
                online.go(&address, &password);
                module.set_online(online);
                module.first_menu = true;
                let own = Rc::new(GameShelf::open(&library, &game, &folder, "en")?);
                module.shelf = Some(own.clone());
                shelf = Some(own);
            }
        }
        let options = Options {
            folders,
            only,
            language,
            settings: Some(keeps.join("settings.json")),
            module: Some(desk.module().to_owned()),
            ..Options::default()
        };
        let host = Host::with_world(options, |world| {
            world.desk = Some(desk);
            world.enter(module);
        })?;
        Ok(Self { play: Play::new(host), game, folder, library, shelf, walls: None, bodies: None })
    }

    /// How far a guest is. Nothing while his server is still being looked up, and once he has left it.
    pub fn going(&self) -> Option<Going> {
        let world = self.play.plugins.world();
        match &world.module.as_ref()?.others {
            Some(Others::Guest(away)) => Some(away.client.going.clone()),
            _ => None,
        }
    }

    /// The buttons that a guest can press now, by their texts, and where they are.
    pub fn buttons(&self) -> Vec<(String, [f32; 2])> {
        let world = self.play.plugins.world();
        let Some(module) = &world.module else { return vec![] };
        let (Some(shelf), screens) = (&module.shelf, &module.machine.screens) else {
            return vec![];
        };
        let mut open = screens.screens().iter().rev();
        let Some(screen) = open.find(|screen| !screen.read_only) else { return vec![] };
        let button = |spot: &Spot| {
            let part = screen.parts().get(spot.part as usize)?;
            let [left, lower, right, upper] = spot.edges;
            let is_button =
                matches!(part.kind, Kind::Button(_) | Kind::GameButton | Kind::InGameButton);
            let middle = [(left + right) / 2.0, (lower + upper) / 2.0];
            (is_button && part.shown).then(|| (part.text.clone(), middle))
        };
        let mut drawn = draw(screens, &**shelf, WINDOW);
        // The shelf knows some shapes only once somebody has asked for them.
        if self.shelf.as_ref().is_some_and(|own| own.supply(&self.library)) {
            drawn = draw(screens, &**shelf, WINDOW);
        }
        let spots = drawn.spots.iter().filter(|spot| spot.presentation == screen.presentation);
        spots.filter_map(button).collect()
    }

    /// Presses the first button with this in its text. False if there is none.
    pub fn press(&mut self, text: &str) -> bool {
        let buttons = self.buttons();
        let Some((_, middle)) = buttons.iter().find(|(own, _)| own.contains(text)) else {
            return false;
        };
        let mut world = self.play.plugins.world_mut();
        let Some(module) = &mut world.module else { return false };
        let Some(shelf) = module.shelf.clone() else { return false };
        for act in [Act::Move(*middle), Act::Down(0), Act::Up(0)] {
            let spots = draw(&module.machine.screens, &*shelf, WINDOW).spots;
            module.machine.touch(&act, &spots);
        }
        true
    }

    /// Holds a key down or lets it go, by the names of `docs/script.md`, such as `w` and `mouse_left`.
    pub fn hold(&mut self, key: &str, down: bool) {
        let Some(key) = Key::named(key) else { return };
        let now = self.play.clock().now();
        match down {
            true => self.play.input.press(key, now),
            false => self.play.input.release(key, now),
        }
    }

    /// Moves the mouse, to the right and down.
    pub fn turn(&mut self, by: [f64; 2]) {
        let now = self.play.clock().now();
        if let Some(mouse) = Key::named("mouse") {
            self.play.input.moved(mouse, by, now);
        }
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

    /// Does something with the module, for whoever builds a server of his own.
    pub fn with<T>(&mut self, does: impl FnOnce(&mut Machine) -> T) -> Option<T> {
        let mut world = self.play.plugins.world_mut();
        world.module.as_mut().map(|module| does(&mut module.machine))
    }

    /// Whether somebody has told it to end.
    pub fn quits(&self) -> bool {
        let world = self.play.plugins.world();
        let module = world.module.as_ref();
        match module.and_then(|module| module.others.as_ref()) {
            Some(Others::Server(house)) => house.console.quits,
            // A guest goes when his server is not there any more.
            _ => module
                .and_then(|module| module.online.as_ref())
                .is_none_or(|own| !own.trouble.en.is_empty()),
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
            let rules = Rulebook::open_module(&self.game, &self.folder, &self.library);
            let rules = rules.map_err(|problem| anyhow!("{problem}"))?;
            self.play.plugins.world_mut().battle.rules = Some(Arc::new(rules));
        }
        let change = {
            let world = self.play.plugins.world();
            let machine = world.module.as_ref().map(|module| &module.machine);
            machine.map(|own| own.scene_change(own.state.campaign.next.scene)).unwrap_or_default()
        };
        let place = Place { scene: scene.to_owned(), change, ..Place::default() };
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
