//! What the player decides about himself, his things and his people.

use crate::{campaign::open, shown::call, support::Module};
use openwarband_script::{Ability, Machine, Rank, Slot, Stack};

const PLAYER: i64 = 0;
/// `pf_limit_members`.
const LIMITED: i64 = 0x10_0000;
const AGILITY: Ability = Ability::Attribute(1);
const INTELLIGENCE: Ability = Ability::Attribute(2);
/// Skills of the table: one that rests on agility and goes up to ten, and one that nobody can learn.
const RIDING: Ability = Ability::Skill(0);
const RESERVED: Ability = Ability::Skill(1);
const ARCHERY: Ability = Ability::Proficiency(3);

/// The first items are a sword for whom is strong enough, a helmet, and bread.
fn begin(name: &str) -> Machine {
    let item = |name: &str, flags: i64, difficulty: i64| {
        format!(
            " itm_{name} {name} {name} 1  {name} 0  {flags} 0 1 0 1.0 100 0 0 0 {difficulty} 0 0 0 0 0 0 0\n 0\n0\n\n"
        )
    };
    let items = [item("sword", 2, 9), item("helmet", 12, 0), item("bread", 0x8_000b, 0)].concat();
    let module = Module::default()
        .file("skills.txt", |_| {
            "2\nskl_riding Riding 1 10 Riding\nskl_reserved Reserved 257 10 Reserved\n".into()
        })
        .file("item_kinds1.txt", |_| format!("itemsfile version 3\n3\n{items}"))
        .script("game_get_party_companion_limit", "assign reg0 12")
        .script(
            "begins",
            "troop_set_attribute trp_0 0 8
             troop_set_attribute trp_0 1 5
             troop_set_attribute trp_0 2 4
             troop_set_skill trp_0 0 0
             troop_set_attribute_points trp_0 2
             troop_set_skill_points trp_0 3
             troop_set_proficiency_points trp_0 0
             troop_set_proficiency trp_0 3 58
             troop_clear_inventory trp_0
             troop_clear_inventory trp_1
             troop_add_item trp_0 itm_0 0
             troop_add_item trp_0 itm_1 0
             troop_add_item trp_0 itm_2 0
             party_clear p_1
             party_add_members p_1 trp_2 10",
        );
    let (mut machine, _) = open(name, module);
    call(&mut machine, "begins");
    machine
}

fn why(done: Result<impl std::fmt::Debug, openwarband_words::Words>) -> String {
    done.unwrap_err().en.to_string()
}

#[test]
fn points_are_spent_as_far_as_the_attribute_behind_a_skill_allows() {
    let mut machine = begin("manage-points");
    let points = |machine: &Machine| machine.state.campaign.troops[0].points;
    // One level for three of agility. The sixth one gives another, and weapon points with it.
    assert_eq!(machine.raise(PLAYER, RIDING), Ok(1));
    assert_eq!(why(machine.raise(PLAYER, RIDING)), "the attribute behind it has to be 6, and is 5");
    assert_eq!(points(&machine), [2, 2, 0]);
    assert_eq!(machine.raise(PLAYER, AGILITY), Ok(6));
    assert_eq!(points(&machine), [1, 2, 5]);
    assert_eq!(machine.raise(PLAYER, RIDING), Ok(2));
    assert_eq!(machine.raise(PLAYER, INTELLIGENCE), Ok(5));
    assert_eq!(points(&machine), [0, 2, 5]);
    assert_eq!(why(machine.raise(PLAYER, AGILITY)), "not enough points");
    assert_eq!(why(machine.raise(PLAYER, RESERVED)), "there is no such skill");
    assert_eq!(points(&machine), [0, 2, 5]);
}

#[test]
fn proficiencies_rise_to_the_limit_and_cost_more_the_higher_they_are() {
    let mut machine = begin("manage-proficiency");
    machine.state.campaign.troops[0].points[2] = 100;
    machine.raise(PLAYER, ARCHERY).unwrap();
    assert_eq!(machine.raise(PLAYER, ARCHERY), Ok(60));
    assert_eq!(why(machine.raise(PLAYER, ARCHERY)), "weapon master allows no more than 60");
    // Two points each time, as close to 60 as it is.
    assert_eq!(machine.state.campaign.troops[0].points[2], 96);
    // As in WSE2 1.1.5.9, and in between and beyond on straight lines.
    let costs =
        [20, 60, 75, 100, 150, 200, 300, 400].map(|now| machine.rules.proficiency_cost(now));
    assert_eq!(costs, [1, 2, 2, 3, 6, 11, 35, 105]);
    let costs = [0, 175, 350, 410].map(|now| machine.rules.proficiency_cost(now));
    assert_eq!(costs, [1, 9, 70, 112]);
}

#[test]
fn things_go_where_they_belong_and_change_places() {
    let mut machine = begin("manage-things");
    let own = |at: usize| Slot { troop: PLAYER, at };
    let there = |machine: &Machine, troop: usize| -> Vec<(usize, i64)> {
        let things = machine.state.campaign.troops[troop].things.iter().enumerate();
        things.filter_map(|(at, thing)| Some((at, (*thing)?.item))).collect()
    };
    let before = there(&machine, 0);
    assert_eq!(before, [(10, 0), (11, 1), (12, 2)]);
    assert_eq!(
        why(machine.move_thing(own(10), own(0))),
        "it needs 9 of strength, and there is only 8"
    );
    assert_eq!(why(machine.move_thing(own(11), own(0))), "it does not belong there");
    assert_eq!(why(machine.move_thing(own(20), own(0))), "there is nothing there");
    assert_eq!(why(machine.move_thing(own(10), own(9999))), "there is no such place");
    assert_eq!(there(&machine, 0), before);
    machine.move_thing(own(11), own(4)).unwrap();
    machine.move_thing(own(12), own(9)).unwrap();
    assert_eq!(there(&machine, 0), [(4, 1), (9, 2), (10, 0)]);
    // The helmet would come to where the bread is.
    assert!(machine.move_thing(own(10), own(4)).is_err());
    machine.move_thing(own(9), own(10)).unwrap_err();
    machine.pass_thing(own(4), 1).unwrap();
    assert_eq!((there(&machine, 0), there(&machine, 1)), (vec![(9, 2), (10, 0)], vec![(10, 1)]));
}

#[test]
fn people_change_places_leave_and_go_over_to_another_party() {
    let mut machine = begin("manage-people");
    let there = |at: usize| Rank { party: 1, prisoners: false, at };
    let own = |at: usize| Rank { party: 0, prisoners: false, at };
    let row = |troop: i64, count: i64| Stack { troop, count, ..Stack::default() };
    machine.state.campaign.parties[0].flags |= LIMITED;
    let begins = machine.state.campaign.parties[0].members.clone();
    machine.state.campaign.parties[1].members =
        vec![row(3, 1), Stack { troop: 2, count: 10, wounded: 4, experience: 100 }];
    let stacks = |machine: &Machine, party: usize| -> Vec<[i64; 4]> {
        let members = &machine.state.campaign.parties[party].members;
        members.iter().map(|s| [s.troop, s.count, s.wounded, s.experience]).collect()
    };
    // The wounded go first, and what the stack has learned stays with it.
    assert_eq!(machine.exchange(there(1), 0, 6), Ok(6));
    assert_eq!(stacks(&machine, 1), [[3, 1, 0, 0], [2, 4, 0, 100]]);
    let last = begins.len();
    assert_eq!(stacks(&machine, 0)[last], [2, 6, 4, 0]);
    // There is room for twelve. Whoever leads the other party stays.
    machine.state.campaign.parties[1].members[1].count = 40;
    assert_eq!(machine.exchange(there(1), 0, 40), Ok(5));
    assert_eq!(why(machine.exchange(there(1), 0, 1)), "there is no room for them");
    assert_eq!(why(machine.exchange(there(0), 0, 1)), "whoever leads the party stays");
    // Heroes stay, and the player at the head, whom nobody passes.
    for done in [machine.exchange(own(0), 1, 1), machine.dismiss(own(0), 1)] {
        assert_eq!(why(done), "heroes do not leave like that");
    }
    assert_eq!(machine.move_rank(own(last), -9), Ok(1));
    // What a stack has learned is gone with the last of them.
    machine.state.campaign.parties[0].members[1].experience = 70;
    assert_eq!(machine.dismiss(own(1), 99), Ok(11));
    assert_eq!(machine.state.campaign.parties[0].members, begins);
}

#[test]
fn everything_can_be_done_by_its_name() {
    let mut machine = begin("manage-names");
    assert_eq!(machine.manage("raise_attribute", &[PLAYER, 0]), Ok(9));
    assert_eq!(machine.manage("move_thing", &[PLAYER, 10, PLAYER, 0]), Ok(0));
    assert_eq!(
        why(machine.manage("move_thing", &[PLAYER, 10])),
        "move_thing takes troop, place, to_troop, to_place, and there are 2 numbers"
    );
    assert!(why(machine.manage("raise_skil", &[0, 0])).contains("raise_skill"));
    assert!(machine.manage("move_thing", &[-1, -1, i64::MAX, i64::MIN]).is_err());
}
