//! The numbers from which the faces and the things of the player's soldiers come: 32 for each of the first 32 stacks.

use crate::{
    agents::rules,
    armies::{members, stage, until_all_are_there, war},
    support::Module,
};
use openwarband_mission::Level;
use openwarband_script::{Machine, PeopleKind, Rank, Stack};

/// Everybody of the player's party comes, one after the other.
const ALL: &str = "0 33558528 0 16 60";

type Table = Vec<Vec<u32>>;

fn table(machine: &Machine) -> Table {
    let file: serde_json::Value = serde_json::from_slice(&machine.save()).unwrap();
    serde_json::from_value(file["state"]["campaign"]["own_dna"].clone()).unwrap()
}

/// The player leads a companion, five soldiers of troop 2 and four of troop 3, and three prisoners of troop 2. Place 7 of row
/// 2 has the number 2007, and so on.
fn begin(name: &str, module: Module) -> (Machine, impl Fn(&Machine, &str) -> i64) {
    let (mut machine, global) = war(name, module, &[ALL]);
    let campaign = &mut machine.state.campaign;
    campaign.shown.met.party = -1;
    campaign.parties[0].members = members(&[(0, 1), (1, 1), (2, 5), (3, 4)]);
    campaign.parties[0].prisoners = members(&[(2, 3)]);
    let mut file: serde_json::Value = serde_json::from_slice(&machine.save()).unwrap();
    let rows: Table = (0..32).map(|row| (0..32).map(|at| row * 1000 + at).collect()).collect();
    file["state"]["campaign"]["own_dna"] = serde_json::json!(rows);
    machine.load(&serde_json::to_vec(&file).unwrap()).unwrap();
    (machine, global)
}

fn run(machine: &mut Machine, name: &str) {
    let part = machine.program().named(name).unwrap();
    assert!(machine.run(part, &[]));
}

/// The places of a row whose numbers have changed.
fn changed(before: &[u32], after: &[u32]) -> Vec<usize> {
    (0..32).filter(|at| before[*at] != after[*at]).collect()
}

fn own(at: usize) -> Rank {
    Rank { party: 0, prisoners: false, at }
}

#[test]
fn rows_follow_what_operations_do_to_the_party() {
    let module = Module::default()
        .script("few", "party_add_members 0 trp_2 3")
        .script("many", "party_add_members 0 trp_2 32")
        .script("less", "party_remove_members 0 trp_2 2")
        .script("none", "party_remove_members 0 trp_2 99")
        .script("switch", "party_switch_stacks 0 2 3")
        .script("prisoners", "party_add_prisoners 0 trp_3 2");
    let (mut machine, _) = begin("looks-operations", module);
    let begun = table(&machine);
    let mut step = |name: &str| {
        let before = table(&machine);
        run(&mut machine, name);
        (before, table(&machine))
    };
    // Whoever comes stands behind the others, and is somebody new.
    let (before, after) = step("few");
    assert_eq!(changed(&before[2], &after[2]), [5, 6, 7]);
    assert!(after[2].iter().all(|number| *number < 1 << 15));
    assert!((0..32).filter(|row| *row != 2).all(|row| before[row] == after[row]));
    // The last place of a row keeps its number.
    let (before, after) = step("many");
    assert_eq!(changed(&before[2], &after[2]), (8..31).collect::<Vec<_>>());
    let (before, after) = step("less");
    assert_eq!(before, after);
    let (before, after) = step("switch");
    assert_eq!((&after[2], &after[3]), (&before[3], &before[2]));
    // Without anybody in it, a row makes room for those behind it.
    let (_, after) = step("none");
    assert_eq!([&after[2], &after[3]], [&begun[3], &begun[4]]);
    // Prisoners stand in a new row.
    let (before, after) = step("prisoners");
    assert_eq!(changed(&before[4], &after[4]), [0, 1]);
}

#[test]
fn a_new_stack_takes_over_the_row_of_the_first_prisoners() {
    // Only the first of these operations gives them numbers of their own.
    for (name, code, new) in [
        ("add", "party_add_members 0 trp_4 2", vec![0, 1]),
        ("join", "troop_join trp_4", vec![]),
        ("catch", "troop_join_as_prisoner trp_3\ntroop_join_as_prisoner trp_2", vec![]),
        ("force", "party_force_add_members 0 trp_4 3", vec![]),
    ] {
        let module = Module::default().script("go", code);
        let (mut machine, _) = begin(&format!("looks-{name}"), module);
        let begun = table(&machine);
        run(&mut machine, "go");
        let after = table(&machine);
        let party = &machine.state.campaign.parties[0];
        assert!(party.members.len() + party.prisoners.len() > 5, "{name}: {party:?}");
        assert_eq!(changed(&begun[4], &after[4]), new, "{name}");
        let others = (0..32).filter(|row| *row != 4);
        others.for_each(|row| assert_eq!(begun[row], after[row], "{name}: {row}"));
    }
}

#[test]
fn nothing_happens_to_the_numbers_when_a_party_rises_by_experience() {
    // All of a stack rise into another one that is there, three of them, and all where there is no other one.
    for (name, others, rise, left) in [
        ("all", &[(2, 5), (3, 4)][..], 5, &[(3, 9)][..]),
        ("some", &[(2, 5), (1, 1)], 3, &[(2, 2), (1, 1), (3, 3)]),
        ("alone", &[(2, 5), (1, 1)], 5, &[(3, 5), (1, 1)]),
    ] {
        let module = Module::default().script("up", "party_upgrade_with_xp 0 0 1");
        let (mut machine, _) = begin(&format!("looks-rises-{name}"), module);
        machine.state.campaign.troops[2].upgrades = [3, 0];
        machine.state.campaign.parties[0].members = members(&[&[(0, 1)], others].concat());
        let (_, price) = machine.upgradeable(0, 1);
        machine.state.campaign.parties[0].members[1].experience = price * rise;
        let begun = table(&machine);
        run(&mut machine, "up");
        let own = machine.state.campaign.parties[0].members.iter().skip(1);
        assert_eq!(own.map(|own| (own.troop, own.count)).collect::<Vec<_>>(), left, "{name}");
        assert_eq!(table(&machine), begun, "{name}");
    }
}

#[test]
fn rows_follow_what_the_player_does_in_the_window() {
    let (mut machine, _) = begin("looks-window", Module::default());
    machine.state.campaign.parties[1].members = members(&[(1, 1), (2, 40)]);
    machine.state.campaign.troops[2].upgrades = [3, 0];
    machine.state.campaign.parties[0].members[2].experience = 1_000_000;
    let begun = table(&machine);
    machine.open_people(PeopleKind::Exchange, 1).unwrap();

    // Two soldiers become better. The last ones of their row take their numbers along.
    machine.promote(2, 0, 2).unwrap();
    let after = table(&machine);
    assert_eq!(after[3][..7], [3000, 3001, 3002, 3003, 2004, 2003, 3006]);
    assert_eq!(after[2], begun[2]);
    // Another one comes, and is somebody new.
    machine.go_over(Rank { party: 1, prisoners: false, at: 1 }, 1).unwrap();
    assert_eq!(changed(&after[2], &table(&machine)[2]), [3]);
    // The row goes down, and the other one up.
    let before = table(&machine);
    machine.move_rank(own(2), 1).unwrap();
    let after = table(&machine);
    assert_eq!((&after[2], &after[3]), (&before[3], &before[2]));
    // All of them go away.
    machine.go_over(own(2), 99).unwrap();
    let last = table(&machine);
    assert_eq!([&last[2], &last[3]], [&before[2], &begun[4]]);

    machine.restore_people().unwrap();
    assert_eq!(table(&machine), begun);
}

#[test]
fn a_whole_row_that_rises_keeps_its_numbers() {
    let (mut machine, _) = begin("looks-rise", Module::default());
    let campaign = &mut machine.state.campaign;
    campaign.parties[0].members = members(&[(0, 1), (2, 3)]);
    campaign.parties[0].members[1].experience = 1_000_000;
    campaign.troops[2].upgrades = [3, 0];
    let begun = table(&machine);
    machine.promote(1, 0, 3).unwrap();
    assert_eq!(machine.state.campaign.parties[0].members[1].troop, 3);
    assert_eq!(table(&machine), begun);
}

#[test]
fn those_of_a_party_that_joins_stand_before_the_others() {
    let (mut machine, _) =
        begin("looks-join", Module::default().script("join", "party_join\nassign reg9 1"));
    let campaign = &mut machine.state.campaign;
    campaign.shown.met.party = 1;
    campaign.parties[1].members = members(&[(2, 3)]);
    campaign.parties[1].prisoners = members(&[(3, 40)]);
    run(&mut machine, "join");
    let first = |troop: u32| 17_883 + 31_671 + 447 * troop;
    let after = table(&machine);
    let soldiers = [first(2), first(2) + 1, first(2) + 2, 2000, 2001];
    assert_eq!((&after[2][..5], after[2][31]), (&soldiers[..], 2028));
    // Row 4 has the prisoners of troop 2, and row 5 those who have come.
    assert_eq!(after[4][..2], [4000, 4001]);
    assert_eq!(after[5], (0..32).map(|n| first(3) + n).collect::<Vec<_>>());
}

#[test]
fn the_wounded_stand_behind_the_others_and_the_dead_are_gone() {
    let (mut machine, _) = begin("looks-fallen", Module::default());
    let begun = table(&machine);
    machine.begin_mission(rules(), &stage()).unwrap();
    until_all_are_there(&mut machine);
    let who = |machine: &Machine, number: u32| {
        let origins = &machine.mission.as_ref().unwrap().agents.origins;
        origins.iter().position(|own| own.dna == number).expect("he has come")
    };
    // The second one is wounded, and the third and the fourth one are dead. All four of the other troop die.
    for (number, knocks_out) in
        [(2001, true), (2002, false), (2003, false), (3000, false), (3001, false)]
    {
        let agent = who(&machine, number);
        machine.mission.as_mut().unwrap().hurt(agent, 1000.0, knocks_out);
        machine.count_fallen(agent);
    }
    let mission = machine.mission.as_mut().unwrap();
    mission.ends = Some(mission.time);
    assert!(!machine.go_on(&Level));
    let after = table(&machine);
    assert_eq!(after[2][..3], [2000, 2004, 2001]);
    assert_eq!(after[2][3..30], begun[2][5..]);
    assert_eq!(after[3][..30], begun[3][2..]);
    let left: Vec<i64> =
        machine.state.campaign.parties[0].members.iter().map(|own| own.count).collect();
    assert_eq!(left, [1, 1, 3, 2]);
}

#[test]
fn operations_know_the_first_number_of_a_stack() {
    let module = Module::default()
        .script("go", "party_stack_get_troop_dna $own 0 2\nparty_prisoner_stack_get_troop_dna $caught 0 0\nparty_stack_get_troop_dna $theirs 1 0\nassign $far 5\nparty_stack_get_troop_dna $far 0 32\nparty_prisoner_stack_get_troop_dna $behind 0 1\nparty_stack_get_troop_dna $near 0 31");
    let (mut machine, global) = begin("looks-first", module);
    let first = |party: i64, troop: i64| 17_883 + 31_671 * party + 447 * troop;
    run(&mut machine, "go");
    let found = |machine: &Machine, names: &[&str]| -> Vec<i64> {
        names.iter().map(|name| global(machine, name)).collect()
    };
    assert_eq!(found(&machine, &["$own", "$caught", "$theirs"]), [2000, 4000, first(1, 2)]);

    // 33 stacks of members, and two of prisoners behind them.
    let soldier = machine.state.campaign.troops[2].clone();
    machine.state.campaign.troops.resize(40, soldier);
    let own = &mut machine.state.campaign.parties[0];
    own.members = (0..33).map(|troop| Stack { troop, count: 1, ..Stack::default() }).collect();
    own.prisoners = members(&[(2, 1), (3, 1)]);
    run(&mut machine, "go");
    assert_eq!(found(&machine, &["$near", "$far", "$behind"]), [31_000, 5, first(0, 3)]);
}

#[test]
fn a_party_gathers_no_more_stacks_than_it_has_room_for() {
    let code = "party_collect_attachments_to_party 1 0\nparty_add_members 0 trp_2 1";
    let (mut machine, _) = begin("looks-many", Module::default().script("go", code));
    let soldier = machine.state.campaign.troops[2].clone();
    machine.state.campaign.troops.resize(1200, soldier);
    let all = |troops: std::ops::Range<i64>| {
        troops.map(|troop| Stack { troop, count: 1, ..Stack::default() }).collect()
    };
    for (number, troops) in [(1, 2..500), (2, 400..1100)] {
        let party = &mut machine.state.campaign.parties[number];
        (party.active, party.members) = (true, all(troops.clone()));
        party.prisoners = all(troops);
    }
    machine.state.campaign.parties[2].attached_to = Some(1);
    run(&mut machine, "go");
    let own = &machine.state.campaign.parties[0];
    assert_eq!((own.members.len(), own.prisoners.len()), (512, 512));
    // Whoever is in both has one stack, and the ones behind the last that has room are left out.
    let counts = [0, 397, 398, 399, 511].map(|at| (own.members[at].troop, own.members[at].count));
    assert_eq!(counts, [(2, 2), (399, 1), (400, 2), (401, 2), (513, 1)]);
}

#[test]
fn a_new_game_draws_all_numbers() {
    let (mut machine, _) = war("looks-new", Module::default(), &[ALL]);
    machine.begin();
    let one = table(&machine);
    assert!(one.len() == 32 && one.iter().flatten().all(|number| *number < 1 << 15));
    let mut numbers: Vec<u32> = one.iter().flatten().copied().collect();
    numbers.sort_unstable();
    numbers.dedup();
    assert!(numbers.len() > 950, "{}", numbers.len());
    machine.begin();
    assert_ne!(table(&machine), one);
}
