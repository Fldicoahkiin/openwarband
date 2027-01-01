//! Plugins: finding them, loading them, calling them and keeping them apart.

pub(crate) mod files;
mod functions;
mod game;
mod manifest;
mod options;
mod problem;
mod processor;
mod reference;
mod registry;
mod schema;
mod screens;
mod tableaus;
mod texts;
mod watchdog;

pub use functions::{ImageFiles, Line, Materials, Models, Skeleton, SoundFiles};
pub use manifest::{Choice, Manifest, Place, Said, Setting, Version, Wanted};
pub use problem::Problem;
pub use reference::{parameter_page, reference, signature, tool_reference};
pub use registry::{FUNCTIONS, Field, Function, Gives, HANDED, Handed, Kind, Text, VALUES};

use crate::{
    Change, Error, Event, Result, Settings, Ticks, World,
    battle::{self, Around, Walkable},
    people::{Blow, Bump, Who},
    status,
    surfaces::sentence,
    tuned::{Tunable, among},
    world::{Owner, Phase},
};
pub(crate) use functions::Shared;
use functions::Source;
use glam::Vec2;
use manifest::Order;
use mlua::{Lua, LuaOptions, StdLib, Table, Value};
use openwarband_table::{By, Given, Watched};
use openwarband_words::{Language, Words, say};
use processor::ThreadClock;
use std::{
    cell::{Ref, RefCell, RefMut},
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};
use watchdog::Watchdog;

// Links LuaJIT.
extern crate openwarband_luajit as _;

/// In the settings, the parameters of the engine stand under this name, where plugins have theirs.
pub const ENGINE: &str = "engine";

pub struct Options {
    /// Folders that hold plugins, each in a folder of its own. A later one wins.
    pub folders: Vec<PathBuf>,
    /// If there are any, only these plugins are looked at.
    pub only: Vec<String>,
    /// The module that is played, for plugins that name some.
    pub module: Option<String>,
    pub language: Language,
    /// The file that keeps what the player has set.
    pub settings: Option<PathBuf>,
    /// What settings have at the start instead of what is in that file.
    pub values: Option<Settings>,
    /// The longest that a plugin may take for one step or frame, and for loading.
    pub step_limit: Duration,
    pub load_limit: Duration,
    /// Bytes that all scripts may use together.
    pub memory: usize,
    /// Reads the bones of model files. Without it, plugins can only pass tables.
    pub models: Option<Models>,
    /// Names the materials of model files. Without it, nobody notices a name that is none.
    pub materials: Option<Materials>,
    /// Reads sound files. Without it, plugins may ask for sounds, and nothing looks into the files.
    pub sounds: Option<SoundFiles>,
    /// The same for pictures on particles.
    pub images: Option<ImageFiles>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            folders: vec![],
            only: vec![],
            module: None,
            language: Language::spoken(),
            settings: None,
            values: None,
            step_limit: Duration::from_millis(500),
            load_limit: Duration::from_secs(10),
            memory: 1 << 30,
            models: None,
            materials: None,
            sounds: None,
            images: None,
        }
    }
}

/// Errors in a row in one function after which its plugin is stopped.
const MOST_ERRORS: u32 = 5;

/// How often a plugin may take too long before it is stopped, if each time comes within `SOON` steps
/// after the one before. A single time can have a reason that goes away.
const MOST_LATE: u32 = 3;
const SOON: u64 = 600;

/// Lua and scripts within it may go deep: a function that calls itself through `string.gsub` uses
/// the stack of the thread. Use the plugins in a thread that has this much.
pub const STACK: usize = 64 << 20;

struct Instance {
    owner: Owner,
    table: Table,
    settings: Table,
    manifest: Manifest,
    /// Time spent in the last step.
    step_time: Duration,
    started: bool,
    /// Calls in a row that ended before any of its functions could tell why.
    failures: u32,
    /// How often it has taken too long, and the step of the last time.
    late: (u32, u64),
}

impl Instance {
    /// Notes that it has taken too long, and says how often it has now.
    fn was_late(&mut self, step: u64) -> u32 {
        let (count, last) = self.late;
        let again = count > 0 && step.saturating_sub(last) <= SOON;
        self.late = (if again { count + 1 } else { 1 }, step);
        self.late.0
    }
}

/// How a plugin is.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Running,
    /// Switched off in `plugins.txt`.
    Off,
    /// Never got to run.
    Refused(Problem),
    /// Ran until this happened.
    Stopped(Problem),
}

/// What one call of a plugin cost.
#[derive(Clone, Debug)]
pub struct Spent {
    pub plugin: Rc<str>,
    /// The number of the step. Nothing for what comes before a picture.
    pub step: Option<u64>,
    /// By the clock on the wall.
    pub time: Duration,
    /// How long the processor has worked on it, in steps of up to 16 ms. Far less than `time` means that
    /// other programs were in the way and not the plugin.
    pub worked: Duration,
    /// What LuaJIT did in this time besides running it.
    pub compiler: Compiler,
}

/// LuaJIT turns code that runs often into machine code. That takes far longer than running it once.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Compiler {
    /// Pieces of code that are compiled now.
    pub compiled: u32,
    /// Attempts that came to nothing, and the line of the last one.
    pub given_up: u32,
    pub at: Option<String>,
    /// How often all compiled code was thrown away, because there was no more room for it.
    pub thrown_away: u32,
}

/// What it did since the last call.
fn compiler(prelude: &Table) -> Compiler {
    let ask = prelude.raw_get::<mlua::Function>("compiler");
    let answer = ask.and_then(|ask| ask.call::<(u32, u32, u32, Option<String>)>(()));
    let (compiled, given_up, thrown_away, at) = answer.unwrap_or_default();
    Compiler { compiled, given_up, at, thrown_away }
}

/// Costs that are kept for somebody who asks for them.
const MOST_SPENT: usize = 100_000;

/// A plugin as others see it.
#[derive(Clone, Debug)]
pub struct Plugin<'a> {
    pub id: &'a str,
    pub manifest: Option<&'a Manifest>,
    pub status: &'a Status,
    /// How long its last step took.
    pub step_time: Duration,
}

struct Slot {
    folder: PathBuf,
    manifest: Option<Manifest>,
    status: Status,
    instance: Option<Instance>,
    /// Files whose change means loading it again.
    files: Watched,
}

pub struct Host {
    lua: Lua,
    prelude: Table,
    shared: Rc<RefCell<Shared>>,
    watchdog: Rc<Watchdog>,
    clock: ThreadClock,
    options: Options,
    slots: BTreeMap<String, Slot>,
    /// Plugins in the order in which they are called.
    order: Vec<String>,
    settings: Settings,
    next: u32,
    problems: Vec<Problem>,
    spent: Vec<Spent>,
    /// The files that the screens of the engine were last made from.
    screens: Watched,
    /// A plugin has run out of memory, and what it had is still there.
    crowded: bool,
    /// Bytes that were left after garbage was last cleared away.
    kept: usize,
}

/// Which of the plugin's functions are called.
#[derive(Clone, Copy)]
enum Call {
    Start,
    /// Blows that have hit somebody.
    Hits,
    /// Loose bodies that have flown into something.
    Bumps,
    Step,
    Frame,
    MissionFrame,
}

/// Somebody who has flown into something, as `prelude.lua` takes it.
fn flown(lua: &Lua, bump: &Bump) -> mlua::Result<Table> {
    let table = lua.create_table_with_capacity(0, 16)?;
    let (at, way) = (bump.at, bump.way);
    for (name, value) in
        [("x", at.x), ("y", at.y), ("z", at.z), ("dx", way.x), ("dy", way.y), ("dz", way.z)]
    {
        table.raw_set(name, value)?;
    }
    table.raw_set("speed", bump.speed)?;
    table.raw_set("push", bump.push)?;
    table.raw_set("with", &*bump.with)?;
    table.raw_set("bone", bump.bone.as_deref())?;
    table.raw_set("blow", bump.blow)?;
    if let Some((normal, material)) = &bump.surface {
        for (name, value) in [("nx", normal.x), ("ny", normal.y), ("nz", normal.z)] {
            table.raw_set(name, value)?;
        }
        table.raw_set("material", &**material)?;
    }
    let out = lua.create_table_from([("who", Value::Number(bump.who.0.into()))])?;
    for (kind, name, who) in [("person", "other", bump.other), ("by_person", "by", bump.by)] {
        if let Some((person, id)) = who.map(Who::number) {
            out.raw_set(kind, person)?;
            out.raw_set(name, id)?;
        }
    }
    out.raw_set("bump", table)?;
    Ok(out)
}

/// A blow as `prelude.lua` takes it.
fn told(lua: &Lua, blow: &Blow) -> mlua::Result<Table> {
    let hit = lua.create_table_with_capacity(0, 11)?;
    let (at, way) = (blow.at, blow.way);
    for (name, value) in
        [("x", at.x), ("y", at.y), ("z", at.z), ("dx", way.x), ("dy", way.y), ("dz", way.z)]
    {
        hit.raw_set(name, value)?;
    }
    hit.raw_set("speed", blow.speed)?;
    hit.raw_set("bone", blow.bone.as_deref())?;
    hit.raw_set("with", &*blow.with)?;
    hit.raw_set("state", &*blow.state)?;
    hit.raw_set("blow", blow.number as f64)?;
    let (person, other) = blow.other.number();
    lua.create_table_from([
        ("who", Value::Number(blow.who.0.into())),
        ("person", Value::Boolean(person)),
        ("other", Value::Number(other.into())),
        ("hit", Value::Table(hit)),
    ])
}

/// Keeps functions quiet that a plugin has given to others. Nothing is made for this, so it works
/// without any memory left.
fn quiet(instance: &Table) {
    let life = instance.raw_get::<Table>("life");
    let stopped = life.and_then(|life| life.raw_set("stopped", true));
    debug_assert!(stopped.is_ok(), "{stopped:?}");
}

fn lua_error(error: mlua::Error) -> Error {
    Error::Lua(error.to_string())
}

impl Host {
    /// Loads every plugin that is there. What goes wrong with one of them is in [`Self::problems`]
    /// and [`Self::plugins`]; an error here is one of the engine.
    pub fn new(options: Options) -> Result<Self> {
        Self::with_world(options, |_| ())
    }

    /// The same, with something in the world before the first plugin looks at it.
    pub fn with_world(mut options: Options, fill: impl FnOnce(&mut World)) -> Result<Self> {
        // SAFETY: the libraries that can do harm stay in `prelude.lua`.
        let lua = unsafe { Lua::unsafe_new_with(StdLib::ALL, LuaOptions::default()) };
        lua.set_memory_limit(options.memory).map_err(lua_error)?;
        let mut shared = Shared::default();
        shared.step_limit = options.step_limit;
        shared.models = options.models.take();
        shared.materials = options.materials.take();
        shared.sounds = options.sounds.take();
        shared.images = options.images.take();
        shared.world.parameters.add(&openwarband_motion::PARAMETERS);
        shared.world.parameters.add(&openwarband_script::PARAMETERS);
        shared.world.parameters.add(&openwarband_script::PRICES);
        shared.world.parameters.add(&openwarband_script::LEVELS);
        shared.world.parameters.add(&openwarband_script::MAP);
        shared.world.parameters.add(&openwarband_visuals::PARAMETERS);
        shared.world.parameters.add(&crate::map::PARAMETERS);
        shared.world.parameters.add(&crate::watch::PARAMETERS);
        shared.world.parameters.add(&crate::status::PARAMETERS);
        for list in openwarband_mission::parameters() {
            shared.world.parameters.add(list);
        }
        fill(&mut shared.world);
        let shared = Rc::new(RefCell::new(shared));
        let state = lua.exec_raw_lua(|raw| raw.state());
        let watchdog = Rc::new(Watchdog::new(state));
        let prelude = (|| {
            let raw = functions::raw(&lua, &shared, &watchdog)?;
            let wrappers = lua.create_table()?;
            for function in FUNCTIONS {
                wrappers.raw_set(function.path, function.wrapper())?;
            }
            lua.load(include_str!("prelude.lua")).set_name("=engine").call::<Table>((
                raw,
                wrappers,
                options.language.code(),
            ))
        })()
        .map_err(lua_error)?;
        let settings = match (&mut options.values, &options.settings) {
            (Some(values), _) => std::mem::take(values),
            (None, Some(path)) if path.exists() => {
                let text = std::fs::read_to_string(path).map_err(|e| Error::file(path, e))?;
                serde_json::from_str(&text)
                    .map_err(|e| Error::Input(format!("{}: {e}", path.display())))?
            }
            _ => BTreeMap::new(),
        };
        let mut host = Self {
            lua,
            prelude,
            shared,
            watchdog,
            clock: ThreadClock::here().expect("a clock for this thread"),
            options,
            slots: BTreeMap::new(),
            order: vec![],
            settings,
            next: 0,
            problems: vec![],
            spent: vec![],
            screens: Watched::default(),
            crowded: false,
            kept: 0,
        };
        for (key, value) in host.settings.get(ENGINE).cloned().unwrap_or_default() {
            if let Err(why) = host.set_parameter(&key, value) {
                host.problems.push(Problem::of(ENGINE, why));
            }
        }
        host.begin_options();
        host.refresh();
        Ok(host)
    }

    pub fn world(&self) -> Ref<'_, World> {
        Ref::map(self.shared.borrow(), |shared| &shared.world)
    }

    pub fn world_mut(&self) -> RefMut<'_, World> {
        RefMut::map(self.shared.borrow_mut(), |shared| &mut shared.world)
    }

    /// Files whose change means that a plugin loads again. All of them lie in the folders of plugins.
    pub fn watched_files(&self) -> impl Iterator<Item = &Path> {
        self.slots.values().flat_map(|slot| slot.files.places())
    }

    /// What went wrong since the last call.
    pub fn problems(&mut self) -> Vec<Problem> {
        std::mem::take(&mut self.problems)
    }

    /// What each step and picture cost each plugin since the last call.
    pub fn spent(&mut self) -> Vec<Spent> {
        std::mem::take(&mut self.spent)
    }

    /// What plugins wrote to the log since the last call.
    pub fn log(&mut self) -> Vec<Line> {
        std::mem::take(&mut self.shared.borrow_mut().log)
    }

    /// Running ones in the order in which they are called, then the others.
    pub fn plugins(&self) -> impl Iterator<Item = Plugin<'_>> {
        let others = self.slots.keys().filter(|id| !self.order.contains(id));
        self.order.iter().chain(others).map(|id| {
            let slot = &self.slots[id];
            let step_time = slot.instance.as_ref().map_or(Duration::ZERO, |i| i.step_time);
            Plugin { id, manifest: slot.manifest.as_ref(), status: &slot.status, step_time }
        })
    }

    fn plugin_folders(&self) -> BTreeMap<String, PathBuf> {
        let mut found = openwarband_layers::plugins_in(&self.options.folders);
        let only = &self.options.only;
        found.retain(|id, _| only.is_empty() || only.contains(id));
        found
    }

    /// The folders of the plugins that run, in the order in which they are called. What a later one has takes the
    /// place of what an earlier one has.
    pub fn folders(&self) -> impl Iterator<Item = &Path> {
        let slots = self.order.iter().filter_map(|id| self.slots.get(id));
        slots.filter(|slot| slot.status == Status::Running).map(|slot| &*slot.folder)
    }

    fn wishes(&self) -> Order {
        if let Some(desk) = &mut self.shared.borrow_mut().world.desk
            && let Ok((order, _)) = desk.running()
        {
            return order;
        }
        let mut order = Order::default();
        for folder in &self.options.folders {
            if let Ok(text) = std::fs::read_to_string(folder.join("plugins.txt")) {
                order.listed.extend(Order::parse(&text).listed);
            }
        }
        order
    }

    /// The folders in which [`Self::refresh`] looks for changes, each with whether it also looks into the folders in
    /// it. Those of single plugins are among them, so the list is another one when one of them has stopped.
    pub fn looks_in(&self) -> Vec<(PathBuf, bool)> {
        let running = self.slots.values().filter(|slot| slot.instance.is_some());
        let folders = self.options.folders.iter().chain(running.map(|slot| &slot.folder));
        let plugins = folders.map(|folder| (folder.clone(), true));
        let world = self.world();
        let module = world.module.iter().flat_map(|module| {
            let parts = screens::FOLDERS.map(|part| (module.folder.join(part), true));
            [(module.folder.clone(), false)].into_iter().chain(parts)
        });
        plugins.chain(module).collect()
    }

    /// Looks for plugins that have been added, changed, switched or removed, and brings the running
    /// ones up to date. A plugin that fails to load again goes on as it was.
    pub fn refresh(&mut self) {
        let mut targets = BTreeSet::new();
        for (id, folder) in self.plugin_folders() {
            match self.slots.get_mut(&id) {
                Some(slot) if slot.folder == folder => {
                    if slot.files.changed() {
                        targets.insert(id);
                    }
                }
                _ => _ = targets.insert(id),
            }
        }
        self.load(targets);
        self.refresh_effects();
        self.refresh_surfaces();
        self.refresh_graphs();
        self.refresh_screens();
    }

    /// Reads graphs of movements again that were saved, and lets everybody follow them.
    fn refresh_graphs(&mut self) {
        let mut shared = self.shared.borrow_mut();
        for (owner, error) in shared.refresh_graphs() {
            let Some(source) = shared.sources.get(&owner) else { continue };
            let note = say!(
                "The graph from before is followed until this is put right.",
                "改好以前，继续用上一个好的动画图。"
            );
            let note = Some(note.to_string());
            let openwarband_motion::Error::Graph(mistakes) = error else {
                self.problems.push(Problem { note, ..Problem::of(&source.id, error) });
                continue;
            };
            for mistake in mistakes {
                let openwarband_motion::Problem { file, line, what, hint } = mistake;
                let what = if hint.is_empty() { what } else { format!("{what}. {hint}") };
                self.problems.push(Problem {
                    file: (!file.is_empty()).then(|| format!("{}/{file}", source.id)),
                    line: (line > 0).then_some(line),
                    note: note.clone(),
                    ..Problem::of(&source.id, what)
                });
            }
        }
    }

    /// Reads effects again that were saved. Those that run already go on as they are.
    fn refresh_effects(&mut self) {
        let mut shared = self.shared.borrow_mut();
        let problems = shared.refresh_effects();
        for (owner, problem) in problems {
            let Some(source) = shared.sources.get(&owner) else { continue };
            let openwarband_effects::Problem { file, line, what, hint } = problem;
            let what = if hint.is_empty() { what } else { format!("{what}. {hint}") };
            self.problems.push(Problem {
                file: (!file.is_empty()).then(|| format!("{}/{file}", source.id)),
                line: (line > 0).then_some(line),
                note: Some(
                    say!(
                        "The effect from before is used until this is put right.",
                        "改好以前，继续用上一个好的特效。"
                    )
                    .to_string(),
                ),
                ..Problem::of(&source.id, what)
            });
        }
    }

    /// Reads surfaces again that were saved, and gives them to whatever wears them.
    fn refresh_surfaces(&mut self) {
        let mut shared = self.shared.borrow_mut();
        for (owner, path, problem) in shared.refresh_surfaces() {
            let Some(source) = shared.sources.get(&owner) else { continue };
            let note = say!(
                "The surface from before is drawn until this is put right.",
                "改好以前，继续用上一个好的表面。"
            );
            self.problems.push(Problem {
                file: Some(format!("{}/{path}", source.id)),
                line: (problem.line > 0).then_some(problem.line),
                note: Some(note.to_string()),
                ..Problem::of(&source.id, sentence(&problem))
            });
        }
    }

    /// Loads a plugin again, whether or not its files have changed, and those that use it.
    pub fn reload(&mut self, id: &str) {
        self.load(BTreeSet::from([id.to_owned()]));
    }

    /// Clears away what no plugin has any use for. It happens by itself, a little at a time; all at once
    /// it takes some milliseconds.
    pub fn clear_garbage(&self) -> Result<()> {
        self.lua.gc_collect().map_err(lua_error)
    }

    /// Bytes that Lua holds for all plugins, without compiled code.
    pub fn memory(&self) -> usize {
        self.lua.used_memory()
    }

    /// How many pieces of compiled code there are, and their bytes.
    pub fn compiled_code(&self) -> (u32, u64) {
        let code = self.prelude.raw_get::<mlua::Function>("code");
        code.and_then(|code| code.call(())).unwrap_or_default()
    }

    /// Starts all plugins again that were stopped, and says how many there were.
    pub fn restart_stopped(&mut self) -> usize {
        let stopped = |(id, slot): (&String, &Slot)| {
            matches!(slot.status, Status::Stopped(_)).then(|| id.clone())
        };
        let stopped: BTreeSet<String> = self.slots.iter().filter_map(stopped).collect();
        let count = stopped.len();
        self.load(stopped);
        count
    }

    fn load(&mut self, targets: BTreeSet<String>) {
        let folders = self.plugin_folders();
        // Gone from the disk.
        let gone: Vec<String> =
            self.slots.keys().filter(|id| !folders.contains_key(*id)).cloned().collect();
        for id in gone {
            if let Some(slot) = self.slots.remove(&id) {
                self.end(&id, slot.instance);
            }
        }
        // What the plugins say about themselves.
        let mut fresh: BTreeMap<String, Manifest> = BTreeMap::new();
        let mut broken = BTreeSet::new();
        for (id, folder) in &folders {
            if !targets.contains(id) {
                continue;
            }
            let manifest = self.manifest(id, folder);
            let instance = self.slots.remove(id).and_then(|slot| slot.instance);
            let mut slot = Slot {
                folder: folder.clone(),
                manifest: None,
                status: Status::Off,
                instance,
                files: self.watched(folder, None),
            };
            match manifest {
                Ok(manifest) => {
                    slot.manifest = Some(manifest.clone());
                    fresh.insert(id.clone(), manifest);
                }
                Err(problem) => {
                    slot.manifest = slot.instance.as_ref().map(|i| i.manifest.clone());
                    if slot.instance.is_some() {
                        slot.status = Status::Running;
                    } else {
                        slot.status = Status::Refused((*problem).clone());
                    }
                    broken.insert(id.clone());
                    self.problems.push(*problem);
                }
            }
            self.slots.insert(id.clone(), slot);
        }
        let manifests: BTreeMap<String, Manifest> = self
            .slots
            .iter()
            .filter_map(|(id, slot)| Some((id.clone(), slot.manifest.clone()?)))
            .collect();
        let wishes = self.wishes();
        let engine = Version::parse(env!("CARGO_PKG_VERSION")).expect("the version of the engine");
        let place = Place { engine, module: self.options.module.clone() };
        let (mut order, mut refused) = manifest::sort(&manifests, &wishes, &place);
        // Those whose changes do not fit the module.
        if let Some(desk) = &mut self.shared.borrow_mut().world.desk
            && let Ok((_, laid)) = desk.running()
        {
            // What is wrong with one that only runs code may have been put right since the start.
            for (id, problem) in &laid.refused {
                if order.contains(id) && openwarband_layers::changes_something(&folders[id]) {
                    order.retain(|own| own != id);
                    refused.insert(id.clone(), problem.to_string());
                }
            }
            // Whoever needs one of them goes too, and so on. They stand behind it.
            for id in order.clone() {
                let needs = manifests[&id].requires.iter().map(|(other, _)| other);
                if let Some(other) = needs.into_iter().find(|other| !order.contains(other)) {
                    let why = say!(
                        "it needs the plugin {other}, which cannot be used",
                        "它要插件 {other}，但那个插件用不了"
                    );
                    order.retain(|own| *own != id);
                    refused.insert(id, why.to_string());
                }
            }
        }
        for id in manifests.keys().filter(|id| !order.contains(id)) {
            let slot = self.slots.get_mut(id).expect("it has a manifest");
            let status = match refused.get(id) {
                Some(reason) => Status::Refused(Problem::of(
                    id,
                    say!("is not loaded: {reason}", "没有加载：{reason}"),
                )),
                None => Status::Off,
            };
            if slot.status != status {
                if let Status::Refused(problem) = &status {
                    self.problems.push(problem.clone());
                }
                slot.status = status;
            }
            let instance = slot.instance.take();
            self.end(id, instance);
        }
        // New ones, and those that use something that has been loaded again.
        let mut again: BTreeSet<String> = order
            .iter()
            .filter(|id| !broken.contains(*id))
            .filter(|id| {
                fresh.contains_key(*id)
                    || matches!(self.slots[*id].status, Status::Off | Status::Refused(_))
            })
            .cloned()
            .collect();
        for id in &order {
            let uses = |m: &Manifest| m.requires.iter().any(|(other, _)| again.contains(other));
            if !broken.contains(id) && uses(&manifests[id]) {
                again.insert(id.clone());
            }
        }
        self.order = order;
        // Plugins that depend on each other change together or not at all.
        let mut groups: Vec<Vec<String>> = vec![];
        for id in self.order.iter().filter(|id| again.contains(*id)) {
            let needs = &manifests[id].requires;
            let tied = |group: &mut Vec<String>| {
                group.iter().any(|member| needs.iter().any(|(other, _)| other == member))
            };
            let mut group: Vec<String> = groups.extract_if(.., tied).flatten().collect();
            group.push(id.clone());
            groups.push(group);
        }
        for group in groups {
            self.replace(&group);
        }
        // Without plugins the menu has nothing to say about them.
        let told = self.plugins().next().is_some().then(|| self.told().to_string());
        let told = told.unwrap_or_default();
        if let Some(module) = &mut self.world_mut().module {
            module.plugins = told;
        }
    }

    /// Which plugins there are, for the player: those that run, and those that do not, or where they were looked for.
    pub fn told(&self) -> Words {
        const MOST: usize = 12;
        let names = |wanted: fn(&Status) -> bool| {
            let all: Vec<String> = (self.plugins())
                .filter(|plugin| wanted(plugin.status))
                .map(|plugin| plugin.manifest.map_or(plugin.id.to_owned(), |m| m.name.to_string()))
                .collect();
            let more = if all.len() > MOST { "…" } else { "" };
            let shown = &all[..all.len().min(MOST)];
            Words {
                en: format!("{}{more}", shown.join(", ")),
                zh: format!("{}{more}", shown.join("、")),
            }
        };
        let runs = names(|status| matches!(status, Status::Running));
        let fails = names(|status| matches!(status, Status::Refused(_) | Status::Stopped(_)));
        let off = names(|status| matches!(status, Status::Off));
        let mut told = vec![];
        if !runs.en.is_empty() {
            told.push(say!("plugins: {runs}", "插件：{runs}", runs = runs));
        }
        if !fails.en.is_empty() {
            told.push(say!("not loaded: {fails}", "没有载入：{fails}", fails = fails));
        }
        if !off.en.is_empty() {
            told.push(say!("switched off: {off}", "关着：{off}", off = off));
        }
        if told.is_empty() {
            let folders = self.options.folders.iter().map(|folder| folder.display().to_string());
            let folders = folders.collect::<Vec<_>>().join(", ");
            return say!("no plugins in {folders}", "{folders} 里没有插件");
        }
        let joined = |pick: fn(&Words) -> &str, with: &str| {
            told.iter().map(pick).collect::<Vec<_>>().join(with)
        };
        Words { en: joined(|w| &w.en, " · "), zh: joined(|w| &w.zh, " · ") }
    }

    /// Loads these anew. If one of them fails that was running, all that were running stay.
    fn replace(&mut self, group: &[String]) {
        let mut made: Vec<(String, Instance)> = vec![];
        let mut failed: Vec<(String, Problem)> = vec![];
        let mut before: Vec<(String, Value)> = vec![];
        for id in group {
            let needs = &self.slots[id].manifest.as_ref().expect("sorted ones have one").requires;
            if let Some((other, _)) =
                needs.iter().find(|(other, _)| failed.iter().any(|(id, _)| id == other))
            {
                let why = say!(
                    "is not loaded: it needs the plugin {other}, which failed",
                    "没有加载：它要插件 {other}，而那个插件出错了"
                );
                failed.push((id.clone(), Problem::of(id, why)));
                continue;
            }
            match self.create(id) {
                Ok(instance) => {
                    let old = self.place(id, Value::Table(instance.table.clone()));
                    before.push((id.clone(), old));
                    made.push((id.clone(), instance));
                }
                Err(problem) => failed.push((id.clone(), *problem)),
            }
        }
        let was_running = |id: &str| self.slots[id].instance.is_some();
        let keep_old = failed.iter().any(|(id, _)| was_running(id));
        if keep_old {
            for (id, old) in before.into_iter().rev() {
                self.place(&id, old);
            }
            for (_, instance) in made {
                self.stop(&instance);
            }
        } else {
            for (id, instance) in made {
                let slot = self.slots.get_mut(&id).expect("it was just loaded");
                slot.status = Status::Running;
                let old = slot.instance.replace(instance);
                if let Some(old) = old {
                    self.stop(&old);
                }
            }
        }
        for (id, mut problem) in failed {
            let slot = self.slots.get_mut(&id).expect("it was just loaded");
            if slot.instance.is_some() {
                problem.note = Some("The version from before the change goes on running.".into());
            } else {
                slot.status = Status::Refused(problem.clone());
            }
            self.problems.push(problem);
        }
    }

    /// Watches the files that a loading has read, or at least those that every plugin has.
    fn watched(&self, folder: &Path, owner: Option<Owner>) -> Watched {
        let mut files: Watched =
            ["plugin.lua", "main.lua"].into_iter().map(|name| folder.join(name)).collect();
        let shared = self.shared.borrow();
        if let Some(source) = owner.and_then(|owner| shared.sources.get(&owner)) {
            files.extend(source.read.clone());
        }
        files
    }

    fn source(&mut self, id: &str, folder: &Path) -> Owner {
        self.next += 1;
        let owner = Owner(self.next);
        let source = Source {
            id: id.to_owned(),
            folder: folder.to_owned(),
            read: Watched::default(),
            tuned: among(&self.settings, id),
        };
        self.shared.borrow_mut().sources.insert(owner, source);
        owner
    }

    /// The path of a plugin as the plugin sees it.
    fn shown(id: &str) -> String {
        format!("plugins/{id}")
    }

    fn manifest(&mut self, id: &str, folder: &Path) -> Result<Manifest, Box<Problem>> {
        let wrong = |problem: openwarband_table::Problem| {
            let openwarband_table::Problem { line, what, hint, .. } = problem;
            let what = if hint.is_empty() { what } else { format!("{what}. {hint}") };
            let file =
                (line > 0 || Manifest::check_id(id).is_ok()).then(|| format!("{id}/plugin.lua"));
            let what = match file {
                Some(_) => what,
                None => say!("is not loaded: {what}", "没有加载：{what}").to_string(),
            };
            let line = (line > 0).then_some(line);
            Problem { file, line, ..Problem::of(id, what) }.into()
        };
        // Most of them are plain data. Lua has to look only at the others.
        if let Some(manifest) = openwarband_layers::manifest(id, folder).map_err(wrong)? {
            return Ok(manifest);
        }
        let owner = self.source(id, folder);
        let limit = self.options.load_limit;
        let (answer, _) = self.watchdog.watch(limit, || {
            self.prelude.get::<mlua::Function>("manifest")?.call::<(Value, Value)>((
                id,
                Self::shown(id),
                owner.0,
            ))
        });
        self.shared.borrow_mut().sources.remove(&owner);
        match answer {
            Ok((Value::Table(table), _)) => {
                let table = manifest::plain(&table);
                let table =
                    table.map_err(|what| wrong(openwarband_table::Problem::new(0, what)))?;
                Manifest::read(id, &table).map_err(wrong)
            }
            Ok((_, Value::Table(problem))) => Err(Problem::read(id, &problem, limit).into()),
            Ok(_) => Err(Problem::of(id, say!("plugin.lua failed", "plugin.lua 出错了")).into()),
            Err(error) => Err(Problem::outside(id, &error, limit).into()),
        }
    }

    fn create(&mut self, id: &str) -> Result<Instance, Box<Problem>> {
        self.make_room();
        let slot = &self.slots[id];
        let (folder, manifest) = (slot.folder.clone(), slot.manifest.clone());
        let manifest = manifest.expect("only plugins with a manifest are made");
        let owner = self.source(id, &folder);
        let limit = self.options.load_limit;
        let result = (|| {
            let settings = self.lua.create_table()?;
            for setting in &manifest.settings {
                settings.raw_set(setting.key.as_str(), self.value_of(id, setting))?;
            }
            let create = self.prelude.get::<mlua::Function>("create")?;
            let table: Table = create.call((id, Self::shown(id), owner.0, &settings))?;
            // One that only changes the module or the picture has nothing to run.
            if !openwarband_layers::runs(&folder, &manifest) {
                return Ok((table, settings, None));
            }
            let main = self.prelude.get::<mlua::Function>("main")?;
            let (problem, _) = self
                .watchdog
                .watch(limit, || main.call::<Option<Table>>((&table, manifest.main.as_str())));
            Ok((table, settings, problem?))
        })();
        // What loading compiles is no cost of the first step.
        compiler(&self.prelude);
        let files = self.watched(&folder, Some(owner));
        let slot = self.slots.get_mut(id).expect("it is being made");
        slot.files.extend(files);
        self.other_problems();
        let problem = match result {
            Ok((table, settings, None)) => {
                return Ok(Instance {
                    owner,
                    table,
                    settings,
                    manifest,
                    step_time: Duration::ZERO,
                    started: false,
                    failures: 0,
                    late: (0, 0),
                });
            }
            Ok((table, _, Some(problem))) => {
                quiet(&table);
                Problem::read(id, &problem, limit)
            }
            Err(error) => Problem::outside(id, &error, limit),
        };
        self.crowded |= problem.is_of_memory();
        let mut shared = self.shared.borrow_mut();
        shared.world.drop_owner(owner);
        shared.sources.remove(&owner);
        Err(problem.into())
    }

    fn place(&self, id: &str, instance: Value) -> Value {
        let place = self.prelude.get::<mlua::Function>("place");
        place.and_then(|f| f.call((id, instance))).unwrap_or(Value::Nil)
    }

    fn stop(&self, instance: &Instance) {
        quiet(&instance.table);
        let mut shared = self.shared.borrow_mut();
        shared.world.drop_owner(instance.owner);
        shared.sources.remove(&instance.owner);
    }

    fn end(&self, id: &str, instance: Option<Instance>) {
        if let Some(instance) = instance {
            self.place(id, Value::Nil);
            self.stop(&instance);
        }
    }

    /// Errors in functions that plugins passed to each other.
    fn other_problems(&mut self) {
        let list = std::mem::take(&mut self.shared.borrow_mut().problems);
        for (owner, table) in list {
            let id = self.shared.borrow().sources.get(&owner).map(|s| s.id.clone());
            let id = id.unwrap_or_default();
            self.judge(&id, Problem::read(&id, &table, self.options.step_limit), 0);
        }
    }

    /// Puts a problem on the list, and stops the plugin if it must not go on. `late` is how often it has
    /// taken too long, or 0 if this is about something else.
    fn judge(&mut self, id: &str, mut problem: Problem, late: u32) {
        // All plugins share the memory. One that has taken it all leaves nothing for the others.
        let full = problem.is_of_memory();
        let slot = self.slots.get_mut(id);
        let running = slot.filter(|slot| slot.instance.as_ref().is_some_and(|i| !i.manifest.vital));
        if let Some(slot) = running
            && (late >= MOST_LATE || full || problem.errors >= MOST_ERRORS)
        {
            let why = match (late >= MOST_LATE, full) {
                (true, _) => say!(
                    "The plugin is stopped, because this has happened {late} times.",
                    "已经第 {late} 次，这个插件停下了。"
                ),
                (_, true) => say!(
                    "The plugin is stopped, so that the others have memory.",
                    "这个插件停下了，把内存让给别的插件。"
                ),
                _ => say!(
                    "The plugin is stopped after {MOST_ERRORS} errors in a row.",
                    "连续出错 {MOST_ERRORS} 次，这个插件停下了。"
                ),
            };
            let note = say!(
                "{why} It loads again when one of its files is saved.",
                "{why}保存它的任何一个文件，就会重新加载。",
                why = why
            );
            problem.note = Some(note.to_string());
            slot.status = Status::Stopped(problem.clone());
            let instance = slot.instance.take();
            self.end(id, instance);
        } else if late > 0 {
            let note = say!("The plugin goes on with the next step.", "插件从下一步接着运行。");
            problem.note = Some(note.to_string());
        }
        self.crowded |= full;
        self.problems.push(problem);
    }

    /// Clears garbage away before a plugin is called, if there is little memory left. LuaJIT does not
    /// do so by itself when an allocation fails, and the next plugin would be blamed for it.
    fn make_room(&mut self) {
        let used = self.lua.used_memory();
        let grown = used > self.options.memory / 4 * 3 && used > self.kept / 4 * 5;
        if (self.crowded || grown) && self.lua.gc_collect().is_ok() {
            self.crowded = false;
            self.kept = self.lua.used_memory();
        }
    }

    fn run(&mut self, call: Call, argument: impl Fn(&Lua) -> mlua::Result<Value>) {
        let (name, in_frame) = match call {
            Call::Start => ("start", false),
            Call::Hits => ("hits", false),
            Call::Bumps => ("bumps", false),
            Call::Step => ("step", false),
            Call::Frame => ("frame", true),
            Call::MissionFrame => ("mission_frame", true),
        };
        let limit = self.options.step_limit;
        let now = self.shared.borrow().world.step;
        for id in self.order.clone() {
            self.make_room();
            let Some(slot) = self.slots.get_mut(&id) else { continue };
            let Some(instance) = &mut slot.instance else { continue };
            if matches!(call, Call::Start) && std::mem::replace(&mut instance.started, true) {
                continue;
            }
            let (start, before) = (Instant::now(), self.clock.time());
            let (result, late) = self.watchdog.watch(limit, || {
                let argument = argument(&self.lua)?;
                let run = self.prelude.raw_get::<mlua::Function>("run")?;
                run.call::<Option<Vec<Table>>>((&instance.table, name, in_frame, argument))
            });
            let time = start.elapsed();
            let worked = match (before, self.clock.time()) {
                (Some(before), Some(after)) => after.saturating_sub(before),
                _ => time,
            };
            let step = match call {
                Call::Step => {
                    instance.step_time = time;
                    Some(Some(now))
                }
                Call::Frame => Some(None),
                _ => None,
            };
            if let Some(step) = step.filter(|_| self.spent.len() < MOST_SPENT) {
                let compiler = compiler(&self.prelude);
                self.spent.push(Spent { plugin: id.as_str().into(), step, time, worked, compiler });
            }
            let problems = match result {
                Ok(list) => {
                    instance.failures = 0;
                    let list = list.unwrap_or_default();
                    list.iter().map(|table| Problem::read(&id, table, limit)).collect()
                }
                Err(error) => {
                    instance.failures += 1;
                    let errors = instance.failures;
                    vec![Problem { errors, ..Problem::outside(&id, &error, limit) }]
                }
            };
            // Nothing more of the plugin is called after a function that took too long.
            let last = problems.len().wrapping_sub(1);
            let late = if late && !problems.is_empty() { instance.was_late(now) } else { 0 };
            for (i, problem) in problems.into_iter().enumerate() {
                self.judge(&id, problem, if i == last { late } else { 0 });
            }
            self.other_problems();
        }
    }

    /// Runs one step. The events are those of [`crate::Input::take`].
    pub fn step(&mut self, number: u64, events: &[Event]) {
        self.world_mut().begin_step(number, events);
        self.run(Call::Start, |_| Ok(Value::Nil));
        let blows = self.world_mut().people.take_blows();
        if !blows.is_empty() {
            self.run(Call::Hits, |lua| {
                let hits = blows.iter().map(|blow| told(lua, blow));
                let hits = hits.collect::<mlua::Result<Vec<Table>>>()?;
                Ok(Value::Table(lua.create_sequence_from(hits)?))
            });
        }
        let bumps = self.world_mut().take_bumps();
        if !bumps.is_empty() {
            self.run(Call::Bumps, |lua| {
                let bumps = bumps.iter().map(|bump| flown(lua, bump));
                let bumps = bumps.collect::<mlua::Result<Vec<Table>>>()?;
                Ok(Value::Table(lua.create_sequence_from(bumps)?))
            });
        }
        self.run(Call::Step, |lua| {
            let list = lua.create_table_with_capacity(events.len(), 0)?;
            for event in events {
                let one = lua.create_table_with_capacity(0, 4)?;
                one.raw_set("key", event.key.name())?;
                one.raw_set("at", event.at())?;
                match event.change {
                    Change::Down => one.raw_set("down", true)?,
                    Change::Up => one.raw_set("down", false)?,
                    Change::Lost => {
                        one.raw_set("down", false)?;
                        one.raw_set("lost", true)?;
                    }
                    Change::Move([x, y]) => {
                        one.raw_set("x", x)?;
                        one.raw_set("y", y)?;
                    }
                }
                list.raw_push(one)?;
            }
            let step = lua.create_table_with_capacity(0, 4)?;
            step.raw_set("number", number)?;
            step.raw_set("time", Ticks(number * Ticks::STEP.0).seconds())?;
            step.raw_set("length", Ticks::STEP.seconds())?;
            step.raw_set("events", list)?;
            Ok(Value::Table(step))
        });
        self.step_module(events);
        let mut world = self.world_mut();
        world.phase = Phase::Other;
        world.end_step();
    }

    /// Lets the scripts of the module do what they do in a step, behind all plugins. What they say to the
    /// player goes into the log.
    fn step_module(&mut self, events: &[Event]) {
        self.show_options();
        // Scripts may call functions of plugins, which look at the world.
        let look = self.world().camera_looks();
        let Some(mut module) = self.world_mut().module.take() else { return };
        module.hear(events);
        self.world().tell_sight(&mut module, events);
        self.shared.borrow_mut().rule_time.clear();
        let mut others = module.others.take();
        if let Some(others) = &mut others {
            let went_on = module.machine.mission.is_some();
            others.before(&mut module.machine);
            if went_on && module.machine.mission.is_none() {
                let World { scene, battle, .. } = &mut self.shared.borrow_mut().world;
                battle.end(scene);
            }
        }
        let goes_on = module.machine.mission.is_some();
        let mut fits = true;
        if goes_on {
            {
                let mut shared = self.shared.borrow_mut();
                let World { scene, battle, .. } = &mut shared.world;
                let mission = module.machine.mission.as_mut().expect("it goes on");
                let mouse = Vec2::from(module.mouse.map(|v| v as f32));
                let look = Vec2::from(look.map(|v| v as f32));
                battle.steer(mission, &module.machine.keys, mouse, look);
                match &mut others {
                    Some(others) => others.step_mission(&mut module.machine, &Walkable(scene)),
                    None => _ = module.machine.step_mission(&Walkable(scene)),
                }
                // Whoever stands on something that has moved has gone with it.
                if let Some(mission) = &module.machine.mission {
                    fits &= battle.settle(scene, mission);
                }
            }
            let around = Around(self.shared.clone());
            battle::act(&mut module.machine, &around);
            let opens = self.world().parameters.value("agent.opens") as f32;
            status::look_ahead(&mut module, &around, opens);
            status::open_chest(&mut module);
            module.machine.tell_mission();
            let World { scene, battle, .. } = &mut self.shared.borrow_mut().world;
            match &module.machine.mission {
                Some(mission) => {
                    fits &= battle.settle(scene, mission);
                    battle.show(mission);
                }
                None => battle.end(scene),
            }
        }
        if goes_on && module.machine.mission.is_none() {
            // The menu that scripts have named for this opens.
            module.machine.back();
        }
        let mut overlook = std::mem::take(&mut self.world_mut().overlook);
        overlook.step(&mut module, events, Ticks::STEP.seconds());
        module.others = others;
        let mut lines = module.step(Ticks::STEP.seconds() * 1000.0);
        if let Some(mut others) = module.others.take() {
            others.after(&mut module.machine);
            module.others = Some(others);
        }
        lines.extend((!fits).then(|| battle::too_many().to_string()));
        let mut shared = self.shared.borrow_mut();
        shared.world.overlook = overlook;
        shared.world.follow_sight(&module);
        for text in lines {
            shared.log_line(&module.name, &text);
        }
        shared.world.module = Some(module);
        drop(shared);
        self.take_options();
    }

    /// Begins the mission that scripts want, in the scene that is there now. What is wrong with it goes into
    /// the log. False if it cannot begin.
    pub fn begin_mission(&mut self) -> bool {
        let (rules, stage) = {
            let world = self.world();
            (world.battle.rules.clone(), world.stage())
        };
        // Triggers may call functions of plugins, which look at the world.
        let Some(mut module) = self.world_mut().module.take() else { return false };
        module.wants_mission = false;
        module.hidden_hints.clear();
        module.machine.ground = Some(Rc::new(Around(self.shared.clone())));
        let begun = rules
            .ok_or_else(battle::no_rules)
            .and_then(|rules| module.machine.begin_mission(rules, &stage));
        let (begins, mut lines) = match begun {
            Ok(lacking) => (true, lacking),
            Err(why) => {
                module.machine.back();
                (false, vec![why])
            }
        };
        if let Some(mission) = &mut module.machine.mission
            && let Some(player) = mission.player
        {
            mission.agents.minds[player].steered = true;
        }
        let mission = module.machine.mission.as_ref();
        let looks = mission.and_then(|own| Some(own.agents.bodies[own.player?].look.x));
        let mut shared = self.shared.borrow_mut();
        shared.world.begin_watching(looks.unwrap_or(0.0).into());
        let World { scene, battle, .. } = &mut shared.world;
        battle.end(scene);
        let mission = module.machine.mission.as_ref();
        let mut fits = mission.is_none_or(|mission| battle.settle(scene, mission));
        drop(shared);
        fits &= self.first_steps(&mut module.machine);
        let mut shared = self.shared.borrow_mut();
        let World { scene, battle, .. } = &mut shared.world;
        match &module.machine.mission {
            Some(mission) => battle.show(mission),
            None => battle.end(scene),
        }
        lines.extend((!fits).then(battle::too_many));
        for line in lines {
            shared.log_line(&module.name, &line.to_string());
        }
        shared.world.module = Some(module);
        shared.world.rule();
        begins
    }

    /// Lets a little time pass before the first picture of a mission, as the original does for somebody who plays alone. So
    /// everybody stands on the ground, and has begun what he does. False if some things did not fit in.
    fn first_steps(&self, machine: &mut openwarband_script::Machine) -> bool {
        const STEPS: usize = 12;
        let mut fits = true;
        if machine.mission.is_none() || machine.online.role != openwarband_script::Role::Alone {
            return fits;
        }
        for _ in 0..STEPS {
            for is_told in [false, true] {
                if is_told {
                    machine.tell_mission();
                } else {
                    machine.step_mission(&Walkable(&self.world().scene));
                }
                if let Some(mission) = &machine.mission {
                    let World { scene, battle, .. } = &mut self.shared.borrow_mut().world;
                    fits &= battle.settle(scene, mission);
                }
            }
            if machine.mission.is_none() {
                // The menu that scripts have named for this opens.
                machine.back();
                break;
            }
        }
        fits
    }

    /// Does not begin the mission that scripts want, or ends the one that has begun, and opens the menu again.
    /// The reason goes into the log.
    pub fn refuse_mission(&mut self, why: &str) {
        let Some(mut module) = self.world_mut().module.take() else { return };
        module.wants_mission = false;
        module.machine.mission = None;
        module.machine.back();
        let mut shared = self.shared.borrow_mut();
        let World { scene, battle, .. } = &mut shared.world;
        battle.end(scene);
        shared.log_line(&module.name, why);
        shared.world.module = Some(module);
    }

    /// Runs what comes before a picture. `time` is the moment that it shows, and `mouse` how far
    /// the mouse has moved since the picture before.
    pub fn frame(&mut self, time: Ticks, length: Ticks, part: f64, mouse: [f64; 2]) {
        self.world_mut().begin_frame(part);
        self.run(Call::MissionFrame, |_| Ok(Value::Nil));
        self.run(Call::Frame, |lua| {
            let moved = lua.create_table_with_capacity(0, 2)?;
            moved.raw_set("x", mouse[0])?;
            moved.raw_set("y", mouse[1])?;
            let frame = lua.create_table_with_capacity(0, 4)?;
            frame.raw_set("mouse", moved)?;
            frame.raw_set("time", time.seconds())?;
            frame.raw_set("length", length.seconds())?;
            frame.raw_set("part", part)?;
            Ok(Value::Table(frame))
        });
        self.world_mut().phase = Phase::Other;
    }

    /// The value that a setting of this plugin has.
    pub fn value(&self, id: &str, setting: &Setting) -> Choice {
        let kept = self.settings.get(id).and_then(|values| values.get(&setting.key));
        let value = kept.and_then(|value| setting.fit(value.clone()).ok());
        value.unwrap_or_else(|| setting.default.clone())
    }

    /// All values that somebody has set.
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    fn value_of(&self, id: &str, setting: &Setting) -> Value {
        match self.value(id, setting) {
            Choice::Flag(v) => Value::Boolean(v),
            Choice::Number(v) => Value::Number(v),
            Choice::Text(v) => self.lua.create_string(v).map_or(Value::Nil, Value::String),
        }
    }

    /// Changes a setting as the player would, tells the plugin and keeps the value in the file. The
    /// answer is the value that the setting has now.
    pub fn set(&mut self, id: &str, key: &str, value: Choice) -> Result<Choice> {
        let value = self.change(id, key, value)?;
        self.keep_settings()?;
        Ok(value)
    }

    /// Writes everything that somebody has set into its file.
    fn keep_settings(&self) -> Result<()> {
        let Some(path) = &self.options.settings else { return Ok(()) };
        let text = serde_json::to_string_pretty(&self.settings).expect("texts and numbers");
        std::fs::write(path, text + "\n").map_err(|e| Error::file(path, e))
    }

    /// The same, but only for as long as the game runs.
    pub fn change(&mut self, id: &str, key: &str, value: Choice) -> Result<Choice> {
        if id == ENGINE {
            let value = self.set_parameter(key, value)?;
            self.settings.entry(id.to_owned()).or_default().insert(key.to_owned(), value.clone());
            return Ok(value);
        }
        let known = self.slots.get(id).and_then(|slot| slot.manifest.as_ref());
        let setting =
            known.and_then(|manifest| manifest.settings.iter().find(|s| s.key == key)).cloned();
        let Some(setting) = setting else { return self.tune(id, key, value) };
        let value = setting.fit(value).map_err(Error::Input)?;
        self.settings.entry(id.to_owned()).or_default().insert(key.to_owned(), value.clone());
        let now = self.value_of(id, &setting);
        if let Some(instance) = self.slots.get(id).and_then(|slot| slot.instance.as_ref()) {
            instance.settings.raw_set(key, &now).map_err(lua_error)?;
            let table = instance.table.clone();
            self.notify(id, &table, "on_setting", (key, now));
        }
        Ok(value)
    }

    /// Changes a parameter of the engine for the player.
    fn set_parameter(&mut self, name: &str, value: Choice) -> Result<Choice> {
        let given: Given = match value {
            Choice::Flag(on) => on.into(),
            Choice::Number(number) => number.into(),
            Choice::Text(_) => {
                let why = say!("{name} is a number, true or false", "{name} 是数字、true 或 false");
                return Err(Error::Input(why.to_string()));
            }
        };
        let set = self.world_mut().parameters.set(By::Player, name, given);
        match set.map_err(|why| Error::Input(why.to_string()))? {
            Given::Flag(on) => Ok(Choice::Flag(on)),
            Given::Number(number) => Ok(Choice::Number(number)),
        }
    }

    /// The owner of what a plugin has made since it was loaded last.
    fn owner(&self, id: &str) -> Option<Owner> {
        Some(self.slots.get(id)?.instance.as_ref()?.owner)
    }

    /// Every number in the files of a plugin that can be tried out while the game runs: in effects and
    /// surfaces that it has read. They can be changed like settings, by their names.
    pub fn numbers(&self, id: &str) -> Vec<Tunable> {
        self.owner(id).map_or(vec![], |owner| self.shared.borrow().numbers(owner))
    }

    /// Tries a number instead of the one in a file.
    fn tune(&mut self, id: &str, name: &str, value: Choice) -> Result<Choice> {
        let input = |why: Words| Error::Input(why.to_string());
        let known = self.numbers(id).into_iter().find(|number| number.name == name);
        let (Some(number), Some(owner)) = (known, self.owner(id)) else {
            return Err(input(say!(
                "{id} has no setting and no number named {name}",
                "{id} 没有叫 {name} 的设置或数字"
            )));
        };
        let Choice::Number(value) = value else {
            return Err(input(say!("{name} is a number", "{name} 是数字")));
        };
        let [least, most] = number.limits;
        let value = if value.is_nan() { number.written } else { value.clamp(least, most) };
        let mut shared = self.shared.borrow_mut();
        let source = shared.sources.get_mut(&owner).expect("it has files");
        let before = source.tuned.clone();
        if value == number.written {
            source.tuned.remove(name);
        } else {
            source.tuned.insert(name.to_owned(), value);
        }
        // Two numbers may go together, such as the least and the most of something.
        if let Err(why) = shared.retune(owner, &number.file) {
            shared.sources.get_mut(&owner).expect("it is still there").tuned = before;
            return Err(Error::Input(why));
        }
        drop(shared);
        let kept = self.settings.entry(id.to_owned()).or_default();
        if value == number.written {
            kept.remove(name);
        } else {
            kept.insert(name.to_owned(), Choice::Number(value));
        }
        Ok(Choice::Number(value))
    }

    /// Writes the numbers that were tried into the files of a plugin, where the old ones stand. The rest of
    /// each file stays as it is. The answer is how many numbers in which files.
    pub fn write_numbers(&mut self, id: &str) -> Result<BTreeMap<String, usize>> {
        let Some(owner) = self.owner(id) else { return Ok(BTreeMap::new()) };
        let folder = self.shared.borrow().sources[&owner].folder.clone();
        let mut files: BTreeMap<String, Vec<Tunable>> = BTreeMap::new();
        for number in self.numbers(id).into_iter().filter(|n| n.value != n.written) {
            files.entry(number.file.clone()).or_default().push(number);
        }
        // A file that was saved a moment ago would have its numbers elsewhere.
        self.refresh();
        let mut out = BTreeMap::new();
        for (path, wanted) in files {
            let now = self.numbers(id);
            let place =
                files::within(&folder, &path).map_err(|refusal| Error::Input(refusal.why))?;
            let text = std::fs::read_to_string(&place).map_err(|e| Error::file(&place, e))?;
            let at =
                |n: &Tunable| Some((now.iter().find(|m| m.name == n.name)?.at.clone(), n.value));
            let changes: Vec<_> = wanted.iter().filter_map(at).collect();
            let text = openwarband_effects::changed(&text, &changes);
            std::fs::write(&place, text).map_err(|e| Error::file(&place, e))?;
            let mut shared = self.shared.borrow_mut();
            let source = shared.sources.get_mut(&owner).expect("it has files");
            let kept = self.settings.entry(id.to_owned()).or_default();
            for number in &wanted {
                source.tuned.remove(&number.name);
                kept.remove(&number.name);
            }
            out.insert(path, changes.len());
        }
        self.refresh();
        Ok(out)
    }

    /// Puts something that is not the fault of its code on the list of what went wrong.
    pub(crate) fn complain(&mut self, id: &str, what: &str) {
        self.problems.push(Problem::of(id, what));
    }

    /// Calls a function of the list for somebody who is no plugin. It has to be a
    /// [question](Function::is_question), and `arguments` are checked as those of plugins are.
    pub fn ask(
        &mut self,
        function: &Function,
        arguments: &serde_json::Map<String, serde_json::Value>,
    ) -> Result<serde_json::Value, Words> {
        if !function.is_question() {
            let path = function.path;
            return Err(say!("{path} is only for plugins", "{path} 只给插件用"));
        }
        function.check(arguments)?;
        let values = schema::to_lua(&self.lua, function, arguments).map_err(Words::same)?;
        let limit = self.options.step_limit;
        // Several values become a table with their names.
        let names = match function.gives {
            Gives::Values(fields, _) => Some(fields.iter().map(|f| f.name).collect::<Vec<_>>()),
            _ => None,
        };
        let (answer, _) = self.watchdog.watch(limit, || {
            self.prelude.get::<mlua::Function>("ask")?.call::<(Value, Option<String>)>((
                function.path,
                values,
                names,
            ))
        });
        let list = matches!(function.gives, Gives::List(..));
        match answer {
            Ok((value, None)) => schema::to_json(value, list).map_err(Words::same),
            Ok((_, Some(problem))) => Err(Words::same(problem)),
            Err(error) => Err(Words::same(error)),
        }
    }

    fn notify(&mut self, id: &str, table: &Table, name: &str, with: (&str, Value)) {
        self.make_room();
        let limit = self.options.step_limit;
        let (result, late) = self.watchdog.watch(limit, || {
            self.prelude
                .get::<mlua::Function>("notify")?
                .call::<Option<Table>>((table, name, with.0, with.1))
        });
        let problem = match result {
            Ok(None) => None,
            Ok(Some(problem)) => Some(Problem::read(id, &problem, limit)),
            Err(error) => Some(Problem::outside(id, &error, limit)),
        };
        if let Some(problem) = problem {
            let now = self.shared.borrow().world.step;
            let instance = self.slots.get_mut(id).and_then(|slot| slot.instance.as_mut());
            let late = instance.filter(|_| late).map_or(0, |instance| instance.was_late(now));
            self.judge(id, problem, late);
        }
        self.other_problems();
    }

    /// What all plugins want to keep in a saved game.
    pub fn save(&mut self) -> Result<String> {
        let save = self.prelude.get::<mlua::Function>("save").map_err(lua_error)?;
        let (text, bad): (String, BTreeMap<String, String>) = save.call(()).map_err(lua_error)?;
        for (id, what) in bad {
            self.problems.push(Problem::of(
                &id,
                say!("nothing of it is saved: {what}", "它的内容没有存下来：{what}"),
            ));
        }
        Ok(text)
    }

    /// Gives plugins what [`Self::save`] kept, and calls their `on_load`.
    pub fn restore(&mut self, text: &str) -> Result<()> {
        let restore = self.prelude.get::<mlua::Function>("restore").map_err(lua_error)?;
        if let Some(problem) = restore.call::<Option<String>>(text).map_err(lua_error)? {
            return Err(Error::Input(problem));
        }
        for id in self.order.clone() {
            let instance = self.slots.get(&id).and_then(|slot| slot.instance.as_ref());
            if let Some(table) = instance.map(|i| i.table.clone()) {
                self.notify(&id, &table, "on_load", ("", Value::Nil));
            }
        }
        Ok(())
    }
}
