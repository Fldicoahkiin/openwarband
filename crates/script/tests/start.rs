//! Starts a new game as WSE2 1.1.5.9 has, and compares everything that a module can see.
//!
//! `OPENWARBAND_MEASURED` names the folder of a module that writes down its own state, which the example
//! `measured` of `openwarband-module` makes. `OPENWARBAND_START` names a file with what it has written in
//! WSE2, one record on a line. What the records mean is said in the example.

use openwarband_script::{AT_HAND, Answers, Event, Handed, Machine, Thing};
use std::{collections::BTreeMap, path::Path};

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
}

#[test]
#[ignore = "needs OPENWARBAND_MEASURED and OPENWARBAND_START"]
fn a_new_game_begins_as_in_wse2() {
    let named = |name: &str| std::env::var_os(name).unwrap_or_else(|| panic!("{name}"));
    let text = std::fs::read(named("OPENWARBAND_START")).unwrap();
    let text = String::from_utf8_lossy(&text);
    let theirs = states(text.lines());
    let folder = named("OPENWARBAND_MEASURED");
    let mut machine =
        Machine::open(Path::new(&folder)).unwrap_or_else(|problem| panic!("{problem}"));
    begin_like(&mut machine, &theirs[0]);
    machine.answers = Some(Answers::read(&text));
    let start = machine.program().named("game_start").unwrap();
    let begun = std::time::Instant::now();
    machine.most_events = usize::MAX;
    // As the options were when the record was made.
    machine.options.campaign_ai = 2;
    let done = machine.run(start, &[]);
    assert!(done, "game_start has failed: {:?}", machine.stopped());
    println!("{} operations in {:.1?}", machine.count(), begun.elapsed());
    for missing in machine.missing() {
        println!(
            "missing: {} {}, {} times, first in {} {}",
            missing.code,
            missing.name(),
            missing.times,
            missing.script,
            missing.place
        );
    }
    let mut lines = vec![];
    for event in machine.take_events() {
        match event {
            Event::Lua { values, .. } => {
                let words = values.into_iter().map(|value| match value {
                    Handed::Number(number) => number.to_string(),
                    Handed::Text(text) => text,
                });
                lines.push(words.collect::<Vec<_>>().join(" "));
            }
            Event::Message { text, .. } => println!("said: {text}"),
            Event::Asked { operation, values } => println!("asked: {operation} {values:?}"),
            Event::Achievement(number) => println!("achieved: {number}"),
        }
    }
    if let Some(file) = std::env::var_os("OPENWARBAND_WRITE") {
        std::fs::write(file, lines.join("\n")).unwrap();
    }
    let mut ours = states(lines.iter().map(String::as_str));
    if !theirs[0].contains_key(&SEED) {
        ours.iter_mut().for_each(|state| _ = state.remove(&SEED));
    }
    assert_eq!(ours.len(), theirs.len(), "states");
    let mut different = 0;
    for (number, (ours, theirs)) in ours.iter().zip(&theirs).enumerate() {
        let mut told = vec![];
        for kind in ours.keys().chain(theirs.keys()).collect::<std::collections::BTreeSet<_>>() {
            let of = |state: &State| state.get(kind).cloned().unwrap_or_default();
            let (mut a, mut b) = (of(ours), of(theirs));
            if a == b {
                continue;
            }
            a.sort();
            b.sort();
            let only = |a: &[String], b: &[String]| -> Vec<String> {
                a.iter().filter(|line| b.binary_search(line).is_err()).cloned().collect()
            };
            let (extra, lacking) = (only(&a, &b), only(&b, &a));
            let few = |lines: &[String]| lines[..lines.len().min(4)].join(" | ");
            told.push(format!(
                "  {kind}: {} of ours [{}], {} of theirs [{}]",
                extra.len(),
                few(&extra),
                lacking.len(),
                few(&lacking)
            ));
        }
        different += told.len();
        if !told.is_empty() {
            println!("state {number}\n{}", told.join("\n"));
        }
    }
    let left = machine.answers.as_ref().is_some_and(|answers| !answers.is_empty());
    goes_on(&mut machine, Path::new(&folder));
    println!("{different} differences, answers left: {}", left);
    assert_eq!(different, 0);
}

/// Saves the game that has just begun, reads it, and lets both go on.
fn goes_on(machine: &mut Machine, folder: &Path) {
    machine.answers = None;
    let begun = std::time::Instant::now();
    let file = machine.save();
    let written = begun.elapsed();
    let mut other = Machine::open(folder).unwrap_or_else(|problem| panic!("{problem}"));
    let begun = std::time::Instant::now();
    other.load(&file).unwrap_or_else(|problem| panic!("{problem}"));
    let read = begun.elapsed();
    println!("saved {} bytes in {written:.1?}, read them in {read:.1?}", file.len());
    assert!(other.state == machine.state, "the state is another one");
    for machine in [&mut *machine, &mut other] {
        machine.most_events = usize::MAX;
        for script in ["update_trade_good_prices", "spawn_bandits", "cf_random_political_event"] {
            // The last one may fail. What counts is that both do the same.
            _ = machine.run(machine.program().named(script).unwrap(), &[]);
        }
    }
    assert!(other.state == machine.state, "they do not go on in the same way");
}

/// Modules are written by different tools and of different age.
#[test]
#[ignore = "needs OPENWARBAND_MODULES, a folder with a folder for each module"]
fn every_module_can_be_opened() {
    let folder = std::env::var_os("OPENWARBAND_MODULES").expect("OPENWARBAND_MODULES");
    let folders = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
    let whole = |path: &std::path::PathBuf| {
        ["scripts.txt", "quests.txt", "skills.txt"].iter().all(|file| path.join(file).is_file())
    };
    let modules: Vec<_> = folders.filter(whole).collect();
    assert!(!modules.is_empty());
    for module in modules {
        let machine = Machine::open(&module).unwrap_or_else(|problem| panic!("{problem}"));
        let campaign = &machine.state.campaign;
        let counts = [campaign.troops.len(), campaign.parties.len(), machine.data().items.len()];
        println!("{}: troops, parties, items {counts:?}", module.file_name().unwrap().display());
        assert!(!counts.contains(&0) && campaign.troops[0].is_hero());
    }
}
