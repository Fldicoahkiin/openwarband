//! Who puts on the best that he has, and when, and what people in a scene have on them after the player has looked at
//! his things: by the rules of the original, which are the same in WSE2 1.1.5.9.

use crate::{
    agents::rules_with,
    campaign::open,
    shown::{call, menus},
    support::Module,
};
use glam::{Vec2, Vec3};
use openwarband_mission::{Actions, Frame, Gear, Item, Level, Mission, Rulebook, Way};
use openwarband_script::{
    AT_HAND, Event, GoodsKind, Machine, Making, Slot, Stack, Stage, Talk, Thing,
};
use std::sync::Arc;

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
const HORSE: i64 = 6;
const AXES: i64 = 7;
const BULLETS: i64 = 8;
const PRIZE_HORSE: i64 = 9;
/// `itp_remove_item_on_use` and `itp_unique`.
const GONE_WITH_USE: i64 = 0x4_0000_0000;
const UNIQUE: i64 = 0x1000;

/// Places for what is worn on the head, and the first two of the baggage.
const HEAD: usize = 4;
const BAGGAGE: [usize; 2] = [10, 11];

/// A sword, a cap that is cheap, a helmet that is dear, a shield that takes 90, a bow with 30 arrows, a horse, axes to
/// throw that nobody gets back, bullets, and a horse that there is only once.
fn items() -> String {
    let item = |name: &str, kind: i64, value: i64, takes: i64, ammo: i64| {
        // What is thrown goes like a javelin.
        let throws = if kind & 0xff == 10 { 0x4_0000 } else { 0 };
        format!(
            " itm_{name} {name} {name}s 1  {name} 0  {kind} {throws} {value} 0 1.0 100 0 0 0 0 {takes} 0 0 0 {ammo} 0 0\n 0\n0\n\n"
        )
    };
    let all = [
        item("sword", 2, 100, 0, 0),
        item("cap", 12, 10, 0, 0),
        item("helmet", 12, 500, 0, 0),
        item("shield", 7, 100, 90, 0),
        item("bow", 8, 100, 0, 0),
        item("arrows", 5, 100, 0, 30),
        item("horse", 1, 100, 0, 0),
        item("axes", 10 | GONE_WITH_USE, 100, 0, 4),
        item("bullets", 18, 100, 0, 12),
        item("prize_horse", 1 | UNIQUE, 900, 0, 0),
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
    again(&mut machine);
    machine
}

/// Lets the mission begin, once more if it was there before.
fn again(machine: &mut Machine) {
    call(machine, "go");
    let entries = [0, 1].map(|n| (n, Frame::upright(Vec3::Y * n as f32 * 50.0, 0.0)));
    let bounds = [Vec2::splat(-100.0), Vec2::splat(100.0)];
    let stage = Stage { entries: entries.into(), bounds, ..Stage::default() };
    machine.begin_mission(throwing_rules(), &stage).unwrap();
}

/// The rules of the other tests, with the movements for what is thrown.
fn throwing_rules() -> Arc<Rulebook> {
    let action = |name: &str, flags: u32| {
        format!(" {name} 0 {flags}  1\n  0.5 clip 0 30 0 0 0.0 0.0 0.0 0.0 \n")
    };
    let text = format!(
        "2\n{}{}",
        action("ready_javelin", 0x0420_000a),
        action("release_javelin", 0x0220_000a)
    );
    let actions = openwarband_module::read("actions.txt", text.into()).unwrap();
    let mut kinds = rules_with(&items()).items.clone();
    kinds.iter_mut().for_each(|kind| kind.speed = 100);
    Arc::new(Rulebook::new(Actions::new(&actions).unwrap(), kinds))
}

/// Gives somebody in the scene a thing into one of his places.
fn give(machine: &mut Machine, agent: usize, at: usize, item: i64) {
    let mission = machine.mission.as_mut().unwrap();
    let item = Item::new(&mission.rules.items, item as u32, 0);
    mission.agents.gear[agent].items[at] = Some(item);
}

fn row(troop: i64, count: i64) -> Stack {
    Stack { troop, count, ..Stack::default() }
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

fn own(at: usize) -> Slot {
    Slot { troop: PLAYER, at }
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
fn whatever_he_does_with_his_things_in_such_a_mission_is_undone_when_it_is_over() {
    let at_hand = [(0, SWORD), (1, SHIELD), (2, ARROWS)];
    let mut machine = in_scene("dress-swaps", BATTLE | SYNCH, "0 16 1 0", &at_hand);
    put(&mut machine, PLAYER, BAGGAGE[1], None);
    // The sword lies somewhere, and the arrows are where the sword was. He has found a bow.
    let arrows = on_him_mut(&mut machine, 2).take();
    *on_him_mut(&mut machine, 0) = arrows;
    *on_him_mut(&mut machine, 3) = Some(Item { kind: BOW as u32, ..Item::default() });
    machine.open_goods(GoodsKind::Own, 0).unwrap();
    assert_eq!(places(&machine), [(0, ARROWS), (1, SHIELD), (3, BOW)]);
    // He throws the shield away for good.
    machine.move_thing(own(1), Slot { troop: COMPANION, at: BAGGAGE[0] }).unwrap();
    machine.close_dealing(true).unwrap();
    machine.close_dealing(true).unwrap();
    assert_eq!(on_him(&machine, 0), [(0, ARROWS), (3, BOW)]);
    end(&mut machine);
    assert_eq!(places(&machine), [(0, SWORD), (1, SHIELD), (2, ARROWS)]);
    assert!(machine.state.campaign.troops[0].things[AT_HAND..].iter().all(Option::is_none));
}

#[test]
fn elsewhere_he_keeps_what_he_does_with_his_things() {
    let mut machine = in_scene("dress-keeps", BATTLE, "0 16 1 0", &[(0, SWORD)]);
    machine.open_goods(GoodsKind::Own, 0).unwrap();
    machine.move_thing(own(0), own(BAGGAGE[0])).unwrap();
    machine.close_dealing(false).unwrap();
    end(&mut machine);
    assert_eq!(places(&machine), []);
}

/// Somebody throws so many of the axes that he has.
fn throw(machine: &mut Machine, agent: usize, count: usize) {
    machine.mission.as_mut().unwrap().agents.minds[agent].steered = true;
    for _ in 0..count {
        let agents = &machine.mission.as_ref().unwrap().agents;
        let is_axes = |own: &Option<Item>| own.is_some_and(|own| i64::from(own.kind) == AXES);
        let place = agents.gear[agent].items.iter().position(is_axes);
        machine.mission.as_mut().unwrap().hold(agent, place);
        // He draws until he can let go, and then does.
        for wants in [Some(Way::Thrust), None] {
            machine.mission.as_mut().unwrap().agents.controls[agent].attack = wants;
            (0..60).for_each(|_| _ = machine.go_on(&Level));
        }
    }
}

fn axes(machine: &Machine, troop: i64) -> Option<i64> {
    let mut things = machine.state.campaign.troops[troop as usize].things.iter().flatten();
    Some(machine.numbers(*things.find(|own| own.item == AXES)?).left)
}

#[test]
fn what_is_thrown_for_good_is_missing_when_the_mission_is_over() {
    for (name, flags) in [("dress-throws", BATTLE | SYNCH), ("dress-throws-here", BATTLE)] {
        let mut machine = in_scene(name, flags, "0 0 1 0", &[(0, AXES), (1, ARROWS)]);
        let party = &mut machine.state.campaign.parties[0];
        party.members = [PLAYER, COMPANION].map(|troop| row(troop, 1)).to_vec();
        for agent in [1, 3] {
            give(&mut machine, agent, 0, AXES);
        }
        put(&mut machine, COMPANION, 0, Some(AXES));
        throw(&mut machine, 0, 1);
        throw(&mut machine, 1, 1);
        // Nobody of that troop goes along, and he has them all again.
        let stranger = machine.mission.as_ref().unwrap().agents.origins[3].troop;
        assert_eq!(stranger, COMPANION);
        assert_eq!(axes(&machine, COMPANION), Some(3), "{name}");
        on_him_mut(&mut machine, 1).as_mut().unwrap().ammo = 5;
        end(&mut machine);
        // The player misses one of them, and has all of his arrows. Others get everything back.
        assert_eq!([PLAYER, COMPANION].map(|troop| axes(&machine, troop)), [Some(3), Some(4)]);
        let arrows = machine.state.campaign.troops[0].things[1].unwrap();
        assert_eq!(machine.numbers(arrows).left, 30, "{name}");
        // He comes to the next one with three, and then there are none.
        again(&mut machine);
        assert_eq!(gear(&machine, 0).items[0].unwrap().ammo, 3);
        throw(&mut machine, 0, 3);
        end(&mut machine);
        assert_eq!(places(&machine), [(1, ARROWS)], "{name}");
    }
}

#[test]
fn everybody_has_his_ammunition_again_but_for_the_bullets_of_the_player() {
    let at_hand = [(0, BULLETS), (1, ARROWS), (2, SHIELD)];
    let mut machine = in_scene("dress-refills", 0, "0 0 1 0", &at_hand);
    for troop in [PLAYER, COMPANION, SOLDIER] {
        let things = &mut machine.state.campaign.troops[troop as usize].things;
        things.resize(64, None);
        for (at, item) in [(0, BULLETS), (1, ARROWS), (40, SHIELD)] {
            things[at] = Some(Thing { item, modifier: 0, amount: 2 });
        }
    }
    end(&mut machine);
    let left = |troop: i64| {
        let things = &machine.state.campaign.troops[troop as usize].things;
        [0, 1, 40].map(|at| machine.numbers(things[at].unwrap()).left)
    };
    assert_eq!([PLAYER, COMPANION, SOLDIER].map(left), [[2, 30, 90], [12, 30, 90], [12, 30, 90]]);
}

/// What somebody is told, and in which color.
type Heard = Option<(String, u32)>;

/// What happens to the thing in a place of the player, and what he hears, in so many missions in which something is
/// done.
fn suffers(
    machine: &mut Machine,
    (at, thing): (usize, Thing),
    does: impl Fn(&mut Machine),
) -> Vec<(Option<i64>, Heard)> {
    let mut all = vec![];
    for seed in 1..=400u64 {
        put(machine, PLAYER, at, Some(thing.item));
        machine.state.campaign.troops[0].things[at] = Some(thing);
        machine.state.random = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        again(machine);
        does(machine);
        assert!(machine.go_on(&Level) && machine.go_on(&Level));
        end(machine);
        let mut heard = machine.take_events().into_iter().filter_map(|event| match event {
            Event::Message { text, color, .. } => Some((text, color?)),
            _ => None,
        });
        let heard = heard.next_back();
        let has = machine.state.campaign.troops[0].things[at].map(|own| own.modifier);
        all.push((has, heard));
    }
    all
}

#[test]
fn a_horse_that_dies_under_the_player_may_be_lame_or_lost() {
    const LAME: i64 = 30;
    const SWAYBACKED: i64 = 31;
    let dies = |machine: &mut Machine| {
        let mission = machine.mission.as_mut().unwrap();
        let horse = mission.agents.riding[0].horse.unwrap();
        mission.hurt(horse, 1000.0, false);
    };
    let happens =
        |name: &str, flags: i64, item: i64, modifier: i64, dies: &dyn Fn(&mut Machine)| {
            let mut machine = in_scene(name, flags, "0 0 1 0", &[(8, HORSE)]);
            end(&mut machine);
            let all = suffers(&mut machine, (8, Thing { item, modifier, amount: 0 }), dies);
            let changed: Vec<_> =
                all.iter().filter(|own| **own != (Some(modifier), None)).collect();
            // One of five, give or take chance.
            let share = changed.len() as f64 / all.len() as f64;
            assert!(changed.is_empty() || (0.14..0.26).contains(&share), "{name}: {share}");
            assert!(changed.windows(2).all(|own| own[0] == own[1]), "{name}: {changed:?}");
            changed.first().map(|own| (*own).clone())
        };
    let told =
        |has: Option<i64>, text: &str, color: u32| Some((has, Some((text.to_owned(), color))));
    let lame = told(Some(LAME), "Horse crippled...", 0xee_bbbb);
    assert_eq!(happens("horse-lame", BATTLE | SYNCH, HORSE, 0, &dies), lame);
    assert_eq!(happens("horse-lame-here", BATTLE, HORSE, 0, &dies), lame);
    let lost = told(None, "Horse fell dead...", 0xdd_6655);
    assert_eq!(happens("horse-lost", BATTLE | SYNCH, HORSE, LAME, &dies), lost);
    assert_eq!(happens("horse-weak", BATTLE | SYNCH, HORSE, SWAYBACKED, &dies), lost);
    // Nothing is kept there, so that it is only said.
    let said = told(Some(LAME), "Horse fell dead...", 0xdd_6655);
    assert_eq!(happens("horse-said", BATTLE, HORSE, LAME, &dies), said);
    assert_eq!(happens("horse-unique", BATTLE | SYNCH, PRIZE_HORSE, 0, &dies), None);
    assert_eq!(happens("horse-street", SYNCH, HORSE, 0, &dies), None);
    // It dies without him.
    let alone = |machine: &mut Machine| {
        let mission = machine.mission.as_mut().unwrap();
        let horse = mission.agents.riding[0].horse.unwrap();
        mission.agents.mount(0, None);
        assert!(machine.go_on(&Level));
        machine.mission.as_mut().unwrap().hurt(horse, 1000.0, false);
    };
    assert_eq!(happens("horse-alone", BATTLE | SYNCH, HORSE, 0, &alone), None);
}

#[test]
fn the_player_may_hear_what_became_of_his_shield_and_has_it_again() {
    for (modifier, text) in [
        (1, "Shield broken."),
        (5, "Shield cracked."),
        (0, "Shield deformed."),
        (25, "Shield deformed."),
    ] {
        let mut machine = in_scene("shield-breaks", BATTLE | SYNCH, "0 0 1 0", &[(1, SHIELD)]);
        end(&mut machine);
        let shield = Thing { item: SHIELD, modifier, amount: 0 };
        let all = suffers(&mut machine, (1, shield), |machine| {
            let mission = machine.mission.as_mut().unwrap();
            mission.hold(0, Some(1));
            mission.wear_shield(0, 1000.0);
            assert!(mission.agents.gear[0].items[1].is_none());
        });
        assert!(all.iter().all(|(has, _)| *has == Some(modifier)));
        let heard: Vec<_> = all.iter().filter_map(|(_, heard)| heard.as_ref()).collect();
        assert!((0.14..0.26).contains(&(heard.len() as f64 / all.len() as f64)), "{}", heard.len());
        assert!(
            heard.iter().all(|heard| (heard.0.as_str(), heard.1) == (text, 0xdd_bbbb)),
            "{modifier}: {heard:?}"
        );
    }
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
    // While it goes on, that is in his places as well.
    machine.open_goods(GoodsKind::Own, 0).unwrap();
    assert_eq!(places(&machine), [(0, SWORD), (HEAD, HELMET)]);
    machine.close_dealing(false).unwrap();
    assert_eq!(on_him(&machine, 0), [(0, SWORD), (HEAD, HELMET)]);
    end(&mut machine);
    assert_eq!(places(&machine), [(0, SWORD), (HEAD, CAP)]);
}

#[test]
fn everybody_of_a_troop_changes_whose_equipment_is_looked_at_in_a_talk() {
    let changes = |talks: bool| {
        let mut machine = in_scene("dress-talk", 0, "0 16 1 0", &[(HEAD, CAP)]);
        // Another visitor comes between the two of this troop.
        assert_eq!(
            [0, 1, 3].map(|agent| on_him(&machine, agent)),
            [vec![(4, CAP)], vec![], vec![]]
        );
        put(&mut machine, PLAYER, BAGGAGE[0], Some(HELMET));
        machine.state.campaign.shown.talk = talks.then(Talk::default);
        machine.open_goods(GoodsKind::Companion, COMPANION).unwrap();
        machine.pass_thing(Slot { troop: PLAYER, at: BAGGAGE[0] }, COMPANION).unwrap();
        machine.close_dealing(false).unwrap();
        [1, 3].map(|agent| on_him(&machine, agent))
    };
    assert_eq!(changes(true), [vec![(HEAD, HELMET)], vec![(HEAD, HELMET)]]);
    assert_eq!(changes(false), [vec![], vec![]]);
}
