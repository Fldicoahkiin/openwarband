//! Scripts, made ready to run.
//!
//! In a file, a script is a list of operations. What belongs together is marked by operations that begin
//! and end something. Here every operation knows where it goes on if it fails, so running a script never has
//! to look for an end.

use crate::operation::{self, code};
use openwarband_module::{Block, Table};
use std::{
    collections::{BTreeSet, HashMap},
    sync::LazyLock,
};

pub(crate) const NOT: u32 = 0x8000_0000;
pub(crate) const OR: u32 = 0x4000_0000;

/// The operation is reversed.
pub(crate) const NEGATED: u8 = 1;
/// The next one need not hold if this one does.
pub(crate) const EITHER: u8 = 2;

/// Where a script goes on that has failed outside of everything.
pub(crate) const GIVE_UP: u32 = u32::MAX;

/// Whether an operation has only to do with the order in which others run, and is carried out as such.
pub(crate) fn is_order(code: u32) -> bool {
    use code::*;
    [CALL, END, TRY, ELSE, FOR_RANGE, FOR_RANGE_BACK, BREAK, CONTINUE].contains(&code)
        || LOOPS.contains_key(&code)
}

/// What an instruction does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Act {
    /// An operation by its place in the list of all of them.
    Do(u16),
    /// One that is in no list. Its number is the first value.
    Unknown,
    Call,
    /// Goes on elsewhere.
    Jump,
    Range,
    RangeNext,
    RangeBack,
    RangeBackNext,
    /// A loop over things, by its place in [`crate::LOOPS`].
    Each(u8),
    EachNext(u8),
    /// Leaves the innermost loop.
    Break,
    /// A loop over something that is not there. It runs no round.
    NoRound,
    Return,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Instruction {
    pub act: Act,
    pub flags: u8,
    /// How many values it has, and the first of them.
    pub count: u8,
    pub first: u32,
    /// Where it goes on if it fails.
    pub fail: u32,
    /// Where a jump leads, a loop after its last round, or the next round of it.
    pub to: u32,
}

/// A list of operations that can be run: a script, or a part of a trigger, menu or dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Part(pub(crate) u32);

#[derive(Clone, Debug)]
pub(crate) struct About {
    pub name: Box<str>,
    pub start: u32,
    /// How many local variables it uses.
    pub locals: u32,
}

/// Everything of a module that can be run.
#[derive(Clone, Debug, Default)]
pub struct Program {
    pub(crate) code: Vec<Instruction>,
    /// The place of each instruction in the file: which operation of its part, counted from 0.
    pub(crate) places: Vec<u32>,
    pub(crate) values: Vec<i64>,
    pub(crate) parts: Vec<About>,
    /// Parts that are scripts, by their number.
    pub(crate) scripts: Vec<Part>,
    names: HashMap<Box<str>, Part>,
}

/// The upper byte of a value says what it stands for.
pub(crate) const fn kind(value: i64) -> u8 {
    (value >> 56) as u8
}

pub(crate) const REGISTER: u8 = 1;
pub(crate) const GLOBAL: u8 = 2;
pub(crate) const STRING: u8 = 3;
pub(crate) const LOCAL: u8 = 17;
pub(crate) const QUICK_STRING: u8 = 22;
/// A text that somebody outside has given. No file has these.
pub(crate) const GIVEN_TEXT: u8 = 100;

/// The lower seven bytes.
pub(crate) const fn number(value: i64) -> i64 {
    value & 0x00ff_ffff_ffff_ffff
}

/// The value that stands for the thing with this number of a kind.
pub(crate) const fn tagged(kind: u8, number: usize) -> i64 {
    ((kind as i64) << 56) | number as i64
}

/// Something that has begun and not ended yet.
struct Open {
    is_loop: bool,
    /// The instruction that begins a loop.
    start: usize,
    /// Instructions that go on behind the present branch if they fail.
    failing: Vec<usize>,
    /// Jumps from the end of a branch, or out of a loop, to the end of all.
    leaving: Vec<usize>,
    /// Jumps to the next round of a loop.
    skipping: Vec<usize>,
}

/// Loops that the engine has, by the numbers of their operations.
static LOOPS: LazyLock<HashMap<u32, u8>> = LazyLock::new(|| {
    let code = |name| operation::named(name).expect("every loop is in the list").code;
    crate::LOOPS.iter().enumerate().map(|(at, (name, ..))| (code(name), at as u8)).collect()
});

impl Program {
    /// All scripts of a module, in the order of its table.
    pub fn new(scripts: &Table) -> Self {
        let mut program = Self::default();
        for row in scripts.rows("scripts") {
            let name = row.text("id").map(|id| id.show().into_owned()).unwrap_or_default();
            program.add_script(&name, row.block("do").unwrap_or(&Block::default()));
        }
        program
    }

    /// Adds a script behind the others.
    pub fn add_script(&mut self, name: &str, block: &Block) -> Part {
        let part = self.add(name, block);
        self.scripts.push(part);
        // If two have the same name, the first one counts.
        self.names.entry(name.into()).or_insert(part);
        part
    }

    /// Makes operations ready to run that are no script. The name is for people.
    pub fn add(&mut self, name: &str, block: &Block) -> Part {
        let (start, first) = (self.code.len(), self.values.len());
        let mut open: Vec<Open> = vec![];
        for (at, (code, values)) in block.iter().enumerate() {
            self.push(at as u32, code, values, &mut open);
        }
        // A part that ends within something ends that as well.
        while let Some(last) = open.pop() {
            self.close(last);
        }
        self.emit(Act::Return, 0, &[], block.len() as u32);
        let used = self.values[first..].iter().filter(|value| kind(**value) == LOCAL);
        let locals = used.map(|value| number(*value) + 1).max().unwrap_or(0);
        // Nobody writes a script with so many of them, and a broken file must not ask for more.
        let locals = locals.min(1 << 16) as u32;
        self.parts.push(About { name: name.into(), start: start as u32, locals });
        Part(self.parts.len() as u32 - 1)
    }

    fn emit(&mut self, act: Act, flags: u8, values: &[i64], place: u32) -> usize {
        let first = self.values.len() as u32;
        let count = values.len().min(255);
        self.values.extend(&values[..count]);
        let (count, fail, to) = (count as u8, GIVE_UP, GIVE_UP);
        self.code.push(Instruction { act, flags, count, first, fail, to });
        self.places.push(place);
        self.code.len() - 1
    }

    fn push(&mut self, place: u32, word: u32, values: &[i64], open: &mut Vec<Open>) {
        let flag = |bit, flag| if word & bit == 0 { 0 } else { flag };
        let flags = flag(NOT, NEGATED) | flag(OR, EITHER);
        let begin = |is_loop, start| {
            let (failing, leaving, skipping) = (vec![], vec![], vec![]);
            Open { is_loop, start, failing, leaving, skipping }
        };
        let code = word & !(NOT | OR);
        let act = match code {
            code::TRY => return open.push(begin(false, 0)),
            code::ELSE => {
                // Outside of a block it means nothing. In a loop, whoever gets here goes on with the next round.
                let Some(last) = open.last_mut() else { return };
                let failing = std::mem::take(&mut last.failing);
                let leaves = self.emit(Act::Jump, 0, &[], place);
                if last.is_loop { &mut last.skipping } else { &mut last.leaving }.push(leaves);
                return self.lead(failing);
            }
            code::END => return open.pop().map_or((), |last| self.close(last)),
            code::FOR_RANGE if values.len() >= 3 => Act::Range,
            code::FOR_RANGE_BACK if values.len() >= 3 => Act::RangeBack,
            code::BREAK | code::CONTINUE => {
                // Outside of loops there is nothing to leave.
                let Some(around) = open.iter().rposition(|open| open.is_loop) else { return };
                let act = if code == code::BREAK { Act::Break } else { Act::Jump };
                let at = self.emit(act, flags, &[], place);
                let around = &mut open[around];
                let list =
                    if code == code::BREAK { &mut around.leaving } else { &mut around.skipping };
                return list.push(at);
            }
            _ if !values.is_empty() && LOOPS.contains_key(&code) => Act::Each(LOOPS[&code]),
            code::FOR_RANGE
            | code::FOR_RANGE_BACK
            | code::FOR_PARTIES
            | code::FOR_AGENTS
            | code::FOR_PROPS
            | code::FOR_PLAYERS
            | code::FOR_KEYS => Act::NoRound,
            code::CALL if !values.is_empty() => Act::Call,
            _ => operation::place(code).map_or(Act::Unknown, |at| Act::Do(at as u16)),
        };
        // The number is all that can be said about some.
        let number = [i64::from(code)];
        let known = !matches!(act, Act::Unknown | Act::NoRound);
        let at = self.emit(act, flags, if known { values } else { &number }, place);
        if let Some(last) = open.last_mut() {
            last.failing.push(at);
        }
        if matches!(act, Act::Range | Act::RangeBack | Act::Each(_) | Act::NoRound) {
            open.push(begin(true, at));
        }
    }

    /// These go on with what comes next if they fail.
    fn lead(&mut self, failing: Vec<usize>) {
        let next = self.code.len() as u32;
        failing.into_iter().for_each(|at| self.code[at].fail = next);
    }

    fn close(&mut self, last: Open) {
        // Whatever fails within a loop ends only the round, so it goes on with the next one.
        self.lead(last.failing);
        let round = self.code.len() as u32;
        last.skipping.into_iter().for_each(|at| self.code[at].to = round);
        if last.is_loop {
            let Instruction { act, first, count, .. } = self.code[last.start];
            let next = match act {
                Act::Range => Act::RangeNext,
                Act::RangeBack => Act::RangeBackNext,
                Act::Each(which) => Act::EachNext(which),
                _ => Act::Jump,
            };
            let at = self.emit(next, 0, &[], self.places[last.start]);
            // It looks at the same values, and leads back to the first operation within.
            (self.code[at].first, self.code[at].count) = (first, count);
            self.code[at].to = last.start as u32 + 1;
            self.code[last.start].to = self.code.len() as u32;
        }
        let end = self.code.len() as u32;
        last.leaving.into_iter().for_each(|at| self.code[at].to = end);
    }

    /// The numbers that scripts themselves give an operation as one of its values. The machine has all values.
    pub(crate) fn given(&self, values: &[i64], operation: &str, at: usize) -> BTreeSet<i64> {
        let place = operation::named(operation).and_then(|own| operation::place(own.code));
        let same = |one: &&Instruction| {
            matches!(one.act, Act::Do(own) if Some(usize::from(own)) == place)
                && at < usize::from(one.count)
        };
        let value = |one: &Instruction| values[one.first as usize + at];
        let own = |value: &i64| !matches!(kind(*value), REGISTER | GLOBAL | LOCAL);
        self.code.iter().filter(same).map(value).filter(own).map(number).collect()
    }

    /// A script by its number.
    pub fn script(&self, number: usize) -> Option<Part> {
        self.scripts.get(number).copied()
    }

    /// The names of all scripts, by their numbers.
    pub fn scripts(&self) -> impl Iterator<Item = &str> {
        self.scripts.iter().map(|part| self.name(*part))
    }

    /// The number of a script by its name, without `script_` in front of it.
    pub fn number(&self, name: &str) -> Option<usize> {
        let part = self.named(name)?;
        self.scripts.iter().position(|known| *known == part)
    }

    /// A script by its name, without `script_` in front of it.
    pub fn named(&self, name: &str) -> Option<Part> {
        self.names.get(name).copied()
    }

    pub fn name(&self, part: Part) -> &str {
        &self.parts[part.0 as usize].name
    }
}
