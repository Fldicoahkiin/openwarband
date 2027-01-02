//! One run of the program: plugins, what they draw, and what they report.

use crate::{
    bench::Bench,
    costs::Costs,
    draw::Drawer,
    editing::{Editing, Keep, Label, Portrait, Sight, Work},
    errands, font, looks, memory, models,
    over::{Left, Over},
    people::People,
    pictures::Pictures,
    reach::Reach,
    remaster::Remaster,
    sight,
    sound::{Clips, Ears, Listening},
    visuals::{Wanted, Wearing},
    waiting::Waiting,
    yard::Yard,
};
use anyhow::{Context, Result};
use openwarband_agent::{Agent, Edited, Engine, Failure, Opening, Thing};
use openwarband_assets::Library;
use openwarband_mission::Rulebook;
use openwarband_play::{
    Errand, Folder, Host, Module, Online, Options, Play, Recording, Settings, ShapeId, Status,
    Ticks, Translation,
};
use openwarband_render::DeviceOptions;
use openwarband_screens::Shelf;
use openwarband_site::{self as place, Bodies, Visit};
use openwarband_stage::{
    Looks, day,
    place::Placed,
    scene::{Place, Scene, View},
    shelf::GameShelf,
    solid::Solid,
    stage::Content,
};
use openwarband_version::VERSION;
use openwarband_words::{Words, say};
use serde_json::{Map, Value};
use std::{
    cell::Cell,
    collections::BTreeMap,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

/// A module that is played.
#[derive(Clone)]
pub struct Campaign {
    pub module: Folder,
    /// Where its scripts keep files.
    pub files: PathBuf,
    /// Where its saved games are. Without it nothing is saved.
    pub saves: Option<PathBuf>,
    /// The language of its texts, by the name of the folder in `languages`.
    pub language: String,
    /// Begins with the main menu, and not with a new campaign.
    pub first_menu: bool,
    /// Where the player keeps his key and the servers that he knows. Without it he cannot go to any.
    pub online: Option<PathBuf>,
    /// The server that he goes to at once.
    pub join: Option<Join>,
}

/// A server and who goes there.
#[derive(Clone, Debug)]
pub struct Join {
    pub address: String,
    pub name: Option<String>,
    pub password: String,
}

#[derive(Clone)]
pub struct Setup {
    /// Folders that hold plugins.
    pub plugins: Vec<PathBuf>,
    /// The ones to run, or none for all.
    pub only: Vec<String>,
    pub language: openwarband_play::Language,
    pub settings: Option<PathBuf>,
    /// The module whose scripts run.
    pub campaign: Option<Campaign>,
    /// The files of the game, and a place in it to put up. Without the name of a scene there is none until a
    /// module goes into one.
    pub visit: Option<Visit>,
    /// The plugins that lie over the module, and a saved game.
    pub over: Option<Over>,
    /// Lets that place be changed, and says where the changes are kept.
    pub keep: Option<Keep>,
    /// Lets whoever sits at the window change it as well, and not only agents.
    pub by_hand: bool,
    /// Shows what stops people in that place instead of the place itself, each thing in a plain
    /// colour.
    pub solid: bool,
    /// Takes the pictures from here instead of from where the plugins want to.
    pub still: Option<View>,
    pub replay: Option<Recording>,
    pub record: Option<PathBuf>,
    pub device: DeviceOptions,
    /// The pack that changes the picture.
    pub visuals: Option<Wanted>,
    /// Folders with models and textures in place of those of the game, besides those of the plugins.
    pub remaster: Vec<PathBuf>,
    pub size: [u32; 2],
    pub listening: Listening,
    /// Lets agents play.
    pub agent: Option<Opening>,
    /// How much the window tells about how fast the game runs, in place of what the player has chosen last. See
    /// `picture.performance`.
    pub performance: Option<f64>,
}

impl Setup {
    /// What the next session begins with, after one that was begun with this. What the player has changed since
    /// stays changed, and a recording ends with the game that it is of.
    pub fn next(self, over: Over) -> Self {
        let lets_in = over.left.as_ref().is_some_and(|left| left.agent);
        let agent = self.agent.filter(|_| lets_in);
        if self.record.is_some() {
            println!("{}", say!("the recording ends here", "录制到这里为止"));
        }
        Self { agent, over: Some(over), replay: None, record: None, ..self }
    }

    /// Opens the files of the game, and what it takes to change the scene if that is wanted. Both have to
    /// be there for as long as the session.
    pub fn game(&mut self) -> Result<(Option<Library>, Option<Work>)> {
        let Some(visit) = &mut self.visit else { return Ok((None, None)) };
        let mut library = match &self.over {
            Some(over) => Library::open_module(&visit.game, &over.folder)?,
            None => Library::open(&visit.game, &visit.module)?,
        };
        let keep = self.keep.as_ref();
        let work = keep.map(|keep| Work::begin(&mut library, visit, keep));
        Ok((Some(library), work.transpose()?))
    }
}

/// The files that plugins have asked for.
#[derive(Clone, Default)]
pub(crate) struct Files {
    pub library: models::Library,
    pub pictures: Pictures,
    pub clips: Clips,
}

/// Says which plugins there are and what has become of each.
pub(crate) fn tell_plugins(host: &Host) {
    println!("{}", host.told());
    for plugin in host.plugins() {
        let state = match plugin.status {
            Status::Running => "runs",
            Status::Off => "is switched off",
            Status::Refused(_) => "is not loaded",
            Status::Stopped(_) => "is stopped",
        };
        println!("{} {state}", plugin.id);
    }
}

/// What every game of a session starts with.
pub(crate) struct Start {
    pub(crate) plugins: Vec<PathBuf>,
    pub(crate) only: Vec<String>,
    pub(crate) language: openwarband_play::Language,
    pub(crate) settings: Option<PathBuf>,
    pub(crate) campaign: Option<Campaign>,
    pub(crate) over: Option<Over>,
    /// What its screens are made of.
    pub(crate) shelf: Option<Rc<GameShelf>>,
    pub(crate) solid: Option<Solid>,
    /// What stops people in the place. It is the first shape of every game, and so has the same number.
    pub(crate) ground: Cell<Option<ShapeId>>,
    /// What the surfaces of the place look like.
    pub(crate) looks: Rc<Looks>,
    pub(crate) listening: Listening,
}

impl Start {
    /// A game before its first step. True if there is no place and no plugin has made one either,
    /// and it has got the yard.
    pub(crate) fn play(
        &self,
        files: &Files,
        placed: Option<&Placed>,
        values: Option<Settings>,
    ) -> Result<(Play, bool)> {
        let Files { library, pictures, clips } = files.clone();
        let (reader, names) = (library.clone(), library.clone());
        let options = Options {
            folders: self.plugins.clone(),
            only: self.only.clone(),
            language: self.language,
            settings: self.settings.clone(),
            module: self.over.as_ref().map(|over| over.desk.module().to_owned()),
            values,
            models: Some(Box::new(move |path: &Path| {
                reader.load(path).map(|loaded| loaded.bones.clone()).map_err(|e| format!("{e:#}"))
            })),
            materials: Some(Box::new(move |path: &Path| {
                names.materials(path).map_err(|e| format!("{e:#}"))
            })),
            sounds: Some(Box::new(move |path: &Path| clips.load(path).map(|clip| clip.seconds()))),
            images: Some(Box::new(move |path: &Path| pictures.load(path))),
            ..Options::default()
        };
        let open = |campaign: &Campaign| -> Result<Module> {
            let own = || campaign.module.clone();
            let folder = self.over.as_ref().map_or_else(own, |over| over.folder.clone());
            let words = Translation::open(&folder, &campaign.language);
            let mut module = Module::open_translated(folder, words)?;
            module.machine.storage = Some(campaign.files.clone());
            module.first_menu = campaign.first_menu;
            let notice = self.over.iter().flat_map(|over| &over.notice);
            module.notice = notice.map(ToString::to_string).collect::<Vec<_>>().join(" · ");
            module.saves = campaign.saves.clone();
            if let Some(folder) = &campaign.online {
                let online = Online::open(folder).with_context(|| folder.display().to_string());
                let mut online = online?;
                if let Some(Join { address, name, password }) = &campaign.join {
                    online.name = name.clone().unwrap_or(online.name);
                    online.go(address, password);
                }
                module.set_online(online);
            }
            module.reopens = self.over.as_ref().is_some_and(|over| over.reopens);
            module.shows_scenes = self.shelf.is_some();
            module.shelf = self.shelf.clone().map(|shelf| shelf as Rc<dyn Shelf>);
            if let Some(file) = self.over.as_ref().and_then(|over| over.saved.as_ref()) {
                module.go_on(file)?;
            }
            Ok(module)
        };
        let module = self.campaign.as_ref().map(open).transpose()?;
        // Plugins ask for the scene from the start.
        let host = Host::with_world(options, |world| {
            world.desk = self.over.as_ref().map(|over| over.desk.clone());
            if let Some(module) = module {
                world.enter(module);
            }
            if let (Some(solid), Some(placed)) = (&self.solid, placed) {
                self.ground.set(Some(place::fill(world, placed, solid)));
            }
            looks::show(world, &self.looks, &library);
        })?;
        // A module comes to a place of its own.
        let bare = self.shelf.is_none() && {
            let world = host.world();
            world.scene.triangles() == 0 && world.models().next().is_none()
        };
        if bare {
            let (yard, mut world) = (Yard::new(), host.world_mut());
            world.scene.add_shape(&yard.corners(), "stone");
            let stones = Looks::plain("stone", &yard.vertices);
            looks::show(&mut world, &Rc::new(stones), &library);
        }
        Ok((Play::new(host), bare))
    }
}

pub struct Session<'a> {
    pub play: Play,
    pub drawer: Drawer<'a>,
    start: Start,
    game: Option<&'a Library>,
    /// What stops people at each prop of the module, once a scene has asked for it.
    bodies: Option<Bodies>,
    visit: Option<Visit>,
    pub editing: Option<Editing<'a>>,
    wearing: Wearing,
    remaster: Remaster,
    ears: Ears,
    clips: Clips,
    record: Option<PathBuf>,
    /// Where the last frame was between two steps.
    pub part: f64,
    /// A picture has been drawn since the game went on.
    drawn: bool,
    /// The last line that a plugin's mistake was worth.
    pub trouble: Option<String>,
    costs: Costs,
    reach: Reach,
    /// The module has no map that can be shown.
    no_map: bool,
    people: People,
}

impl<'a> Session<'a> {
    /// `game` and `work` are what [`Setup::game`] gives.
    pub fn new(setup: Setup, game: Option<&'a Library>, work: Option<Work>) -> Result<Self> {
        let mut drawer = Drawer::new(&setup.device, setup.size, setup.still)?;
        println!("{}", drawer.adapter());
        // The place comes first: which of two surfaces in the same spot is seen depends on that.
        if let (Some(visit), Some(game)) = (&setup.visit, game)
            && !visit.place.scene.is_empty()
        {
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
        let editing = match (work, game, &setup.visit) {
            (Some(work), Some(game), Some(visit)) => {
                // The answers for an agent are in the language of its tools.
                let language = setup.agent.as_ref().map_or(setup.language, |agent| agent.language);
                Some(Editing::new(work, game, &visit.place.scene, language)?)
            }
            _ => None,
        };
        let shelf = match (&setup.campaign, &setup.visit, game) {
            (Some(campaign), Some(visit), Some(game)) => {
                let own = || campaign.module.clone();
                let folder = setup.over.as_ref().map_or_else(own, |over| over.folder.clone());
                let shelf = GameShelf::open(game, &visit.game, &folder, &campaign.language)?;
                let shelf = Rc::new(shelf);
                drawer.show_screens(shelf.clone(), game);
                Some(shelf)
            }
            _ => None,
        };
        let left = setup.over.as_ref().and_then(|over| over.left.as_ref());
        let pack_off = left.is_some_and(|left| left.pack_off);
        let start = Start {
            shelf,
            plugins: setup.plugins,
            only: setup.only,
            language: setup.language,
            settings: setup.settings,
            campaign: setup.campaign,
            over: setup.over,
            solid,
            ground: Cell::new(None),
            looks: Rc::new(drawer.looks().unwrap_or_default()),
            listening: setup.listening,
        };
        // A recording knows the values that it was made with if it knows what came of it.
        let values = setup.replay.as_ref().filter(|replay| !replay.results.is_empty());
        let values = values.map(|replay| replay.settings.clone());
        let left = start.over.as_ref().and_then(|over| over.left.as_ref());
        let values = values.or(left.map(|left| left.values.clone()));
        let files = Files {
            library: drawer.library.clone(),
            pictures: drawer.pictures.clone(),
            clips: clips.clone(),
        };
        let (mut play, bare) = start.play(&files, drawer.placed(), values)?;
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
            game,
            bodies: None,
            visit: setup.visit,
            editing,
            wearing: Wearing::new(setup.visuals, setup.device.api, pack_off),
            remaster: Remaster::new(setup.remaster),
            ears,
            clips,
            record: setup.record,
            part: 0.0,
            drawn: false,
            trouble: None,
            costs: Costs::default(),
            reach: Reach::default(),
            no_map: false,
            people: People::default(),
        };
        // The plugins have only just said what they are.
        if session.remaster.any(&session.play.plugins) {
            session.show_again()?;
        }
        session.report(None);
        tell_plugins(&session.play.plugins);
        println!("{} triangles in the way", session.play.plugins.world().scene.triangles());
        Ok(session)
    }

    fn files(&self) -> Files {
        Files {
            library: self.drawer.library.clone(),
            pictures: self.drawer.pictures.clone(),
            clips: self.clips.clone(),
        }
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
        for complaint in self.drawer.surfaces.complaints() {
            eprintln!("{complaint}");
            self.trouble = Some(complaint);
        }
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
        let stopped =
            |plugin: &openwarband_play::Plugin| matches!(plugin.status, Status::Stopped(_));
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
        println!("an agent can play with {access} access; the key is in {file}");
        Ok(agent)
    }

    /// One step of the game for an agent.
    pub fn step(&mut self, agent: &mut Agent) -> Result<()> {
        self.part = self.play.frame(Ticks::STEP).part;
        self.follow_mission();
        self.hear(Ticks::STEP.seconds())?;
        self.report(Some(agent));
        Ok(())
    }

    /// The module as the saved game needs it that the player has chosen, for another session. If that game cannot
    /// go on, the player is told why, and this session does. `agent` is whether agents still get in.
    pub fn reopening(&mut self, agent: bool) -> Option<Over> {
        let name = self.play.plugins.world_mut().module.as_mut()?.reopen.take()?;
        match self.start.over.as_ref()?.goes_on(&name) {
            Ok(over) => {
                let values = self.play.plugins.settings().clone();
                let pack_off = self.wearing.is_off();
                Some(Over { left: Some(Left { values, agent, pack_off }), ..over })
            }
            Err(error) => {
                let mut world = self.play.plugins.world_mut();
                world.module.as_mut()?.refuse_load(format!("{error:#}"));
                None
            }
        }
    }

    /// The player has the game before him, or has left it himself.
    pub fn got_going(&mut self) -> Result<()> {
        self.start.over.as_mut().map_or(Ok(()), Over::got_going)
    }

    /// Whether the player has chosen to leave the game.
    pub fn quits(&self) -> bool {
        self.play.plugins.world().module.as_ref().is_some_and(|module| module.quits)
    }

    /// Lets the sounds be heard that belong to the picture which is drawn next. `seconds` go by until
    /// the one after it.
    pub fn hear(&mut self, seconds: f64) -> Result<()> {
        self.ears.hear(&mut self.play.plugins.world_mut(), seconds)
    }

    /// Draws the moment that lies `part` of the way from the step before to the last one.
    pub fn draw(&mut self, part: f64) -> Result<()> {
        self.prepare()?;
        let step = self.play.clock().steps();
        self.drawer.draw(&self.play.plugins.world(), step, part)?;
        self.look_after();
        Ok(())
    }

    /// Lets the painter draw everything on its way to the last step, which takes `span`.
    pub(crate) fn tell(&mut self, span: Duration) -> Result<()> {
        self.prepare()?;
        let step = self.play.clock().steps();
        self.drawer.tell(&self.play.plugins.world(), step, span)?;
        self.look_after();
        Ok(())
    }

    /// Draws the last step, by the game or as the painter does.
    #[cfg(test)]
    pub(crate) fn draw_step(&mut self, as_told: bool) -> Result<()> {
        if !as_told {
            return self.draw(1.0);
        }
        self.prepare()?;
        let step = self.play.clock().steps();
        self.drawer.draw_as_told(&self.play.plugins.world(), step)?;
        self.look_after();
        Ok(())
    }

    /// Brings everything that is to be seen up to what it is now.
    fn prepare(&mut self) -> Result<()> {
        {
            let mut world = self.play.plugins.world_mut();
            let patient = self.drawer.surfaces.patient;
            for told in self.wearing.renew(&mut self.drawer, &mut world, patient) {
                eprintln!("{told}");
                self.trouble = Some(told.to_string());
            }
        }
        if self.remaster.changed(&self.play.plugins)
            && let Err(error) = self.drawer.forget_map().and_then(|()| self.show_again())
        {
            println!("{error:#}");
        }
        if let Some(made) = self.drawer.remade().filter(|made| self.remaster.has_grown(made))
            && let Some(trouble) = self.remaster.follow(made)
        {
            self.trouble = Some(trouble);
        }
        self.follow_people(self.drawer.surfaces.patient)?;
        self.drawn = true;
        self.follow_map();
        Ok(())
    }

    /// Lets the game know what it needs to know of a picture.
    fn look_after(&mut self) {
        let [eye, _] = self.drawer.eye();
        self.play.plugins.world_mut().seen_from(eye);
        self.run_errands();
    }

    /// Does what scripts want of the computer of the player. The picture that is there now is what they see of it.
    fn run_errands(&mut self) {
        let errands = match &mut self.play.plugins.world_mut().module {
            Some(module) => module.take_errands(),
            None => return,
        };
        for errand in errands {
            let done = match errand {
                Errand::Address(address) => errands::open_address(&address),
                Errand::Picture(path, how) => self.drawer.pixels().and_then(|pixels| {
                    errands::keep_picture(&path, how, pixels, self.drawer.size())
                }),
            };
            if let Err(error) = done {
                println!("{error:#}");
            }
        }
    }

    /// Shows the map of the campaign while the player is on it. Without one that can be read, only the names on it
    /// are left, and the reason is written down once.
    fn follow_map(&mut self) {
        let world = self.play.plugins.world();
        let shown = world.module.as_ref().is_some_and(Module::on_map);
        self.drawer.show_map(shown);
        let (Some(campaign), Some(game)) = (&self.start.campaign, self.game) else { return };
        if !shown || self.start.shelf.is_none() || self.no_map {
            return;
        }
        let own = || campaign.module.clone();
        let folder = self.start.over.as_ref().map_or_else(own, |over| over.folder.clone());
        let packs = || self.remaster.packs(&self.play.plugins);
        match self.drawer.load_map(game, &folder, packs, &world.parameters) {
            Ok(false) => {}
            Ok(true) => {
                let made = self.drawer.map_remade();
                let trouble =
                    made.and_then(|made| self.remaster.follow_map(made, &self.play.plugins));
                self.trouble = trouble.or(self.trouble.take());
            }
            Err(error) => {
                eprintln!("no map: {error:#}");
                self.no_map = true;
            }
        }
    }

    /// Draws until edges are smooth. Shaders that are still being made are waited for.
    fn settle(&mut self) -> Result<()> {
        let patient = std::mem::replace(&mut self.drawer.surfaces.patient, true);
        let drawn = (0..PICTURES).try_for_each(|_| self.draw(self.part));
        self.drawer.surfaces.patient = patient;
        drawn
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

    /// Loads the scene again from where the draft is kept, and puts it in place of the one that is there. The
    /// game goes on in it.
    fn load(&mut self) -> Result<()> {
        let (Some(visit), Some(game)) = (&self.visit, self.game) else { return Ok(()) };
        let scene = day::visit(game, visit.place.clone(), self.drawer.size())?;
        let content = self.content(game, &scene)?;
        self.fill(&content)?;
        self.show(content, &scene)
    }

    /// What a scene holds, with what packs have in place of it.
    fn content(&mut self, game: &'a Library, scene: &Scene) -> Result<Content<'a>> {
        Content::with(game, self.remaster.open(&self.play.plugins), scene)
    }

    /// Loads what is seen once more, and nothing else. The game goes on in it.
    fn show_again(&mut self) -> Result<()> {
        let (Some(place), Some(game)) = (self.drawer.place(), self.game) else { return Ok(()) };
        let scene = day::visit(game, place, self.drawer.size())?;
        let content = self.content(game, &scene)?;
        if self.play.plugins.world().sight().is_some() {
            return self.show_mission(content, &scene);
        }
        self.show(content, &scene)
    }

    /// Puts what stops people into the world.
    fn fill(&mut self, content: &Content) -> Result<()> {
        let placed = content.place.as_ref().context("the scene is not there")?;
        let mut world = self.play.plugins.world_mut();
        let (library, last) = (content.catalog.library, self.start.ground.take());
        let (shape, solid) = place::put_up(&mut world, library, placed, last, &mut self.bodies)?;
        self.start.ground.set(Some(shape));
        self.start.solid = Some(solid);
        Ok(())
    }

    fn show(&mut self, content: Content<'a>, scene: &Scene) -> Result<()> {
        self.drawer.enter_with(content, scene)?;
        self.start.looks = Rc::new(self.drawer.looks().unwrap_or_default());
        if let Some(trouble) = self.drawer.remade().and_then(|made| self.remaster.follow(made)) {
            self.trouble = Some(trouble);
        }
        let mut world = self.play.plugins.world_mut();
        looks::show(&mut world, &self.start.looks, &self.drawer.library);
        Ok(())
    }

    /// The folder of the module that is played or whose scene is there.
    pub fn module_name(&self) -> Option<&str> {
        let over = self.start.over.as_ref().map(|over| over.desk.module());
        over.or_else(|| self.visit.as_ref().map(|visit| &*visit.module))
    }

    /// The name of the scene that is there.
    pub fn place_name(&self) -> Option<String> {
        self.drawer.place().map(|place| place.scene).filter(|scene| !scene.is_empty())
    }

    /// The folder in `languages` for texts over the game while no module runs.
    pub fn texts(&self) -> &'static str {
        match self.start.language {
            openwarband_play::Language::English => "en",
            openwarband_play::Language::Chinese => "cns",
        }
    }

    /// Whether anything can be written over the game, which takes the letters of the game. They are fetched if
    /// there is only a scene so far.
    pub fn can_write(&mut self) -> Result<bool> {
        if let (false, Some(visit), Some(game)) =
            (self.drawer.has_screens(), &self.visit, self.game)
        {
            let folder = Folder::of(&visit.game, &visit.module);
            let shelf = GameShelf::open(game, &visit.game, &folder, self.texts())?;
            self.drawer.show_screens(Rc::new(shelf), game);
        }
        Ok(self.drawer.has_screens())
    }

    /// Goes into the scene of a mission if scripts want one. Whoever lets the game go on calls this behind it.
    /// If that goes wrong, the menu opens again, and the log says why.
    pub fn follow_mission(&mut self) {
        self.look_up_screens();
        let Some(wanted) = self.play.plugins.world().mission_wanted() else { return };
        self.drawer.waiting = Waiting::new(&self.play.plugins.world());
        let went = wanted
            .map_err(|why| why.to_string())
            .and_then(|scene| self.go_into(&scene).map_err(|error| format!("{scene}: {error:#}")));
        self.drawer.waiting = None;
        if let Err(why) = went {
            self.play.plugins.refuse_mission(&why);
        }
    }

    /// Looks up the meshes of screens that nobody has drawn yet. Buttons can only be touched where these are.
    fn look_up_screens(&mut self) {
        if std::mem::take(&mut self.drawn) {
            return;
        }
        let world = self.play.plugins.world();
        let (Some(shelf), Some(game), Some(module)) = (&self.start.shelf, self.game, &world.module)
        else {
            return;
        };
        let size = self.drawer.size().map(|edge| edge as f32);
        if world.wants_pointer() {
            loop {
                openwarband_screens::draw(&module.machine.screens, &**shelf, size);
                if !shelf.supply(game) {
                    break;
                }
            }
        }
    }

    /// Loads a scene, lets the mission begin there, and dresses everybody who comes. Nothing changes before the
    /// scene is read.
    fn go_into(&mut self, name: &str) -> Result<()> {
        let (Some(visit), Some(game)) = (&self.visit, self.game) else {
            // This writes down why it cannot begin.
            self.play.plugins.begin_mission();
            return Ok(());
        };
        self.drawer.wait(0.0)?;
        if self.play.plugins.world().battle.rules.is_none() {
            let own = || Folder::of(&visit.game, &visit.module);
            let folder = self.start.over.as_ref().map_or_else(own, |over| over.folder.clone());
            let rules = Rulebook::open_module(&visit.game, &folder, game);
            let rules = rules.map_err(|problem| anyhow::anyhow!("{problem}"))?;
            self.play.plugins.world_mut().battle.rules = Some(Arc::new(rules));
        }
        self.drawer.wait(0.3)?;
        let mut place = Place { scene: name.to_owned(), ..visit.place.clone() };
        let weather = {
            let mut world = self.play.plugins.world_mut();
            let machine = world.module.as_mut().map(|module| &mut module.machine);
            let machine = machine.context("no module is there")?;
            place.change = machine.scene_change(machine.state.campaign.next.scene);
            machine.sight.skies = Some(sight::skies(game, &place)?);
            machine.weather()
        };
        let place = sight::place(&place, &weather);
        let mut scene = day::visit(game, place.clone(), self.drawer.size())?;
        let mut content = self.content(game, &scene)?;
        self.drawer.wait(0.7)?;
        self.fill(&content)?;
        self.visit.iter_mut().for_each(|visit| visit.place = place.clone());
        if !self.play.plugins.begin_mission() {
            return self.show(content, &scene);
        }
        // Scripts may have chosen another hour or another sky before anybody saw the scene.
        let chosen =
            self.play.plugins.world().sight().map(|own| sight::place(&place, &own.weather));
        if let Some(chosen) = chosen.filter(|chosen| *chosen != place) {
            scene = day::visit(game, chosen, self.drawer.size())?;
            content = self.content(game, &scene)?;
        }
        self.show_mission(content, &scene)
    }

    /// Shows the scene of a mission, with everybody who is in it.
    fn show_mission(&mut self, mut content: Content<'a>, scene: &Scene) -> Result<()> {
        content.bring_particles()?;
        self.show(content, scene)?;
        self.people = People::default();
        self.follow_people(true)
    }

    /// Dresses those who have come into the mission, and lets those go who have gone.
    fn follow_people(&mut self, patient: bool) -> Result<()> {
        let Some(game) = self.game else { return Ok(()) };
        self.people.follow(&mut self.play.plugins, &mut self.drawer, game, patient)
    }

    /// Brings what is seen and what stops people up to the draft, if that has changed.
    pub fn renew(&mut self) -> Result<()> {
        let Some(editing) = self.editing.as_mut().filter(|editing| editing.changed) else {
            return Ok(());
        };
        editing.put()?;
        self.load()
    }

    /// Lets somebody at the window change the scene, and marks on the next picture what they do.
    pub fn edit_by_hand(&mut self, bench: &mut Bench, seconds: f64) {
        let Some(editing) = &mut self.editing else { return };
        if bench.on {
            bench.tick(seconds as f32, editing);
        }
        if let Err(error) = self.renew() {
            bench.note = Some(say!("{error:#}", "{error:#}"));
        }
        let Some(editing) = self.editing.as_mut().filter(|_| bench.on) else { return };
        bench.look(editing);
        self.drawer.over = bench.overlay(editing, self.drawer.size());
        self.drawer.look_from(Some(bench.view()));
    }

    /// Pictures of the scene for whoever changes it.
    fn sight(&mut self, sight: &Sight, labels: &[Label]) -> Result<(Vec<u8>, [u32; 2])> {
        let before = self.drawer.look_from(Some(sight.view.clone()));
        let haze = sight.plan.map(|_| self.drawer.set_haze(0.0));
        let one = |session: &mut Self| -> Result<(Vec<u8>, [u32; 2])> {
            if haze.is_some() {
                session.drawer.set_haze(0.0);
            }
            session.drawer.begin_again();
            session.settle()?;
            let pixels = session.drawer.pixels()?;
            Ok(smaller(&pixels, session.drawer.size(), sight.size[0]))
        };
        let mut seen = vec![];
        let drawn = (|| -> Result<()> {
            if sight.before
                && let Some(editing) = &mut self.editing
            {
                editing.put_before()?;
                self.load()?;
                seen.push(one(self)?);
                self.renew()?;
            }
            let (mut now, size) = one(self)?;
            for Label { at, text } in labels {
                font::write(&mut now, size, *at, text, sight.scale());
            }
            seen.push((now, size));
            Ok(())
        })();
        self.drawer.look_from(before);
        if let Some(Some(haze)) = haze {
            self.drawer.set_haze(haze);
        }
        self.drawer.begin_again();
        drawn?;
        let mut seen = seen.into_iter();
        let (first, size) = seen.next().context("nothing was drawn")?;
        let Some((second, _)) = seen.next() else { return Ok((first, size)) };
        Ok(beside(&first, &second, size))
    }

    /// One picture with a small one of each thing, and its number.
    fn sheet(&mut self, portraits: &[Portrait]) -> Result<Vec<u8>> {
        const EDGE: u32 = 192;
        const ACROSS: u32 = 6;
        let game = self.game.context("there are no files of the game")?;
        let shown = self.drawer.portraits(game, portraits, EDGE)?;
        let count = portraits.len() as u32;
        let size = [count.clamp(1, ACROSS) * EDGE, count.div_ceil(ACROSS).max(1) * EDGE];
        let mut sheet = vec![200u8; (size[0] * size[1] * 4) as usize];
        for (i, (portrait, pixels)) in portraits.iter().zip(&shown).enumerate() {
            let (x, y) = (i as u32 % ACROSS * EDGE, i as u32 / ACROSS * EDGE);
            for (row, line) in pixels.as_chunks::<{ EDGE as usize * 4 }>().0.iter().enumerate() {
                let at = (((y + row as u32) * size[0] + x) * 4) as usize;
                sheet[at..at + line.len()].copy_from_slice(line);
            }
            let text = portrait.number.to_string();
            let middle = [x as i32 + 12 + 5 * text.len() as i32, y as i32 + 14];
            font::write(&mut sheet, size, middle, &text, 2);
        }
        png(sheet, size)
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
        let files = self.files();
        let (mut play, _) = self.start.play(&files, self.drawer.placed(), Some(values))?;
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
        from: Option<openwarband_play::View>,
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
        let drawn = self.settle();
        let pixels = drawn.and_then(|()| self.drawer.pixels());
        if let Some(before) = before {
            self.drawer.look_from(before);
            self.drawer.begin_again();
        }
        let (pixels, size) = smaller(&pixels?, self.drawer.size(), width);
        Ok((png(pixels, size)?, size))
    }

    fn edit(&mut self, tool: &str, arguments: &Map<String, Value>) -> Result<Edited, Failure> {
        let size = self.drawer.size();
        let Some(editing) = &mut self.editing else {
            return Err(Failure::new(
                "no_scene",
                say!("no scene of the game is up that could be changed", "没有搭起可以改的场景"),
                say!("start the program with --game and --scene", "启动时写上 --game 和 --scene"),
            ));
        };
        match tool {
            "edit" => {
                let edited = editing.edit(arguments)?;
                self.renew().map_err(|error| not_drawn(&error))?;
                Ok(edited)
            }
            "find" => {
                let (mut edited, portraits) = editing.find(arguments)?;
                if !portraits.is_empty() {
                    let sheet = self.sheet(&portraits).map_err(|error| not_drawn(&error))?;
                    edited.picture = Some(sheet);
                }
                Ok(edited)
            }
            _ => {
                let sight = editing.sight(arguments, size)?;
                let none = (vec![], 0);
                let (labels, without) = if sight.numbers { editing.labels(&sight)? } else { none };
                let drawn = self.sight(&sight, &labels);
                let (pixels, [width, height]) = drawn.map_err(|error| not_drawn(&error))?;
                let mut told = Map::new();
                told.insert("width".into(), width.into());
                told.insert("height".into(), height.into());
                if without > 0 {
                    told.insert("without_number".into(), without.into());
                }
                if let Some(high) = sight.plan {
                    let wide = high * sight.size[0] as f32 / sight.size[1] as f32;
                    let metres = [wide, high].map(|v| (f64::from(v) * 10.0).round() / 10.0);
                    told.insert("metres".into(), metres.to_vec().into());
                }
                let picture = png(pixels, [width, height]).map_err(|error| not_drawn(&error))?;
                Ok(Edited { told, picture: Some(picture) })
            }
        }
    }
}

/// What did not work while a picture was made.
fn not_drawn(error: &anyhow::Error) -> Failure {
    Failure::new(
        "not_drawn",
        say!("{error:#}", "{error:#}"),
        say!("try again, or look at another place", "再试一次，或者换个位置"),
    )
}

/// Two pictures of the same size with a line between them.
fn beside(left: &[u8], right: &[u8], [width, height]: [u32; 2]) -> (Vec<u8>, [u32; 2]) {
    const LINE: u32 = 6;
    let bytes = width as usize * 4;
    let mut out = Vec::with_capacity((bytes * 2 + LINE as usize * 4) * height as usize);
    for (left, right) in left.chunks_exact(bytes).zip(right.chunks_exact(bytes)) {
        out.extend_from_slice(left);
        out.resize(out.len() + LINE as usize * 4, 255);
        out.extend_from_slice(right);
    }
    (out, [width * 2 + LINE, height])
}

/// A PNG file. The pixels come with blue first.
pub(crate) fn png(mut pixels: Vec<u8>, [width, height]: [u32; 2]) -> Result<Vec<u8>> {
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
