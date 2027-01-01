//! Who puts on the best that he has, and when, and what people in a scene have on them after the player has looked at
//! his things: by the rules of the original, which are the same in WSE2 1.1.5.9.

use crate::{
    agents::rules_with,
    campaign::open,
    shown::{call, menus},
    support::Module,
};
use openwarband_mission::{Frame, Gear, Item, Level, Mission};
use openwarband_script::{AT_HAND, GoodsKind, Machine, Making, Slot, Stage, Talk, Thing};

const PLAYER: i64 = 0;
const COMPANION: i64 = 1;
const MERCHANT: i64 = 2;
const SOLDIER: i64 = 3;

const HERO: i64 = 0x10;
const IS_MERCHANT: i64 = 0x1000;
/// `tf_guarantee_helmet`.
const SURE_HELMET: i64 = 0x40_0000;

const SWORD: i64 = 0;
const CAP: i64 = 1;
const HELMET: i64 = 2;
const SHIELD: i64 = 3;
const BOW: i64 = 4;
const ARROWS: i64 = 5;

/// Places for what is worn on the head, and the first two of the baggage.
const HEAD: usize = 4;
const BAGGAGE: [usize; 2] = [10, 11];

/// A sword, a cap that is cheap, a helmet that is dear, a shield that takes 90, and a bow with 30 arrows.
fn items() -> String {
    let item = |name: &str, kind: i64, value: i64, takes: i64, ammo: i64| {
        format!(
            " itm_{name} {name} {name}s 1  {name} 0  {kind} 0 {value} 0 1.0 100 0 0 0 0 {takes} 0 0 0 {ammo} 0 0\n 0\n0\n\n"
        )
    };
    let all = [
        item("sword", 2, 100, 0, 0),
        item("cap", 12, 10, 0, 0),
        item("helmet", 12, 500, 0, 0),
        item("shield", 7, 100, 90, 0),
        item("bow", 8, 100, 0, 0),
        item("arrows", 5, 100, 0, 30),
    ];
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
        troop("soldier", SURE_HELMET),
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
    let [player, companion, merchant, soldier] = everybody.map(|troop| at_hand(&machine, troop));
    assert_eq!([player, companion, merchant], [bare, DRESSED, bare]);
    // The soldier draws one of two helmets.
    assert!(soldier == DRESSED || soldier == [Some(SWORD), Some(CAP)], "{soldier:?}");
    let agents = &machine.mission.as_ref().unwrap().agents;
    let has = |agent: usize| {
        [0, HEAD].map(|at| agents.gear[agent].items[at].map(|item| i64::from(item.kind)))
    };
    assert_eq!([0, 1, 2, 3].map(has), [bare, DRESSED, bare, soldier]);
}

#[test]
fn soldiers_with_the_same_number_take_the_same_and_the_last_one_leaves_it_in_his_troop() {
    // With 9 the helmet draws 0.003. With 4 it draws 0.862, and for one of two things that is too much.
    let module = module()
        .script("go", "modify_visitors_at_site 0\nset_visitor 0 trp_3 9\nset_visitor 1 trp_3 9\nset_visitor 2 trp_3 4\nset_jump_mission 0\njump_to_scene 0")
        .file("mission_templates.txt", |_| {
            let record = "0 4112 0 0 1 0  \n";
            format!("missionsfile version 1\n 1\nmst_one one 0  -1\nOne \n\n3 {}0\n\n\n", record.repeat(3))
        });
    let (mut machine, _) = open("dress-number", module);
    pack(&mut machine);
    call(&mut machine, "go");
    let stage = Stage { entries: [(0, Frame::default())].into(), ..Stage::default() };
    machine.begin_mission(rules_with(&items()), &stage).unwrap();
    let agents = &machine.mission.as_ref().unwrap().agents;
    let heads = [0, 1, 2].map(|agent| i64::from(agents.gear[agent].items[HEAD].unwrap().kind));
    assert_eq!(heads, [HELMET, HELMET, CAP]);
    assert_eq!(at_hand(&machine, SOLDIER), [Some(SWORD), Some(CAP)]);
}

/// `mtf_arena_fight`, `mtf_battle_mode` and `mtf_synch_inventory`.
const ARENA: i64 = 1;
const BATTLE: i64 = 2;
const SYNCH: i64 = 0x1_0000;

/// The player in a scene with these things at hand. `chooses` is what the record of the mission says: the places whose
/// things it leaves out, and what there is instead.
fn in_scene(name: &str, flags: i64, chooses: &str, at_hand: &[(usize, i64)]) -> Machine {
    let record = format!("0 4112 {chooses} ");
    let module = module()
        .script("go", "modify_visitors_at_site 0\nset_visitor 0 trp_0\nset_visitors 1 trp_1 2\nset_visitor 2 trp_2\nset_jump_mission 0\njump_to_scene 0")
        .file("mission_templates.txt", move |_| {
            format!(
                "missionsfile version 1\n 1\nmst_one one {flags}  -1\nOne \n\n3 {record} \n1 4112 0 0 2 0  \n1 4112 0 0 2 0  \n0\n\n\n"
            )
        });
    let (mut machine, _) = open(name, module);
    for (at, item) in at_hand {
        put(&mut machine, PLAYER, *at, Some(*item));
    }
    call(&mut machine, "go");
    let entries = [0, 1].map(|n| (n, Frame::default()));
    let stage = Stage { entries: entries.into(), ..Stage::default() };
    machine.begin_mission(rules_with(&items()), &stage).unwrap();
    machine
}

fn put(machine: &mut Machine, troop: i64, at: usize, item: Option<i64>) {
    let things = &mut machine.state.campaign.troops[troop as usize].things;
    things.resize(things.len().max(at + 1), None);
    things[at] = item.map(|item| Thing { item, modifier: 0, amount: 0 });
}

/// What the player has at hand, by its places.
fn places(machine: &Machine) -> Vec<(usize, i64)> {
    let things = machine.state.campaign.troops[0].things.iter().take(AT_HAND).enumerate();
    things.filter_map(|(at, thing)| Some((at, thing.as_ref()?.item))).collect()
}

fn gear(machine: &Machine, agent: usize) -> &Gear {
    &machine.mission.as_ref().unwrap().agents.gear[agent]
}

fn on_him(machine: &Machine, agent: usize) -> Vec<(usize, i64)> {
    let items = gear(machine, agent).items.iter().enumerate();
    items.filter_map(|(at, item)| Some((at, item.as_ref()?.kind.into()))).collect()
}

fn on_him_mut(machine: &mut Machine, at: usize) -> &mut Option<Item> {
    &mut machine.mission.as_mut().unwrap().agents.gear[0].items[at]
}

/// Lets the mission come to its end.
fn end(machine: &mut Machine) {
    machine.call("finish_mission", &[crate::handed(0)]).unwrap();
    assert!((0..200).any(|_| !machine.go_on(&Level)) && machine.mission.is_none());
}

#[test]
fn what_the_player_puts_on_in_a_scene_is_on_him_at_once_and_his_hands_are_empty() {
    let mut machine = in_scene("dress-town", 0, "0 16 1 0", &[(0, SWORD), (HEAD, CAP)]);
    put(&mut machine, PLAYER, BAGGAGE[0], Some(HELMET));
    machine.mission.as_mut().unwrap().hold(0, Some(0));
    // Nobody has asked for what is left of his things.
    *on_him_mut(&mut machine, 0) = None;
    machine.open_goods(GoodsKind::Own, 0).unwrap();
    assert_eq!(places(&machine), [(0, SWORD), (HEAD, CAP)]);
    let own = |at: usize| Slot { troop: PLAYER, at };
    machine.move_thing(own(BAGGAGE[0]), own(HEAD)).unwrap();
    assert_eq!(on_him(&machine, 0), [(HEAD, CAP)]);
    machine.close_dealing(false).unwrap();
    assert_eq!(on_him(&machine, 0), [(0, SWORD), (HEAD, HELMET)]);
    assert_eq!(gear(&machine, 0).held, [None; 2]);
}

#[test]
fn in_a_battle_and_in_the_arena_the_first_weapon_and_the_first_shield_are_in_his_hands_again() {
    let at_hand = [(0, ARROWS), (1, SHIELD), (2, SWORD), (3, BOW)];
    for (name, flags, held) in [
        ("dress-battle", BATTLE, [Some(2), Some(1)]),
        ("dress-arena", ARENA, [Some(2), Some(1)]),
        ("dress-street", 0, [None; 2]),
    ] {
        let mut machine = in_scene(name, flags, "0 16 1 0", &at_hand);
        machine.mission.as_mut().unwrap().hold(0, Some(3));
        machine.open_goods(GoodsKind::Own, 0).unwrap();
        machine.close_dealing(false).unwrap();
        assert_eq!(gear(&machine, 0).held, held, "{name}");
    }
}

#[test]
fn his_places_take_the_arrows_and_the_shield_that_he_has_left_until_the_scene_is_over() {
    let at_hand = [(0, SWORD), (1, SHIELD), (2, ARROWS), (3, ARROWS)];
    let left = |machine: &Machine| {
        let things = &machine.state.campaign.troops[0].things;
        [1, 2, 3].map(|at| machine.numbers(things[at].unwrap()).left)
    };
    for (name, flags, seen) in
        [("dress-left", BATTLE | SYNCH, [12, 7, 0]), ("dress-whole", BATTLE, [90, 30, 30])]
    {
        let mut machine = in_scene(name, flags, "0 16 1 0", &at_hand);
        on_him_mut(&mut machine, 1).as_mut().unwrap().hit_points = 12;
        on_him_mut(&mut machine, 2).as_mut().unwrap().ammo = 7;
        on_him_mut(&mut machine, 3).as_mut().unwrap().ammo = 0;
        machine.open_goods(GoodsKind::Own, 0).unwrap();
        assert_eq!(left(&machine), seen, "{name}");
        machine.close_dealing(false).unwrap();
        let has = gear(&machine, 0).items;
        let has = [has[1].unwrap().hit_points, has[2].unwrap().ammo, has[3].unwrap().ammo];
        assert_eq!(has.map(i64::from), seen, "{name}");
        end(&mut machine);
        assert_eq!(left(&machine), [90, 30, 30], "{name}");
    }
}

#[test]
fn what_he_has_dropped_and_picked_up_is_in_his_places_until_the_scene_is_over() {
    let at_hand = [(0, SWORD), (1, SHIELD), (2, ARROWS)];
    let mut machine = in_scene("dress-swaps", BATTLE | SYNCH, "0 16 1 0", &at_hand);
    // The sword lies somewhere, and the arrows are where the sword was. He has found a bow.
    let arrows = on_him_mut(&mut machine, 2).take();
    *on_him_mut(&mut machine, 0) = arrows;
    *on_him_mut(&mut machine, 3) = Some(Item { kind: BOW as u32, ..Item::default() });
    machine.open_goods(GoodsKind::Own, 0).unwrap();
    assert_eq!(places(&machine), [(0, ARROWS), (1, SHIELD), (3, BOW)]);
    machine.close_dealing(false).unwrap();
    assert_eq!(on_him(&machine, 0), [(0, ARROWS), (1, SHIELD), (3, BOW)]);
    end(&mut machine);
    // The place of the sword is taken, so that it lies in the baggage.
    assert_eq!(places(&machine), [(0, ARROWS), (1, SHIELD)]);
    assert_eq!(machine.state.campaign.troops[0].things[BAGGAGE[0]].unwrap().item, SWORD);
}

#[test]
fn a_game_that_was_saved_in_a_scene_goes_on_with_everything_that_he_had() {
    let at_hand = [(0, SWORD), (2, ARROWS)];
    let mut machine = in_scene("dress-saved", BATTLE | SYNCH, "0 16 1 0", &at_hand);
    *on_him_mut(&mut machine, 0) = None;
    on_him_mut(&mut machine, 2).as_mut().unwrap().ammo = 7;
    machine.open_goods(GoodsKind::Own, 0).unwrap();
    machine.close_dealing(false).unwrap();
    assert_eq!(places(&machine), [(2, ARROWS)]);
    let file = machine.save();
    machine.mission = None;
    machine.load(&file).unwrap();
    assert_eq!(places(&machine), [(0, SWORD), (2, ARROWS)]);
    let arrows = machine.state.campaign.troops[0].things[2].unwrap();
    assert_eq!(machine.numbers(arrows).left, 30);
}

#[test]
fn what_the_mission_has_chosen_for_him_stays() {
    // It leaves out what is on his head, and has a helmet for that.
    let mut machine = in_scene("dress-chosen", SYNCH, "16 16 1 1 2", &[(0, SWORD), (HEAD, CAP)]);
    assert_eq!(on_him(&machine, 0), [(0, SWORD), (HEAD, HELMET)]);
    machine.open_goods(GoodsKind::Own, 0).unwrap();
    assert_eq!(places(&machine), [(0, SWORD), (HEAD, CAP)]);
    machine.close_dealing(false).unwrap();
    assert_eq!(on_him(&machine, 0), [(0, SWORD), (HEAD, HELMET)]);
    end(&mut machine);
    assert_eq!(places(&machine), [(0, SWORD), (HEAD, CAP)]);
}

#[test]
fn everybody_of_a_troop_changes_whose_equipment_is_looked_at_in_a_talk() {
    let changes = |talks: bool| {
        let mut machine = in_scene("dress-talk", 0, "0 16 1 0", &[(HEAD, CAP)]);
        assert_eq!(
            [0, 1, 2].map(|agent| on_him(&machine, agent)),
            [vec![(4, CAP)], vec![], vec![]]
        );
        put(&mut machine, PLAYER, BAGGAGE[0], Some(HELMET));
        machine.state.campaign.shown.talk = talks.then(Talk::default);
        machine.open_goods(GoodsKind::Companion, COMPANION).unwrap();
        machine.pass_thing(Slot { troop: PLAYER, at: BAGGAGE[0] }, COMPANION).unwrap();
        machine.close_dealing(false).unwrap();
        [1, 2].map(|agent| on_him(&machine, agent))
    };
    assert_eq!(changes(true), [vec![(HEAD, HELMET)], vec![(HEAD, HELMET)]]);
    assert_eq!(changes(false), [vec![], vec![]]);
}
