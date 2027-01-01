//! The window of things: what the player wears and has in his baggage, and beside it what he throws away, what a
//! merchant has, what was found, what lies in a chest, or what a companion wears. What may go where, and what it costs,
//! is decided by [`openwarband_script::Dealing`].

use super::{ALT, CONTROL, Then, about, data, flag, number, text};
use crate::Module;
use openwarband_screens::{Data, Datum, Press, put_in};
use openwarband_script::{
    AT_HAND, Asks, Dealing, Goods as Open, GoodsKind, Item, Slot, Thing, Troop,
};
use std::ops::RangeInclusive;

/// Places at hand that have pictures of their own: weapons, clothes, the horse, and the food of the player.
const WORN: usize = AT_HAND;
/// Those of them that protect or weigh something.
const CARRIED: usize = 8;

/// Clothes, by `itp_type_` in `header_items.py`: for the head, the body, the feet and the hands.
const CLOTHES: RangeInclusive<i64> = 12..=15;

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
        let about = told.map(|(place, own)| {
            // What counts is who would use it: the player, or the companion who has it on.
            let whose = if is_companion && !place.is_own { other } else { player(module) };
            let buys = kind == GoodsKind::Trade && !place.is_own;
            about::lines(module, own, whose, (kind == GoodsKind::Trade).then_some(buys))
        });
        let about = about.unwrap_or_default();
        all.insert("has_about".to_owned(), flag(!about.is_empty()));
        all.insert("about".to_owned(), Datum::Lines(about));
        all
    }
}

pub(super) fn item(module: &Module, thing: Thing) -> Option<&Item> {
    module.machine.data().items.get(usize::try_from(thing.item).ok()?)
}

/// The name of a thing with its modifier, such as `Rusty Sword`.
pub(super) fn called(module: &Module, thing: Thing) -> String {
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

/// What somebody's clothes hold off, and how heavy all that he has at hand is.
fn armor(module: &Module, whose: i64) -> Vec<Data> {
    let things = troop(module, whose).map(|own| own.things.as_slice()).unwrap_or_default();
    let (mut sums, mut weight) = ([0; 3], 0.0);
    for thing in things.iter().take(CARRIED).flatten() {
        let own = module.machine.numbers(*thing);
        weight += own.weight;
        // Of everything else these numbers say something else.
        if item(module, *thing).is_some_and(|own| CLOTHES.contains(&own.kind())) {
            sums[0] = own.head_armor.saturating_add(sums[0]);
            sums[1] = own.body_armor.saturating_add(sums[1]);
            sums[2] = own.leg_armor.saturating_add(sums[2]);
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
