//! Runs scripts.
//!
//! The rules were measured in WSE2 1.1.5.9, see `tests/rules.rs`:
//!
//! - An operation that fails ends the innermost thing it is in: a round of a loop, or what was tried.
//!   Outside of everything it ends the script, and the operation that called the script has failed.
//! - `else_try` ends what was tried, or the round of a loop. What comes behind it is for those that failed.
//! - When one with `this_or_next` holds, the next plain operation is passed over, whatever it is. `try_begin`
//!   and loops are none, so the first one within them is meant. A call is carried out all the same, and
//!   nothing is passed over behind it. This also goes on from the end of a script to where it was called.
//! - `neg` turns the outcome of every operation around, and those that cannot fail fail then. Only calls do
//!   not heed it.

use crate::{
    answers::Answers,
    armies::Armies,
    campaign::{Campaign, Data, open, translated},
    dealing::Dealing,
    decide::{RuleScripts, rule_scripts},
    editing::Editing,
    guest::Struck,
    hooks::{Enter, Hooks},
    idle,
    items::ItemPart,
    laws::CampaignLaws,
    letters::Letters,
    lua::{Lua, LuaValue},
    menus,
    online::Online,
    operation::{operation, operations},
    outside::{ASKED, Keys, Options},
    parameters::Rules,
    program::{
        Act, EITHER, GIVE_UP, GIVEN_TEXT, GLOBAL, Instruction, LOCAL, NEGATED, Part, Program,
        QUICK_STRING, REGISTER, STRING, kind, number, tagged,
    },
    redirects::Redirect,
    requests::Requests,
    room::Growing,
    scenes::{SceneState, Touching},
    shown::Tables,
    sight::Sight,
    state::{Kind, State},
    tableaus::{self, Dress, Easel},
    talks,
    text::{MOST_TEXT, fill, within},
    triggers::{Happening, Triggers},
    visit::Question,
};
use openwarband_assets::SceneChange;
use openwarband_mission::{Ground, Mission};
use openwarband_module::{Folder, Problem, Row, Table, Translation};
use openwarband_screens::{Pages, Screens};
use openwarband_table::meant;
use openwarband_words::{Words, say};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fmt,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

/// Scripts that run within each other: the first one, and 256 calls. The next call is passed over.
const DEEPEST: usize = 257;

/// The values of an operation that runs.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Given {
    first: u32,
    pub count: usize,
}

/// Gives the thing behind the last one in a loop, or the first one.
pub(crate) type Next = fn(&mut Machine, Given, Option<i64>) -> Option<i64>;

/// How an operation is carried out.
#[derive(Clone, Copy)]
enum How {
    Do(Does),
    /// By whoever shows the game.
    Ask,
    /// The engine does not have it, but a plugin wants to know about it.
    Miss,
    /// It does nothing, and holds.
    Idle,
}

/// Values that may wait for a function of Lua.
const MOST_HANDED: usize = 1 << 12;

/// Bytes that a name may have. There can be many thousand of them.
pub const MOST_NAME: usize = 1 << 10;

/// Bytes that a text of a quest may have.
const MOST_PAGE: usize = 1 << 14;

/// Bytes of text that may wait in events and values together.
const MOST_WAITING: usize = 1 << 26;

/// Local variables of all scripts that run within each other. Those of large modules have some hundred each.
const MOST_LOCALS: usize = 1 << 20;

/// Runs within runs: a script that an operation or a plugin has run may contain the same operation. The next
/// one fails.
const MOST_RUNS: usize = 16;

/// Carries an operation out. False if it has failed.
pub(crate) type Does = fn(&mut Machine, Given) -> bool;

/// Texts of a module that scripts refer to.
#[derive(Clone, Debug, Default)]
pub struct Texts {
    pub strings: Vec<String>,
    pub quick: Vec<String>,
}

/// Operations that were asked for and passed over, because the engine does not have them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Missing {
    pub code: u32,
    /// The script and the operation in it that asked first, counted from 0.
    pub script: String,
    pub place: u32,
    pub times: u64,
}

impl Missing {
    pub fn name(&self) -> &'static str {
        operation(self.code).map_or("an unknown operation", |operation| operation.name)
    }
}

/// Why a run was ended from outside.
#[derive(Clone, Debug, PartialEq)]
pub struct Stopped {
    /// The script, and the operation in it, counted from 0.
    pub script: String,
    pub place: u32,
    pub why: Words,
}

impl Mistake {
    /// All of it in one line.
    pub fn said(&self) -> Words {
        let Self { script, place, operation, why, .. } = self;
        if script.is_empty() {
            return why.clone();
        }
        say!(
            "{script}, operation {place} ({operation}): {why}",
            "{script} 第 {place} 个操作（{operation}）：{why}"
        )
    }
}

/// Something in a script that cannot be right, such as a register that is not there. The script goes on.
#[derive(Clone, Debug, PartialEq)]
pub struct Mistake {
    /// The script, and the operation in it, counted from 0. It has no name if the tables of the module do not
    /// fit together.
    pub script: String,
    pub place: u32,
    pub operation: &'static str,
    pub why: Words,
    pub times: u64,
}

/// Mistakes that are kept, each with its place.
const MOST_MISTAKES: usize = 1000;

/// What has come of a call from outside.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Called {
    /// Whether a condition holds, or a script has not failed.
    pub holds: bool,
    /// What the operation has stored in the values that it writes, in their order.
    pub values: Vec<i64>,
}

/// Something for whoever looks at the game.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A line for the player. The colour is red, green and blue.
    Message { text: String, color: Option<u32>, logged: bool },
    /// What a script has handed to a function of Lua.
    Lua { function: String, values: Vec<LuaValue> },
    /// An operation that only whoever shows the game can carry out, such as `play_sound`.
    Asked { operation: &'static str, values: Vec<Handed> },
    /// A sound of `sounds.txt` that begins at a place in the scene, or with nothing the one from there that
    /// ends. The flags are `sf_`.
    Sound { sound: Option<i64>, from: Source, flags: i64 },
    /// The player has achieved something, by the numbers of `header_common.py`.
    Achievement(i64),
}

/// Where a sound comes from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Source {
    At([f32; 3]),
    Agent(usize),
    /// The number of the prop instance.
    Prop(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Handed {
    Number(i64),
    Text(String),
}

impl Handed {
    /// What it takes of the memory.
    fn bytes(&self) -> usize {
        size_of::<Self>() + if let Self::Text(text) = self { text.len() } else { 0 }
    }
}

struct Frame {
    /// Where the caller goes on, and where it goes on if the script fails.
    back: u32,
    fail: u32,
    /// Its local variables and its parameters begin here.
    locals: u32,
    given: u32,
    loops: u32,
    part: Part,
}

/// On which kinds of ground somebody can go, on foot and in a ship.
type Passable = [[bool; 16]; 2];

pub struct Machine {
    program: Arc<Program>,
    /// The values of all instructions, and behind them those of calls from outside.
    values: Vec<i64>,
    /// Texts of calls from outside.
    given_texts: Vec<String>,
    texts: Arc<Texts>,
    pub(crate) data: Arc<Data>,
    pub state: State,
    /// As it was at the very beginning.
    pub(crate) begun: Arc<State>,
    /// What another engine has decided at random, to be done in the same way here.
    pub answers: Option<Answers>,
    pub options: Options,
    pub rules: Rules,
    /// Where scripts keep files, such as dictionaries. Without a folder they cannot.
    pub storage: Option<PathBuf>,
    pub keys: Keys,
    /// The player lets time pass on the map without going anywhere, and how many times faster it passes than usual.
    /// Whoever hears the keys says so before each step.
    pub waits: bool,
    pub hurry: f64,
    /// Something lies over the game that the player has opened himself, and time stands still.
    pub holds: bool,
    /// Milliseconds for which a script wants the whole game to stand still, and a battle or visit in it.
    pub(crate) sleeps: [f64; 2],
    /// What scripts show over the picture.
    pub screens: Screens,
    /// The files that menus and talks are made from.
    pub pages: Pages,
    /// The tableau that a script puts things on.
    pub(crate) easel: Option<Easel>,
    /// What the thing looks like that is just being made.
    pub(crate) made: Option<Dress>,
    /// Runs a line of a script as the console of the server does, and gives the answer. Whoever has a console sets it.
    pub console: Option<fn(&mut Machine, &str) -> String>,
    /// A script wants the talk to go on by itself.
    pub(crate) goes_on: bool,
    /// What scripts have done to the things of people, by whose they are and their place, each with the kind of thing.
    pub(crate) dresses: HashMap<(openwarband_mission::AgentId, usize), (u32, Dress)>,
    /// Presses on screens of the engine that somebody else takes, see [`Self::touch`].
    pub takes: BTreeSet<String>,
    /// The texts of the module and of the game in the language of the player. The words of the engine are among
    /// them, by names such as `ui_custom_battle`.
    pub words: Translation,
    /// The battle or the visit that goes on, if there is one.
    pub mission: Option<Box<Mission>>,
    /// Those who fight in it, and who have not come yet.
    pub(crate) armies: Armies,
    pub(crate) question: Option<Question>,
    /// What scripts do to its picture.
    pub sight: Sight,
    /// The ground and the walls of the scene that is there, for operations that ask for them.
    pub ground: Option<Rc<dyn Ground>>,
    /// The triggers of a prop run that has been struck.
    pub(crate) striking: bool,
    /// The missile that has just met something does not stay there.
    pub(crate) removes_missile: bool,
    /// A script hurts somebody right now.
    pub(crate) delivers: bool,
    /// Whom the blow is for whose triggers run now.
    pub(crate) hitting: Option<openwarband_mission::AgentId>,
    /// Until when offers between two agents count: whom they are made to, and by whom.
    pub(crate) offers: BTreeMap<(i64, i64), f64>,
    /// What the engine can do, in the order of the list of all operations, and whether plugins are asked before.
    does: Vec<(Option<How>, bool)>,
    /// What those did before that do nothing now.
    idled: Vec<(usize, Option<How>)>,
    pub(crate) hooks: Hooks,
    pub(crate) rule_scripts: RuleScripts,
    pub(crate) tables: Arc<Tables>,
    /// Lines of the menu that opens at a party on the map, while a script puts it together.
    pub(crate) context_lines: Vec<(String, i64)>,
    /// Where the player points at on the map.
    pub pointer_on_map: [f32; 2],
    /// Seconds since 1970: universal time, and that of the place where the player is.
    pub now: [i64; 2],
    /// Where the tables of the module are.
    pub(crate) folder: Option<Folder>,
    pub(crate) letters: Letters,
    pub(crate) requests: Requests,
    /// What has been asked for to be opened, the last one behind the others.
    pub(crate) redirects: Vec<Redirect>,
    /// An operation runs that no script has in it, but a plugin or a tool.
    pub(crate) is_called: bool,
    /// The window of things or of the party that is open.
    pub(crate) dealing: Option<Dealing>,
    /// See [`Self::look_anew`].
    pub(crate) looks_anew: bool,
    /// Something has been done that the player decides, so whoever shows it has to look again.
    pub has_managed: bool,
    pub(crate) scene: SceneState,
    /// What scripts have changed about scenes, by their numbers.
    pub(crate) sites: BTreeMap<i64, SceneChange>,
    /// Missions that have begun so far.
    pub(crate) missions: u64,
    /// Blows that others have to hear of, see [`Self::take_struck`].
    pub(crate) struck: Vec<Struck>,
    /// What functions in Lua a script can call.
    pub lua: Lua,
    /// A function in Lua wants the `lua_call` that runs it to fail. It says so here.
    pub lua_fails: bool,
    pub editing: Editing,
    pub touching: Touching,
    /// How much nearer everything looks when the player looks closely.
    pub zoom: f64,
    /// The files that scripts have last read tables from again, by the usual one.
    pub(crate) reloaded: BTreeMap<&'static str, String>,
    /// What scripts have changed about kinds of items.
    pub(crate) changed_items: BTreeMap<(i64, ItemPart), i64>,
    /// Rules that a game may exchange.
    pub laws: CampaignLaws,
    /// The other people in the game, if there are any.
    pub online: Online,
    /// Parties that fight on the map, while all of them move.
    pub(crate) fighting: HashSet<i64>,
    /// Those that are attached to each party, meanwhile.
    pub(crate) guests: Option<HashMap<i64, Vec<i64>>>,
    /// Where on the map somebody can go on foot and in a ship, for the kinds of ground that each of them can cross.
    pub(crate) regions: Option<(Passable, [Vec<u32>; 2])>,
    /// A script wants to know what takes so long.
    pub profiles: bool,
    /// What the present line of a talk is about, if there is one for every troop, party and so on.
    pub(crate) repeated: i64,
    pub(crate) triggers: Triggers,
    pub(crate) happening: Happening,
    missing: BTreeMap<u32, Missing>,
    mistakes: BTreeMap<(u32, u32), Mistake>,
    fresh: Vec<(u32, u32)>,
    /// The instruction that runs, for whoever wants to say where something is wrong.
    here: u32,
    events: Vec<Event>,
    pub(crate) handed: Vec<LuaValue>,
    /// Bytes of text in the two.
    pub(crate) waiting: usize,
    /// Operations that one run may take. A script that never ends is stopped.
    pub most: u64,
    /// Events that may wait until somebody takes them, and the bytes that they and values for Lua may take. A
    /// script that makes more is stopped.
    pub most_events: usize,
    pub most_waiting: usize,
    // What a run needs.
    frames: Vec<Frame>,
    locals: Vec<i64>,
    given: Vec<i64>,
    pub(crate) loops: Vec<i64>,
    /// The present keys of loops over dictionaries, and how many loops are around each.
    pub(crate) keys_before: Vec<(usize, String)>,
    /// Where the local variables of the present script begin.
    base: usize,
    pass_over: bool,
    run: u64,
    /// The run may go on to this number of operations.
    end: u64,
    /// What a script or a trigger has given back to the engine.
    pub(crate) result: Option<i64>,
    pub(crate) result_text: Option<String>,
    /// Scripts that operations and plugins have run, within each other.
    runs: usize,
    /// An operation has asked for more than there may be.
    too_much: Option<Words>,
    /// What was wrong with a call from outside.
    complaint: Option<Words>,
    stopped: Option<Stopped>,
}

impl fmt::Debug for Machine {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let scripts = self.program.scripts.len();
        f.debug_struct("Machine")
            .field("scripts", &scripts)
            .field("run", &self.run)
            .finish_non_exhaustive()
    }
}

/// Whether an operation that is only told takes a text in the place with this name.
fn is_text(name: &str) -> bool {
    const TEXTS: [&str; 3] = ["url", "file", "path_from_module_directory"];
    name != "string_register"
        && (name.starts_with("string_")
            || name.ends_with("string_id")
            || name.ends_with("_name")
            || TEXTS.contains(&name))
}

impl Machine {
    pub fn new(program: Program, texts: Texts, state: State) -> Self {
        let mut does = vec![(None, false); operations().len()];
        let places: HashMap<_, _> =
            operations().iter().enumerate().map(|(at, operation)| (operation.name, at)).collect();
        for (name, how) in crate::OPERATIONS.iter().copied().flatten() {
            let place = places.get(name);
            does[*place.unwrap_or_else(|| panic!("{name} is in no list"))].0 = Some(How::Do(*how));
        }
        for name in ASKED {
            does[places[name]].0 = Some(How::Ask);
        }
        for name in idle::EVERYWHERE {
            does[places[name]].0 = Some(How::Idle);
        }
        let mut program = program;
        let rule_scripts = rule_scripts(&program);
        let mut machine = Self {
            values: std::mem::take(&mut program.values),
            given_texts: vec![],
            program: Arc::new(program),
            texts: Arc::new(texts),
            data: Arc::default(),
            begun: Arc::new(state.clone()),
            state,
            answers: None,
            options: Options::default(),
            rules: Rules::default(),
            storage: None,
            keys: Keys::default(),
            holds: false,
            sleeps: [0.0; 2],
            waits: false,
            hurry: 1.0,
            screens: Screens::default(),
            pages: Pages::default(),
            takes: BTreeSet::new(),
            easel: None,
            made: None,
            dresses: HashMap::new(),
            goes_on: false,
            console: None,
            words: Translation::default(),
            mission: None,
            armies: Armies::default(),
            question: None,
            sight: Sight::default(),
            ground: None,
            striking: false,
            removes_missile: false,
            delivers: false,
            hitting: None,
            offers: BTreeMap::new(),
            hooks: Hooks::default(),
            rule_scripts,
            tables: Arc::default(),
            context_lines: vec![],
            pointer_on_map: [0.0; 2],
            now: [0; 2],
            folder: None,
            letters: Letters::default(),
            requests: Requests::default(),
            redirects: vec![],
            is_called: false,
            dealing: None,
            looks_anew: false,
            has_managed: false,
            scene: SceneState::default(),
            sites: BTreeMap::new(),
            struck: vec![],
            missions: 0,
            lua: Lua::default(),
            lua_fails: false,
            editing: Editing::default(),
            touching: Touching::default(),
            zoom: 1.0,
            reloaded: BTreeMap::new(),
            changed_items: BTreeMap::new(),
            laws: CampaignLaws::default(),
            online: Online::default(),
            idled: vec![],
            fighting: HashSet::new(),
            guests: None,
            regions: None,
            profiles: false,
            repeated: 0,
            triggers: Triggers::default(),
            happening: Happening::default(),
            does,
            missing: BTreeMap::new(),
            mistakes: BTreeMap::new(),
            fresh: vec![],
            here: 0,
            events: vec![],
            handed: vec![],
            waiting: 0,
            most: 2_000_000_000,
            most_events: 100_000,
            most_waiting: MOST_WAITING,
            frames: vec![],
            locals: vec![],
            given: vec![],
            loops: vec![],
            keys_before: vec![],
            base: 0,
            pass_over: false,
            run: 0,
            end: 0,
            result: None,
            result_text: None,
            runs: 0,
            too_much: None,
            complaint: None,
            stopped: None,
        };
        machine.idle(&idle::FOR_PLAYERS);
        machine
    }

    /// Lets these operations do nothing, and all others what they do.
    pub(crate) fn idle(&mut self, names: &[&str]) {
        for (place, how) in std::mem::take(&mut self.idled) {
            self.does[place].0 = how;
        }
        for place in names.iter().filter_map(|name| crate::operation::place_of(name)) {
            let before = self.does[place].0.replace(How::Idle);
            self.idled.push((place, before));
        }
    }

    /// Opens the module in this folder. The state is that before the first script of a new game runs.
    pub fn open(folder: &Path) -> Result<Self, Problem> {
        Self::open_translated(folder, Translation::default())
    }

    /// The same with its texts in another language, see [`Translation::open`]. Which one it is does not matter to
    /// scripts, but names that they have stored go into saved games as they are.
    pub fn open_translated(
        folder: impl Into<Folder>,
        translation: Translation,
    ) -> Result<Self, Problem> {
        let folder = &folder.into();
        let strings = |file: &str| -> Result<Vec<String>, Problem> {
            let table = translated(folder, file, &translation)?;
            let text = |row: &Row| row.text("text").map(|text| text.show().replace('_', " "));
            Ok(table.rows("strings").iter().map(|row| text(row).unwrap_or_default()).collect())
        };
        let texts =
            Texts { strings: strings("strings.txt")?, quick: strings("quick_strings.txt")? };
        let (campaign, data) = Campaign::open(folder, &translation)?;
        let mut state = State { globals: vec![0; data.names.globals.len()], ..State::default() };
        for (kind, count) in [
            (Kind::Troop, campaign.troops.len()),
            (Kind::Party, campaign.parties.len()),
            (Kind::Faction, campaign.factions.len()),
            (Kind::Scene, data.names.scenes.len()),
            (Kind::Template, data.templates.len()),
            (Kind::Quest, campaign.quests.len()),
            (Kind::Item, data.items.len()),
        ] {
            state.slots_mut(kind).room(count);
        }
        state.campaign = campaign;
        let mut program = Program::new(&open(folder, "scripts.txt")?);
        let triggers = Triggers::read(&mut program, &mut |file| match folder.has(file) {
            true => open(folder, file).map(Some),
            false => Ok(None),
        })?;
        let table = |file: &str| -> Result<Option<Table>, Problem> {
            let there = folder.has(file);
            there.then(|| translated(folder, file, &translation)).transpose()
        };
        let menus = table("menus.txt")?.map_or(vec![], |table| menus::read(&mut program, &table));
        let lines =
            table("conversation.txt")?.map_or(vec![], |table| talks::read(&mut program, &table));
        let tableaus = table("tableau_materials.txt")?;
        let tableaus = tableaus.map_or(vec![], |table| tableaus::read(&mut program, &table));
        let mut machine = Self::new(program, texts, state);
        machine.tables = Arc::new(Tables { menus, lines, tableaus });
        machine.triggers = triggers;
        // The screens of the engine lie as the module says.
        machine.pages.variables = crate::screens::variables(&data.game_variables);
        machine.data = Arc::new(data);
        machine.words = translation;
        machine.folder = Some(folder.clone());
        Ok(machine)
    }

    /// The files of the module, if it was read from any.
    pub fn folder(&self) -> Option<&Folder> {
        self.folder.as_ref()
    }

    pub fn data(&self) -> &Data {
        &self.data
    }

    pub fn program(&self) -> &Program {
        &self.program
    }

    /// Whether the engine has an operation. Those that whoever shows the game carries out count as well.
    pub fn can(&self, code: u32) -> bool {
        let place = crate::operation::place(code);
        crate::program::is_order(code) || place.is_some_and(|place| self.does[place].0.is_some())
    }

    /// Takes an operation away, as if the engine did not have it. Only for tests. False if there is no such
    /// operation, or if it begins or ends a block.
    #[doc(hidden)]
    pub fn without(&mut self, operation: &str) -> bool {
        let place = operations().iter().position(|own| own.name == operation);
        let place = place.filter(|at| !crate::program::is_order(operations()[*at].code));
        place.is_some_and(|place| self.does[place].0.take().is_some())
    }

    /// Whether an operation is only told to whoever shows the game, see [`Event::Asked`].
    pub fn tells(&self, code: u32) -> bool {
        let place = crate::operation::place(code);
        place.is_some_and(|place| {
            let is_wish = |(name, _): &(&str, Does)| *name == operations()[place].name;
            matches!(self.does[place].0, Some(How::Ask))
                || crate::wishes::OPERATIONS.iter().any(is_wish)
                || crate::redirects::TOLD.contains(&operations()[place].name)
        })
    }

    /// What was passed over so far.
    pub fn missing(&self) -> impl Iterator<Item = &Missing> {
        self.missing.values()
    }

    /// What scripts have done that cannot be right.
    pub fn mistakes(&self) -> impl Iterator<Item = &Mistake> {
        self.mistakes.values()
    }

    /// Says that the present operation has been asked for something that cannot be right.
    pub(crate) fn wrong(&mut self, why: Words) {
        // One that was called from outside is told to whoever has called it.
        let Some(frame) = self.frames.last() else {
            self.complaint = Some(why);
            return;
        };
        let at = self.here as usize;
        let (part, place) = (frame.part, self.program.places[at]);
        let key = (part.0, place);
        if self.mistakes.len() < MOST_MISTAKES || self.mistakes.contains_key(&key) {
            let operation = match self.program.code[at].act {
                Act::Do(which) => operations()[usize::from(which)].name,
                _ => "",
            };
            let script = self.program.name(part).to_owned();
            let fresh = &mut self.fresh;
            let new = || {
                fresh.push(key);
                Mistake { script, place, operation, why, times: 0 }
            };
            self.mistakes.entry(key).or_insert_with(new).times += 1;
        }
    }

    /// Says that something is wrong with the tables of the module, and not with a single operation.
    pub(crate) fn complain(&mut self, why: Words) {
        let of_tables = (u32::MAX, 0)..=(u32::MAX, u32::MAX);
        let count = self.mistakes.len() as u32;
        let mut known = self.mistakes.range_mut(of_tables).map(|(_, mistake)| mistake);
        if let Some(mistake) = known.find(|mistake| mistake.why == why) {
            mistake.times += 1;
        } else if self.mistakes.len() < MOST_MISTAKES {
            let mistake = Mistake { script: String::new(), place: 0, operation: "", why, times: 1 };
            self.mistakes.insert((u32::MAX, count), mistake);
            self.fresh.push((u32::MAX, count));
        }
    }

    /// Those of [`Self::mistakes`] that nobody has asked for yet.
    pub fn new_mistakes(&mut self) -> Vec<Mistake> {
        let fresh = std::mem::take(&mut self.fresh);
        fresh.iter().filter_map(|key| self.mistakes.get(key).cloned()).collect()
    }

    /// Carries out one operation for somebody outside, such as a plugin. There is a value for each one that
    /// it takes. Those that it writes begin with what is given.
    ///
    /// A number in the place of a text is that of a register.
    pub fn call(&mut self, name: &str, values: &[Handed]) -> Result<Called, Words> {
        let Some(place) = crate::operation::place_of(name) else {
            let hint = meant(name, operations().iter().map(|operation| operation.name));
            return Err(say!(
                "there is no operation `{name}`. {hint}",
                "没有叫 `{name}` 的操作。{hint}"
            ));
        };
        let operation = &operations()[place];
        if operation.code == crate::operation::code::CALL {
            return self.call_script(values);
        }
        if crate::program::is_order(operation.code) {
            return Err(say!(
                "`{name}` only makes sense between others",
                "`{name}` 只能和别的操作放在一起用"
            ));
        }
        let (how, watched) = self.does[place];
        let Some(how) = how.or(watched.then_some(How::Miss)) else {
            return Err(say!("the engine does not have `{name}` yet", "引擎还没有 `{name}`"));
        };
        let needed = operation.takes.iter().filter(|taken| !taken.optional).count();
        let (given, most) = (values.len(), operation.takes.len().max(needed));
        if given < needed || given > most.max(16) {
            let takes: Vec<_> = operation.takes.iter().map(|taken| taken.name).collect();
            let takes = takes.join(", ");
            return Err(say!(
                "`{name}` takes {needed} values and has got {given}: {takes}",
                "`{name}` 要 {needed} 个值，给了 {given} 个：{takes}"
            ));
        }
        if self.runs >= MOST_RUNS {
            return Err(say!(
                "`{name}` was called from within itself {MOST_RUNS} times",
                "`{name}` 在自己里面又调用自己，已有 {MOST_RUNS} 层"
            ));
        }
        self.runs += 1;
        let first = self.values.len();
        let (base, texts) = (self.base, self.given_texts.len());
        self.base = self.locals.len();
        for (at, value) in values.iter().enumerate() {
            let written = operation.takes.get(at).is_some_and(|taken| taken.written);
            let value = match value {
                Handed::Text(text) => {
                    self.given_texts.push(within(text, MOST_TEXT).to_owned());
                    tagged(GIVEN_TEXT, self.given_texts.len() - 1)
                }
                // A large number would be taken for something else.
                Handed::Number(number) if !written && matches!(kind(*number), 0 | 128..) => *number,
                Handed::Number(number) => {
                    self.locals.push(*number);
                    tagged(LOCAL, self.locals.len() - self.base - 1)
                }
            };
            self.values.push(value);
        }
        let given = Given { first: first as u32, count: values.len() };
        let (pass_over, frames) =
            (std::mem::take(&mut self.pass_over), std::mem::take(&mut self.frames));
        self.complaint = None;
        let was_called = std::mem::replace(&mut self.is_called, true);
        let holds = if watched {
            self.operate(place, how, given, 0)
        } else {
            self.carry_out(place, how, given, 0)
        };
        self.is_called = was_called;
        self.runs -= 1;
        let written = operation.takes.iter().enumerate().take(values.len());
        let written = written.filter(|(_, taken)| taken.written).map(|(at, _)| self.get(given, at));
        let written = written.collect();
        self.values.truncate(first);
        self.given_texts.truncate(texts);
        self.locals.truncate(self.base);
        (self.base, self.pass_over, self.frames) = (base, pass_over, frames);
        match self.too_much.take().or(self.complaint.take()) {
            Some(why) => Err(why),
            None => Ok(Called { holds, values: written }),
        }
    }

    /// The first value says which script, by its number or name, and the others are its parameters.
    fn call_script(&mut self, values: &[Handed]) -> Result<Called, Words> {
        let (script, parameters) = values.split_first().ok_or_else(|| {
            say!("`call_script` has to be told which script", "`call_script` 要写明是哪个脚本")
        })?;
        let part = match script {
            Handed::Number(number) => {
                usize::try_from(*number).ok().and_then(|at| self.program.script(at))
            }
            Handed::Text(name) => self.program.named(name.strip_prefix("script_").unwrap_or(name)),
        };
        let part = part.ok_or_else(|| match script {
            Handed::Number(number) => {
                say!("there is no script {number}", "没有编号是 {number} 的脚本")
            }
            Handed::Text(name) => {
                let hint = meant(name, self.program.scripts());
                say!("there is no script `{name}`. {hint}", "没有叫 `{name}` 的脚本。{hint}")
            }
        })?;
        let numbers = parameters.iter().map(|value| match value {
            Handed::Number(number) => Ok(*number),
            Handed::Text(text) => Err(say!(
                "scripts take numbers and not the text {text:?}; put it into a register",
                "脚本的参数只能是数，不能是文字 {text:?}；请放进文字寄存器"
            )),
        });
        let numbers: Vec<_> = numbers.collect::<Result<_, _>>()?;
        let holds = self.run(part, &numbers);
        match self.stopped() {
            Some(stopped) => Err(stopped.why.clone()),
            None => Ok(Called { holds, values: vec![] }),
        }
    }

    /// What has happened since the last time somebody asked.
    pub fn take_events(&mut self) -> Vec<Event> {
        self.waiting = self.handed.iter().map(LuaValue::bytes).sum();
        std::mem::take(&mut self.events)
    }

    /// How many operations have run.
    pub fn count(&self) -> u64 {
        self.run
    }

    /// The numbers that scripts themselves give an operation as one of its values, such as the props that they
    /// put up.
    pub fn given(&self, operation: &str, at: usize) -> BTreeSet<i64> {
        self.program.given(&self.values, operation, at)
    }

    /// Ends the run, since there would be too much of something. An operation returns what this does.
    pub(crate) fn stop_for(&mut self, why: Words) -> bool {
        self.too_much = Some(why);
        false
    }

    /// Why something has been stopped while no script runs, for whoever tells it on.
    pub(crate) fn take_reason(&mut self) -> Words {
        self.too_much.take().unwrap_or_default()
    }

    /// Counts work that takes longer than an operation does, so that a run also ends if it has only little to
    /// do very often.
    pub(crate) fn spend(&mut self, bytes: usize) {
        self.run = self.run.saturating_add(bytes as u64 / 64);
    }

    /// Counts things that were looked at as if each of them had been an operation.
    pub(crate) fn look(&mut self, things: usize) {
        self.run = self.run.saturating_add(things as u64);
    }

    /// How many more operations may be counted before the present run is stopped.
    pub(crate) fn steps_left(&self) -> u64 {
        self.end.saturating_sub(self.run)
    }

    /// Whether so many more bytes of text may wait.
    fn wait_for(&mut self, bytes: usize) -> bool {
        let fits = self.waiting + bytes <= self.most_waiting;
        self.waiting += if fits { bytes } else { 0 };
        fits
    }

    /// Adds an event. The bytes are those of texts that were not waiting before.
    pub(crate) fn tell(&mut self, event: Event, bytes: usize) -> bool {
        if self.events.len() >= self.most_events || !self.wait_for(bytes) {
            let count = self.events.len();
            return self.stop_for(say!(
                "{count} messages and calls to Lua are waiting, and there is no room for more",
                "有 {count} 条消息和对 Lua 的调用还没有取走，放不下更多"
            ));
        }
        self.events.push(event);
        true
    }

    /// Asks whoever shows the game for something. Texts are filled in now, since registers change.
    fn ask(&mut self, which: usize, given: Given) -> bool {
        let operation = &operations()[which];
        // Whatever else stands behind them in a file means nothing.
        let count = given.count.min(operation.takes.len());
        let mut values = Vec::with_capacity(count);
        for (at, taken) in operation.takes[..count].iter().enumerate() {
            let is_text = is_text(taken.name);
            // A number below 0 in place of a text asks for something else, such as to close a window.
            values.push(match is_text && self.raw(given, at) >= 0 {
                true => match self.known_text(given, at) {
                    Some(text) => Handed::Text(text),
                    None => return true,
                },
                false => Handed::Number(self.get(given, at)),
            });
        }
        let bytes = values.iter().map(Handed::bytes).sum();
        self.tell(Event::Asked { operation: operation.name, values }, bytes)
    }

    /// The same for an operation that has looked at its values before.
    pub(crate) fn wish(&mut self, operation: &str, given: Given) -> bool {
        crate::operation::place_of(operation).is_none_or(|which| self.ask(which, given))
    }

    /// Runs a script that the engine itself looks for, and gives its result. There is none if the module has
    /// no such script.
    pub(crate) fn consult(&mut self, script: &str, parameters: &[i64]) -> Option<i64> {
        self.program.named(script)?;
        // Old modules leave it in the first register only.
        Some(self.told_by(script, parameters).unwrap_or(self.state.registers[0]))
    }

    /// The same, but nothing as well if the script has not said it with `set_trigger_result`.
    pub(crate) fn told_by(&mut self, script: &str, parameters: &[i64]) -> Option<i64> {
        let part = self.program.named(script)?;
        self.result = None;
        self.run(part, parameters);
        self.result.take()
    }

    /// Keeps a value for the next call of a function of Lua.
    pub(crate) fn hand(&mut self, value: LuaValue) -> bool {
        let bytes = value.bytes();
        if self.handed.len() >= MOST_HANDED || !self.wait_for(bytes) {
            let count = self.handed.len();
            return self.stop_for(say!(
                "{count} values are waiting for a call to Lua, and there is no room for more",
                "给 Lua 准备的 {count} 个值还没有用掉，放不下更多"
            ));
        }
        self.handed.push(value);
        true
    }

    /// Takes the last of the values that were kept.
    pub(crate) fn take_handed(&mut self, count: i64) -> Vec<LuaValue> {
        let count = usize::try_from(count).unwrap_or(0).min(self.handed.len());
        self.handed.split_off(self.handed.len() - count)
    }

    fn number_at(&self, value: i64) -> i64 {
        match kind(value) {
            // A colour, or a number below 0, from the time when numbers had 32 bits.
            0 if value >> 24 == 0xff => value - (1 << 32),
            0 => value,
            LOCAL => self.locals.get(self.base + number(value) as usize).copied().unwrap_or(0),
            GLOBAL => self.state.globals.get(number(value) as usize).copied().unwrap_or(0),
            REGISTER => self.state.registers.get(number(value) as usize).copied().unwrap_or(0),
            // Numbers below 0 have all of the upper bits.
            128.. => value,
            _ => number(value),
        }
    }

    /// A value as it stands in the file.
    pub(crate) fn raw(&self, given: Given, at: usize) -> i64 {
        self.values[given.first as usize + at]
    }

    /// The number that a value stands for. One that was left out is 0.
    pub(crate) fn get(&self, given: Given, at: usize) -> i64 {
        if at < given.count { self.number_at(self.raw(given, at)) } else { 0 }
    }

    /// Writes the variable that a value names.
    pub(crate) fn put(&mut self, given: Given, at: usize, number: i64) {
        if at < given.count {
            self.write(self.raw(given, at), number);
        }
    }

    fn write(&mut self, variable: i64, value: i64) {
        let at = number(variable) as usize;
        let place = match kind(variable) {
            LOCAL => self.locals.get_mut(self.base + at),
            GLOBAL => {
                if at >= self.state.globals.len() && at < 1 << 20 {
                    self.state.globals.resize(at + 1, 0);
                }
                self.state.globals.get_mut(at)
            }
            REGISTER => self.state.registers.get_mut(at),
            _ => None,
        };
        if let Some(place) = place {
            *place = value;
        }
    }

    /// A text by a value: a register for texts, or a text of the module. It is not filled in.
    fn text_at(&self, value: i64) -> &str {
        self.find_text(value).map_or("", String::as_str)
    }

    fn find_text(&self, value: i64) -> Option<&String> {
        let (texts, at) = match kind(value) {
            0 => (&self.state.strings, value),
            QUICK_STRING => (&self.texts.quick, number(value)),
            STRING => (&self.texts.strings, number(value)),
            GIVEN_TEXT => (&self.given_texts, number(value)),
            _ => (&self.texts.strings, self.number_at(value)),
        };
        usize::try_from(at).ok().and_then(|at| texts.get(at))
    }

    /// The text that a value stands for, with everything in it filled in.
    pub(crate) fn text(&mut self, given: Given, at: usize) -> String {
        if at >= given.count {
            return String::new();
        }
        let value = self.raw(given, at);
        let text = self.text_at(value);
        let length = text.len().min(MOST_TEXT);
        // What is in a register was filled in when it got there.
        let out = if kind(value) == 0 {
            text.to_owned()
        } else {
            let mut out = Growing::default();
            fill(text, &self.state, &mut out);
            out.finish()
        };
        self.spend(length + out.len());
        out
    }

    /// Fills in a text that does not come from a script. It never becomes longer than a page.
    pub(crate) fn fill(&mut self, text: &str) -> String {
        let mut out = Growing::up_to(MOST_PAGE);
        fill(text, &self.state, &mut out);
        let out = out.finish();
        self.spend(text.len() + out.len());
        out
    }

    /// The same, or nothing if there is no such text, which is written down.
    pub(crate) fn known_text(&mut self, given: Given, at: usize) -> Option<String> {
        let value = if at < given.count { self.raw(given, at) } else { -1 };
        if self.find_text(value).is_none() {
            let number = if at < given.count { self.get(given, at) } else { -1 };
            self.wrong(match kind(value) {
                0 if value >= 0 => {
                    say!(
                        "there is no register s{number} for texts",
                        "没有 s{number} 这个文字寄存器"
                    )
                }
                _ => {
                    say!("there is no text with the number {number}", "没有编号是 {number} 的文字")
                }
            });
            return None;
        }
        Some(self.text(given, at))
    }

    /// A name, or another text that many things have one of.
    pub(crate) fn short_text(&mut self, given: Given, at: usize) -> String {
        within(&self.text(given, at), MOST_NAME).to_owned()
    }

    /// The register for texts that a value names, or nothing if there is none, which is written down.
    pub(crate) fn known_register(&mut self, given: Given, at: usize) -> Option<usize> {
        let number = self.get(given, at);
        let register = usize::try_from(number).ok().filter(|at| *at < self.state.strings.len());
        if register.is_none() {
            self.wrong(say!(
                "there is no register s{number} for texts",
                "没有 s{number} 这个文字寄存器"
            ));
        }
        register
    }

    pub(crate) fn put_text(&mut self, given: Given, at: usize, text: String) {
        if let Some(register) = self.known_register(given, at) {
            self.state.strings[register] = text;
        }
    }

    /// The parameter of the present script with this number, counted from 1.
    pub(crate) fn parameter(&self, number: i64) -> Option<i64> {
        let frame = self.frames.last()?;
        let at = usize::try_from(number).ok()?.checked_sub(1)?;
        self.given[frame.given as usize..].get(at).copied()
    }

    /// Whether there is a thing of a kind with the number that a value gives. Otherwise that is written down.
    pub(crate) fn has(&mut self, kind: Kind, given: Given, at: usize) -> bool {
        let number = if at < given.count { self.get(given, at) } else { -1 };
        let count = match kind {
            Kind::Troop => self.state.campaign.troops.len(),
            Kind::Item => self.data.items.len(),
            _ => self.state.slots(kind).things(),
        };
        let is_there = usize::try_from(number).is_ok_and(|at| at < count)
            && (kind != Kind::Party || self.state.campaign.party(number).is_some());
        if !is_there {
            let (en, zh) = kind.names();
            self.wrong(say!("there is no {en} {number}", "没有编号是 {number} 的{zh}"));
        }
        is_there
    }

    /// The agent of a troop in the present mission, the first one if there are several.
    pub(crate) fn agent_of(&self, troop: i64) -> Option<i64> {
        let agents = &self.mission.as_ref()?.agents;
        agents.iter().find(|id| agents.origins[*id].troop == troop).map(|id| id as i64)
    }

    pub(crate) fn troop_of(&self, agent: i64) -> Option<i64> {
        let agents = &self.mission.as_ref()?.agents;
        Some(agents.origins[agents.find(agent)?].troop)
    }

    /// Runs a script or another part. False if it has failed.
    pub fn run(&mut self, part: Part, parameters: &[i64]) -> bool {
        // What runs within something else has no more time than that.
        let is_late = !self.frames.is_empty() && self.run > self.end;
        if self.runs >= MOST_RUNS || is_late {
            return false;
        }
        self.runs += 1;
        // An operation can have a script run while another one does.
        let outside = (std::mem::take(&mut self.frames), self.base, self.pass_over);
        if outside.0.is_empty() {
            self.end = self.run.saturating_add(self.most);
            self.stopped = None;
        }
        let (locals, given, loops) = (self.locals.len(), self.given.len(), self.loops.len());
        self.pass_over = false;
        self.given.extend(parameters);
        let done = match self.may_enter(part, given) {
            Some(failed) => !failed,
            None if !self.has_room(part) => {
                let script = self.program.name(part).to_owned();
                self.stopped = Some(Stopped { script, place: 0, why: crowded() });
                false
            }
            None => {
                self.enter(part, given as u32, GIVE_UP, GIVE_UP);
                self.go(self.program.parts[part.0 as usize].start)
            }
        };
        self.runs -= 1;
        (self.frames, self.base, self.pass_over) = outside;
        self.locals.truncate(locals);
        self.given.truncate(given);
        self.loops.truncate(loops);
        if self.frames.is_empty() {
            // Nobody calls Lua with them any more.
            self.waiting -= self.handed.drain(..).map(|value| value.bytes()).sum::<usize>();
        }
        done
    }

    /// Asks the plugins about a script whose parameters are in place from this one on. Gives whether the call has
    /// failed if they do not let it run.
    fn may_enter(&mut self, part: Part, parameters: usize) -> Option<bool> {
        if !self.hooks.has_script(part) {
            return None;
        }
        let given = self.given[parameters..].to_vec();
        match self.ask_script(part, &given) {
            Enter::Run => None,
            Enter::With(given) => {
                self.given.truncate(parameters);
                self.given.extend(given);
                None
            }
            Enter::Skip { failed } => Some(failed),
        }
    }

    fn has_room(&self, part: Part) -> bool {
        self.locals.len() + self.program.parts[part.0 as usize].locals as usize <= MOST_LOCALS
    }

    fn enter(&mut self, part: Part, given: u32, back: u32, fail: u32) {
        let locals = self.locals.len();
        self.base = locals;
        self.spend(self.program.parts[part.0 as usize].locals as usize * 8);
        self.locals.resize(locals + self.program.parts[part.0 as usize].locals as usize, 0);
        let loops = self.loops.len() as u32;
        self.frames.push(Frame { back, fail, locals: locals as u32, given, loops, part });
    }

    /// Leaves the present script. Gives where the caller goes on, or nothing if there is none.
    fn leave(&mut self, failed: bool) -> Option<u32> {
        let frame = self.frames.pop()?;
        self.locals.truncate(frame.locals as usize);
        self.given.truncate(frame.given as usize);
        self.loops.truncate(frame.loops as usize);
        self.base = self.frames.last()?.locals as usize;
        Some(if failed { frame.fail } else { frame.back })
    }

    fn go(&mut self, start: u32) -> bool {
        let program = self.program.clone();
        let mut at = start;
        loop {
            if at == GIVE_UP {
                // The present script has failed outside of everything.
                match self.leave(true) {
                    Some(fail) => at = fail,
                    None => return false,
                }
                continue;
            }
            let instruction = program.code[at as usize];
            let Instruction { act, flags, count, first, fail, to } = instruction;
            let given = Given { first, count: usize::from(count) };
            self.run += 1;
            match act {
                Act::Do(which) => {
                    if self.pass_over {
                        // One that is passed over and lets the next one off as well keeps doing so.
                        self.pass_over = flags & EITHER != 0;
                        at += 1;
                        continue;
                    }
                    let (does, watched) = self.does[usize::from(which)];
                    let does = if watched { does.or(Some(How::Miss)) } else { does };
                    let Some(does) = does else {
                        self.miss(operations()[usize::from(which)].code, at);
                        at += 1;
                        continue;
                    };
                    self.here = at;
                    let done = if watched {
                        self.operate(usize::from(which), does, given, at)
                    } else {
                        self.carry_out(usize::from(which), does, given, at)
                    };
                    if !done && let Some(why) = self.too_much.take() {
                        return self.stop(at, why);
                    }
                    at = if flags == 0 {
                        if done { at + 1 } else { fail }
                    } else {
                        let done = done != (flags & NEGATED != 0);
                        if flags & EITHER != 0 {
                            self.pass_over = done;
                            at + 1
                        } else if done {
                            at + 1
                        } else {
                            fail
                        }
                    };
                }
                Act::Call => {
                    self.pass_over = false;
                    let script = self.get(given, 0);
                    let part =
                        usize::try_from(script).ok().and_then(|script| program.script(script));
                    if self.run > self.end {
                        return self.stop(at, endless());
                    }
                    let Some(part) = part.filter(|_| self.frames.len() < DEEPEST) else {
                        at += 1;
                        continue;
                    };
                    let parameters = self.given.len();
                    for value in 1..given.count {
                        let value = self.get(given, value);
                        self.given.push(value);
                    }
                    if self.hooks.any_script()
                        && let Some(failed) = self.may_enter(part, parameters)
                    {
                        self.given.truncate(parameters);
                        at = if failed { fail } else { at + 1 };
                        continue;
                    }
                    if !self.has_room(part) {
                        return self.stop(at, crowded());
                    }
                    self.enter(part, parameters as u32, at + 1, fail);
                    at = program.parts[part.0 as usize].start;
                }
                Act::Jump => at = to,
                Act::Range => {
                    let (low, high) = (self.get(given, 1), self.get(given, 2));
                    self.put(given, 0, low);
                    at = if low < high {
                        self.loops.push(low);
                        at + 1
                    } else {
                        to
                    };
                }
                Act::RangeNext => {
                    if self.run > self.end {
                        return self.stop(at, endless());
                    }
                    // Where the loop is does not depend on what has become of its variable. Where it ends is
                    // looked up in every round.
                    let next = self.loops.pop().map_or(i64::MAX, |last| last.saturating_add(1));
                    at = if next < self.get(given, 2) {
                        self.put(given, 0, next);
                        self.loops.push(next);
                        to
                    } else {
                        at + 1
                    };
                }
                Act::RangeBack => {
                    let (low, high) = (self.get(given, 1), self.get(given, 2));
                    let first = high.wrapping_sub(1);
                    self.put(given, 0, first);
                    at = if first >= low {
                        self.loops.push(first);
                        at + 1
                    } else {
                        to
                    };
                }
                Act::RangeBackNext => {
                    if self.run > self.end {
                        return self.stop(at, endless());
                    }
                    let next = self.loops.pop().map_or(i64::MIN, |last| last.saturating_sub(1));
                    at = if next >= self.get(given, 1) {
                        self.put(given, 0, next);
                        self.loops.push(next);
                        to
                    } else {
                        at + 1
                    };
                }
                Act::Each(which) | Act::EachNext(which) => {
                    if self.run > self.end {
                        return self.stop(at, endless());
                    }
                    let first = matches!(act, Act::Each(_));
                    let last = if first { None } else { self.loops.pop() };
                    let (_, stores, next) = crate::LOOPS[usize::from(which)];
                    let next = next(self, given, last);
                    at = match next {
                        Some(next) => {
                            if stores {
                                self.put(given, 0, next);
                            }
                            self.loops.push(next);
                            if first { at + 1 } else { to }
                        }
                        None if first => to,
                        None => at + 1,
                    };
                }
                Act::Break => {
                    at = if std::mem::replace(&mut self.pass_over, flags & EITHER != 0) {
                        at + 1
                    } else {
                        self.pass_over = false;
                        self.loops.pop();
                        to
                    };
                }
                Act::NoRound => {
                    self.miss(self.raw(given, 0) as u32, at);
                    at = to;
                }
                Act::Unknown => {
                    self.pass_over &= flags & EITHER != 0;
                    self.miss(self.raw(given, 0) as u32, at);
                    at += 1;
                }
                Act::Return => match self.leave(false) {
                    Some(back) if back != GIVE_UP => at = back,
                    _ => return true,
                },
            }
        }
    }

    fn carry_out(&mut self, which: usize, how: How, given: Given, at: u32) -> bool {
        match how {
            How::Do(does) => does(self, given),
            How::Ask => self.ask(which, given),
            How::Miss => {
                self.miss(operations()[which].code, at);
                true
            }
            How::Idle => true,
        }
    }

    /// Carries an operation out as far as the plugins let it.
    fn operate(&mut self, which: usize, how: How, given: Given, at: u32) -> bool {
        let values: Vec<_> = (0..given.count).map(|at| self.get(given, at)).collect();
        let answer = self.ask_operation(which, &values);
        // Nobody misses what a plugin does instead.
        let done = !answer.run || self.carry_out(which, how, given, at);
        if let Some(value) = answer.value {
            self.put(given, 0, value);
        }
        answer.holds.unwrap_or(done)
    }

    /// Whether plugins are asked before an operation runs.
    pub(crate) fn watch(&mut self, place: usize, watched: bool) {
        self.does[place].1 = watched;
    }

    fn miss(&mut self, code: u32, at: u32) {
        let place = self.program.places[at as usize];
        let part = self.frames.last().map(|frame| frame.part);
        let program = &self.program;
        let new = || Missing {
            code,
            script: part.map(|part| program.name(part).to_owned()).unwrap_or_default(),
            place,
            times: 0,
        };
        self.missing.entry(code).or_insert_with(new).times += 1;
    }

    /// Ends a run from outside.
    fn stop(&mut self, at: u32, why: Words) -> bool {
        let script = self.frames.last().map(|frame| self.program.name(frame.part).to_owned());
        let place = self.program.places[at as usize];
        self.here = at;
        self.wrong(why.clone());
        self.stopped = Some(Stopped { script: script.unwrap_or_default(), place, why });
        self.frames.clear();
        false
    }

    /// Why the last run was ended from outside, if it was.
    pub fn stopped(&self) -> Option<&Stopped> {
        self.stopped.as_ref()
    }
}

fn crowded() -> Words {
    say!(
        "scripts that run within each other have more than {MOST_LOCALS} local variables",
        "一层层调用的脚本，局部变量加起来超过 {MOST_LOCALS} 个"
    )
}

fn endless() -> Words {
    say!("it does not come to an end", "它一直没有结束")
}
