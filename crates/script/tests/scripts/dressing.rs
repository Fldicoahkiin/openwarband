//! Who puts on the best that he has, and when: by the rules of the original, which are the same in WSE2 1.1.5.9.

use crate::{
    agents::rules_with,
    campaign::open,
    shown::{call, menus},
    support::Module,
};
use openwarband_mission::Mission;
use openwarband_script::{Machine, Making, Thing};

const PLAYER: i64 = 0;
const COMPANION: i64 = 1;
const MERCHANT: i64 = 2;
const SOLDIER: i64 = 3;

const HERO: i64 = 0x10;
const IS_MERCHANT: i64 = 0x1000;

const SWORD: i64 = 0;
const CAP: i64 = 1;
const HELMET: i64 = 2;

/// Places for what is worn on the head, and the first two of the baggage.
const HEAD: usize = 4;
const BAGGAGE: [usize; 2] = [10, 11];

/// A sword, a cap that is cheap, and a helmet that is dear.
fn items() -> String {
    let item = |name: &str, kind: i64, value: i64| {
        format!(
            " itm_{name} {name} {name}s 1  {name} 0  {kind} 0 {value} 0 1.0 100 0 0 0 0 0 0 0 0 0 0 0\n 0\n0\n\n"
        )
    };
    let all = [item("sword", 2, 100), item("cap", 12, 10), item("helmet", 12, 500)];
    format!("itemsfile version 3\n{}\n{}", all.len(), all.concat())
}

fn module() -> Module {
    let troop = |name: &str, flags: i64| {
        let things = "-1 0 ".repeat(64);
        format!(
            "trp_{name} {name} {name}s 0 {flags} 0 0 1 0 0\n  {things}\n  8 6 5 4 10\n 0 0 0 0 0 0 0\n0 0 0 0 0 0 \n  0 0 0 0 0 0 0 0 \n\n"
        )
    };
    let troops = [
        troop("player", HERO),
        troop("companion", HERO),
        troop("merchant", HERO | IS_MERCHANT),
        troop("soldier", 0),
    ];
    Module::default().file("item_kinds1.txt", |_| items()).file("troops.txt", move |_| {
        format!("troopsfile version 2\n{} \n{}", troops.len(), troops.concat())
    })
}

/// Everybody wears the cap, and has the helmet and the sword in his baggage.
fn pack(machine: &mut Machine) {
    for troop in &mut machine.state.campaign.troops {
        let thing = |item: i64| Some(Thing { item, modifier: 0, amount: 0 });
        troop.things.fill(None);
        troop.things.resize(64, None);
        troop.things[HEAD] = thing(CAP);
        troop.things[BAGGAGE[0]] = thing(HELMET);
        troop.things[BAGGAGE[1]] = thing(SWORD);
    }
}

/// What somebody has in his first hand and on his head.
fn at_hand(machine: &Machine, troop: i64) -> [Option<i64>; 2] {
    let things = &machine.state.campaign.troops[troop as usize].things;
    [0, HEAD].map(|at| Some(things[at]?.item))
}

const PACKED: [Option<i64>; 2] = [None, Some(CAP)];
const DRESSED: [Option<i64>; 2] = [Some(SWORD), Some(HELMET)];

#[test]
fn the_player_dresses_when_he_has_made_his_character() {
    let module = module().script("leave", "change_screen_return");
    let module = menus(module, &[("start", "Who was he?", "", &[("A smith.", "", "leave")])]);
    let (mut machine, _) = open("dress-made", module);
    machine.begin();
    pack(&mut machine);
    assert!(machine.choose(0));
    assert_eq!(machine.state.campaign.shown.making, Making::Character);
    assert_eq!(at_hand(&machine, PLAYER), PACKED);
    machine.character_is_made();
    assert_eq!([PLAYER, COMPANION].map(|troop| at_hand(&machine, troop)), [DRESSED, PACKED]);
}

#[test]
fn soldiers_dress_when_a_saved_game_has_been_loaded_and_heroes_do_not() {
    let (mut machine, _) = open("dress-loaded", module());
    pack(&mut machine);
    let file = machine.save();
    machine.load(&file).unwrap();
    assert_eq!(
        [PLAYER, COMPANION, MERCHANT, SOLDIER].map(|troop| at_hand(&machine, troop)),
        [PACKED, PACKED, PACKED, DRESSED]
    );
}

#[test]
fn whoever_a_computer_leads_dresses_when_he_comes_into_a_scene() {
    let everybody = [PLAYER, COMPANION, MERCHANT, SOLDIER];
    let spawns: String = everybody.map(|troop| format!("spawn_agent trp_{troop}\n")).concat();
    let module = module().script("go", &format!("set_spawn_position pos1\n{spawns}"));
    let (mut machine, _) = open("dress-scene", module);
    pack(&mut machine);
    // Whoever has nothing on comes with nothing on.
    for troop in [PLAYER, MERCHANT] {
        machine.state.campaign.troops[troop as usize].things[HEAD] = None;
    }
    machine.mission = Some(Box::new(Mission::new(rules_with(&items()), 0, 0)));
    call(&mut machine, "go");
    let bare = [None; 2];
    assert_eq!(everybody.map(|troop| at_hand(&machine, troop)), [bare, DRESSED, bare, DRESSED]);
    let agents = &machine.mission.as_ref().unwrap().agents;
    let has = |agent: usize| {
        [0, HEAD].map(|at| agents.gear[agent].items[at].map(|item| i64::from(item.kind)))
    };
    // The soldier picks one of two things for his head.
    assert_eq!([0, 1, 2].map(has), [bare, DRESSED, bare]);
    assert_eq!(has(3)[0], Some(SWORD));
}
