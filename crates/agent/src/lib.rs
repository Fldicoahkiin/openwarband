//! Lets an agent play: it looks, walks, waits, changes values, and repeats what was done.
//!
//! The game belongs to the agent from its first call on, and then runs only inside of its calls.
//! What the agent does arrives as keys and movements of the mouse, step by step, so a recording holds
//! all of it. See `docs/ai.md`.

mod files;
mod log;
mod look;
mod module;
mod runs;
mod steer;
mod tools;
mod values;

pub use look::Thing;
pub use tools::{EDITING, INSTRUCTIONS, TOOLS, allows, callable, reference, tools};

use anyhow::Result;
use files::Shelf;
use glam::DVec3;
use log::Log;
use openwarband_mcp::{About, Answer, Call, Gate};
use openwarband_play::{
    Function, Host, Key, Line, Play, Problem, Settings, Ticks, View, World, signature,
};
use openwarband_version::VERSION;
use openwarband_words::{Language, Words, say};
use serde_json::{Map, Value, json};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// The longest that one call may let the game run, in seconds.
pub const MOST_SECONDS: f64 = 30.0;
/// Without a call for this long, the game goes back to the player.
pub const IDLE: Duration = Duration::from_secs(300);

/// What the player allows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// What a player can see and do.
    Player,
    /// Everything but changing the scene.
    Test,
    /// All of that, and changing the scene.
    Editor,
}

impl Access {
    pub fn name(self) -> &'static str {
        match self {
            Self::Player => "player",
            Self::Test => "test",
            Self::Editor => "editor",
        }
    }

    /// Whether somebody may know what a player cannot see.
    pub fn sees_all(self) -> bool {
        self != Self::Player
    }
}

/// What came of a tool that has to do with changing the scene.
#[derive(Clone, Debug, Default)]
pub struct Edited {
    pub told: Map<String, Value>,
    /// A PNG file.
    pub picture: Option<Vec<u8>>,
}

/// The program around the game.
pub trait Engine {
    fn play(&mut self) -> &mut Play;

    /// Another game from its first step, with these values of settings, that keeps a recording. The
    /// present one goes on beside it.
    fn fresh(&mut self, values: Settings) -> Result<Play>;

    /// Goes on with this game instead of the present one.
    fn adopt(&mut self, play: Play) -> Result<()>;

    /// A picture of now as a PNG file that is this wide at most, and its size. It is the same one
    /// every time for the same moment.
    fn picture(&mut self, width: u32, from: Option<View>) -> Result<(Vec<u8>, [u32; 2])>;

    /// Does what one of [`tools::EDITING`] is for.
    fn edit(&mut self, _tool: &str, _arguments: &Map<String, Value>) -> Result<Edited, Failure> {
        Err(Failure::new(
            "no_scene",
            say!("there is no scene of the game that could be changed", "没有可以改的场景"),
            say!("start the program with --game and --scene", "启动时写上 --game 和 --scene"),
        ))
    }
}

/// What the game has to do next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// Run by the clock. It belongs to the player.
    Free,
    /// Stand still.
    Stand,
    /// Run one step. It belongs to the agent.
    Step,
}

/// Why something cannot be done.
#[derive(Clone, Debug, PartialEq)]
pub struct Failure {
    pub code: &'static str,
    /// Why, and what helps.
    said: Box<[Words; 2]>,
    /// More about it.
    more: Map<String, Value>,
}

impl Failure {
    pub fn new(code: &'static str, why: Words, help: Words) -> Self {
        Self { code, said: Box::new([why, help]), more: Map::new() }
    }

    fn with(mut self, name: &str, value: impl Into<Value>) -> Self {
        self.more.insert(name.to_owned(), value.into());
        self
    }
}

/// What came of a call.
type Done = Result<Map<String, Value>, Failure>;

/// How a longer call goes on.
enum Going {
    /// After one more step of the game.
    Step,
    /// At once, but others may have a turn first.
    Again,
    Over(Done),
}

/// A call that takes longer than a moment.
trait Task {
    fn next(&mut self, desk: &mut Desk, engine: &mut dyn Engine) -> Going;
}

/// What the tools share.
struct Desk {
    access: Access,
    language: Language,
    place: String,
    things: Vec<Thing>,
    /// Things that a player has seen in this game.
    seen: BTreeSet<usize>,
    log: Log,
    recordings: Shelf,
    values: Shelf,
}

pub struct Agent {
    gate: Gate,
    desk: Desk,
    busy: Option<(Call, Box<dyn Task>)>,
    /// The step that the game was at when the task wanted the next one.
    asked_at: Option<u64>,
    /// The game stands still for the next call.
    held: bool,
    /// Since the last call ended, or since somebody could call.
    idle: Idle,
}

/// Time in which nobody has called. What a computer sleeps through is not part of it, because nobody
/// could.
struct Idle {
    time: Duration,
    looked: Instant,
}

impl Idle {
    /// Somebody looks at least this often while the program runs.
    const LOOK: Duration = Duration::from_secs(1);

    fn begin(now: Instant) -> Self {
        Self { time: Duration::ZERO, looked: now }
    }

    fn look(&mut self, now: Instant) {
        self.time += now.saturating_duration_since(self.looked).min(Self::LOOK);
        self.looked = now;
    }
}

/// Where an agent gets in, and how far.
#[derive(Clone, Debug)]
pub struct Opening {
    pub access: Access,
    /// The file for the address and the token.
    pub key_file: PathBuf,
    /// The folder for what agents keep.
    pub files: PathBuf,
    /// What the tools and their answers are written in.
    pub language: Language,
}

fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

/// Numbers for people: three digits are a millimetre.
fn round(value: f64) -> f64 {
    (value * 1e3).round() / 1e3
}

fn told(place: DVec3) -> Value {
    json!([round(place.x), round(place.y), round(place.z)])
}

fn number(arguments: &Map<String, Value>, name: &str) -> Option<f64> {
    arguments.get(name).and_then(Value::as_f64)
}

fn words<'a>(arguments: &'a Map<String, Value>, name: &str) -> Option<&'a str> {
    arguments.get(name).and_then(Value::as_str)
}

fn list<'a>(arguments: &'a Map<String, Value>, name: &str) -> Option<Vec<&'a str>> {
    Some(arguments.get(name)?.as_array()?.iter().filter_map(Value::as_str).collect())
}

fn place(arguments: &Map<String, Value>, name: &str) -> Option<DVec3> {
    let numbers: Vec<f64> =
        arguments.get(name)?.as_array()?.iter().filter_map(Value::as_f64).collect();
    <[f64; 3]>::try_from(numbers).ok().map(DVec3::from)
}

/// Steps in these seconds, no more than one call may take.
fn steps(seconds: f64) -> u64 {
    (seconds.min(MOST_SECONDS) / Ticks::STEP.seconds()).round().max(1.0) as u64
}

fn seconds(steps: u64) -> f64 {
    round(steps as f64 * Ticks::STEP.seconds())
}

/// Whoever is played: the first body that a plugin has made.
#[derive(Clone, Copy, Debug)]
struct Character {
    foot: DVec3,
    /// Height above the ground below, if there is any.
    height: Option<f64>,
}

/// The first bone of a person who stands is not higher above the ground than this.
const STANDS: f64 = 1.4;

impl Character {
    fn find(world: &World) -> Result<Self, Failure> {
        let bone =
            world.bodies().filter(|(_, body)| body.posed()).find_map(|(_, b)| b.bones().first());
        let root = bone.map(|bone| bone.place.as_dvec3()).ok_or_else(|| {
            Failure::new(
                "no_character",
                say!("no plugin has made a body yet", "还没有插件做出身体"),
                say!(
                    "look at the plugins and the events, and wait a little",
                    "看看插件和事件，再等一会儿"
                ),
            )
        })?;
        let below = world.scene.ground(root, 200.0).map(|ground| root.z - ground.height);
        let height = below.map(|below| (below - STANDS).max(0.0));
        let foot = root - DVec3::Z * below.unwrap_or(0.0).min(STANDS);
        Ok(Self { foot, height })
    }
}

fn key(name: &str) -> Key {
    Key::named(name).expect("it is on the list of keys")
}

impl Agent {
    /// `place` is the name of the scene, and `things` is what stands in it.
    pub fn open(opening: &Opening, place: String, things: Vec<Thing>) -> Result<Self> {
        let Opening { access, key_file, files, language } = opening;
        let about = About {
            name: "openwarband".into(),
            version: VERSION.into(),
            instructions: match access {
                Access::Editor => {
                    INSTRUCTIONS.pick(*language).to_owned() + tools::EDITOR.pick(*language)
                }
                _ => INSTRUCTIONS.pick(*language).into(),
            },
            tools: tools(*access, *language),
        };
        let desk = Desk {
            access: *access,
            language: *language,
            place,
            things,
            seen: BTreeSet::new(),
            log: Log::default(),
            recordings: Shelf::new(files, "recordings"),
            values: Shelf::new(files, "values"),
        };
        let gate = Gate::open(about, access.name(), key_file)?;
        Ok(Self {
            gate,
            desk,
            busy: None,
            asked_at: None,
            held: false,
            idle: Idle::begin(Instant::now()),
        })
    }

    pub fn key_file(&self) -> &Path {
        self.gate.key_file()
    }

    /// Whether the game belongs to the agent now.
    pub fn holds(&self) -> bool {
        self.held || self.busy.is_some()
    }

    /// How long nobody has wanted anything.
    pub fn quiet(&self) -> Duration {
        if self.busy.is_some() { Duration::ZERO } else { self.idle.time }
    }

    /// Takes in what plugins have written since the last time, and what went wrong with them.
    pub fn hear(&mut self, step: u64, host: &Host, lines: &[Line], problems: &[Problem]) {
        self.desk.log.hear(step, host, lines, problems);
    }

    /// What the game does next. Answers calls meanwhile, and waits for one as long as `patience` if
    /// the game stands still anyway.
    pub fn next(&mut self, engine: &mut dyn Engine, patience: Duration) -> Next {
        loop {
            self.idle.look(Instant::now());
            if let Some((call, mut task)) = self.busy.take() {
                if call.is_gone() {
                    let play = engine.play();
                    play.input.let_go(play.clock().now());
                    self.asked_at = None;
                    self.idle = Idle::begin(Instant::now());
                    self.held = true;
                    continue;
                }
                let step = engine.play().clock().steps();
                if self.asked_at == Some(step) {
                    // The step has not run yet, and the keys for it are pressed already.
                    self.busy = Some((call, task));
                    return Next::Step;
                }
                match task.next(&mut self.desk, engine) {
                    Going::Over(done) => {
                        self.asked_at = None;
                        self.answer(call, engine, done, None);
                    }
                    Going::Step => {
                        self.asked_at = Some(step);
                        self.busy = Some((call, task));
                        return Next::Step;
                    }
                    Going::Again => {
                        self.busy = Some((call, task));
                        return Next::Stand;
                    }
                }
            }
            let patience = if self.held { patience } else { Duration::ZERO };
            match self.gate.next(patience) {
                Some(call) => self.begin(call, engine),
                None if self.held && self.idle.time < IDLE => {
                    return Next::Stand;
                }
                None => {
                    self.held = false;
                    return Next::Free;
                }
            }
        }
    }

    /// The player takes the game back. Nobody gets in any more.
    pub fn close(mut self, engine: &mut dyn Engine) {
        let play = engine.play();
        play.input.let_go(play.clock().now());
        let mut waiting = self.busy.take().map(|(call, _)| call);
        // Those behind it get the same answer.
        while let Some(call) = waiting.or_else(|| self.gate.next(Duration::ZERO)) {
            let why = say!("the player has taken the game back", "玩家把游戏收回去了");
            let help = say!("ask the player before you go on", "先问过玩家再继续");
            let failure = Failure::new("interrupted", why, help);
            self.answer(call, engine, Err(failure), None);
            waiting = None;
        }
    }

    fn begin(&mut self, call: Call, engine: &mut dyn Engine) {
        if !self.held {
            // Whatever the player holds down is not meant for the agent.
            let play = engine.play();
            play.input.let_go(play.clock().now());
        }
        let known = |tool: &&Function| tool.path == call.tool && allows(self.desk.access, tool);
        let Some(tool) = TOOLS.iter().find(known) else {
            let name = &call.tool;
            let why = say!("there is no tool named {name}", "没有叫 {name} 的工具");
            let help = say!("list the tools", "列出全部工具看看");
            let failure = Failure::new("unknown_tool", why, help);
            return self.answer(call, engine, Err(failure), None);
        };
        if let Err(why) = tool.check(&call.arguments) {
            let failure =
                Failure::new("bad_argument", why, say!("change the arguments", "改一下参数"));
            return self.answer(call, engine, Err(failure), None);
        }
        let arguments = &call.arguments;
        let desk = &mut self.desk;
        let mut picture = None;
        let begun: Result<Box<dyn Task>, Done> = match tool.path {
            "look" => Err(desk.look(engine.play(), arguments)),
            "picture" => Err(desk.picture(engine, arguments).map(|(told, png)| {
                picture = Some(png);
                told
            })),
            "events" => Err(Ok(desk.events(arguments))),
            "values" => Err(desk.change_values(engine.play(), arguments)),
            "call" => Err(call_function(engine.play(), arguments, desk.language)),
            "layers" => Err(module::layers(engine.play(), arguments, desk.access)),
            "module" => Err(module::ask(engine.play(), arguments, desk.language)),
            "rules" => Err(module::rules(engine.play(), desk.language)),
            "recording" => desk.recording(engine, arguments),
            "go" => steer::Go::begin(desk, engine.play(), arguments).map_err(Err),
            "turn" => steer::Turn::begin(desk, engine.play(), arguments).map_err(Err),
            "press" => Press::begin(engine.play(), arguments).map_err(Err),
            "wait" => {
                if arguments.get("let_go") == Some(&Value::Bool(true)) {
                    self.answer(call, engine, Ok(object(json!({ "seconds": 0 }))), None);
                    self.held = false;
                    return;
                }
                Ok(Box::new(Wait::new(&desk.log, engine.play(), arguments)))
            }
            name if tools::EDITING.contains(&name) => {
                Err(engine.edit(name, arguments).map(|edited| {
                    picture = edited.picture;
                    edited.told
                }))
            }
            _ => unreachable!("{} is on the list and nobody does it", tool.path),
        };
        match begun {
            Ok(task) => self.busy = Some((call, task)),
            Err(done) => self.answer(call, engine, done, picture),
        }
    }

    fn answer(
        &mut self,
        call: Call,
        engine: &mut dyn Engine,
        done: Done,
        picture: Option<Vec<u8>>,
    ) {
        let failed = done.is_err();
        let language = self.desk.language;
        let mut data = done.unwrap_or_else(|failure| {
            let Failure { code, said, more } = failure;
            let [why, help] = *said;
            let mut map = object(json!({
                "failed": code,
                "why": why.pick(language),
                "try": help.pick(language),
            }));
            map.extend(more);
            map
        });
        data.insert("access".into(), self.desk.access.name().into());
        data.insert("step".into(), engine.play().clock().steps().into());
        data.insert("last_event".into(), self.desk.log.last().into());
        call.answer(Answer { data: Value::Object(data), picture, failed });
        self.idle = Idle::begin(Instant::now());
        self.held = true;
    }
}

/// Lets the game run until something happens.
struct Wait {
    first: u64,
    last: u64,
    after: u64,
    until: Vec<String>,
    text: String,
}

impl Wait {
    fn new(log: &Log, play: &Play, arguments: &Map<String, Value>) -> Self {
        let first = play.clock().steps();
        let most = steps(MOST_SECONDS);
        let count = match (number(arguments, "steps"), number(arguments, "seconds")) {
            (Some(count), _) => (count.ceil() as u64).min(most),
            (None, length) => steps(length.unwrap_or(1.0)),
        };
        Self {
            first,
            last: first + count,
            after: log.last(),
            until: list(arguments, "until")
                .unwrap_or_default()
                .iter()
                .map(|k| (*k).into())
                .collect(),
            text: words(arguments, "text").unwrap_or_default().to_owned(),
        }
    }
}

impl Task for Wait {
    fn next(&mut self, desk: &mut Desk, engine: &mut dyn Engine) -> Going {
        let now = engine.play().clock().steps();
        let until: Vec<&str> = self.until.iter().map(String::as_str).collect();
        let event = desk.log.find(self.after, &until, &self.text);
        if event.is_none() && now < self.last {
            return Going::Step;
        }
        let mut told = object(json!({ "seconds": seconds(now - self.first) }));
        if !until.is_empty() {
            told.insert("event".into(), event.map_or(Value::Null, log::Event::told));
        }
        Going::Over(Ok(told))
    }
}

/// Holds keys for a while.
struct Press {
    keys: Vec<Key>,
    first: u64,
    count: u64,
    mouse: [f64; 2],
    /// Where the character was.
    from: Option<DVec3>,
}

impl Press {
    fn begin(play: &Play, arguments: &Map<String, Value>) -> Result<Box<dyn Task>, Failure> {
        let mut keys = vec![];
        for name in list(arguments, "keys").unwrap_or_default() {
            let key = Key::named(name).filter(|_| openwarband_play::KEYS.contains(&name));
            keys.push(key.ok_or_else(|| {
                let known = openwarband_play::KEYS.join(", ");
                let help = say!("the keys are {known}", "可以用的键：{known}");
                let why = say!("there is no key named {name}", "没有叫 {name} 的键");
                Failure::new("unknown_key", why, help)
            })?);
        }
        let mouse =
            ["mouse_right", "mouse_down"].map(|name| number(arguments, name).unwrap_or(0.0));
        if keys.is_empty() && mouse == [0.0; 2] {
            let why =
                say!("there is nothing to press and nothing to move", "没有要按的键，鼠标也不用动");
            let help = say!(
                "give keys, mouse_right or mouse_down",
                "写上 keys、mouse_right 或 mouse_down"
            );
            return Err(Failure::new("bad_argument", why, help));
        }
        Ok(Box::new(Self {
            keys,
            first: play.clock().steps(),
            count: steps(number(arguments, "seconds").unwrap_or(0.1)),
            mouse,
            from: Character::find(&play.plugins.world()).ok().map(|character| character.foot),
        }))
    }
}

impl Task for Press {
    fn next(&mut self, _: &mut Desk, engine: &mut dyn Engine) -> Going {
        let play = engine.play();
        let (now, gone) = (play.clock().now(), play.clock().steps() - self.first);
        if gone < self.count {
            if gone == 0 {
                self.keys.iter().for_each(|key| play.input.press(*key, now));
            }
            // The whole way in whole counts, in as many steps as there are.
            let at = |step: u64, way: f64| (way * step as f64 / self.count as f64).round();
            let by = self.mouse.map(|way| at(gone + 1, way) - at(gone, way));
            if by != [0.0; 2] {
                play.input.moved(key("mouse"), by, now);
            }
            return Going::Step;
        }
        if gone == self.count {
            // Letting go belongs to a step as well.
            self.keys.iter().for_each(|key| play.input.release(*key, now));
            return Going::Step;
        }
        let mut told = Map::new();
        if let Ok(character) = Character::find(&play.plugins.world()) {
            told.insert("place".into(), self::told(character.foot));
            let moved = self.from.map(|from| round(from.distance(character.foot)));
            told.insert("moved".into(), json!(moved));
        }
        Going::Over(Ok(told))
    }
}

/// Runs a function of the plugins, or lists them.
fn call_function(play: &mut Play, arguments: &Map<String, Value>, language: Language) -> Done {
    let Some(path) = words(arguments, "function") else {
        let list = callable().map(|function| {
            let text = function.text.pick(language);
            let end = text.find(['.', ':', '。', '：']).unwrap_or(text.len());
            (signature(function), text[..end].into())
        });
        return Ok(object(json!({ "functions": list.collect::<Map<String, Value>>() })));
    };
    let Some(function) = callable().find(|function| function.path == path) else {
        let why = say!(
            "{path} is no function that can be called from here",
            "{path} 不是能从这里调用的函数"
        );
        let help = say!("call it without `function` for a list", "不写 `function` 就会列出全部");
        return Err(Failure::new("unknown_function", why, help));
    };
    let none = Map::new();
    let given = arguments.get("arguments").and_then(Value::as_object).unwrap_or(&none);
    match play.plugins.ask(function, given) {
        Ok(answer) => Ok(object(json!({ "answer": answer }))),
        Err(why) => {
            let failure = Failure::new("bad_argument", why, say!("see `takes`", "看 `takes`"));
            Err(failure.with("takes", function.schema(language)["properties"].clone()))
        }
    }
}

impl Desk {
    fn picture(
        &mut self,
        engine: &mut dyn Engine,
        arguments: &Map<String, Value>,
    ) -> Result<(Map<String, Value>, Vec<u8>), Failure> {
        let from = match (place(arguments, "from"), place(arguments, "toward")) {
            (None, None) => None,
            _ if !self.access.sees_all() => {
                return Err(needs_test(say!("a picture from elsewhere", "从别处取的画面")));
            }
            (Some(from), Some(toward)) if from.distance(toward) > 1e-3 => {
                let way = (toward - from).normalize();
                let (yaw, pitch) = ((-way.x).atan2(way.y), way.z.asin());
                Some(View { place: from, yaw, pitch, fov: 60f64.to_radians() })
            }
            _ => {
                let why = say!(
                    "from and toward go together and are two places",
                    "from 和 toward 要一起写，而且是两个不同的位置"
                );
                let help = say!("give both, or neither", "两个都写，或者都不写");
                return Err(Failure::new("bad_argument", why, help));
            }
        };
        let width = number(arguments, "width").unwrap_or(640.0).clamp(64.0, 4096.0) as u32;
        let (png, size) = engine.picture(width, from).map_err(|error| {
            let help = say!("look at the events of the plugins", "看看插件的事件");
            Failure::new("no_picture", Words::same(format!("{error:#}")), help)
        })?;
        Ok((object(json!({ "size": size })), png))
    }

    fn events(&self, arguments: &Map<String, Value>) -> Map<String, Value> {
        let kinds = list(arguments, "kinds");
        let most = number(arguments, "most").unwrap_or(20.0) as usize;
        let after = number(arguments, "after").map(|after| after.max(0.0) as u64);
        let events = self.log.after(after.unwrap_or(0));
        let events = events.filter(|e| kinds.as_ref().is_none_or(|kinds| kinds.contains(&e.kind)));
        let all: Vec<&log::Event> = events.collect();
        // From a number on, the next ones; otherwise the latest.
        let from = if after.is_some() { 0 } else { all.len().saturating_sub(most) };
        let told: Vec<Value> = all[from..].iter().take(most).map(|event| event.told()).collect();
        object(json!({
            "later": all.len() - from - told.len(),
            "lost": after.map_or(0, |after| self.log.lost(after)),
            "events": told,
        }))
    }
}

fn needs_test(what: Words) -> Failure {
    let why = say!(
        "{what} is only for tests, and the player allows what a player can do",
        "{what}只给测试用，而玩家只允许做玩家能做的事",
        what = what
    );
    let help = say!(
        "do without it, or ask the player for `--agent test`",
        "不用它，或者请玩家用 `--agent test` 启动"
    );
    Failure::new("not_allowed", why, help)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_night_of_sleep_does_not_end_the_wait_for_a_call() {
        let start = Instant::now();
        let mut idle = Idle::begin(start);
        idle.look(start + Duration::from_millis(400));
        idle.look(start + Duration::from_secs(8 * 3600));
        assert_eq!(idle.time, Duration::from_millis(1400));
    }
}
