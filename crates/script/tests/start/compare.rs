//! Starts a new game as WSE2 1.1.5.9 has, and compares everything that a module can see.
//!
//! It needs a module that writes down its own state, which the example `measured` of `openwarband-module`
//! makes, and what this module has written in WSE2, one record on a line. What the records mean is said in
//! that example.

use openwarband_script::{AT_HAND, Answers, Event, Handed, LuaValue, Machine, Thing};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    time::{Duration, Instant},
};

/// Names depend on the language that WSE2 was played in.
const NAMES: [u32; 2] = [16, 25];

/// How far the random numbers of the scripts have got. Older copies do not write it down.
const SEED: u32 = 58;

/// The records of one state, by what they are.
type State = BTreeMap<u32, Vec<String>>;

fn states<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<State> {
    let mut states = vec![];
    for line in lines {
        let (kind, rest) = line.split_once(' ').unwrap_or((line, ""));
        let kind = kind.parse().unwrap();
        if kind == 1 {
            states.push(State::new());
        }
        let state: &mut State = states.last_mut().expect("the first record begins a state");
        if !NAMES.contains(&kind) {
            state.entry(kind).or_default().push(rest.to_owned());
        }
    }
    states
}

fn numbers(line: &str) -> Vec<i64> {
    line.split(' ').map(|word| word.parse().unwrap()).collect()
}

/// WSE2 gives heroes points for their level, and equips everybody, before the first script runs. The first
/// state is taken over, so that what the scripts do can be compared.
fn begin_like(machine: &mut Machine, state: &State) {
    let of = |kind: u32| state.get(&kind).into_iter().flatten().map(|line| numbers(line));
    let troops = &mut machine.state.campaign.troops;
    for line in of(20) {
        troops[line[0] as usize].level = line[2];
    }
    for troop in troops.iter_mut().filter(|troop| troop.is_hero()) {
        troop.attributes.fill(0);
        troop.skills.fill(0);
    }
    for line in of(21) {
        troops[line[0] as usize].attributes[line[1] as usize] = line[2];
    }
    for line in of(22) {
        troops[line[0] as usize].skills[line[1] as usize] = line[2];
    }
    troops.iter_mut().for_each(|troop| troop.things = vec![None; AT_HAND + 64]);
    for line in of(24) {
        let things = &mut troops[line[0] as usize].things;
        let place = line[1] as usize;
        things.resize(things.len().max(place + 1), None);
        things[place] = Some(Thing { item: line[2], modifier: line[3], amount: 0 });
    }
    // A level that was written down counts what somebody's books add, and his own does not.
    for line in of(22) {
        let who = [0, line[1], line[0]].map(Handed::Number);
        let level = machine.call("store_skill_level", &who).unwrap().values[0];
        let own = &mut machine.state.campaign.troops[line[0] as usize].skills[line[1] as usize];
        *own -= level - line[2];
    }
}

/// What came out.
pub struct Outcome {
    pub machine: Machine,
    /// Points at which everything was compared, and records of WSE2.
    pub states: usize,
    pub records: usize,
    /// One text for each kind of record that differs in a state.
    pub different: Vec<String>,
    operations: u64,
    time: Duration,
    /// What was said and asked of whoever shows the game.
    told: Vec<String>,
}

impl Outcome {
    /// Prints it, with the first things of each kind.
    pub fn show(&self) {
        println!("{} operations in {:.1?}", self.operations, self.time);
        self.told.iter().take(20).for_each(|told| println!("told: {told}"));
        for m in self.machine.missing() {
            let (code, name, times) = (m.code, m.name(), m.times);
            println!("missing: {code} {name}, {times} times, first in {} {}", m.script, m.place);
        }
        self.different.iter().for_each(|different| println!("{different}"));
        let (count, states, records) = (self.different.len(), self.states, self.records);
        println!("{count} differences at {states} points, {records} records");
    }
}

/// Runs `game_start` of the module in this folder, and compares it with the record. `OPENWARBAND_WRITE` may
/// name a file for our own record.
pub fn start(folder: &Path, record: &Path, campaign_ai: i64) -> Outcome {
    let text = std::fs::read(record).unwrap();
    let text = String::from_utf8_lossy(&text);
    // Remarks say which options WSE2 had, and what could not be asked for.
    let (remarks, lines): (Vec<_>, Vec<_>) = text.lines().partition(|line| line.starts_with('#'));
    let theirs = states(lines.iter().copied());
    let mut machine = Machine::open(folder).unwrap_or_else(|problem| panic!("{problem}"));
    begin_like(&mut machine, &theirs[0]);
    machine.answers = Some(Answers::read(&text));
    (machine.most_events, machine.most_waiting) = (usize::MAX, usize::MAX);
    let option = |name: &str| {
        let value =
            |line: &&str| line.strip_prefix("# before ")?.strip_prefix(name)?.trim().parse().ok();
        remarks.iter().find_map(value)
    };
    machine.options.campaign_ai = option("campaign_ai").unwrap_or(campaign_ai);
    let start = machine.program().named("game_start").unwrap();
    let begun = Instant::now();
    let done = machine.run(start, &[]);
    let time = begun.elapsed();
    let (mut written, mut told) = (vec![], vec![]);
    for event in machine.take_events() {
        match event {
            Event::Lua { values, .. } => {
                let words = values.into_iter().map(|value| match value {
                    LuaValue::Number(number) => number.to_string(),
                    LuaValue::Text(text) => text,
                    other => format!("{other:?}"),
                });
                written.push(words.collect::<Vec<_>>().join(" "));
            }
            other => told.push(format!("{other:?}")),
        }
    }
    let mut ours = states(written.iter().map(String::as_str));
    if !theirs[0].contains_key(&SEED) {
        ours.iter_mut().for_each(|state| _ = state.remove(&SEED));
    }
    let mut different = vec![];
    if !done {
        different.push(format!("game_start has failed: {:?}", machine.stopped()));
    }
    if ours.len() != theirs.len() {
        different.push(format!("{} states of ours, {} of theirs", ours.len(), theirs.len()));
    }
    // Whatever differs once goes on to do so, often in the same way, and is said again when it changes.
    let mut said = BTreeMap::new();
    for (number, (ours, theirs)) in ours.iter().zip(&theirs).enumerate() {
        for kind in ours.keys().chain(theirs.keys()).collect::<BTreeSet<_>>() {
            let difference = difference(ours.get(kind), theirs.get(kind));
            if said.get(kind) != difference.as_ref() {
                let text = difference.as_deref().unwrap_or("the same again");
                different.push(format!("state {number}, {kind}: {text}"));
            }
            _ = match difference {
                Some(difference) => said.insert(*kind, difference),
                None => said.remove(kind),
            };
        }
    }
    if machine.answers.as_ref().is_some_and(|answers| !answers.is_empty()) {
        different.push("some decisions of the record were not asked for".into());
    }
    let operations = machine.count();
    let (states, records) = (theirs.len(), lines.len());
    if let Some(file) = std::env::var_os("OPENWARBAND_WRITE") {
        std::fs::write(file, written.join("\n")).unwrap();
    }
    Outcome { machine, states, records, different, operations, time, told }
}

fn difference(ours: Option<&Vec<String>>, theirs: Option<&Vec<String>>) -> Option<String> {
    let [mut ours, mut theirs] = [ours, theirs].map(|lines| lines.cloned().unwrap_or_default());
    if ours == theirs {
        return None;
    }
    ours.sort();
    theirs.sort();
    let only = |a: &[String], b: &[String]| {
        let lines: Vec<&str> =
            (a.iter().filter(|line| b.binary_search(line).is_err())).map(String::as_str).collect();
        format!("{} [{}]", lines.len(), lines[..lines.len().min(4)].join(" | "))
    };
    Some(format!("{} of ours, {} of theirs", only(&ours, &theirs), only(&theirs, &ours)))
}
