//! Battles between parties.

use crate::{agents::rules, campaign::open, support::Module};
use glam::{Vec2, Vec3};
use openwarband_mission::{Frame, Level};
use openwarband_script::{Machine, Stack, Stage, Thing, Troop};

/// A template with these records, and with the scripts `tab` and `answered` as triggers if there are any.
fn template(module: Module, records: &[&str]) -> Module {
    let records: Vec<String> = records.iter().map(|own| (*own).to_owned()).collect();
    module.file("mission_templates.txt", move |module| {
        let all: String = records.iter().map(|own| format!("{own} 0  \n")).collect();
        if module.table().contains("\ntab ") {
            let [tab, answered] = ["tab", "answered"].map(|name| module.operations(name));
            return format!(
                "missionsfile version 1\n 1\nmst_one one 2  -1\nOne \n\n{} {all}2\n-21.0 0.0 0.0 0 {tab}\n-8.0 0.0 0.0 0 {answered}\n\n",
                records.len()
            );
        }
        format!(
            "missionsfile version 1\n 1\nmst_one one 2  -1\nOne \n\n{} {all}0\n\n",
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
    let (mut machine, global) = open(name, template(module, records));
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

#[test]
fn both_parties_come_with_those_who_can_fight_and_with_whoever_is_attached_to_them() {
    let (mut machine, _) =
        war("armies", Module::default(), &[DEFENDERS, "0 4160 0 16 0", ATTACKERS]);
    assert!(machine.begin_mission(rules(), &stage()).unwrap().is_empty());
    let own = [(0, 0, 1), (0, 1, 1), (0, 2, 6), (0, 3, 4)];
    let theirs = [(1, 2, 20), (2, 3, 10)];
    assert_eq!(there(&machine), [&own[..], &theirs].concat());
    let mission = machine.mission.as_ref().unwrap();
    // The player attacks, so that he is in the second team, and comes in at the entry point of the attackers.
    let player = mission.player.unwrap();
    assert_eq!(mission.agents.sides[player].team, 1);
    assert_eq!(mission.agents.bodies[player].at.y, 80.0);
    assert_eq!(mission.teams[1].leader, Some(player));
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
    assert_eq!(there(&machine), [(-1, 3, 1), (0, 0, 1), (0, 1, 1), (0, 2, 5)]);
    let mission = machine.mission.as_ref().unwrap();
    let player = mission.player.unwrap();
    assert_eq!((player, mission.agents.sides[player].team), (0, 0));
    assert!(mission.relation(player, 7) < 0);
}

#[test]
fn flags_leave_people_out_and_put_others_first() {
    let cases = [
        // Only the leader, all but him, and only soldiers of the second class first.
        ("0 33560064 0 16 9", vec![(0, 0, 1)]),
        ("0 33558784 0 16 3", vec![(0, 1, 1), (0, 2, 2)]),
        ("0 33689600 0 16 4", vec![(0, 3, 4)]),
        // From the last stack to the first.
        ("0 50335744 0 16 5", vec![(0, 2, 1), (0, 3, 4)]),
    ];
    for (n, (record, wanted)) in cases.into_iter().enumerate() {
        let (mut machine, _) = war(&format!("flags-{n}"), Module::default(), &[record]);
        machine.state.campaign.shown.met.party = -1;
        machine.begin_mission(rules(), &stage()).unwrap();
        assert_eq!(there(&machine), wanted, "{record}");
    }
}

#[test]
fn a_small_field_has_room_for_a_part_and_the_others_come_later() {
    let module = Module::default()
        .script(
            "count",
            "store_normalized_team_count $own 1\nstore_normalized_team_count $theirs 0",
        )
        .script("more", "add_reinforcements_to_entry 1 6");
    let (mut machine, global) = war("waves", module, &[DEFENDERS, ATTACKERS]);
    // 42 people want in, and there is room for 21.
    machine.rules.battle = [21, 21];
    machine.begin_mission(rules(), &stage()).unwrap();
    // Every party gives as large a part as it has.
    let first = [(0, 0, 1), (0, 1, 1), (0, 2, 4), (1, 2, 10), (2, 3, 5)];
    assert_eq!(there(&machine), first);
    let run = |machine: &mut Machine, name: &str| {
        let part = machine.program().named(name).unwrap();
        assert!(machine.run(part, &[]));
    };
    run(&mut machine, "count");
    assert_eq!((global(&machine, "$own"), global(&machine, "$theirs")), (12, 12));
    // Nobody more comes as long as the field is full.
    run(&mut machine, "more");
    assert_eq!(there(&machine), first);
    let mission = machine.mission.as_mut().unwrap();
    let own = mission.agents.iter().filter(|id| mission.agents.origins[*id].troop == 2);
    let own: Vec<usize> = own.filter(|id| mission.agents.origins[*id].party == 0).collect();
    own.iter().for_each(|id| assert!(mission.hurt(*id, 1000.0, false)));
    run(&mut machine, "count");
    assert_eq!(global(&machine, "$own"), 4);
    // Half a wave, of six who came at first.
    run(&mut machine, "more");
    let now = there(&machine);
    assert_eq!(now[..4], [(0, 0, 1), (0, 1, 1), (0, 2, 6), (0, 3, 1)]);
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
    // Many do not come in one step, and a troop that does not exist never does.
    run(&mut machine, "crowd");
    machine.go_on(&Level);
    let few = there(&machine)[0].2;
    assert!((5..150).contains(&few), "{few}");
    (0..10).for_each(|_| _ = machine.go_on(&Level));
    assert_eq!(there(&machine), [(-1, 3, 154), (0, 0, 1)]);
    assert!(!run(&mut machine, "two"));
    let why: Vec<_> = machine.mistakes().map(|own| own.why.en.clone()).collect();
    assert_eq!(why, ["the mission has no record 9"]);
    // Nobody talks to his enemies.
    assert!(!machine.talk_to(1) && !machine.talk_to(77));
}

#[test]
fn both_sides_face_each_other_in_a_scene_that_makes_its_entry_points_itself() {
    for (flags, wanted) in [(0x400, [-50.0, 50.0]), (0, [0.0, 0.0])] {
        let module = Module::default().file("scenes.txt", move |_| {
            format!("scenesfile version 1\n 1\nscn_field field {flags} none none -100.0 -100.0 100.0 100.0 -0.5 0x0 \n  0 \n  0 \n outer_terrain_plain \n")
        });
        let (mut machine, _) = war(&format!("field-{flags}"), module, &[DEFENDERS, ATTACKERS]);
        let stage = Stage { bounds: stage().bounds, ..Stage::default() };
        machine.begin_mission(rules(), &stage).unwrap();
        let mission = machine.mission.as_ref().unwrap();
        let entries = [1, 4].map(|entry| mission.entry(entry).unwrap());
        assert!(entries.iter().all(|entry| entry.generated));
        assert_eq!(entries.map(|entry| entry.frame.at.y), wanted);
        let ahead = entries.map(|entry| (entry.frame.axes * Vec3::Y).y.round());
        assert_eq!(ahead, if flags == 0 { [1.0, 1.0] } else { [1.0, -1.0] });
    }
}

#[test]
fn only_whoever_is_alarmed_comes_with_a_weapon_in_his_hand() {
    // With aif_start_alarmed, as in a battle, and without it, as on a visit.
    let holds = |record: &str| {
        let (mut machine, _) = war("draws", Module::default(), &[record]);
        machine.state.campaign.shown.met.party = -1;
        let sword = Thing { item: 0, modifier: 0, amount: 0 };
        machine.state.campaign.troops[0].things = vec![Some(sword)];
        machine.begin_mission(rules(), &stage()).unwrap();
        for _ in 0..120 {
            machine.go_on(&Level);
        }
        let mission = machine.mission.as_ref().unwrap();
        let gear = &mission.agents.gear[mission.player.unwrap()];
        (gear.items[0].is_some(), gear.held[0])
    };
    assert_eq!(holds("0 33558528 0 16 1"), (true, Some(0)));
    assert_eq!(holds("0 33558528 0 0 1"), (true, None));
}
