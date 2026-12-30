//! Begins new games in real modules.

mod compare;

use openwarband_script::Machine;
use std::path::Path;

/// `OPENWARBAND_MEASURED` names the folder of the module and `OPENWARBAND_START` the record, see `compare.rs`.
/// `OPENWARBAND_CAMPAIGN_AI` says what the option was then.
#[test]
#[ignore = "needs OPENWARBAND_MEASURED and OPENWARBAND_START"]
fn a_new_game_begins_as_in_wse2() {
    let named = |name: &str| std::env::var_os(name).unwrap_or_else(|| panic!("{name}"));
    let folder = named("OPENWARBAND_MEASURED");
    let campaign_ai = std::env::var("OPENWARBAND_CAMPAIGN_AI").map_or(2, |ai| ai.parse().unwrap());
    let record = named("OPENWARBAND_START");
    let mut outcome = compare::start(Path::new(&folder), Path::new(&record), campaign_ai);
    outcome.show();
    let complete = outcome.different.is_empty() && outcome.machine.missing().count() == 0;
    goes_on(&mut outcome.machine, Path::new(&folder));
    assert!(complete);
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
        (machine.most_events, machine.most_waiting) = (usize::MAX, usize::MAX);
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
