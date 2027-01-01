//! The windows of things and of the party: what goes over in each of them, by the rules of the original, and which
//! screen opens them.

use crate::{
    campaign::open,
    shown::{call, menus},
    support::Module,
};
use openwarband_script::{
    AT_HAND, Asks, Dealing, GoodsKind, Handed, Machine, PeopleKind, Rank, Role, Slot, Stack, Thing,
};

const PLAYER: i64 = 0;
/// The program throws things away into the baggage of this one, and sends people into this party.
const TEMP_TROOP: i64 = 1;
const TEMP_PARTY: usize = 1;
const MERCHANT: i64 = 2;
const COMPANION: i64 = 4;
const SOLDIER: i64 = 5;
const VETERAN: i64 = 6;
const STAYS: i64 = 7;
const LORD: i64 = 8;

const HERO: i64 = 0x10;
const IS_MERCHANT: i64 = 0x1000;
const UNMOVEABLE: i64 = 0x1000_0000;
const LIMITED: i64 = 0x10_0000;

const BREAD: i64 = 1;
const ARROWS: i64 = 2;
const HORSE: i64 = 3;
const SWORD: i64 = 4;
const HELMET: i64 = 5;
const WORTHLESS: i64 = 6;
const PISTOL: i64 = 7;

fn thing(item: i64) -> Thing {
    Thing { item, modifier: 0, amount: 0 }
}

/// A module with people and things of every kind that counts here. Things cost what they are worth, and a menu opens
/// whatever a script wants.
fn module() -> Module {
    let item = |name: &str, flags: i64, value: i64, difficulty: i64, ammo: i64| {
        format!(
            " itm_{name} {name} {name}s 1  {name} 0  {flags} 0 {value} 0 1.0 100 0 0 0 {difficulty} 0 0 0 0 {ammo} 0 0\n 0\n0\n\n"
        )
    };
    let items = [
        item("spear", 4, 5, 0, 0),
        // Goods that are food and have portions, and a quiver.
        item("bread", 0x208_000b, 40, 0, 20),
        item("arrows", 0x200_0005, 60, 0, 30),
        item("horse", 1, 200, 2, 0),
        item("sword", 2, 100, 9, 0),
        item("helmet", 12, 50, 0, 0),
        item("dust", 11, 0, 0, 0),
        item("pistol", 16, 300, 1, 0),
    ];
    let troop = |name: &str, flags: i64, upgrade: i64| {
        format!(
            "trp_{name} {name} {name}s 0 {flags} 0 0 1 {upgrade} 0\n  {}\n  8 6 5 4 10\n 0 0 0 0 0 0 0\n0 0 0 0 0 0 \n  0 0 0 0 0 0 0 0 \n\n",
            "-1 0 ".repeat(64)
        )
    };
    let troops = [
        troop("player", HERO, 0),
        troop("nobody", HERO, 0),
        troop("merchant", HERO, 0),
        troop("other", HERO, 0),
        troop("companion", HERO, 0),
        troop("soldier", 0, 6),
        troop("veteran", 0, 0),
        troop("stays", UNMOVEABLE, 0),
        troop("lord", HERO, 0),
    ];
    let skills = "42\n".to_owned() + &"skl_some Some 2 10 About_it.\n".repeat(42);
    Module::default()
        .file("item_kinds1.txt", |_| {
            format!("itemsfile version 3\n{}\n{}", items.len(), items.concat())
        })
        .file("troops.txt", |_| {
            format!("troopsfile version 2\n{} \n{}", troops.len(), troops.concat())
        })
        .file("skills.txt", |_| skills.clone())
        .script("game_get_item_buy_price_factor", "set_trigger_result 100")
        .script("game_get_item_sell_price_factor", "set_trigger_result 50")
        .script("game_event_buy_item", "val_add $bought 1\nstore_script_param $back 2")
        .script("game_event_sell_item", "val_add $sold 1\nstore_script_param $back 2")
        .script("game_get_party_companion_limit", "set_trigger_result 10")
        .script("game_get_party_prisoner_limit", "set_trigger_result 3")
        .script("game_get_join_cost", "val_add $asked 1\nset_trigger_result 20")
        .script("game_get_prisoner_price", "set_trigger_result 50")
        .script("game_check_prisoner_can_be_sold", "store_script_param :troop 1\nassign :can 1\ntry_begin\neq :troop 6\nassign :can 0\ntry_end\nset_trigger_result :can")
        .script("game_get_upgrade_cost", "set_trigger_result 7")
        .script("game_get_upgrade_xp", "set_trigger_result 100")
}

fn ready(name: &str) -> (Machine, impl Fn(&Machine, &str) -> i64 + use<>) {
    let (mut machine, global) = open(name, module());
    machine.state.campaign.parties[0].flags |= LIMITED;
    machine.state.campaign.parties[0].members = vec![row(PLAYER, 1)];
    (machine, global)
}

fn row(troop: i64, count: i64) -> Stack {
    Stack { troop, count, ..Stack::default() }
}

fn has(machine: &mut Machine, troop: i64, at: usize, thing: Thing) {
    let things = &mut machine.state.campaign.troops[troop as usize].things;
    things.resize(things.len().max(at + 1), None);
    things[at] = Some(thing);
}

/// What a troop has, by its places.
fn things(machine: &Machine, troop: i64) -> Vec<(usize, Thing)> {
    let things = machine.state.campaign.troops[troop as usize].things.iter().enumerate();
    things.filter_map(|(at, thing)| Some((at, (*thing)?))).collect()
}

fn rows(machine: &Machine, party: usize) -> [Vec<[i64; 2]>; 2] {
    let party = &machine.state.campaign.parties[party];
    [&party.members, &party.prisoners].map(|rows| rows.iter().map(|r| [r.troop, r.count]).collect())
}

fn own(at: usize) -> Slot {
    Slot { troop: PLAYER, at }
}

fn why(done: Result<impl std::fmt::Debug, openwarband_words::Words>) -> String {
    done.unwrap_err().en.to_string()
}

fn gold(machine: &Machine, troop: i64) -> i64 {
    machine.state.campaign.troops[troop as usize].gold
}

#[test]
fn only_heroes_are_asked_what_they_can_do_and_modifiers_ask_for_more() {
    let (mut machine, _) = ready("windows-difficulty");
    let hand = |troop: i64| Slot { troop, at: 0 };
    assert_eq!(
        why(machine.may_lie(thing(SWORD), hand(PLAYER))),
        "it needs 9 of strength, and there is only 8"
    );
    assert!(machine.may_lie(thing(SWORD), hand(SOLDIER)).is_ok());
    machine.state.campaign.troops[0].attributes[0] = 9;
    assert!(machine.may_lie(thing(SWORD), hand(PLAYER)).is_ok());
    // A masterwork needs four more, and a heavy one of something that needs nothing still needs nothing.
    let with = |item: i64, modifier: i64| Thing { item, modifier, amount: 0 };
    assert!(why(machine.may_lie(with(SWORD, 17), hand(PLAYER))).starts_with("it needs 13"));
    assert!(machine.may_lie(with(HELMET, 18), Slot { troop: PLAYER, at: 4 }).is_ok());
    // No strength and no skill is for firearms.
    assert!(machine.may_lie(thing(PISTOL), hand(PLAYER)).is_err());
    // A timid horse lets somebody ride who could not otherwise.
    machine.state.campaign.troops[0].skills[24] = 1;
    let saddle = Slot { troop: PLAYER, at: 8 };
    assert!(machine.may_lie(with(HORSE, 0), saddle).is_err());
    assert!(machine.may_lie(with(HORSE, 33), saddle).is_ok());
    assert!(machine.may_lie(with(HORSE, 36), saddle).is_err());
}

#[test]
fn two_quivers_of_a_kind_become_one() {
    let (mut machine, _) = ready("windows-quivers");
    let quiver = |amount: i64| Thing { item: ARROWS, modifier: 0, amount };
    has(&mut machine, PLAYER, 10, quiver(12));
    has(&mut machine, PLAYER, 11, quiver(25));
    // The one that lies there is filled up first.
    machine.move_thing(own(10), own(11)).unwrap();
    assert_eq!(things(&machine, PLAYER), [(10, quiver(7)), (11, quiver(30))]);
    // Into one that is full, nothing goes, and both change places.
    machine.move_thing(own(10), own(11)).unwrap();
    assert_eq!(things(&machine, PLAYER), [(10, quiver(30)), (11, quiver(7))]);
    has(&mut machine, PLAYER, 12, quiver(3));
    machine.move_thing(own(12), own(11)).unwrap();
    assert_eq!(things(&machine, PLAYER), [(10, quiver(30)), (11, quiver(10))]);
    // Another kind of quiver, and portions of food, stay by themselves.
    has(&mut machine, PLAYER, 12, Thing { modifier: 42, ..quiver(3) });
    machine.move_thing(own(12), own(11)).unwrap();
    assert_eq!(things(&machine, PLAYER)[1].1.modifier, 42);
    has(&mut machine, PLAYER, 13, Thing { amount: 5, ..thing(BREAD) });
    has(&mut machine, PLAYER, 14, Thing { amount: 6, ..thing(BREAD) });
    machine.move_thing(own(13), own(14)).unwrap();
    let left = things(&machine, PLAYER);
    assert_eq!([left[3].1.amount, left[4].1.amount], [6, 5]);
}

#[test]
fn what_is_thrown_away_is_lost_when_the_window_closes() {
    let (mut machine, _) = ready("windows-dump");
    has(&mut machine, TEMP_TROOP, 0, thing(SWORD));
    has(&mut machine, TEMP_TROOP, AT_HAND, thing(SWORD));
    has(&mut machine, PLAYER, 10, thing(HELMET));
    machine.open_goods(GoodsKind::Own, 0).unwrap();
    // It is empty at first, and has nine places. What the other one wears is none of the player's.
    assert_eq!(things(&machine, TEMP_TROOP), [(0, thing(SWORD))]);
    assert_eq!(machine.other_places(), 10..19);
    assert!(machine.waits_for_player());
    machine.pass_thing(own(10), TEMP_TROOP).unwrap();
    assert_eq!(things(&machine, TEMP_TROOP)[1], (10, thing(HELMET)));
    assert_eq!(machine.close_dealing(false), Ok(Some(Asks::Lose(1))));
    // The player thinks better of it, and is asked again the next time.
    machine.stay();
    assert!(machine.dealing().is_some());
    assert_eq!(machine.close_dealing(false), Ok(Some(Asks::Lose(1))));
    assert_eq!(machine.close_dealing(true), Ok(None));
    assert!(!machine.waits_for_player());
    assert_eq!(things(&machine, TEMP_TROOP), [(0, thing(SWORD))]);
    assert!(things(&machine, PLAYER).is_empty());
}

#[test]
fn a_horse_with_the_food_becomes_the_second_item_of_the_module() {
    let (mut machine, _) = ready("windows-meat");
    has(&mut machine, PLAYER, 10, thing(HORSE));
    // Only where it is asked about later, and where the player has a place for food at all.
    assert!(machine.move_thing(own(10), own(9)).is_err());
    machine.open_goods(GoodsKind::Companion, COMPANION).unwrap();
    assert!(machine.move_thing(own(10), own(9)).is_err());
    machine.close_dealing(false).unwrap();
    machine.open_goods(GoodsKind::Own, 0).unwrap();
    machine.move_thing(own(10), own(9)).unwrap();
    assert_eq!(machine.close_dealing(false), Ok(Some(Asks::Slaughter(HORSE))));
    assert_eq!(machine.close_dealing(true), Ok(None));
    assert_eq!(things(&machine, PLAYER), [(9, thing(1))]);
    let module = module().file("module.ini", |_| "disable_food_slot = 1\n".into());
    let (mut machine, _) = open("windows-no-food", module);
    has(&mut machine, PLAYER, 10, thing(BREAD));
    assert_eq!(why(machine.move_thing(own(10), own(9))), "it does not belong there");
}

#[test]
fn a_trade_is_paid_for_at_the_end_and_goes_back_for_the_same_price() {
    let (mut machine, global) = ready("windows-trade");
    machine.state.campaign.troops[0].gold = 90;
    machine.state.campaign.troops[MERCHANT as usize].gold = 30;
    has(&mut machine, MERCHANT, 10, thing(ARROWS));
    has(&mut machine, MERCHANT, 11, thing(HELMET));
    has(&mut machine, PLAYER, 10, thing(SWORD));
    has(&mut machine, PLAYER, 11, thing(WORTHLESS));
    machine.open_goods(GoodsKind::Trade, MERCHANT).unwrap();
    let theirs = |at: usize| Slot { troop: MERCHANT, at };
    // Straight into a hand, and into the baggage.
    machine.move_thing(theirs(10), own(1)).unwrap();
    machine.pass_thing(theirs(11), PLAYER).unwrap();
    let owed = |machine: &Machine| match machine.dealing() {
        Some(Dealing::Goods(goods)) => goods.owed(),
        other => panic!("{other:?}"),
    };
    assert_eq!((owed(&machine), gold(&machine, PLAYER)), (110, 90));
    assert_eq!((global(&machine, "$bought"), global(&machine, "$back")), (2, 0));
    assert!(why(machine.close_dealing(false)).starts_with("it costs 110"));
    // The arrows go back for what they have cost, and not for half of it.
    machine.pass_thing(own(1), MERCHANT).unwrap();
    assert_eq!((owed(&machine), global(&machine, "$back")), (50, 1));
    // A sword brings half of its value, and can be had back for that.
    machine.pass_thing(own(10), MERCHANT).unwrap();
    assert_eq!((owed(&machine), machine.owes_nothing()), (0, true));
    assert_eq!(machine.price_over(thing(SWORD), true), Ok((50, true)));
    assert_eq!(why(machine.pass_thing(own(11), MERCHANT)), "it is worth nothing");
    // The merchant has less than he owes, and gives all of it if the player agrees.
    let helmet = things(&machine, PLAYER).iter().find(|(_, own)| own.item == HELMET).unwrap().0;
    machine.pass_thing(own(helmet), MERCHANT).unwrap();
    assert_eq!(owed(&machine), -50);
    let asks = Asks::TakeLess { owes: 50, has: 30 };
    assert_eq!(machine.close_dealing(false), Ok(Some(asks)));
    assert_eq!(machine.close_dealing(true), Ok(None));
    assert_eq!([gold(&machine, PLAYER), gold(&machine, MERCHANT)], [120, 0]);
    assert!(things(&machine, MERCHANT).iter().any(|(_, own)| own.item == SWORD));
}

#[test]
fn goods_that_were_sold_come_back_before_others_of_their_kind() {
    let (mut machine, _) = ready("windows-goods");
    machine.state.campaign.troops[0].gold = 1000;
    let half = Thing { amount: 10, ..thing(BREAD) };
    has(&mut machine, PLAYER, 10, half);
    has(&mut machine, PLAYER, 11, thing(SWORD));
    for (at, own) in [(10, BREAD), (11, BREAD), (12, SWORD)] {
        has(&mut machine, MERCHANT, at, thing(own));
    }
    machine.open_goods(GoodsKind::Trade, MERCHANT).unwrap();
    let theirs = |at: usize| Slot { troop: MERCHANT, at };
    // Half of a loaf is worth half of it.
    assert_eq!(machine.price_over(half, false), Ok((10, false)));
    machine.pass_thing(own(10), MERCHANT).unwrap();
    let refused = why(machine.pass_thing(theirs(10), PLAYER));
    assert_eq!(refused, "the goods that were sold have to be taken back first");
    let sold = things(&machine, MERCHANT).iter().find(|(_, own)| *own == half).unwrap().0;
    machine.pass_thing(theirs(sold), PLAYER).unwrap();
    machine.pass_thing(theirs(10), PLAYER).unwrap();
    assert_eq!(
        why(machine.pass_thing(own(10), MERCHANT)),
        "the goods that were bought have to be given back first"
    );
    // That goes for goods alone: a sword can be sold, and another one bought.
    machine.pass_thing(own(11), MERCHANT).unwrap();
    machine.pass_thing(theirs(12), PLAYER).unwrap();
}

#[test]
fn a_companion_dresses_when_the_window_closes() {
    let (mut machine, _) = ready("windows-companion");
    for troop in [MERCHANT, COMPANION, LORD] {
        has(&mut machine, troop, 10, thing(HELMET));
    }
    machine.state.campaign.troops[LORD as usize].flags |= IS_MERCHANT;
    has(&mut machine, PLAYER, 10, thing(SWORD));
    machine.state.campaign.troops[COMPANION as usize].attributes[0] = 20;
    for troop in [MERCHANT, LORD, COMPANION] {
        machine.open_goods(GoodsKind::Companion, troop).unwrap();
        // The baggage of a companion is not for the player to see.
        assert_eq!(machine.other_places(), 0..9);
        if troop == COMPANION {
            machine.pass_thing(own(10), troop).unwrap();
            assert_eq!(things(&machine, troop)[0], (0, thing(SWORD)));
        }
        machine.close_dealing(false).unwrap();
    }
    let wears =
        |machine: &Machine, troop: i64| things(machine, troop).iter().any(|(at, _)| *at == 4);
    // Not those with the first numbers, and nobody who keeps his things for sale.
    assert_eq!(
        [MERCHANT, LORD, COMPANION].map(|troop| wears(&machine, troop)),
        [false, false, true]
    );
}

#[test]
fn each_kind_of_the_window_of_the_party_lets_other_people_go() {
    use PeopleKind::*;
    let (mut machine, _) = ready("windows-people");
    let begin = |machine: &mut Machine| {
        let parties = &mut machine.state.campaign.parties;
        parties[0].members =
            vec![row(PLAYER, 1), row(COMPANION, 1), row(SOLDIER, 2), row(STAYS, 1)];
        parties[0].prisoners = vec![row(SOLDIER, 1), row(VETERAN, 1)];
        parties[2].members = vec![row(LORD, 1), row(SOLDIER, 3)];
        parties[2].prisoners = vec![row(SOLDIER, 1)];
        machine.state.campaign.troops[0].gold = 1000;
    };
    let member = |party: i64, at: usize| Rank { party, prisoners: false, at };
    let prisoner = |party: i64, at: usize| Rank { party, prisoners: true, at };
    // The player, a companion, a soldier, somebody who never moves, two prisoners, and those on the other side: who
    // leads, a soldier and a prisoner.
    let all = [
        member(0, 0),
        member(0, 1),
        member(0, 2),
        member(0, 3),
        prisoner(0, 0),
        prisoner(0, 1),
        member(2, 0),
        member(2, 1),
        prisoner(2, 0),
    ];
    let mut goes = |kind: PeopleKind| -> String {
        begin(&mut machine);
        machine.open_people(kind, 2).unwrap();
        let goes = all.map(|rank| if machine.going(rank).is_ok() { 'x' } else { '-' });
        machine.close_dealing(false).unwrap();
        goes.iter().collect()
    };
    assert_eq!(goes(Own), "--x-xx---");
    assert_eq!(goes(OwnInScene), "--x-xx---");
    assert_eq!(goes(Exchange), "--x-xx-xx");
    assert_eq!(goes(SellPrisoners), "----x----");
    assert_eq!(goes(Hire), "------xx-");
    assert_eq!(goes(ExchangeWithParty), "--x-xxxxx");
    assert_eq!(goes(ExchangeLeaders), "xxx-xxxxx");
    assert_eq!(goes(Give), "--x------");
}

#[test]
fn soldiers_are_hired_one_by_one_until_the_money_or_the_room_is_gone() {
    let (mut machine, global) = ready("windows-hire");
    machine.state.campaign.parties[2].members = vec![row(LORD, 1), row(SOLDIER, 30)];
    machine.state.campaign.troops[0].gold = 90;
    machine.open_people(PeopleKind::Hire, 2).unwrap();
    let soldiers = Rank { party: 2, prisoners: false, at: 1 };
    assert_eq!(machine.going(soldiers), Ok(20));
    assert_eq!(machine.go_over(soldiers, 30), Ok(4));
    assert_eq!((gold(&machine, PLAYER), rows(&machine, 0)[0][1]), (10, [SOLDIER, 4]));
    // Each of them has asked for the price himself, and the one whom nobody could pay as well.
    assert_eq!(global(&machine, "$asked"), 6);
    machine.state.campaign.troops[0].gold = 1000;
    assert_eq!(machine.go_over(soldiers, 30), Ok(5));
    assert_eq!(why(machine.go_over(soldiers, 1)), "there is no room for them");
    machine.restore_people().unwrap();
    assert_eq!((gold(&machine, PLAYER), rows(&machine, 0)[0].len()), (90, 1));
    assert_eq!(rows(&machine, 2)[0], [[LORD, 1], [SOLDIER, 30]]);
}

#[test]
fn nobody_is_dismissed_where_the_ground_forbids_it() {
    let module = module().file("module.ini", |_| "disable_disband_on_terrain_type = 3\n".into());
    let (mut machine, _) = open("windows-ground", module);
    machine.state.campaign.parties[0].members = vec![row(PLAYER, 1), row(SOLDIER, 2)];
    let soldiers = Rank { party: 0, prisoners: false, at: 1 };
    machine.open_people(PeopleKind::Own, 0).unwrap();
    assert_eq!(why(machine.go_over(soldiers, 1)), "nobody can leave the party here");
    // The right half of this map has another ground.
    machine.state.campaign.parties[0].place = [50.0, 0.0, 5.0];
    assert_eq!(machine.go_over(soldiers, 1), Ok(1));
    assert_eq!(rows(&machine, TEMP_PARTY)[0], [[SOLDIER, 1]]);
    machine.close_dealing(false).unwrap();
    assert!(rows(&machine, TEMP_PARTY)[0].is_empty());
}

#[test]
fn a_whole_row_becomes_better_where_it_stands_and_a_part_of_it_goes_to_the_others() {
    let (mut machine, _) = ready("windows-promote");
    machine.state.campaign.troops[0].gold = 1000;
    let soldiers = Stack { troop: SOLDIER, count: 3, wounded: 2, experience: 300 };
    let begins = vec![row(PLAYER, 1), soldiers, row(STAYS, 1)];
    machine.state.campaign.parties[0].members = begins.clone();
    assert_eq!(machine.promote(1, 0, 3), Ok(21));
    let wanted = Stack { troop: VETERAN, count: 3, wounded: 2, experience: 0 };
    assert_eq!(machine.state.campaign.parties[0].members[1], wanted);
    // Two of them: the healthy one first, and whoever was wounded still is.
    machine.state.campaign.parties[0].members = begins;
    assert_eq!(machine.promote(1, 0, 2), Ok(14));
    let members = &machine.state.campaign.parties[0].members;
    assert_eq!(members[1], Stack { troop: SOLDIER, count: 1, wounded: 1, experience: 100 });
    assert_eq!(members[3], Stack { troop: VETERAN, count: 2, wounded: 1, experience: 0 });
}

/// What is open now.
fn opened(machine: &Machine) -> String {
    match machine.dealing() {
        Some(Dealing::Goods(goods)) => format!("{:?} {}", goods.kind, goods.other),
        Some(Dealing::People(people)) => format!("{:?} {}", people.kind, people.other),
        None => String::new(),
    }
}

#[test]
fn a_menu_opens_what_it_knows_and_stops_at_what_it_does_not_know() {
    let asks = [
        ("loot", "change_screen_loot trp_3", "Loot 3"),
        ("loot_of_nobody", "change_screen_loot", "Loot 1"),
        ("trade", "change_screen_trade trp_2", "Trade 2"),
        ("equip", "change_screen_equip_other trp_4", "Companion 4"),
        ("exchange", "change_screen_exchange_members 0 p_2", "Exchange 2"),
        ("leaders", "change_screen_exchange_members 1 p_2", "ExchangeLeaders 2"),
        ("met", "change_screen_exchange_members 0", "Exchange 3"),
        ("give", "change_screen_give_members p_2", "Give 2"),
        ("party", "change_screen_exchange_with_party p_2", "ExchangeWithParty 2"),
        // The last one counts.
        ("two", "change_screen_loot trp_3\nchange_screen_trade trp_2", "Trade 2"),
        ("sell", "change_screen_trade_prisoners", ""),
        ("hire", "change_screen_buy_mercenaries", ""),
        ("view", "change_screen_view_character", ""),
        ("options", "change_screen_options", ""),
    ];
    let with = asks.iter().fold(module(), |module, (name, script, _)| module.script(name, script));
    let with = with.script("counts", "val_add $seen 1").script("opens", "val_add $opened 1");
    let options: Vec<_> = asks.iter().map(|(name, ..)| (*name, "", *name)).collect();
    let with = menus(with, &[("a", "a", "opens", &options), ("b", "b", "", &[])]);
    let (mut machine, global) = open("windows-menu", with);
    machine.state.campaign.shown.met.party = 3;
    for (at, (name, _, wanted)) in asks.iter().enumerate() {
        machine.call("jump_to_menu", &[Handed::Number(0)]).unwrap();
        machine.settle();
        let before = global(&machine, "$opened");
        assert!(machine.choose(at), "{name}");
        assert_eq!(opened(&machine), *wanted, "{name}");
        if wanted.is_empty() {
            // It does not answer any more, whatever the player takes.
            assert!(!machine.choose(0), "{name}");
            // Whatever comes back from another window makes it anew.
            machine.back();
        } else {
            machine.close_dealing(false).unwrap();
        }
        assert_eq!(global(&machine, "$opened"), before + 1, "{name}");
        assert_eq!(machine.state.campaign.shown.menu.as_ref().unwrap().number, 0);
    }
}

#[test]
fn the_menu_that_was_named_first_comes_behind_the_window_that_was_named_last() {
    let with = module()
        .script("kills", "jump_to_menu 1\nchange_screen_loot trp_3")
        .script("leaves", "jump_to_menu 1\nchange_screen_return");
    let with = menus(
        with,
        &[("a", "a", "", &[("kills", "", "kills"), ("leaves", "", "leaves")]), ("b", "b", "", &[])],
    );
    let (mut machine, _) = open("windows-behind", with);
    let begin = |machine: &mut Machine| {
        machine.call("jump_to_menu", &[Handed::Number(0)]).unwrap();
        machine.settle();
    };
    begin(&mut machine);
    machine.choose(0);
    assert_eq!(opened(&machine), "Loot 3");
    machine.close_dealing(false).unwrap();
    assert_eq!(machine.state.campaign.shown.menu.as_ref().unwrap().number, 1);
    begin(&mut machine);
    machine.choose(1);
    assert!(machine.state.campaign.shown.menu.is_none() && !machine.waits_for_player());
}

#[test]
fn the_map_keeps_what_it_does_not_know() {
    let with = module()
        .script("trades", "change_screen_trade trp_2")
        .script("jumps", "jump_to_menu 0\nchange_screen_trade trp_2");
    let with = menus(with, &[("a", "a", "", &[])]);
    let (mut machine, _) = open("windows-map", with);
    call(&mut machine, "jumps");
    assert!(opened(&machine).is_empty() && machine.state.campaign.shown.menu.is_none());
    // Whoever calls the operation from outside has no screen that could know it.
    machine.call("change_screen_trade", &[Handed::Number(MERCHANT)]).unwrap();
    machine.settle();
    assert_eq!(opened(&machine), "Trade 2");
}

#[test]
fn whoever_stays_behind_after_a_battle_goes_his_own_way() {
    let leaves = "party_clear p_1\nparty_add_members p_1 trp_5 3\nparty_add_members p_1 trp_4 1\nparty_add_prisoners p_1 trp_8 1\nparty_add_prisoners p_1 trp_6 2\nchange_screen_exchange_with_party p_1";
    let with = module()
        .script("stays", leaves)
        .script("leaves", &format!("leave_encounter\n{leaves}"))
        .file("party_templates.txt", |_| {
            let template =
                |name: &str| format!("pt_{name} {name} 0 0 0 0 5 9 9 0 -1 -1 -1 -1 -1 \n");
            let all = ["none", "rescued", "enemy"].map(template);
            format!("partytemplatesfile version 1\n3\n{}", all.concat())
        });
    let options = [("stays", "", "stays"), ("leaves", "", "leaves")];
    let with = menus(with, &[("a", "a", "", &options)]);
    let (mut machine, _) = open("windows-left", with);
    let begin = |machine: &mut Machine, option: usize| {
        machine.call("jump_to_menu", &[Handed::Number(0)]).unwrap();
        machine.settle();
        machine.choose(option);
        assert_eq!(opened(machine), "ExchangeWithParty 1");
        machine.close_dealing(false).unwrap();
    };
    let count = machine.state.campaign.parties.len();
    // With a menu to follow, they are left to that.
    begin(&mut machine, 0);
    assert_eq!(machine.state.campaign.parties.len(), count);
    begin(&mut machine, 1);
    assert!(machine.state.campaign.shown.menu.is_none());
    let new: Vec<_> = machine.state.campaign.parties[count..].iter().collect();
    let told: Vec<_> = new
        .iter()
        .map(|party| {
            let members: Vec<_> = party.members.iter().map(|row| [row.troop, row.count]).collect();
            (party.template, party.name.as_str(), members)
        })
        .collect();
    // The companion is in two of them, as in the original. The other prisoners are let go.
    assert_eq!(
        told,
        [
            (1, "rescued", vec![[SOLDIER, 3], [COMPANION, 1]]),
            (1, "companion", vec![[COMPANION, 1]]),
            (2, "lord", vec![[LORD, 1]]),
        ]
    );
    assert_eq!(rows(&machine, TEMP_PARTY), [vec![], vec![]] as [Vec<[i64; 2]>; 2]);
}

/// Everything that an AI or a plugin needs for a whole visit is there by name.
#[test]
fn a_window_can_be_opened_and_closed_by_name() {
    let (mut machine, _) = ready("windows-names");
    machine.state.campaign.troops[0].gold = 100;
    has(&mut machine, MERCHANT, 10, thing(ARROWS));
    assert_eq!(machine.manage("open_goods", &[2, MERCHANT]), Ok(0));
    assert!(machine.manage("open_people", &[0, 0]).is_err());
    assert_eq!(machine.manage("buy", &[MERCHANT, 10]), Ok(60));
    assert_eq!(gold(&machine, PLAYER), 100);
    assert_eq!(machine.manage("close_window", &[0]), Ok(0));
    assert_eq!(gold(&machine, PLAYER), 40);
    assert!(machine.manage("close_window", &[0]).is_err());
    assert_eq!(machine.manage("open_goods", &[0, 0]), Ok(0));
    machine.manage("pass_thing", &[PLAYER, 10, TEMP_TROOP]).unwrap();
    assert_eq!(why(machine.manage("close_window", &[0])), "1 things would be lost for good");
    assert_eq!(machine.manage("close_window", &[1]), Ok(0));
    assert!(machine.manage("open_goods", &[9, 0]).is_err());
    assert!(machine.manage("open_people", &[1, i64::MAX]).is_err());
}

#[test]
fn some_menus_let_the_keys_of_windows_through() {
    let options = [("sells", "", "sells")];
    let with = module().script("sells", "change_screen_trade_prisoners");
    let (mut machine, _) = open("windows-keys", menus(with, &[("a", "a", "", &options)]));
    machine.call("jump_to_menu", &[Handed::Number(0)]).unwrap();
    machine.settle();
    // `mnf_enable_hot_keys`, and the same with `mnf_disable_all_keys`.
    for (flags, lets) in [(0, false), (0x100, true), (0x300, false)] {
        machine.state.campaign.shown.menu.as_mut().unwrap().flags = flags;
        assert_eq!(machine.menu_lets_keys_through(), lets, "{flags:#x}");
    }
    // A menu that does not answer any more still does, and that is the way out of it.
    machine.state.campaign.shown.menu.as_mut().unwrap().flags = 0x100;
    assert!(machine.choose(0) && !machine.choose(0) && machine.is_menu_stuck());
    assert!(machine.menu_lets_keys_through());
    machine.open_people(PeopleKind::Own, 0).unwrap();
    assert!(!machine.is_menu_seen() && !machine.menu_lets_keys_through());
    machine.close_dealing(false).unwrap();
    assert!(machine.is_menu_seen() && !machine.is_menu_stuck());
}

/// Somebody who plays along on a server has no campaign, and cannot change what others have.
#[test]
fn these_windows_are_not_for_those_who_play_with_others() {
    let (mut machine, _) = ready("windows-guest");
    has(&mut machine, PLAYER, AT_HAND, thing(BREAD));
    has(&mut machine, MERCHANT, AT_HAND, thing(SWORD));
    let before = [PLAYER, MERCHANT].map(|troop| things(&machine, troop));
    for role in [Role::Guest, Role::Host] {
        machine.online.role = role;
        assert!(machine.open_goods(GoodsKind::Trade, MERCHANT).is_err());
        assert!(machine.open_people(PeopleKind::Exchange, 2).is_err());
        machine.call("change_screen_trade", &[Handed::Number(MERCHANT)]).unwrap();
        machine.settle();
        assert!(machine.dealing().is_none());
    }
    machine.online.role = Role::Guest;
    for (deed, values) in [
        ("open_goods", vec![2, MERCHANT]),
        ("open_people", vec![1, 2]),
        ("move_thing", vec![MERCHANT, AT_HAND as i64, PLAYER, 0]),
        ("exchange_members", vec![0, 0, 2, 1]),
    ] {
        let said = why(machine.manage(deed, &values));
        assert!(said.contains("only the server decides"), "{deed}: {said}");
    }
    assert_eq!([PLAYER, MERCHANT].map(|troop| things(&machine, troop)), before);
}

/// Scripts can give any number for what something costs and how many there may be. Eight of its 64 bits say what kind
/// of thing a number in their files is.
#[test]
fn the_largest_numbers_of_scripts_do_no_harm() {
    let most = (1i64 << 56) - 1;
    let with = module()
        .script("game_get_troop_wage", &format!("set_trigger_result {most}"))
        .script("game_get_join_cost", &format!("set_trigger_result {most}"))
        .script("game_get_prisoner_price", &format!("set_trigger_result {most}"))
        .script("game_get_item_sell_price_factor", &format!("set_trigger_result {most}"));
    let (mut machine, _) = open("windows-most", with);
    machine.state.campaign.parties[0].members = vec![row(PLAYER, 1), row(SOLDIER, 3)];
    machine.state.campaign.parties[0].prisoners = vec![row(SOLDIER, 3)];
    machine.state.campaign.troops[0].gold = i64::MAX - 1;
    machine.open_people(PeopleKind::SellPrisoners, 0).unwrap();
    let rank = Rank { party: 0, prisoners: true, at: 0 };
    assert_eq!(machine.go_over(rank, 3), Ok(3));
    assert_eq!(gold(&machine, PLAYER), i64::MAX);
    assert_eq!(machine.total_wage(), 3 * most);
    machine.close_dealing(false).unwrap();
    has(&mut machine, PLAYER, AT_HAND, thing(HELMET));
    machine.open_goods(GoodsKind::Trade, MERCHANT).unwrap();
    machine.pass_thing(own(AT_HAND), MERCHANT).unwrap();
    assert!(machine.close_dealing(false).unwrap().is_some());
    machine.close_dealing(true).unwrap();
    assert!(machine.dealing().is_none() && gold(&machine, PLAYER) == i64::MAX);
}
