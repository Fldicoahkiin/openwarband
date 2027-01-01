//! What is told about a thing under the pointer, line by line, as the original has it.

use super::{
    data,
    goods::{called, item},
    number, text,
};
use crate::Module;
use openwarband_mission::itp;
use openwarband_screens::{Data, Datum, put_in};
use openwarband_script::{Item, Numbers, Thing};

/// The size of most lines, as a share of the width of the screen, and how large letters are at the scale 1 of a page.
const USUAL: f64 = 0.024;
const LETTERS: f64 = 0.02;

const WHITE: i64 = 0xff_ffff;
const DAMAGE: i64 = 0xff_b0a0;
const UNFIT: i64 = 0xee_4444;

/// `itp_food` in `header_items.py`.
const FOOD: i64 = 0x8_0000;

/// What each point of the quality of food adds to the morale.
const TASTE: f64 = 0.02;
/// No weapon hits better than this.
const BEST_ACCURACY: i64 = 100;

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

/// The lines in the making.
struct Lines<'m> {
    module: &'m Module,
    all: Vec<Data>,
}

impl Lines<'_> {
    /// Adds a line with letters as large as this.
    fn sized(&mut self, said: String, size: f64, colour: i64) {
        self.all.push(data([
            ("text", text(said)),
            ("scale", Datum::Number(size / LETTERS)),
            ("colour", number(colour)),
        ]));
    }

    /// Adds a line with words of the game, and what stands there if it has none.
    fn say(&mut self, (key, usual): (&str, &str), values: &[String], colour: i64) {
        self.sized(put_in(&self.module.word(key, usual), values), USUAL, colour);
    }

    fn count(&mut self, words: (&str, &str), value: i64, colour: i64) {
        self.say(words, &[value.to_string()], colour);
    }

    /// A damage, if there is any: its points, and the letter for how it hurts.
    fn harm(&mut self, words: (&str, &str), [points, kind]: [i64; 2]) {
        let (key, usual) = match kind {
            1 => ("ui_pierce_short", "p"),
            2 => ("ui_blunt_short", "b"),
            _ => ("ui_cut_short", "c"),
        };
        if points > 0 {
            self.say(words, &[points.to_string(), self.module.word(key, usual)], DAMAGE);
        }
    }

    /// The type of a weapon. `next` is the one that it becomes when it is turned.
    fn type_of(&mut self, item: &Item, next: Option<&Item>) {
        let module = self.module;
        let word = |item: &Item| way_to_hold(item).map(|(key, usual)| module.word(key, usual));
        let other = next.and_then(word);
        match (word(item), other) {
            (Some(own), Some(other)) => self.sized(format!("{own}/{other}"), 0.021, 0xc0_b0e0),
            (Some(own), None) => self.sized(own, 0.021, 0xc0_b0e0),
            (None, Some(other)) if item.kind() == kind::THROWN => {
                let form = module.word("ui_thrown_or_s", "Thrown/%s");
                self.sized(put_in(&form, &[other]), 0.021, 0xe0_b0e0);
            }
            _ => {}
        }
    }

    /// What a weapon does, how well it hits, and how fast it is.
    fn strength(&mut self, item: &Item, own: &Numbers, is_turned: bool) {
        self.harm(("ui_swing", "Swing: %d%s"), own.swing);
        let words = match item.kind() {
            kind::ONE_HANDED..=kind::POLEARM => ("ui_thrust", "Thrust: %d%s"),
            // Something else stands below it for when it is not thrown.
            kind::THROWN if is_turned => ("ui_ranged_damage", "Ranged: %d%s"),
            _ => ("ui_damage", "Damage: %d%s"),
        };
        self.harm(words, own.thrust);
        let aims = matches!(
            item.kind(),
            kind::BOW | kind::CROSSBOW | kind::PISTOL | kind::MUSKET if own.leg_armor > 0
        );
        if aims {
            let accuracy = own.leg_armor.min(BEST_ACCURACY);
            self.count(("ui_accuracy", "Accuracy: %d"), accuracy, 0xee_bbfe);
        }
        if own.speed > 0 {
            self.count(("ui_speed_rating", "Speed rating: %d"), own.speed, WHITE);
        }
    }
}

/// Whether an item has this of [`itp`].
fn has(item: &Item, property: u64) -> bool {
    item.flags as u64 & property != 0
}

fn is_weapon(item: &Item) -> bool {
    matches!(
        item.kind(),
        kind::ONE_HANDED..=kind::POLEARM
            | kind::BOW..=kind::THROWN
            | kind::PISTOL
            | kind::MUSKET
    )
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

/// All lines about a thing. `whose` is who would use it, and `trades` says whether the player would buy or sell it, if a
/// merchant is there.
pub(super) fn lines(
    module: &mut Module,
    thing: Thing,
    whose: i64,
    trades: Option<bool>,
) -> Vec<Data> {
    // Scripts say the price and have texts of their own.
    let price = match trades {
        Some(buys) => module.machine.price_over(thing, buys).map_err(|why| why.to_string()),
        None => {
            let player = module.machine.state.campaign.player_troop;
            Ok((module.machine.selling_price(player, thing), false))
        }
    };
    let texts = module.machine.item_texts(thing.item, thing.modifier);
    let own = module.machine.numbers(thing);
    let (needed, able, skill) = module.machine.demand(whose, thing);

    let module = &*module;
    let mut lines = Lines { module, all: vec![] };
    lines.sized(called(module, thing), 0.025, 0xf0_e0d0);
    let Some(item) = item(module, thing) else { return lines.all };
    let next = Thing { item: thing.item + 1, ..thing };
    let next = (is_weapon(item) && has(item, itp::NEXT_ITEM_AS_MELEE))
        .then(|| Some((self::item(module, next)?, module.machine.numbers(next))))
        .flatten();
    lines.type_of(item, next.as_ref().map(|(item, _)| *item));
    let kind = item.kind();
    let is_ammo = matches!(kind, kind::ARROWS | kind::BOLTS | kind::BULLETS);
    let is_food = item.flags & FOOD != 0;
    let is_used_up = is_ammo || is_food || matches!(kind, kind::THROWN | kind::SHIELD);
    if is_used_up && own.whole > 0 {
        lines.sized(format!("({} / {})", own.left, own.whole), USUAL, WHITE);
    }
    match price {
        Ok((price, back)) => {
            let words = match (trades.unwrap_or(false), back) {
                (false, false) => ("ui_sell_price", "Sell price: %d"),
                (false, true) => ("ui_return_price", "Return price: %d"),
                (true, false) => ("ui_buying_price", "Buying price: %d"),
                (true, true) => ("ui_reclaim_price", "Reclaim price: %d"),
            };
            lines.count(words, price, 0xcc_bb33);
        }
        // Goods that have to go back first have no price now.
        Err(why) => lines.sized(why, USUAL, UNFIT),
    }
    if own.weight > 0.0 {
        let form = module.word("ui_weight", "Weight: %2.1f");
        lines.sized(put_in(&form, &[format!("{:.1}", own.weight)]), 0.022, WHITE);
    }
    if (kind::HEAD..=kind::HAND).contains(&kind) {
        for (value, key, usual) in [
            (own.head_armor, "ui_plus_value_to_head_armor", "+%d to head armor"),
            (own.body_armor, "ui_plus_value_to_body_armor", "+%d to body armor"),
            (own.leg_armor, "ui_plus_value_to_leg_armor", "+%d to leg armor"),
        ] {
            if value > 0 {
                lines.count((key, usual), value, WHITE);
            }
        }
    }
    if is_weapon(item) {
        lines.strength(item, &own, next.is_some());
        if let Some((other, numbers)) = &next {
            lines.type_of(other, None);
            lines.strength(other, numbers, false);
        }
        if (kind::ONE_HANDED..=kind::POLEARM).contains(&kind) {
            lines.count(("ui_weapon_reach", "Weapon reach: %d"), own.length, WHITE);
        }
    }
    if is_ammo && own.thrust[0] > 0 {
        let more = ["+".to_owned(), own.thrust[0].to_string()];
        lines.say(("ui_value_to_damage", "%c%d to damage"), &more, DAMAGE);
    }
    if kind == kind::SHIELD {
        lines.count(("ui_resistance", "Resistance: %d"), own.body_armor, WHITE);
        // The height of a shield stands where others have the speed of what they shoot.
        let (wide, high) = (own.length, own.missile_speed);
        if high > wide {
            let sizes = [wide, high].map(|own| own.to_string());
            lines.say(("ui_shield_size2", "Size: %dx%d"), &sizes, WHITE);
        } else {
            lines.count(("ui_size", "Size: %d"), wide, WHITE);
        }
        lines.count(("ui_speed_rating", "Speed rating: %d"), own.speed, WHITE);
    }
    if is_food && module.machine.has_food_place() {
        // How good food is stands in the place for the armour of heads.
        let more = format!("{:.1}", own.head_armor as f64 * TASTE);
        lines.say(("ui_value_to_morale", "+%1.1f to party morale"), &[more], 0xa0_f0b0);
    }
    if kind == kind::HORSE {
        lines.count(("ui_armor", "Armor: %d"), own.body_armor, 0xdd_ddff);
        lines.count(("ui_speed", "Speed: %d"), own.missile_speed, WHITE);
        lines.count(("ui_maneuver", "Maneuver: %d"), own.speed, WHITE);
        lines.count(("ui_charge", "Charge: %d"), own.thrust[0], WHITE);
        let points = [own.hit_points.to_string(), own.hit_points.to_string()];
        lines.say(("ui_hit_points", "Hit Points: %d/%d"), &points, WHITE);
    }
    if needed > 0 {
        let skill = skill.and_then(|skill| module.machine.data().skills.get(skill));
        let what = skill.map(|skill| skill.name.trim().to_owned());
        let what = what.unwrap_or_else(|| module.word("ui_strength", "strength"));
        let colour = if able < needed { UNFIT } else { 0x66_ff44 };
        let words = ("ui_requires_value_difficulty", "Requires %s: %d");
        lines.say(words, &[what, needed.to_string()], colour);
    }
    let on_foot = itp::CANT_USE_ON_HORSEBACK | itp::CANT_RELOAD_ON_HORSEBACK;
    #[rustfmt::skip]
    let remarks = [
        (itp::BONUS_AGAINST_SHIELD, "ui_bonus_against_shields", "Bonus against shields", 0xbb_ff22),
        (itp::NO_PARRY, "ui_cant_be_used_to_block", "Can't be used to block", 0xff_6600),
        (on_foot, "ui_cannot_be_used_on_horseback", "Cannot be used on horseback", 0xff_6600),
        (itp::UNBALANCED, "ui_unbalanced", "Unbalanced", 0xee_8800),
        (itp::CRUSH_THROUGH, "ui_can_crush_through_blocks", "Can crush through blocks", 0xff_cc00),
    ];
    // The same bits say something else about other things.
    for (_, key, usual, colour) in remarks.iter().filter(|own| is_weapon(item) && has(item, own.0))
    {
        lines.say((key, usual), &[], *colour);
    }
    for (said, colour) in texts {
        let colour = if colour & WHITE == 0 { WHITE } else { colour & WHITE };
        lines.sized(said, USUAL, colour);
    }
    lines.all
}
