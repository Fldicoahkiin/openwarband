//! Runs scripts.
//!
//! The rules were measured in WSE2 1.1.5.9, see `tests/rules.rs`:
//!
//! - An operation that fails ends the innermost thing it is in: a round of a loop, or what was tried.
//!   Outside of everything it ends the script, and the operation that called the script has failed.
//! - When one with `this_or_next` holds, the next plain operation is passed over, whatever it is. `try_begin`
//!   and loops are none, so the first one within them is meant. A call is carried out all the same, and
//!   nothing is passed over behind it. This also goes on from the end of a script to where it was called.
//! - `neg` turns the outcome of every operation around, and those that cannot fail fail then. Only calls do
//!   not heed it.

use crate::{
    answers::Answers,
    campaign::{Campaign, Data, open},
    hooks::{Enter, Hooks},
    operation::{operation, operations},
    outside::{ASKED, Keys, Options},
    parameters::Rules,
    program::{
        Act, EITHER, GIVE_UP, GLOBAL, Instruction, LOCAL, NEGATED, Part, Program, QUICK_STRING,
        REGISTER, STRING, kind, number,
    },
    state::{Kind, State},
    text::{MOST_TEXT, fill, within},
    triggers::{Happening, Triggers},
};
use openwarband_module::{Problem, Row};
use openwarband_screens::Screens;
use openwarband_words::{Words, say};
use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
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

/// How an operation is carried out.
#[derive(Clone, Copy)]
enum How {
    Do(Does),
    /// By whoever shows the game.
    Ask,
    /// The engine does not have it, but a plugin wants to know about it.
    Miss,
}

/// Values that may wait for a function of Lua.
const MOST_HANDED: usize = 1 << 12;

/// Bytes that a name may have. There can be many thousand of them.
const MOST_NAME: usize = 1 << 10;

/// Bytes that a text of a quest may have.
const MOST_PAGE: usize = 1 << 14;

/// Bytes of text that may wait in events and values together.
const MOST_WAITING: usize = 1 << 26;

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

/// Something for whoever looks at the game.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A line for the player. The colour is red, green and blue.
    Message { text: String, color: Option<u32>, logged: bool },
    /// What a script has handed to a function of Lua.
    Lua { function: String, values: Vec<Handed> },
    /// An operation that only whoever shows the game can carry out, such as `play_sound`.
    Asked { operation: &'static str, values: Vec<Handed> },
    /// The player has achieved something, by the numbers of `header_common.py`.
    Achievement(i64),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Handed {
    Number(i64),
    Text(String),
}

impl Handed {
    fn bytes(&self) -> usize {
        match self {
            Self::Number(_) => 0,
            Self::Text(text) => text.len(),
        }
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

pub struct Machine {
    program: Arc<Program>,
    texts: Arc<Texts>,
    pub(crate) data: Arc<Data>,
    pub state: State,
    /// As it was at the very beginning.
    pub(crate) begun: Arc<State>,
    /// What another engine has decided at random, to be done in the same way here.
    pub answers: Option<Answers>,
    pub options: Options,
    pub rules: Rules,
    pub keys: Keys,
    /// What scripts show over the picture.
    pub screens: Screens,
    /// What the engine can do, in the order of the list of all operations, and whether plugins are asked before.
    does: Vec<(Option<How>, bool)>,
    pub(crate) hooks: Hooks,
    pub(crate) triggers: Triggers,
    pub(crate) happening: Happening,
    missing: BTreeMap<u32, Missing>,
    events: Vec<Event>,
    handed: Vec<Handed>,
    /// Bytes of text in the two.
    waiting: usize,
    /// Operations that one run may take. A script that never ends is stopped.
    pub most: u64,
    /// Events that may wait until somebody takes them. A script that makes more is stopped.
    pub most_events: usize,
    // What a run needs.
    frames: Vec<Frame>,
    locals: Vec<i64>,
    given: Vec<i64>,
    loops: Vec<i64>,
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
    stopped: Option<Stopped>,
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
        Self {
            program: Arc::new(program),
            texts: Arc::new(texts),
            data: Arc::default(),
            begun: Arc::new(state.clone()),
            state,
            answers: None,
            options: Options::default(),
            rules: Rules::default(),
            keys: Keys::default(),
            screens: Screens::default(),
            hooks: Hooks::default(),
            triggers: Triggers::default(),
            happening: Happening::default(),
            does,
            missing: BTreeMap::new(),
            events: vec![],
            handed: vec![],
            waiting: 0,
            most: 2_000_000_000,
            most_events: 100_000,
            frames: vec![],
            locals: vec![],
            given: vec![],
            loops: vec![],
            base: 0,
            pass_over: false,
            run: 0,
            end: 0,
            result: None,
            result_text: None,
            runs: 0,
            too_much: None,
            stopped: None,
        }
    }

    /// Opens the module in this folder. The state is that before the first script of a new game runs.
    pub fn open(folder: &Path) -> Result<Self, Problem> {
        let strings = |file: &str| -> Result<Vec<String>, Problem> {
            let table = open(folder, file)?;
            let text = |row: &Row| row.text("text").map(|text| text.show().replace('_', " "));
            Ok(table.rows("strings").iter().map(|row| text(row).unwrap_or_default()).collect())
        };
        let texts =
            Texts { strings: strings("strings.txt")?, quick: strings("quick_strings.txt")? };
        let (campaign, data) = Campaign::open(folder)?;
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
        let triggers =
            Triggers::read(&mut program, &mut |file| match folder.join(file).is_file() {
                true => open(folder, file).map(Some),
                false => Ok(None),
            })?;
        let mut machine = Self::new(program, texts, state);
        machine.triggers = triggers;
        machine.data = Arc::new(data);
        Ok(machine)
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

    /// What was passed over so far.
    pub fn missing(&self) -> impl Iterator<Item = &Missing> {
        self.missing.values()
    }

    /// What has happened since the last time somebody asked.
    pub fn take_events(&mut self) -> Vec<Event> {
        self.waiting = self.handed.iter().map(Handed::bytes).sum();
        std::mem::take(&mut self.events)
    }

    /// How many operations have run.
    pub fn count(&self) -> u64 {
        self.run
    }

    /// Ends the run, since there would be too much of something. An operation returns what this does.
    pub(crate) fn stop_for(&mut self, why: Words) -> bool {
        self.too_much = Some(why);
        false
    }

    /// Counts work that takes longer than an operation does, so that a run also ends if it has only little to
    /// do very often.
    pub(crate) fn spend(&mut self, bytes: usize) {
        self.run = self.run.saturating_add(bytes as u64 / 64);
    }

    /// Whether so many more bytes of text may wait.
    fn wait_for(&mut self, bytes: usize) -> bool {
        let fits = self.waiting + bytes <= MOST_WAITING;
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
        let value = |at: usize| {
            let name = operation.takes.get(at).map_or("", |taken| taken.name);
            match name.starts_with("string_")
                || name.ends_with("string_id")
                || name.ends_with("_name")
            {
                // A number below 0 in place of a text asks for something else, such as to close a window.
                true if self.raw(given, at) >= 0 => Handed::Text(self.text(given, at)),
                _ => Handed::Number(self.get(given, at)),
            }
        };
        let values: Vec<_> = (0..given.count).map(value).collect();
        let bytes = values.iter().map(Handed::bytes).sum();
        self.tell(Event::Asked { operation: operation.name, values }, bytes)
    }

    /// Runs a script that the engine itself looks for, and gives its result. There is none if the module has
    /// no such script.
    pub(crate) fn consult(&mut self, script: &str, parameters: &[i64]) -> Option<i64> {
        let part = self.program.named(script)?;
        self.result = None;
        self.run(part, parameters);
        // Old modules leave it in the first register only.
        Some(self.result.take().unwrap_or(self.state.registers[0]))
    }

    /// Keeps a value for the next call of a function of Lua.
    pub(crate) fn hand(&mut self, value: Handed) -> bool {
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
    pub(crate) fn take_handed(&mut self, count: i64) -> Vec<Handed> {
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
        self.program.values[given.first as usize + at]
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
        let (texts, at) = match kind(value) {
            0 => (&self.state.strings, value),
            QUICK_STRING => (&self.texts.quick, number(value)),
            STRING => (&self.texts.strings, number(value)),
            _ => (&self.texts.strings, self.number_at(value)),
        };
        usize::try_from(at).ok().and_then(|at| texts.get(at)).map_or("", String::as_str)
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
            let mut out = String::with_capacity(length + 16);
            fill(text, &self.state, &mut out);
            out
        };
        self.spend(length + out.len());
        out
    }

    /// Fills in a text that does not come from a script.
    pub(crate) fn fill(&mut self, text: &str) -> String {
        let mut out = String::with_capacity(text.len() + 16);
        fill(text, &self.state, &mut out);
        self.spend(text.len() + out.len());
        out.truncate(within(&out, MOST_PAGE).len());
        out
    }

    /// A name, or another text that many things have one of.
    pub(crate) fn short_text(&mut self, given: Given, at: usize) -> String {
        within(&self.text(given, at), MOST_NAME).to_owned()
    }

    pub(crate) fn put_text(&mut self, given: Given, at: usize, text: String) {
        let register = usize::try_from(self.get(given, at)).unwrap_or(usize::MAX);
        if let Some(place) = self.state.strings.get_mut(register) {
            *place = text;
        }
    }

    /// The parameter of the present script with this number, counted from 1.
    pub(crate) fn parameter(&self, number: i64) -> Option<i64> {
        let frame = self.frames.last()?;
        let at = usize::try_from(number).ok()?.checked_sub(1)?;
        self.given[frame.given as usize..].get(at).copied()
    }

    /// Runs a script or another part. False if it has failed.
    pub fn run(&mut self, part: Part, parameters: &[i64]) -> bool {
        if self.runs >= MOST_RUNS {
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
                Act::Parties | Act::PartiesNext => {
                    let first = act == Act::Parties;
                    let last = if first { None } else { self.loops.pop() };
                    let next = self.state.campaign.party_after(last);
                    at = match next {
                        Some(next) => {
                            self.put(given, 0, next);
                            self.loops.push(next);
                            if first { at + 1 } else { to }
                        }
                        None if first => to,
                        None => at + 1,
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
        self.stopped = Some(Stopped { script: script.unwrap_or_default(), place, why });
        self.frames.clear();
        false
    }

    /// Why the last run was ended from outside, if it was.
    pub fn stopped(&self) -> Option<&Stopped> {
        self.stopped.as_ref()
    }
}

fn endless() -> Words {
    say!("it does not come to an end", "它一直没有结束")
}
