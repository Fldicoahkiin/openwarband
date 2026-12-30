//! Begins new games in real modules.

mod compare;

use openwarband_script::{Aim, Machine, Making};
use std::path::Path;

/// `OPENWARBAND_MEASURED` names the folder of the module and `OPENWARBAND_START` the record, see `compare.rs`.
/// `OPENWARBAND_CAMPAIGN_AI` says what the option was then.
///
/// Places that WSE2 has drawn at random have two digits in a record. In the second record of Viking Conquest one of
/// them is `263.50`, and a later state that knows only whole units says 264 where 263 comes out here. So that
/// record has one difference, and nothing is wrong.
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

/// Takes the first choice in every menu and talk until the player stands on the map, and lets a day pass there.
/// It shows what comes up on the way, for each module in `OPENWARBAND_MODULES`.
#[test]
#[ignore = "needs OPENWARBAND_MODULES, a folder with a folder for each module"]
fn a_campaign_can_be_begun_through_its_menus() {
    let folder = std::env::var_os("OPENWARBAND_MODULES").expect("OPENWARBAND_MODULES");
    let folders = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
    for module in folders.filter(|path| path.join("menus.txt").is_file()) {
        let Ok(mut machine) = Machine::open(&module) else { continue };
        println!("== {}", module.file_name().unwrap().to_string_lossy());
        machine.begin();
        let (mut hours, mut said) = (0.0, vec![]);
        for _ in 0..200 {
            let shown = &machine.state.campaign.shown;
            if shown.making == Making::Character {
                machine.character_is_made();
            } else if let Some(talk) = &shown.talk {
                said.push(format!("talk: {}", talk.text));
                assert!(machine.answer(0) || machine.proceed());
            } else if let Some(menu) = &shown.menu {
                let id = &machine.data().names.menus[menu.number as usize];
                said.push(format!("{id}: {} / {}", menu.text, menu.choices.len()));
                if !machine.choose(0) {
                    break;
                }
            } else if machine.take_mission() {
                said.push(format!("scene {}", machine.state.campaign.next.scene));
                machine.back();
            } else if hours < 24.0 {
                let begun = std::time::Instant::now();
                let passed = machine.travel(24.0 - hours);
                println!("{passed:.1} hours took {:?}", begun.elapsed());
                hours += passed;
            } else {
                break;
            }
            // What is told to whoever shows the game is of no use here.
            machine.take_events();
        }
        if hours >= 24.0 {
            visit_a_town(&mut machine);
        }
        for line in said.iter().take(40) {
            println!("{}", line.chars().take(150).collect::<String>());
        }
        println!("{} screens, {hours} hours", said.len());
        let campaign = &machine.state.campaign;
        let new = campaign.parties.iter().skip(campaign.own_parties).filter(|party| party.active);
        let sizes: Vec<_> = new.map(|party| party.members.iter().map(|s| s.count).sum()).collect();
        let empty = sizes.iter().filter(|size: &&i64| **size == 0).count();
        let people: i64 = sizes.iter().sum();
        println!("{} new parties with {people} people, {empty} of them empty", sizes.len());
        let merchants = campaign.troops.iter().filter(|troop| troop.flags & 0x1000 != 0);
        let goods: Vec<_> = merchants.map(|troop| troop.things.iter().flatten().count()).collect();
        let (most, none) = (goods.iter().max(), goods.iter().filter(|goods| **goods == 0).count());
        println!("{} merchants, {none} without goods, the most have {most:?}", goods.len());
        machine.mistakes().take(20).for_each(|mistake| println!("wrong: {}", mistake.said().en));
        let mut missing: Vec<_> = machine.missing().map(|m| (m.times, m.name())).collect();
        missing.sort_unstable_by(|a, b| b.cmp(a));
        println!("missing: {:?}", missing.iter().take(40).collect::<Vec<_>>());
    }
}

/// Rides to the nearest town, says what opens there, and leaves by the last choice that does so.
fn visit_a_town(machine: &mut Machine) {
    let campaign = &machine.state.campaign;
    let place = campaign.parties[0].place;
    let far = |at: usize| {
        let there = campaign.parties[at].place;
        (there[0] - place[0]).hypot(there[1] - place[1])
    };
    let names = &machine.data().names.parties;
    let towns = (0..names.len()).filter(|at| names[*at].starts_with("p_town_"));
    let town = towns.filter(|at| campaign.parties[*at].is_enabled());
    let Some(town) = town.min_by(|a, b| far(*a).total_cmp(&far(*b))) else { return };
    println!("to {}, {:.1} units away", names[town], far(town));
    machine.send(Some(Aim::Party(town as i64)));
    let mut hours = 0.0;
    for _ in 0..50 {
        if machine.state.campaign.aim.is_some() {
            hours += machine.travel(24.0);
        }
        machine.take_events();
        let Some(menu) = &machine.state.campaign.shown.menu else {
            // Somebody else was in the way.
            machine.send(Some(Aim::Party(town as i64)));
            continue;
        };
        let id = machine.data().names.menus[menu.number as usize].clone();
        let choices: Vec<_> = menu.choices.iter().map(|choice| choice.text.clone()).collect();
        println!("{hours:.1} hours: {id} {choices:?}");
        let leaves = choices.iter().rposition(|text| text.to_lowercase().contains("leave"));
        machine.choose(leaves.unwrap_or(0));
        if machine.state.campaign.shown.menu.is_none() && id.contains("town") {
            break;
        }
    }
    let hours = machine.travel(1.0);
    println!("out again, and {hours} hours pass");
}
