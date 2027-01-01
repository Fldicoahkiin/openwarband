//! The window of things: what the player wears and has in his baggage, and beside it what he throws away, what a
//! merchant has, what was found, what lies in a chest, or what a companion wears. What may go where, and what it costs,
//! is decided by [`openwarband_script::Dealing`].

use super::{ALT, CONTROL, Then, data, flag, number, text};
use crate::Module;
use openwarband_mission::itp;
use openwarband_screens::{Data, Datum, Press, put_in};
use openwarband_script::{
    AT_HAND, Asks, Dealing, Goods as Open, GoodsKind, Item, Numbers, Slot, Thing, Troop,
};

/// Places at hand that have pictures of their own: weapons, clothes, the horse, and the food of the player.
const WORN: usize = AT_HAND;
/// Those of them that protect or weigh something.
const CARRIED: usize = 8;

const WHITE: i64 = 0xff_ffff;
const NAME: i64 = 0xe1d2c3;
const KIND: i64 = 0xb2a3ff;
const PRICE: i64 = 0xc7b732;
const DAMAGE: i64 = 0xf3a899;
const ACCURACY: i64 = 0xdeafed;
const ENOUGH: i64 = 0x61f341;
const UNFIT: i64 = 0xf26100;

/// `itp_food` and `itp_consumable` in `header_items.py`.
const FOOD: i64 = 0x8_0000;
const CONSUMABLE: i64 = 0x200_0000;

/// `itp_type_` in `header_items.py`.
mod kind {
    pub const HORSE: i64 = 1;
    pub const ONE_HANDED: i64 = 2;
    pub const TWO_HANDED: i64 = 3;
    pub const POLEARM: i64 = 4;
    pub const ARROWS: i64 = 5;
    pub const BOLTS: i64 = 6;
    pub const SHIELD: i64 = 7;
    pub const BOW: i64 = 8;
    pub const CROSSBOW: i64 = 9;
    pub const THROWN: i64 = 10;
    pub const HEAD: i64 = 12;
    pub const HAND: i64 = 15;
    pub const PISTOL: i64 = 16;
    pub const MUSKET: i64 = 17;
    pub const BULLETS: i64 = 18;
}

/// A place on one of both sides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place {
    is_own: bool,
    at: usize,
}

#[derive(Debug)]
pub(super) struct Goods {
    /// Which window it is, and whose things are on the other side.
    about: (GoodsKind, i64),
    /// The thing that the player holds at the pointer. It lies there until he has put it down.
    carried: Option<Place>,
}

fn open(module: &Module) -> Option<&Open> {
    match module.machine.dealing() {
        Some(Dealing::Goods(goods)) => Some(goods),
        _ => None,
    }
}

/// What the player has to answer before the window closes.
pub(super) fn asked(module: &Module) -> Option<Asks> {
    open(module)?.asked()
}

fn player(module: &Module) -> i64 {
    module.machine.state.campaign.player_troop
}

fn troop(module: &Module, number: i64) -> Option<&Troop> {
    module.machine.state.campaign.troop(number)
}

fn name_of(module: &Module, number: i64) -> String {
    troop(module, number).map(|own| own.name.trim().to_owned()).unwrap_or_default()
}

/// The troop that has the things of a side.
fn owner(module: &Module, is_own: bool) -> Option<i64> {
    let other = open(module)?.other;
    Some(if is_own { player(module) } else { other })
}

fn slot(module: &Module, place: Place) -> Option<Slot> {
    Some(Slot { troop: owner(module, place.is_own)?, at: place.at })
}

fn thing(module: &Module, place: Place) -> Option<Thing> {
    *troop(module, owner(module, place.is_own)?)?.things.get(place.at)?
}

/// The place that a press is about. Those at hand have a number in the name of their press, and the others are lines of
/// a list.
fn place(module: &Module, press: &Press) -> Option<Place> {
    if let Some((whose @ ("own" | "their"), number)) = press.name.rsplit_once('_') {
        let at = number.parse().ok().filter(|at| *at < WORN)?;
        return Some(Place { is_own: whose == "own", at });
    }
    let (is_own, first) = match press.name.as_str() {
        "bag" => (true, AT_HAND),
        "theirs" => (false, module.machine.other_places().start),
        _ => return None,
    };
    Some(Place { is_own, at: press.line? + first })
}

impl Goods {
    pub fn new(open: &Open) -> Self {
        Self { about: (open.kind, open.other), carried: None }
    }

    pub fn is_about(&self, open: &Open) -> bool {
        self.about == (open.kind, open.other)
    }

    /// Moves a thing. What lies in the new place comes back.
    fn drop_at(module: &mut Module, from: Place, to: Place) -> Result<(), String> {
        let Some((from, to)) = slot(module, from).zip(slot(module, to)) else { return Ok(()) };
        module.machine.move_thing(from, to).map_err(|why| why.to_string())
    }

    /// Moves a thing to the other side at once.
    fn pass(module: &mut Module, from: Place) -> Result<(), String> {
        let to = owner(module, !from.is_own);
        let Some((from, to)) = slot(module, from).zip(to) else { return Ok(()) };
        module.machine.pass_thing(from, to).map_err(|why| why.to_string())
    }

    pub fn press(&mut self, module: &mut Module, press: &Press) -> Option<Then> {
        if asked(module).is_some() {
            let closed = match press.name.as_str() {
                "say_yes" => module.machine.close_dealing(true),
                "say_no" | "close" => {
                    module.machine.stay();
                    Ok(None)
                }
                _ => Ok(None),
            };
            module.say_why(closed);
            return Some(Then::Stays);
        }
        match press.name.as_str() {
            // Escape does not leave a trade that somebody has to pay for, or something that is held.
            "close" if self.carried.is_some() || !module.machine.owes_nothing() => {
                return Some(Then::Stays);
            }
            "done" | "close" => {
                self.carried = None;
                let closed = module.machine.close_dealing(false);
                module.say_why(closed);
                return Some(Then::Stays);
            }
            _ => {}
        }
        let place = place(module, press)?;
        let is_there = thing(module, place).is_some();
        let moved = match self.carried.take() {
            Some(from) if from != place => Self::drop_at(module, from, place),
            // A click takes it into the hand, and another one in the same place puts it back.
            Some(from) => {
                self.carried = (press.value == 0.0).then_some(from);
                Ok(())
            }
            // The button came up over an empty place.
            None if press.value == 0.0 || !is_there => Ok(()),
            None if CONTROL
                .iter()
                .chain(&ALT)
                .any(|key| module.machine.keys.down.contains(key)) =>
            {
                Self::pass(module, place)
            }
            None => {
                self.carried = Some(place);
                Ok(())
            }
        };
        if let Err(why) = moved {
            module.said.push(why);
        }
        Some(Then::Stays)
    }

    /// What a place shows: the number of the item or -1, its modifier, and its name.
    fn shown(&self, module: &Module, place: Place) -> Data {
        let own = thing(module, place).filter(|_| self.carried != Some(place));
        let named = own.map(|own| called(module, own)).unwrap_or_default();
        data([
            ("item", number(own.map_or(-1, |own| own.item))),
            ("modifier", number(own.map_or(0, |own| own.modifier))),
            ("name", text(named)),
            ("is_empty", flag(own.is_none())),
        ])
    }

    pub fn data(&mut self, module: &mut Module) -> Data {
        let Some(Open { kind, other, .. }) = open(module).cloned() else { return Data::new() };
        // A script may have taken what he holds.
        self.carried = self.carried.filter(|place| thing(module, *place).is_some());
        let own = player(module);
        let is_companion = kind == GoodsKind::Companion;
        let rules = module.machine.rules;
        let own_places = troop(module, own).map_or(AT_HAND, |own| own.places(&rules));
        let lines = |is_own: bool, places: std::ops::Range<usize>| {
            Datum::Lines(places.map(|at| self.shown(module, Place { is_own, at })).collect())
        };
        let bag = lines(true, AT_HAND..own_places);
        let theirs = lines(false, if is_companion { 0..0 } else { module.machine.other_places() });
        let gold = |module: &mut Module, whose: i64| {
            let gold = troop(module, whose).map_or(0, |own| own.gold);
            let sum = module.machine.money_text(gold);
            put_in(&module.word("ui_money_value", "Money: %s"), &[sum])
        };
        let owed = open(module).map_or(0, Open::owed);
        let sum = module.machine.money_text(owed.saturating_abs());
        let owes = match owed {
            0 => module.word("ui_no_cost", "No cost"),
            1.. => {
                put_in(&module.word("ui_notification_payment_value", "You must pay %s."), &[sum])
            }
            _ => put_in(
                &module.word("ui_notification_payment_receive_value", "You will receive %s."),
                &[sum],
            ),
        };
        let their_name = match kind {
            GoodsKind::Own => module.word("ui_dump", "Discard"),
            GoodsKind::Trade => name_of(module, other),
            // Nobody stands behind what was found, and a companion is seen.
            GoodsKind::Loot | GoodsKind::Chest | GoodsKind::Companion => String::new(),
        };
        let their_money = match kind {
            GoodsKind::Own | GoodsKind::Companion => String::new(),
            GoodsKind::Loot | GoodsKind::Trade | GoodsKind::Chest => gold(module, other),
        };
        let mut all = data([
            ("kind", number(kind as i64)),
            ("bag", bag),
            ("theirs", theirs),
            ("name", text(name_of(module, own))),
            ("money", text(gold(module, own))),
            ("their_name", text(their_name)),
            ("their_money", text(their_money)),
            ("is_companion", flag(is_companion)),
            ("has_food", flag(module.machine.has_food_place())),
            ("trades", flag(kind == GoodsKind::Trade)),
            ("owes", text(owes)),
            ("person", number(own)),
            ("their_person", number(if is_companion { other } else { -1 })),
            ("armor", Datum::Lines(armor(module, own))),
            ("their_armor", Datum::Lines(if is_companion { armor(module, other) } else { vec![] })),
        ]);
        for (whose, is_own) in [("own", true), ("their", false)] {
            for at in 0..WORN {
                let shown = match is_own || is_companion {
                    true => self.shown(module, Place { is_own, at }),
                    false => data([("item", number(-1)), ("is_empty", flag(true))]),
                };
                let named = |(name, datum): (String, Datum)| match &*name {
                    "item" => (format!("{whose}_{at}"), datum),
                    _ => (format!("{whose}_{at}_{name}"), datum),
                };
                all.extend(shown.into_iter().map(named));
            }
        }
        let carried = self.carried.and_then(|place| thing(module, place));
        all.extend(data([
            ("carried", number(carried.map_or(-1, |own| own.item))),
            ("carried_modifier", number(carried.map_or(0, |own| own.modifier))),
        ]));
        let seen = module.machine.screens.under().and_then(|press| place(module, press));
        let seen = seen.filter(|_| carried.is_none());
        let told = seen.and_then(|place| Some((place, thing(module, place)?)));
        let about = told.map(|(place, own)| about(module, kind, place, own)).unwrap_or_default();
        all.insert("has_about".to_owned(), flag(!about.is_empty()));
        all.insert("about".to_owned(), Datum::Lines(about));
        all
    }
}

fn item(module: &Module, thing: Thing) -> Option<&Item> {
    module.machine.data().items.get(usize::try_from(thing.item).ok()?)
}

/// Whether an item has this of [`itp`].
fn has(item: &Item, property: u64) -> bool {
    item.flags as u64 & property != 0
}

/// The name of a thing with its modifier, such as `Rusty Sword`.
fn called(module: &Module, thing: Thing) -> String {
    let data = module.machine.data();
    let name = item(module, thing).map(|item| item.name.trim().to_owned()).unwrap_or_default();
    let modifier = usize::try_from(thing.modifier).ok().filter(|modifier| *modifier > 0);
    match modifier.and_then(|modifier| data.modifier_names.get(modifier)) {
        Some([key, usual]) => put_in(&module.word(key, usual), &[name]),
        None => name,
    }
}

/// What the player reads before the window closes, with the words for both answers.
pub(super) fn question(module: &mut Module, asks: Asks) -> Data {
    let yes_no = [("ui_yes", "Yes"), ("ui_no", "No")];
    let (said, [yes, no]) = match asks {
        Asks::Slaughter(item) => {
            let name = called(module, Thing { item, modifier: 0, amount: 0 });
            let said =
                module.word("ui_question_slaughter_food_and_eat", "Slaughter this %s and eat it?");
            (put_in(&said, &[name]), yes_no)
        }
        Asks::Lose(1) => {
            let said = "One item will be permanently lost, are you sure?";
            (module.word("ui_dumping_value_item", said), yes_no)
        }
        Asks::Lose(count) => {
            let said = "%d items will be permanently lost, are you sure?";
            (put_in(&module.word("ui_dumping_value_items", said), &[count.to_string()]), yes_no)
        }
        Asks::TakeLess { owes, has } => {
            let merchant = open(module).map_or(-1, |own| own.other);
            let [owes, has] = [owes, has].map(|sum| module.machine.money_text(sum));
            let said = "%s: I can't afford %s. I have only %s.";
            let said = module.word("ui_merchant_cant_afford_value", said);
            let answers = [
                ("ui_merchant_pay_whatever", "Allright, just pay whatever you can."),
                ("ui_merchant_think_of_something_else", "Hmm. Let us think of something else."),
            ];
            (put_in(&said, &[name_of(module, merchant), owes, has]), answers)
        }
    };
    data([
        ("question", text(said)),
        ("yes", text(module.word(yes.0, yes.1))),
        ("no", text(module.word(no.0, no.1))),
    ])
}

/// What is told about a thing under the pointer, line by line.
fn about(module: &mut Module, kind: GoodsKind, place: Place, thing: Thing) -> Vec<Data> {
    let mut lines = vec![];
    let mut say = |said: String, colour: i64| {
        lines.push(data([("text", text(said)), ("colour", number(colour))]));
    };
    say(called(module, thing), NAME);
    let Some(item) = item(module, thing).cloned() else { return lines };
    if let Some((key, usual)) = way_to_hold(&item) {
        say(module.word(key, usual), KIND);
    }
    let trades = kind == GoodsKind::Trade;
    // Goods that have to go back first have no price now.
    let price = match trades {
        true => module.machine.price_over(thing, !place.is_own).map_err(|why| why.to_string()),
        false => Ok((module.machine.selling_price(player(module), thing), false)),
    };
    match price {
        Ok((price, back)) => {
            let (key, usual) = match (trades && !place.is_own, back) {
                (false, false) => ("ui_sell_price", "Sell price: %d"),
                (false, true) => ("ui_return_price", "Return price: %d"),
                (true, false) => ("ui_buying_price", "Buying price: %d"),
                (true, true) => ("ui_reclaim_price", "Reclaim price: %d"),
            };
            say(put_in(&module.word(key, usual), &[price.to_string()]), PRICE);
        }
        Err(why) => say(why, UNFIT),
    }
    let numbers = module.machine.numbers(thing);
    numbers_of(module, &item, &numbers).into_iter().for_each(|(said, colour)| say(said, colour));
    // What counts is who would use it: the player, or the companion who has it on.
    let whose = match kind {
        GoodsKind::Companion if !place.is_own => owner(module, false),
        _ => None,
    };
    let (needed, able, skill) =
        module.machine.demand(whose.unwrap_or_else(|| player(module)), thing);
    if needed > 0 {
        let skill = skill.and_then(|skill| module.machine.data().skills.get(skill));
        let what = skill.map(|skill| skill.name.trim().to_owned());
        let what = what.unwrap_or_else(|| module.word("ui_strength", "strength"));
        let form = module.word("ui_requires_value_difficulty", "Requires %s: %d");
        let colour = if able < needed { UNFIT } else { ENOUGH };
        say(put_in(&form, &[what, needed.to_string()]), colour);
    }
    #[rustfmt::skip]
    let remarks = [
        (itp::BONUS_AGAINST_SHIELD, "ui_bonus_against_shields", "Bonus against shields", ENOUGH),
        (itp::CRUSH_THROUGH, "ui_can_crush_through_blocks", "Can crush through blocks", ENOUGH),
        (itp::UNBALANCED, "ui_unbalanced", "Unbalanced", UNFIT),
        (itp::NO_PARRY, "ui_cant_be_used_to_block", "Can't be used to block", UNFIT),
        (itp::CANT_USE_ON_HORSEBACK, "ui_cannot_be_used_on_horseback", "Cannot be used on horseback", UNFIT),
    ];
    let fights = matches!(item.kind(), kind::ONE_HANDED..=kind::POLEARM | kind::BOW..=kind::THROWN)
        || matches!(item.kind(), kind::PISTOL | kind::MUSKET);
    for (_, key, usual, colour) in remarks.iter().filter(|own| fights && has(&item, own.0)) {
        say(module.word(key, usual), *colour);
    }
    for (said, colour) in module.machine.item_texts(thing.item, thing.modifier) {
        say(said, if colour & WHITE == 0 { WHITE } else { colour & WHITE });
    }
    lines
}

/// With how many hands a weapon is held: the name of the words, and what they are without them.
fn way_to_hold(item: &Item) -> Option<(&'static str, &'static str)> {
    let both = has(item, itp::TWO_HANDED);
    match item.kind() {
        kind::ONE_HANDED => Some(("ui_one_handed", "One-handed")),
        kind::TWO_HANDED if both => Some(("ui_two_handed", "Two-handed")),
        kind::TWO_HANDED => Some(("ui_two_handed_one_handed", "Two-handed/One-handed")),
        kind::POLEARM if both => Some(("ui_polearm_no_shield", "Polearm (No shield)")),
        kind::POLEARM => Some(("ui_polearm", "Polearm")),
        _ => None,
    }
}

/// The numbers of an item with their words and colours.
fn numbers_of(module: &Module, item: &Item, own: &Numbers) -> Vec<(String, i64)> {
    let mut lines = vec![];
    let mut say = |key: &str, usual: &str, values: &[String], colour: i64| {
        lines.push((put_in(&module.word(key, usual), values), colour));
    };
    let hurts = |[points, kind]: [i64; 2]| {
        let (key, usual) = match kind {
            1 => ("ui_pierce_short", "p"),
            2 => ("ui_blunt_short", "b"),
            _ => ("ui_cut_short", "c"),
        };
        [points.to_string(), module.word(key, usual)]
    };
    let one = |value: i64| [value.to_string()];
    let takes = [own.hit_points.to_string(), own.hit_points.to_string()];
    say("ui_weight", "Weight: %2.1f", &[format!("{:.1}", own.weight)], WHITE);
    match item.kind() {
        kind::ONE_HANDED..=kind::POLEARM => {
            if own.swing[0] > 0 {
                say("ui_swing", "Swing: %d%s", &hurts(own.swing), DAMAGE);
            }
            if own.thrust[0] > 0 {
                say("ui_thrust", "Thrust: %d%s", &hurts(own.thrust), DAMAGE);
            }
            say("ui_speed_rating", "Speed rating: %d", &one(own.speed), WHITE);
            say("ui_weapon_reach", "Weapon reach: %d", &one(own.length), WHITE);
        }
        kind::BOW | kind::CROSSBOW | kind::THROWN | kind::PISTOL | kind::MUSKET => {
            say("ui_damage", "Damage: %d%s", &hurts(own.thrust), DAMAGE);
            if own.leg_armor > 0 {
                say("ui_accuracy", "Accuracy: %d", &one(own.leg_armor), ACCURACY);
            }
            say("ui_speed_rating", "Speed rating: %d", &one(own.speed), WHITE);
        }
        kind::ARROWS | kind::BOLTS | kind::BULLETS if own.thrust[0] > 0 => {
            let more = ["+".to_owned(), own.thrust[0].to_string()];
            say("ui_value_to_damage", "%c%d to damage", &more, DAMAGE);
        }
        kind::HORSE => {
            say("ui_armor", "Armor: %d", &one(own.body_armor), WHITE);
            say("ui_speed", "Speed: %d", &one(own.missile_speed), WHITE);
            say("ui_maneuver", "Maneuver: %d", &one(own.speed), WHITE);
            say("ui_charge", "Charge: %d", &one(own.thrust[0]), WHITE);
            say("ui_hit_points", "Hit Points: %d/%d", &takes, WHITE);
        }
        kind::SHIELD => {
            say("ui_resistance", "Resistance: %d", &one(own.body_armor), WHITE);
            say("ui_hit_points", "Hit Points: %d/%d", &takes, WHITE);
            say("ui_speed_rating", "Speed rating: %d", &one(own.speed), WHITE);
            say("ui_size", "Size: %d", &one(own.length), WHITE);
        }
        kind::HEAD..=kind::HAND => {
            for (value, key, usual) in [
                (own.head_armor, "ui_plus_value_to_head_armor", "+%d to head armor"),
                (own.body_armor, "ui_plus_value_to_body_armor", "+%d to body armor"),
                (own.leg_armor, "ui_plus_value_to_leg_armor", "+%d to leg armor"),
            ] {
                if value > 0 {
                    say(key, usual, &one(value), WHITE);
                }
            }
        }
        _ => {}
    }
    // Arrows, things to throw, and portions of food. The game has no words for how many there are.
    let is_used_up =
        matches!(item.kind(), kind::ARROWS | kind::BOLTS | kind::BULLETS | kind::THROWN)
            || item.flags & (FOOD | CONSUMABLE) != 0;
    if own.whole > 0 && is_used_up {
        lines.push((format!("{} / {}", own.left, own.whole), WHITE));
    }
    lines
}

/// What somebody's clothes hold off, and how heavy all that he has at hand is.
fn armor(module: &Module, whose: i64) -> Vec<Data> {
    let things = troop(module, whose).map(|own| own.things.as_slice()).unwrap_or_default();
    let (mut sums, mut weight) = ([0; 3], 0.0);
    for thing in things.iter().take(CARRIED).flatten() {
        let own = module.machine.numbers(*thing);
        weight += own.weight;
        // Of everything else these numbers say something else.
        if item(module, *thing).is_some_and(|own| (kind::HEAD..=kind::HAND).contains(&own.kind())) {
            sums[0] += own.head_armor;
            sums[1] += own.body_armor;
            sums[2] += own.leg_armor;
        }
    }
    let [head, body, legs] = sums.map(|sum: i64| sum.to_string());
    let line = |key: &str, usual: &str, value: String| {
        data([("text", text(put_in(&module.word(key, usual), &[value])))])
    };
    vec![
        line("ui_head_armor", "Head Armor: %d", head),
        line("ui_body_armor", "Body Armor: %d", body),
        line("ui_leg_armor", "Leg Armor: %d", legs),
        line("ui_encumbrance", "Encumbrance: %2.1f", format!("{weight:.1}")),
    ]
}
