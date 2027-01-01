//! Battles between parties.

use crate::{agents::rules, campaign::open, support::Module};
use glam::{Vec2, Vec3};
use openwarband_mission::{Frame, Level};
use openwarband_script::{Event, Machine, Stack, Stage, Thing, Troop};
use std::rc::Rc;

/// A template with these flags and records, and with the scripts `tab` and `answered` as triggers if there are any.
fn template(module: Module, flags: i64, records: &[&str]) -> Module {
    let records: Vec<String> = records.iter().map(|own| (*own).to_owned()).collect();
    module.file("mission_templates.txt", move |module| {
        let all: String = records.iter().map(|own| format!("{own} 0  \n")).collect();
        if module.table().contains("\ntab ") {
            let [tab, answered] = ["tab", "answered"].map(|name| module.operations(name));
            return format!(
                "missionsfile version 1\n 1\nmst_one one {flags}  -1\nOne \n\n{} {all}2\n-21.0 0.0 0.0 0 {tab}\n-8.0 0.0 0.0 0 {answered}\n\n",
                records.len()
            );
        }
        format!(
            "missionsfile version 1\n 1\nmst_one one {flags}  -1\nOne \n\n{} {all}0\n\n",
            records.len()
        )
    })
}

pub fn stage() -> Stage {
    let entry = |n: i64| (n, Frame::upright(Vec3::new(0.0, n as f32 * 20.0, 0.0), 0.0));
    let bounds = [Vec2::splat(-200.0), Vec2::splat(200.0)];
    Stage { entries: (0..5).map(entry).collect(), bounds, ..Stage::default() }
}

const HERO: i64 = 0x10;

/// The player with a companion and soldiers of two troops, and against him party 1 with another one attached to
/// it, which is party 2. Troop 0 is the player, 1 his companion, 2 and 3 are soldiers.
pub fn war(
    name: &str,
    module: Module,
    records: &[&str],
) -> (Machine, impl Fn(&Machine, &str) -> i64) {
    mission(name, module, 2, records)
}

/// The same in a mission with other flags than `mtf_battle_mode`.
fn mission(
    name: &str,
    module: Module,
    flags: i64,
    records: &[&str],
) -> (Machine, impl Fn(&Machine, &str) -> i64) {
    let (mut machine, global) = open(name, template(module, flags, records));
    let troop = |flags: i64, class: i64| Troop { flags, class, ..Troop::default() };
    let campaign = &mut machine.state.campaign;
    campaign.troops = vec![troop(HERO, 0), troop(HERO, 0), troop(0, 0), troop(0, 1)];
    let stack =
        |troop: i64, count: i64, wounded: i64| Stack { troop, count, wounded, experience: 0 };
    campaign.parties[0].members =
        vec![stack(0, 1, 0), stack(1, 1, 0), stack(2, 10, 4), stack(3, 4, 0)];
    campaign.parties[1].members = vec![stack(2, 20, 0)];
    campaign.parties[2].members = vec![stack(3, 10, 0)];
    campaign.parties[2].attached_to = Some(1);
    campaign.shown.met.party = 1;
    campaign.next.mission = 0;
    (machine, global)
}

/// How many of each troop are there of each party.
fn there(machine: &Machine) -> Vec<(i64, i64, usize)> {
    let agents = &machine.mission.as_ref().unwrap().agents;
    let mut all: Vec<(i64, i64)> =
        agents.iter().map(|id| (agents.origins[id].party, agents.origins[id].troop)).collect();
    all.sort_unstable();
    all.chunk_by(|a, b| a == b).map(|own| (own[0].0, own[0].1, own.len())).collect()
}

const DEFENDERS: &str = "1 4160 0 16 12";
const ATTACKERS: &str = "4 8320 0 16 12";

/// Lets the mission go on until nobody waits any more who could come. In one step, chance may leave somebody out.
pub fn until_all_are_there(machine: &mut Machine) {
    for _ in 0..600 {
        if machine.call("mission_tpl_are_all_agents_spawned", &[]).unwrap().holds {
            return;
        }
        assert!(machine.go_on(&Level));
    }
    panic!("somebody still waits");
}

/// Lets a mission with these records begin, without any enemy on the map, and waits for all who come.
fn come(name: &str, records: &[&str], change: impl FnOnce(&mut Machine)) -> Machine {
    let (mut machine, _) = war(name, Module::default(), records);
    machine.state.campaign.shown.met.party = -1;
    change(&mut machine);
    machine.begin_mission(rules(), &stage()).unwrap();
    until_all_are_there(&mut machine);
    machine
}

pub fn members(troops: &[(i64, i64)]) -> Vec<Stack> {
    let stack =
        |(troop, count): &(i64, i64)| Stack { troop: *troop, count: *count, ..Stack::default() };
    troops.iter().map(stack).collect()
}

#[test]
fn numbers_and_tactics_decide_how_many_come_on_both_sides() {
    // The examples of the rules: so many against so many, the tactics of the player, and then the advantage and how many
    // come on both sides by a record with the number 12. The slider for the size of battles stands where it does at first.
    for ([own, theirs], tactics, wanted) in [
        ([20, 200], 0, [-9, 13, 50]),
        ([20, 200], 6, [-6, 19, 44]),
        ([100, 100], 0, [0, 31, 31]),
        ([100, 100], 6, [3, 38, 25]),
        ([300, 50], 0, [5, 42, 21]),
        // The best that numbers can give.
        ([300, 20], 6, [6, 44, 19]),
    ] {
        let (mut machine, _) =
            war(&format!("numbers-{own}-{tactics}"), Module::default(), &[DEFENDERS, ATTACKERS]);
        let campaign = &mut machine.state.campaign;
        campaign.troops[0].skills = vec![0; 42];
        campaign.troops[0].skills[15] = tactics;
        campaign.parties[0].members = members(&[(0, 1), (2, own - 1)]);
        campaign.parties[1].members = members(&[(3, theirs)]);
        campaign.parties[2].attached_to = None;
        machine.call("select_enemy", &[crate::handed(0)]).unwrap();
        let advantage = machine.state.campaign.advantage;
        machine.begin_mission(rules(), &stage()).unwrap();
        until_all_are_there(&mut machine);
        let agents = &machine.mission.as_ref().unwrap().agents;
        let came = |party: i64| agents.origins.iter().filter(|own| own.party == party).count();
        assert_eq!([advantage, came(0) as i64, came(1) as i64], wanted, "{own} against {theirs}");
    }
}

#[test]
fn both_parties_come_with_those_who_can_fight_and_with_whoever_is_attached_to_them() {
    let (mut machine, _) =
        war("armies", Module::default(), &[DEFENDERS, "0 4160 0 16 0", ATTACKERS]);
    assert!(machine.begin_mission(rules(), &stage()).unwrap().is_empty());
    // There is room for 31 on each side, and nobody left for more.
    until_all_are_there(&mut machine);
    let own = [(0, 0, 1), (0, 1, 1), (0, 2, 6), (0, 3, 4)];
    let theirs = [(1, 2, 20), (2, 3, 10)];
    assert_eq!(there(&machine), [&own[..], &theirs].concat());
    let mission = machine.mission.as_ref().unwrap();
    // The player attacks, so that he comes in at the entry point of the attackers, and before all others of his side.
    let player = mission.player.unwrap();
    let first = mission.agents.iter().find(|id| mission.agents.origins[*id].party == 0);
    assert_eq!((Some(player), mission.agents.sides[player].team), (first, 1));
    assert_eq!(mission.teams[1].leader, Some(player));
    let origins = &mission.agents.origins;
    assert!(origins.iter().all(|own| own.entry == if own.party == 0 { 2 } else { 0 }));
}

#[test]
fn without_a_team_the_side_of_the_player_is_the_first_one() {
    for attacks in [false, true] {
        let (mut machine, _) =
            war("teams", Module::default(), &["1 64 0 16 4", "4 128 0 16 4", "4 1 0 16 2"]);
        machine.state.campaign.shown.met.attacks = attacks;
        machine.begin_mission(rules(), &stage()).unwrap();
        let agents = &machine.mission.as_ref().unwrap().agents;
        let is_right = |id: usize| agents.sides[id].team == i32::from(agents.origins[id].party > 0);
        assert!(agents.iter().all(is_right));
    }
}

#[test]
fn whoever_is_attacked_defends_himself() {
    let (mut machine, _) = war("attacked", Module::default(), &[DEFENDERS, ATTACKERS]);
    machine.state.campaign.shown.met.attacks = true;
    machine.begin_mission(rules(), &stage()).unwrap();
    let mission = machine.mission.as_ref().unwrap();
    assert_eq!(mission.agents.sides[mission.player.unwrap()].team, 0);
}

#[test]
fn a_record_without_a_side_brings_so_many_of_the_players_own_party() {
    // As in the alley of the beginning: seven at most, and somebody who waits there.
    let module = Module::default().script("go", "modify_visitors_at_site 0\nset_visitor 1 trp_3");
    let (mut machine, _) = war("alley", module, &["0 33558528 0 16 7", "1 8208 0 16 20"]);
    machine.state.campaign.shown.met.party = -1;
    let go = machine.program().named("go").unwrap();
    machine.run(go, &[]);
    machine.begin_mission(rules(), &stage()).unwrap();
    until_all_are_there(&mut machine);
    let all = there(&machine);
    // Heroes come as soon as it is their turn, and chance decides about soldiers.
    assert_eq!(all[..3], [(-1, 3, 1), (0, 0, 1), (0, 1, 1)]);
    assert_eq!(all[3..].iter().map(|own| own.2).sum::<usize>(), 5);
    let mission = machine.mission.as_ref().unwrap();
    let player = mission.player.unwrap();
    assert_eq!((player, mission.agents.sides[player].team), (0, 0));
    assert!(mission.relation(player, 1) < 0);
}

#[test]
fn a_number_may_be_left_to_chance_whatever_kind_it_is() {
    // Ten records with 20 as it is, one with a single visitor, and the last one without the bit.
    let mut records = vec!["1 33558528 0 16 536870932"; 10];
    records.extend(["1 8208 0 16 536870913", "1 33558528 0 16 20"]);
    let machine = come("chances", &records, |machine| {
        machine.state.campaign.parties[0].members = members(&[(0, 1), (2, 400)]);
        for (name, values) in
            [("modify_visitors_at_site", vec![0]), ("set_visitors", vec![10, 3, 20])]
        {
            let values: Vec<_> = values.into_iter().map(crate::handed).collect();
            machine.call(name, &values).unwrap();
        }
    });
    let origins = &machine.mission.as_ref().unwrap().agents.origins;
    let came = |line: i64| origins.iter().filter(|own| own.entry == line).count();
    let counts: Vec<usize> = (0..10).map(came).collect();
    assert!(counts.iter().all(|count| (12..=28).contains(count)), "{counts:?}");
    assert!(counts.iter().max() > counts.iter().min(), "{counts:?}");
    // Visitors come as long as their queue has somebody.
    assert_eq!([came(10), came(11)], [20, 20]);
}

#[test]
fn flags_leave_people_out_and_put_others_first() {
    const RANGED: i64 = 0x400_0000;
    const HORSE: i64 = 0x100_0000;
    // The player comes first whatever the flags say.
    let cases = [
        // Only the leader, no leader, and no companions.
        ("0 33560064 0 16 9", vec![(0, 0, 1)]),
        ("0 33558784 0 16 2", vec![(0, 0, 1), (0, 1, 1)]),
        ("0 33559040 0 16 20", vec![(0, 0, 1), (0, 2, 6), (0, 3, 4)]),
        // Archers, riders, and riders who have to leave their horses outside, which is why nobody is one.
        ("0 33689600 0 16 5", vec![(0, 0, 1), (0, 3, 4)]),
        ("0 33820672 0 16 7", vec![(0, 0, 1), (0, 2, 6)]),
        ("0 33820672 256 16 2", vec![(0, 0, 1), (0, 1, 1)]),
    ];
    for (n, (record, wanted)) in cases.into_iter().enumerate() {
        let machine = come(&format!("flags-{n}"), &[record], |machine| {
            machine.state.campaign.troops[2].flags = HORSE;
            machine.state.campaign.troops[3].flags = RANGED;
        });
        assert_eq!(there(&machine), wanted, "{record}");
    }
}

#[test]
fn a_companion_with_a_horse_is_one_of_the_riders() {
    for (has_horse, wanted) in [(true, (0, 1, 1)), (false, (0, 2, 1))] {
        // The player, and then one rider.
        let machine = come("rides", &["0 33820672 0 16 2"], |machine| {
            machine.state.campaign.troops[2].flags = 0x100_0000;
            let horse = Thing { item: 6, modifier: 0, amount: 0 };
            let things = &mut machine.state.campaign.troops[1].things;
            things.resize(10, None);
            things[8] = has_horse.then_some(horse);
        });
        assert_eq!(there(&machine), [(0, 0, 1), wanted]);
    }
}

#[test]
fn the_first_stacks_come_first_but_others_come_between_them() {
    let soldiers = |flags: i64, first: i64, second: i64, count: i64| {
        let record = format!("0 {} 0 16 {count}", 33_558_528 | flags);
        let machine = come("stacks", &[&record], |machine| {
            machine.state.campaign.parties[0].members = members(&[(0, 1), (2, first), (3, second)]);
        });
        there(&machine)[1..].iter().map(|own| own.2).collect::<Vec<_>>()
    };
    // Nine of ten, and a quarter: nobody of the second stack before all of the first one have come.
    assert_eq!(soldiers(0, 90, 10, 91), [90]);
    assert_eq!(soldiers(0, 90, 10, 96), [90, 5]);
    // A tenth and a quarter of the time, somebody of the first one comes, and otherwise of the second one.
    let shares = soldiers(0, 40, 360, 101);
    assert!((25..=45).contains(&shares[0]) && shares[0] + shares[1] == 100, "{shares:?}");
    // With `mtef_reverse_order` it is the other way around.
    assert_eq!(soldiers(0x100_0000, 10, 90, 91), [90]);
}

#[test]
fn each_party_of_a_side_has_the_same_chance() {
    let (mut machine, _) = war("parties", Module::default(), &["4 33554433 0 16 60"]);
    let parties = &mut machine.state.campaign.parties;
    parties[1].members = members(&[(2, 200)]);
    parties[2].members = members(&[(3, 50)]);
    machine.begin_mission(rules(), &stage()).unwrap();
    until_all_are_there(&mut machine);
    let all = there(&machine);
    assert!(all.len() == 2 && all.iter().all(|own| own.2 > 20), "{all:?}");
}

#[test]
fn records_take_turns_and_reinforcements_come_by_their_own_one() {
    let module = Module::default()
        .script("count", "store_normalized_team_count $theirs 0")
        .script("more", "add_reinforcements_to_entry 1 2\nadd_reinforcements_to_entry 9 2")
        .script("friends", "add_reinforcements_to_entry 3 1");
    let records = ["1 4161 0 16 3", "2 4161 0 16 0", "3 8193 0 16 3", "4 8320 0 16 0"];
    let (mut machine, global) = war("waves", module, &records);
    machine.state.campaign.parties[1].members = members(&[(2, 200)]);
    machine.state.campaign.parties[2].attached_to = None;
    machine.begin_mission(rules(), &stage()).unwrap();
    until_all_are_there(&mut machine);
    let lines = |machine: &Machine| -> Vec<i64> {
        let origins = &machine.mission.as_ref().unwrap().agents.origins;
        origins.iter().map(|own| own.entry).collect()
    };
    // Three times 2.618 are eight.
    assert_eq!(lines(&machine), [0, 2].repeat(8));
    let run = |machine: &mut Machine, name: &str| {
        let part = machine.program().named(name).unwrap();
        assert!(machine.run(part, &[]));
    };
    run(&mut machine, "count");
    assert_eq!(global(&machine, "$theirs"), 3);
    run(&mut machine, "more");
    assert_eq!(lines(&machine).len(), 16);
    machine.take_events();
    machine.go_on(&Level);
    until_all_are_there(&mut machine);
    assert_eq!(lines(&machine)[16..], [1; 5]);
    let told = |machine: &mut Machine| -> Vec<(String, Option<u32>)> {
        let events = machine.take_events().into_iter().filter_map(|event| match event {
            Event::Message { text, color, .. } => Some((text, color)),
            _ => None,
        });
        events.collect()
    };
    let white = |text: &str| vec![(text.to_owned(), Some(0xff_ffff))];
    assert_eq!(told(&mut machine), white("New enemies have arrived."));
    run(&mut machine, "friends");
    machine.go_on(&Level);
    until_all_are_there(&mut machine);
    assert_eq!(told(&mut machine), white("Reinforcements have arrived."));
    let why: Vec<_> = machine.mistakes().map(|own| own.why.en.clone()).collect();
    assert_eq!(why, ["the mission has no record 9"]);
}

#[test]
fn those_who_stand_are_counted_as_a_record_would_have_brought_them() {
    let module = Module::default().script(
        "count",
        "store_normalized_team_count $own 0\nstore_normalized_team_count $theirs 1",
    );
    let (mut machine, global) = war("normal", module, &["1 33554433 0 16 21", "4 33554432 0 16 2"]);
    machine.state.campaign.advantage = 3;
    machine.begin_mission(rules(), &stage()).unwrap();
    until_all_are_there(&mut machine);
    let count = |machine: &mut Machine| {
        let part = machine.program().named("count").unwrap();
        machine.run(part, &[]);
        (global(machine, "$own"), global(machine, "$theirs"))
    };
    // 21 by 0.8 and 2.618 are ten, and two by 1.2 and 2.618 are less than one.
    assert_eq!(count(&mut machine), (1, 10));
    // Friends count as well, and nobody is nobody.
    let mission = machine.mission.as_mut().unwrap();
    mission.agents.iter().collect::<Vec<_>>().into_iter().for_each(|id| {
        if mission.agents.sides[id].team == 0 {
            mission.hurt(id, 1000.0, false);
        }
    });
    assert_eq!(count(&mut machine), (0, 10));
    let mission = machine.mission.as_mut().unwrap();
    mission.teams[0].relations[1] = 1;
    assert_eq!(count(&mut machine).0, 7);
}

#[test]
fn soldiers_of_the_player_look_the_same_in_each_battle_and_after_loading() {
    let looks = |machine: &mut Machine| {
        machine.state.campaign.next.mission = 0;
        machine.begin_mission(rules(), &stage()).unwrap();
        until_all_are_there(machine);
        let origins = &machine.mission.take().unwrap().agents.origins;
        let of = |troop: i64| {
            let own = origins.iter().filter(move |own| own.party == 0 && own.troop == troop);
            own.map(|own| own.dna).collect::<Vec<_>>()
        };
        [of(1), of(2), of(3)]
    };
    let start = || {
        let (mut machine, _) = war("looks", Module::default(), &["0 33558528 0 16 60"]);
        machine.state.campaign.shown.met.party = -1;
        machine.state.campaign.parties[0].members = members(&[(0, 1), (1, 1), (2, 40), (3, 4)]);
        machine
    };
    let mut machine = start();
    let [hero, many, few] = looks(&mut machine);
    assert_eq!((hero, many.len(), few.len()), (vec![u32::MAX], 40, 4));
    // Only the first 32 of a stack stay the same.
    let [_, others, again] = looks(&mut machine);
    assert_eq!((&others[..32], &again), (&many[..32], &few));
    assert!(others[32..].iter().zip(&many[32..]).all(|(a, b)| a != b));
    assert!(many.iter().chain(&few).all(|number| *number < 1 << 15));
    let saved = machine.save();
    let mut loaded = start();
    loaded.load(&saved).unwrap();
    assert_eq!(looks(&mut loaded)[2], few);
}

#[test]
fn whoever_was_named_last_comes_first_and_only_once() {
    let module = Module::default()
        .script("go", "modify_visitors_at_site 0\nset_visitors 0 trp_2 2\nset_visitor 0 trp_3\nset_visitor 1 trp_2 77\nset_visitor 1 trp_2 77")
        .script("spawned", "store_trigger_param_1 :who\nstore_trigger_param_2 $point\nagent_get_entry_no $line :who\nval_mul $points 10\nval_add $points $point\nval_mul $lines 10\nval_add $lines $line");
    let module = module.file("mission_templates.txt", |module| {
        let spawned = module.operations("spawned");
        format!("missionsfile version 1\n 1\nmst_one one 2  -1\nOne \n\n2 3 8208 0 16 1 0  \n4 8208 0 16 1 0  \n1\n-25.0 0.0 0.0 0 {spawned}\n\n")
    });
    let (mut machine, global) = open("visitors", module);
    let soldier = Troop::default();
    machine.state.campaign.troops = vec![soldier; 4];
    machine.state.campaign.player_troop = 0;
    machine.state.campaign.seed = 1000;
    machine.state.campaign.next.mission = 0;
    let go = machine.program().named("go").unwrap();
    machine.run(go, &[]);
    machine.begin_mission(rules(), &stage()).unwrap();
    let origins = machine.mission.take().unwrap().agents.origins.clone();
    // Both records take turns.
    assert_eq!(origins.iter().map(|own| own.troop).collect::<Vec<_>>(), [3, 2, 2, 2, 2]);
    assert_eq!((global(&machine, "$points"), global(&machine, "$lines")), (34343, 1010));
    // 147 times the seed, and 19 for each who came before by the same record. The others have the number of the script.
    let dna: Vec<_> = origins.iter().map(|own| own.dna).collect();
    assert_eq!(dna, [147_000, 77, 147_019, 77, 147_038]);
    machine.begin_mission(rules(), &stage()).unwrap();
    assert_eq!(machine.mission.as_ref().unwrap().agents.len(), 0);
}

#[test]
fn a_record_has_one_number_for_the_looks_of_all_its_visitors() {
    let module = Module::default()
        .script("named", "modify_visitors_at_site 0\nset_visitor 0 trp_2 77\nset_visitor 0 trp_3 0")
        .script("more", "set_visitor 0 trp_2")
        .script("others", "set_visitors 0 trp_2 2")
        .script("again", "reset_visitors\nset_visitor 0 trp_2");
    let (mut machine, _) = war("one-number", module, &["3 8208 0 16 1"]);
    machine.state.campaign.shown.met.party = -1;
    machine.state.campaign.seed = 1000;
    let mut dna = |names: &[&str]| -> Vec<u32> {
        for name in names {
            let part = machine.program().named(name).unwrap();
            assert!(machine.run(part, &[]));
        }
        machine.begin_mission(rules(), &stage()).unwrap();
        machine.mission.take().unwrap().agents.origins.iter().map(|own| own.dna).collect()
    };
    assert_eq!(dna(&["named"]), [77, 77]);
    // It stays for those who come later, until others are named without one.
    assert_eq!(dna(&["more"]), [77]);
    assert_eq!(dna(&["more", "others"]), [147_000, 147_019, 147_038]);
    assert_eq!(dna(&["named", "again"]), [147_000]);
}

#[test]
fn a_party_loses_those_who_fall_and_heroes_keep_their_wounds() {
    let (mut machine, _) = war("losses", Module::default(), &[DEFENDERS, ATTACKERS]);
    machine.begin_mission(rules(), &stage()).unwrap();
    let find = |machine: &Machine, party: i64, troop: i64| {
        let agents = &machine.mission.as_ref().unwrap().agents;
        let is_it = |id: &usize| {
            (agents.origins[*id].party, agents.origins[*id].troop) == (party, troop)
                && agents.is_alive(*id)
        };
        agents.iter().find(is_it).unwrap()
    };
    let strike = |machine: &mut Machine, to: usize, wounded: bool| {
        let mission = machine.mission.as_mut().unwrap();
        assert!(mission.hurt(to, 1000.0, wounded));
        machine.count_fallen(to);
    };
    for (troop, wounded) in [(2, false), (2, true), (1, true)] {
        let to = find(&machine, 0, troop);
        strike(&mut machine, to, wounded);
    }
    let to = find(&machine, 2, 3);
    strike(&mut machine, to, false);
    let members = |machine: &Machine, party: usize| -> Vec<(i64, i64, i64)> {
        let members = &machine.state.campaign.parties[party].members;
        members.iter().map(|own| (own.troop, own.count, own.wounded)).collect()
    };
    assert_eq!(members(&machine, 0), [(0, 1, 0), (1, 1, 0), (2, 9, 5), (3, 4, 0)]);
    assert_eq!(members(&machine, 2), [(3, 9, 0)]);
    assert_eq!(machine.state.campaign.troops[1].hurt, 100);
    // The player has lost a quarter of his health when it is over.
    let mission = machine.mission.as_mut().unwrap();
    let player = mission.player.unwrap();
    mission.agents.lives[player].health *= 0.75;
    mission.ends = Some(0.0);
    assert!(!machine.go_on(&Level));
    assert_eq!(machine.state.campaign.troops[0].hurt, 25);
    assert_eq!(machine.state.campaign.troops[1].hurt, 100);
}

#[test]
fn a_hero_who_has_fallen_goes_home_with_the_health_that_a_script_gives_him() {
    let module = Module::default().script("mend", "agent_set_hit_points 0 90");
    let (mut machine, _) = war("mended", module, &["0 33558528 0 16 1"]);
    machine.state.campaign.shown.met.party = -1;
    machine.begin_mission(rules(), &stage()).unwrap();
    assert!(machine.mission.as_mut().unwrap().hurt(0, 1000.0, true));
    machine.count_fallen(0);
    assert_eq!(machine.state.campaign.troops[0].hurt, 100);
    let mend = machine.program().named("mend").unwrap();
    machine.run(mend, &[]);
    machine.mission.as_mut().unwrap().ends = Some(0.0);
    assert!(!machine.go_on(&Level));
    assert_eq!(machine.state.campaign.troops[0].hurt, 10);
}

#[test]
fn the_player_and_those_who_live_there_come_into_a_place_of_peace() {
    let records = ["1 4100 0 0 1", "2 4100 0 0 1", "9 4 0 0 1", "10 4 0 0 1"];
    let (mut machine, _) = war("visit", Module::default(), &records);
    machine.state.campaign.shown.met.party = -1;
    machine.state.campaign.next.entry = 2;
    machine.begin_mission(rules(), &stage()).unwrap();
    assert_eq!(there(&machine), [(-1, 0, 1)]);
    let mission = machine.mission.as_ref().unwrap();
    assert_eq!(mission.agents.bodies[mission.player.unwrap()].at.y, 40.0);
}

#[test]
fn the_player_leaves_if_the_triggers_let_him_and_answers_what_they_ask() {
    let module = Module::default()
        .script("tab", "question_box \"@Do you want to go?\" \"@Off\"\nset_trigger_result $free")
        .script(
            "answered",
            "store_trigger_param_1 $answer\nval_add $answers 1\neq $answer 0\nassign $free 1",
        );
    let (mut machine, global) = war("leaves", module, &["0 33558528 0 16 1"]);
    machine.state.campaign.shown.met.party = -1;
    machine.begin_mission(rules(), &stage()).unwrap();
    assert!(machine.question().is_none());
    machine.leave_mission();
    let question = machine.question().unwrap().clone();
    assert_eq!((question.text.contains("Do you want"), question.yes.contains("Off")), (true, true));
    assert!(machine.go_on(&Level) && question.no.is_empty());
    machine.answer_question(false);
    assert_eq!((global(&machine, "$answer"), machine.question()), (1, None));
    // Nobody has asked anything.
    machine.answer_question(true);
    assert_eq!(global(&machine, "$answers"), 1);
    machine.leave_mission();
    machine.answer_question(true);
    machine.leave_mission();
    assert!(!machine.go_on(&Level));
}

#[test]
fn others_come_while_the_battle_goes_on_and_it_is_known_how_many_teams_are_left() {
    let module = Module::default().script("two", "num_active_teams_le 1").script(
        "more",
        "add_visitors_to_current_scene 1 trp_3 4\nadd_visitors_to_current_scene 9 trp_3 4",
    );
    let module = module.script(
        "crowd",
        "add_visitors_to_current_scene 1 trp_77 9\nadd_visitors_to_current_scene 1 trp_3 150",
    );
    let (mut machine, _) = war("late", module, &["0 33558528 0 16 1", "1 8208 0 16 20"]);
    machine.state.campaign.shown.met.party = -1;
    machine.begin_mission(rules(), &stage()).unwrap();
    let run = |machine: &mut Machine, name: &str| {
        let part = machine.program().named(name).unwrap();
        machine.run(part, &[])
    };
    assert!(run(&mut machine, "two"));
    run(&mut machine, "more");
    // A script goes on before anybody comes.
    assert_eq!(there(&machine), [(0, 0, 1)]);
    machine.go_on(&Level);
    assert_eq!(there(&machine), [(-1, 3, 4), (0, 0, 1)]);
    // Not more than a hundred come by a record in one step, and a troop that does not exist never does.
    run(&mut machine, "crowd");
    machine.go_on(&Level);
    assert_eq!(there(&machine), [(-1, 3, 104), (0, 0, 1)]);
    machine.go_on(&Level);
    assert_eq!(there(&machine), [(-1, 3, 154), (0, 0, 1)]);
    assert!(!run(&mut machine, "two"));
    let why: Vec<_> = machine.mistakes().map(|own| own.why.en.clone()).collect();
    assert_eq!(why, ["the mission has no record 9"]);
    // Nobody talks to his enemies.
    assert!(!machine.talk_to(1) && !machine.talk_to(77));
}

#[test]
fn both_sides_face_each_other_in_a_scene_that_makes_its_entry_points_itself() {
    // The sides of the ground in the code of the terrain, and how far apart both sides begin.
    for (side, [least, most]) in [(420.0, [214.4, 222.8]), (250.0, [116.4, 121.0])] {
        let module = Module::default().file("scenes.txt", |_| {
            "scenesfile version 1\n 1\nscn_field field 1280 none none 0.0 0.0 100.0 100.0 -0.5 0x0 \n  0 \n  0 \n outer_terrain_plain \n".into()
        });
        let (mut machine, _) = war("field", module, &[DEFENDERS, ATTACKERS]);
        // 24 metres at the edges do not count.
        let bounds = [Vec2::splat(24.0), Vec2::splat(side - 24.0)];
        let stage = Stage { bounds, ..Stage::default() };
        let mut ways = [0, 0];
        for _ in 0..40 {
            machine.state.campaign.next.mission = 0;
            machine.begin_mission(rules(), &stage).unwrap();
            let mission = machine.mission.as_ref().unwrap();
            let points = [1, 4].map(|point| mission.entry(point).unwrap());
            assert!(points.iter().all(|point| point.generated));
            let [one, other] = points.map(|point| point.frame);
            let ahead = one.axes * Vec3::Y;
            assert!(
                (other.at - one.at).dot(ahead) > least && ahead.dot(other.axes * Vec3::Y) < -0.99
            );
            assert!((other.at - one.at).dot(ahead) < most);
            ways[usize::from(ahead.x.abs() > 0.5)] += 1;
        }
        assert!(ways.iter().all(|count| *count > 8), "{ways:?}");
    }
}

#[test]
fn players_come_in_all_over_a_field_that_makes_its_entry_points_itself() {
    let module = Module::default().file("scenes.txt", |_| {
        "scenesfile version 1\n 1\nscn_field field 1280 none none 0.0 0.0 100.0 100.0 -0.5 0x0 \n  0 \n  0 \n outer_terrain_plain \n".into()
    });
    let (mut machine, _) = war("field-online", module, &[DEFENDERS, ATTACKERS]);
    machine.host(None);
    machine.state.campaign.next.mission = 0;
    let (low, high) = (Vec2::splat(24.0), Vec2::splat(396.0));
    machine.begin_mission(rules(), &Stage { bounds: [low, high], ..Stage::default() }).unwrap();
    let mission = machine.mission.as_ref().unwrap();
    let point = |number: i64| mission.entry(number).unwrap().frame;
    let ahead = |frame: Frame| frame.axes * Vec3::Y;
    // Two for each side, ten metres from each other.
    for first in [0, 32] {
        let way = point(first + 1).at - point(first).at;
        assert!(way.distance(ahead(point(first)) * 10.0) < 1e-3, "{first}: {way}");
    }
    assert!(ahead(point(0)).dot(ahead(point(32))) < -0.99);
    // The others are in the field and look to its middle. None of the first 64 is close to another one.
    let middle = ((low + high) / 2.0).extend(0.0);
    for number in (2..32).chain(34..70) {
        let own = point(number);
        let share = (own.at.truncate() - low) / (high - low);
        assert!(share.cmpge(Vec2::splat(0.1)).all() && share.cmple(Vec2::splat(0.9)).all());
        assert!(ahead(own).dot((middle - own.at).normalize()) > 0.999, "{number}");
        let close = (0..64).filter(|other| *other != number);
        let close = close.map(|other| point(other).at.distance(own.at)).fold(f32::MAX, f32::min);
        assert!(close >= 3.0, "{number}: {close}");
    }
    // The next one is where points without a place are: in rows of eight behind the middle.
    assert!(point(70).at.distance(middle + Vec3::new(7.0, 9.0, 0.0)) < 1e-3);
}

#[test]
fn a_scene_has_128_entry_points_whatever_its_file_says() {
    let (mut machine, _) = war("points", Module::default(), &[DEFENDERS]);
    machine.ground = Some(Rc::new(Level));
    machine.begin_mission(rules(), &stage()).unwrap();
    let entry = |number: i64| machine.mission.as_ref().unwrap().entry(number);
    assert_eq!(entry(4).map(|own| (own.frame.at, own.generated)), Some((Vec3::Y * 80.0, false)));
    // Rows of eight behind the middle of the scene.
    for (number, place) in [(5, [6.0, 1.0]), (64, [1.0, 9.0]), (127, [8.0, 16.0])] {
        let own = entry(number).unwrap();
        assert_eq!((own.frame.at, own.generated), (Vec2::from(place).extend(0.0), true));
    }
    assert!(entry(128).is_none());
}

#[test]
fn only_the_player_comes_with_his_weapon_in_his_hand_and_only_to_a_fight() {
    const SHIELD: i64 = 2;
    // The player and his companion have a shield before their sword. Both are alarmed from the beginning.
    let hands = |name: &str, flags: i64| {
        let (mut machine, _) = mission(name, Module::default(), flags, &["0 33558528 0 16 2"]);
        machine.state.campaign.shown.met.party = -1;
        for troop in &mut machine.state.campaign.troops {
            let thing = |item: i64| Some(Thing { item, modifier: 0, amount: 0 });
            troop.things = [thing(SHIELD), thing(0)].into();
        }
        machine.begin_mission(rules(), &stage()).unwrap();
        let gear = machine.mission.as_ref().unwrap().agents.gear.clone();
        [0, 1].map(|agent| gear[agent].held)
    };
    let (armed, empty) = ([Some(1), Some(0)], [None, None]);
    for (flags, wanted) in [(2, armed), (1, armed), (0, empty), (0x1_0000, empty)] {
        assert_eq!(hands(&format!("hands-{flags}"), flags), [wanted, empty], "{flags}");
    }
}

#[test]
fn heroes_come_as_hurt_as_they_are_and_hungry_soldiers_are_weaker() {
    let health = |name: &str, hunger: f64, food: &str| {
        let food = format!("disable_food_slot = {food}\n");
        let module = Module::default().file("module.ini", move |_| food.clone());
        let (mut machine, _) = war(name, module, &["1 4160 0 16 20", "4 8320 0 16 20"]);
        let campaign = &mut machine.state.campaign;
        campaign.hunger = hunger;
        // 35 for everybody, one for each point of strength, and two for each level of ironflesh.
        for troop in &mut campaign.troops {
            troop.attributes = vec![15];
            troop.skills = vec![0; 42];
        }
        campaign.troops[0].hurt = 40;
        machine.begin_mission(rules(), &stage()).unwrap();
        until_all_are_there(&mut machine);
        let agents = machine.mission.as_ref().unwrap().agents.clone();
        let of = |party: i64, troop: i64| {
            let is_it = |id: &usize| {
                (agents.origins[*id].party, agents.origins[*id].troop) == (party, troop)
            };
            let life = agents.lives[agents.iter().find(is_it).unwrap()];
            [life.health, life.most].map(f32::round)
        };
        [of(0, 0), of(0, 2), of(1, 2)]
    };
    let full = [50.0, 50.0];
    assert_eq!(health("health", 0.5, "0"), [[30.0, 50.0], full, full]);
    assert_eq!(health("hungry", 0.9, "0"), [[30.0, 50.0], [30.0, 50.0], full]);
    // Without a place for food nobody is hungry.
    assert_eq!(health("no-food", 0.9, "1"), [[30.0, 50.0], full, full]);
}

#[test]
fn a_script_that_asks_about_long_queues_again_and_again_is_stopped() {
    let module = Module::default()
        .script("fill", "modify_visitors_at_site 0\ntry_for_range :n 0 1000\nset_visitors 0 trp_2 2\ntry_end")
        .script("none", "modify_visitors_at_site 0\nset_visitors 1 trp_2 0\nset_visitors 1 trp_2 -5")
        .script("more", "try_for_range :n 0 1000000\nadd_reinforcements_to_entry 0 1\nval_add $asked 1\ntry_end")
        .script("all", "try_for_range :n 0 1000000\nneg|mission_tpl_are_all_agents_spawned\nval_add $seen 1\ntry_end");
    // A record of visitors, and many that bring nobody.
    let records: Vec<&str> = ["1 8208 0 16 1"].into_iter().chain(["1 8192 0 16 0"; 200]).collect();
    let (mut machine, global) = war("queues", module, &records);
    machine.state.campaign.shown.met.party = -1;
    let run = |machine: &mut Machine, name: &str| {
        let part = machine.program().named(name).unwrap();
        machine.run(part, &[]);
    };
    machine.begin_mission(rules(), &stage()).unwrap();
    run(&mut machine, "none");
    assert!(machine.state.campaign.visitors.is_empty());
    run(&mut machine, "fill");
    assert_eq!(machine.state.campaign.visitors[&(0, 0)].groups.len(), 1000);
    machine.most = 100_000;
    for (name, asked, wanted) in [("more", "$asked", 90..=100), ("all", "$seen", 400..=500)] {
        run(&mut machine, name);
        assert!(machine.stopped().is_some(), "{name}");
        assert!(wanted.contains(&global(&machine, asked)), "{name}: {}", global(&machine, asked));
    }
}

#[test]
fn a_hero_comes_only_once_although_several_records_could_bring_him() {
    // He is a visitor, lives at point 2 with a soldier and another hero, and is in the party of the player.
    let module = Module::default().script(
        "go",
        "modify_visitors_at_site 0\nset_visitor 0 trp_1\nadd_troop_to_site trp_1 0 2\nadd_troop_to_site trp_2 0 2",
    );
    let (mut machine, _) =
        war("once", module, &["1 8208 0 16 1", "2 4100 0 0 9", "3 33558528 0 16 9"]);
    machine.state.campaign.shown.met.party = -1;
    machine.state.campaign.parties[0].members = members(&[(0, 1), (1, 1), (3, 2)]);
    let go = machine.program().named("go").unwrap();
    machine.run(go, &[]);
    machine.begin_mission(rules(), &stage()).unwrap();
    until_all_are_there(&mut machine);
    assert_eq!(there(&machine), [(-1, 1, 1), (-1, 2, 1), (0, 0, 1), (0, 3, 2)]);
}
