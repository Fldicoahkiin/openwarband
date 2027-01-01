//! Operations with kinds of items. What scripts change about them counts for as long as the module is open, whatever
//! campaign is played, and is in no saved game.

use crate::{
    campaign::{Item, Thing},
    machine::{Does, Given, Machine},
    state::Kind,
};
use serde::{Deserialize, Serialize};

/// Kinds of items that shoot or are thrown.
const SHOOTS: [i64; 5] = [8, 9, 10, 16, 17];

/// The damage, and above it how it hurts.
const DAMAGE: i64 = 0xff;

/// A number of an item that scripts can change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ItemPart {
    Thrust,
    Swing,
    HeadArmor,
    BodyArmor,
    LegArmor,
    Speed,
    MissileSpeed,
    /// Red, green and blue of a horse's blood, and the two kinds of particles that it is made of.
    BloodColor,
    Blood,
    MoreBlood,
}

impl Item {
    fn part(&self, part: ItemPart) -> i64 {
        match part {
            ItemPart::Thrust => self.thrust,
            ItemPart::Swing => self.swing,
            ItemPart::HeadArmor => self.head_armor,
            ItemPart::BodyArmor => self.body_armor,
            ItemPart::LegArmor => self.leg_armor,
            ItemPart::Speed => self.speed,
            ItemPart::MissileSpeed => self.missile_speed,
            ItemPart::BloodColor | ItemPart::Blood | ItemPart::MoreBlood => -1,
        }
    }
}

/// What a modifier adds to the numbers of a thing, by `imod_`: damage, speed, armour, and what a shield takes. The
/// program has these, and no module can change them.
const CHANGES: [(i64, [i64; 4]); 20] = [
    (1, [-5, 0, -4, -56]),
    (2, [-3, 0, -3, 0]),
    (3, [-3, -3, 0, 0]),
    (4, [-1, 0, 0, 0]),
    (5, [0, 0, -2, -26]),
    (7, [-2, 0, -1, 0]),
    (10, [1, 0, 0, 0]),
    (13, [3, 3, 0, 0]),
    (14, [4, 0, 0, 0]),
    (17, [5, 1, 0, 0]),
    (18, [2, -2, 3, 10]),
    (19, [3, -3, 0, 0]),
    (21, [0, 0, -3, 0]),
    (22, [0, 0, -2, 0]),
    (24, [0, 0, 1, 0]),
    (25, [0, 0, 2, 47]),
    (26, [0, 0, 3, 0]),
    (27, [0, 0, 4, 83]),
    (29, [0, 0, 6, 155]),
    (32, [0, 0, 0, 5]),
];

/// The same for a horse: its speed, how well it turns, and how hard it charges.
const HORSE_CHANGES: [(i64, [i64; 3]); 5] =
    [(30, [-10, -5, 0]), (31, [-4, -2, 0]), (35, [2, 1, 1]), (36, [4, 2, 2]), (18, [0, 0, 4])];
/// Two modifiers of horses whose speed a module says in `module.ini`.
const SPEED_BY_MODULE: [(i64, &str); 2] =
    [(33, "timid_modifier_speed_bonus"), (34, "meek_modifier_speed_bonus")];

/// `itp_type_horse`, and what a horse takes whose row does not say it.
const HORSE: i64 = 1;
const SHIELD: i64 = 7;
const HORSE_TAKES: i64 = 100;

/// The numbers of a thing with its modifier. What they are about hangs on its kind: the speed of a horse is
/// `missile_speed` in the table, and its `speed` says how well it turns.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Numbers {
    pub weight: f64,
    /// Points, and how they hurt: 0 cuts, 1 pierces, and 2 is blunt.
    pub swing: [i64; 2],
    pub thrust: [i64; 2],
    pub head_armor: i64,
    pub body_armor: i64,
    /// Of what shoots it is how well it hits.
    pub leg_armor: i64,
    pub speed: i64,
    pub missile_speed: i64,
    pub length: i64,
    pub hit_points: i64,
    /// Arrows, portions or points of a shield that are left, and how many there can be.
    pub left: i64,
    pub whole: i64,
}

impl Machine {
    /// The numbers of a thing as they are now, with what its modifier does to them.
    pub fn numbers(&self, thing: Thing) -> Numbers {
        let Some(item) = self.item(thing.item) else { return Numbers::default() };
        let now = |part: ItemPart| self.item_part(thing.item, part);
        let of = |changes: &[(i64, [i64; 4])]| {
            let own = changes.iter().find(|(modifier, _)| *modifier == thing.modifier);
            own.map_or([0; 4], |(_, change)| *change)
        };
        // What is not there does not get better.
        let more =
            |value: i64, by: i64| if value == 0 { 0 } else { value.saturating_add(by).max(0) };
        let [harder, faster, thicker, longer] = of(&CHANGES);
        let hurts = |part: ItemPart| [now(part) & DAMAGE, now(part) >> 8 & 3];
        let (swing, thrust) = (hurts(ItemPart::Swing), hurts(ItemPart::Thrust));
        let mut own = Numbers {
            weight: item.weight,
            swing,
            thrust,
            head_armor: now(ItemPart::HeadArmor),
            body_armor: now(ItemPart::BodyArmor),
            leg_armor: now(ItemPart::LegArmor),
            speed: now(ItemPart::Speed),
            missile_speed: now(ItemPart::MissileSpeed),
            length: item.length,
            hit_points: item.hit_points,
            left: self.left(thing),
            whole: self.whole(thing),
        };
        if item.kind() == HORSE {
            let change = HORSE_CHANGES.iter().find(|(modifier, _)| *modifier == thing.modifier);
            let [speed, turns, charges] = change.map_or([0; 3], |(_, change)| *change);
            let by_module = SPEED_BY_MODULE.iter().find(|(own, _)| *own == thing.modifier);
            let by_module = by_module.and_then(|(_, name)| self.data().settings.get(*name));
            let by_module = by_module.and_then(|text| text.trim().parse::<f64>().ok());
            let speed = speed.saturating_add(by_module.unwrap_or(0.0) as i64);
            own.missile_speed = own.missile_speed.saturating_add(speed).max(1);
            own.speed = own.speed.saturating_add(turns).max(1);
            own.thrust[0] = more(own.thrust[0], charges);
            own.hit_points = if own.hit_points == 0 { HORSE_TAKES } else { own.hit_points };
            own.hit_points = own.hit_points.saturating_add(longer).max(1);
            return own;
        }
        own.swing[0] = more(own.swing[0], harder);
        own.thrust[0] = more(own.thrust[0], harder);
        own.speed = more(own.speed, faster);
        own.head_armor = more(own.head_armor, thicker);
        own.body_armor = more(own.body_armor, thicker);
        own.hit_points = more(own.hit_points, longer);
        if item.kind() == SHIELD {
            own.whole = own.hit_points;
            own.left = if thing.amount == 0 { own.whole } else { own.left.min(own.whole) };
        }
        // How well something hits stands in the place for the armour of legs.
        if !SHOOTS.contains(&item.kind()) {
            own.leg_armor = more(own.leg_armor, thicker);
        }
        own
    }

    /// A number of an item as it is now. One that is not there has 0.
    pub fn item_part(&self, item: i64, part: ItemPart) -> i64 {
        if let Some(changed) = self.changed_items.get(&(item, part)) {
            return *changed;
        }
        let item = usize::try_from(item).ok().and_then(|item| self.data().items.get(item));
        item.map_or(0, |item| item.part(part))
    }

    fn change_item(&mut self, given: Given, part: ItemPart, value: i64) -> bool {
        if self.has(Kind::Item, given, 0) {
            let item = self.get(given, 0);
            self.changed_items.insert((item, part), value);
        }
        true
    }
}

fn item(m: &Machine, v: Given, at: usize) -> Option<&Item> {
    usize::try_from(m.get(v, at)).ok().and_then(|at| m.data().items.get(at))
}

/// Stores something that the table says. Of an item that is not there, nothing is stored.
fn get(m: &mut Machine, v: Given, of: fn(&Item) -> i64) -> bool {
    if m.has(Kind::Item, v, 1) {
        let value = item(m, v, 1).map_or(0, of);
        m.put(v, 0, value);
    }
    true
}

/// The same for what is given in hundredths there. What is less than a unit of the script is cut off.
fn get_hundredths(m: &mut Machine, v: Given, of: fn(&Item) -> i64) -> bool {
    if m.has(Kind::Item, v, 1) {
        let value = item(m, v, 1).map_or(0, of);
        m.put(v, 0, value.saturating_mul(m.state.multiplier) / 100);
    }
    true
}

fn now(m: &mut Machine, v: Given, part: ItemPart, of: fn(i64) -> i64) -> bool {
    if m.has(Kind::Item, v, 1) {
        let value = m.item_part(m.get(v, 1), part);
        m.put(v, 0, of(value));
    }
    true
}

fn set(m: &mut Machine, v: Given, part: ItemPart) -> bool {
    let value = m.get(v, 1);
    m.change_item(v, part, value)
}

/// Changes the damage, or how it hurts. Only the lowest bits of both count.
fn set_damage(m: &mut Machine, v: Given, part: ItemPart, kind: bool) -> bool {
    let (old, value) = (m.item_part(m.get(v, 0), part), m.get(v, 1));
    let new = match kind {
        true => (old & DAMAGE) | (value & 3) << 8,
        false => (old & !DAMAGE) | (value & DAMAGE),
    };
    m.change_item(v, part, new)
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("item_get_weight", |m, v| {
        let weight = item(m, v, 1).map(|item| item.weight);
        !m.has(Kind::Item, v, 1) || m.put_real(v, 0, weight.unwrap_or(0.0))
    }),
    ("item_get_value", |m, v| get(m, v, |item| item.value)),
    ("store_item_value", |m, v| get(m, v, |item| item.value)),
    ("item_get_difficulty", |m, v| get(m, v, |item| item.difficulty)),
    ("item_get_head_armor", |m, v| now(m, v, ItemPart::HeadArmor, |armor| armor)),
    ("item_get_body_armor", |m, v| now(m, v, ItemPart::BodyArmor, |armor| armor)),
    ("item_get_leg_armor", |m, v| now(m, v, ItemPart::LegArmor, |armor| armor)),
    ("item_get_hit_points", |m, v| get(m, v, |item| item.hit_points)),
    ("item_get_weapon_length", |m, v| get(m, v, |item| item.length)),
    ("item_get_speed_rating", |m, v| now(m, v, ItemPart::Speed, |speed| speed)),
    ("item_get_missile_speed", |m, v| now(m, v, ItemPart::MissileSpeed, |speed| speed)),
    ("item_get_max_ammo", |m, v| get(m, v, |item| item.ammo)),
    // Some places of the table mean something else for shields, horses, food and what shoots.
    ("item_get_accuracy", |m, v| now(m, v, ItemPart::LegArmor, |accuracy| accuracy)),
    ("item_get_shield_height", |m, v| get_hundredths(m, v, |item| item.missile_speed)),
    ("item_get_horse_scale", |m, v| {
        get_hundredths(m, v, |item| if item.length > 0 { item.length } else { 100 })
    }),
    ("item_get_horse_speed", |m, v| now(m, v, ItemPart::MissileSpeed, |speed| speed)),
    ("item_get_horse_maneuver", |m, v| now(m, v, ItemPart::Speed, |maneuver| maneuver)),
    ("item_get_food_quality", |m, v| now(m, v, ItemPart::HeadArmor, |quality| quality)),
    ("item_get_abundance", |m, v| get(m, v, |item| item.abundance)),
    ("item_get_thrust_damage", |m, v| now(m, v, ItemPart::Thrust, |thrust| thrust & DAMAGE)),
    ("item_get_thrust_damage_type", |m, v| now(m, v, ItemPart::Thrust, |thrust| thrust >> 8)),
    ("item_get_swing_damage", |m, v| now(m, v, ItemPart::Swing, |swing| swing & DAMAGE)),
    ("item_get_swing_damage_type", |m, v| now(m, v, ItemPart::Swing, |swing| swing >> 8)),
    ("item_get_horse_charge_damage", |m, v| now(m, v, ItemPart::Thrust, |thrust| thrust & DAMAGE)),
    ("item_has_property", |m, v| {
        let property = m.get(v, 1);
        item(m, v, 0).is_some_and(|item| item.flags & property == property)
    }),
    ("item_has_capability", |m, v| {
        let capability = m.get(v, 1);
        item(m, v, 0).is_some_and(|item| item.capabilities & capability == capability)
    }),
    ("item_has_faction", |m, v| {
        let faction = m.get(v, 1);
        item(m, v, 0)
            .is_some_and(|item| item.factions.is_empty() || item.factions.contains(&faction))
    }),
    ("item_has_modifier", |m, v| {
        let modifier = u32::try_from(m.get(v, 1)).ok().and_then(|at| 1i64.checked_shl(at));
        item(m, v, 0).is_some_and(|item| item.modifiers & modifier.unwrap_or(0) != 0)
    }),
    ("item_set_thrust_damage", |m, v| set_damage(m, v, ItemPart::Thrust, false)),
    ("item_set_thrust_damage_type", |m, v| set_damage(m, v, ItemPart::Thrust, true)),
    ("item_set_swing_damage", |m, v| set_damage(m, v, ItemPart::Swing, false)),
    ("item_set_swing_damage_type", |m, v| set_damage(m, v, ItemPart::Swing, true)),
    ("item_set_head_armor", |m, v| set(m, v, ItemPart::HeadArmor)),
    ("item_set_body_armor", |m, v| set(m, v, ItemPart::BodyArmor)),
    ("item_set_leg_armor", |m, v| set(m, v, ItemPart::LegArmor)),
    ("item_set_speed_rating", |m, v| set(m, v, ItemPart::Speed)),
    ("item_set_missile_speed", |m, v| set(m, v, ItemPart::MissileSpeed)),
    ("item_set_horse_blood_color", |m, v| set(m, v, ItemPart::BloodColor)),
    ("item_set_horse_blood_particles", |m, v| {
        let (one, other) = (m.get(v, 1), m.get(v, 2));
        m.change_item(v, ItemPart::Blood, one) && m.change_item(v, ItemPart::MoreBlood, other)
    }),
    ("reset_price_rates", |m, _| {
        m.state.campaign.price_rates.clear();
        true
    }),
    ("set_price_rate_for_item", |m, v| rate(m, v, 0)),
    // Whole kinds stand below 0.
    ("set_price_rate_for_item_type", |m, v| rate(m, v, 1)),
    ("set_merchandise_modifier_quality", |m, v| {
        m.state.campaign.goods_quality = m.get(v, 0);
        true
    }),
    ("str_store_item_name", |m, v| name(m, v, |item| item.name.clone())),
    ("str_store_item_name_plural", |m, v| name(m, v, |item| item.plural.clone())),
    ("str_store_item_name_by_count", |m, v| {
        let count = m.get(v, 2);
        name(m, v, |item| crate::troops::counted(count, &item.name, &item.plural))
    }),
];

fn rate(m: &mut Machine, v: Given, of_kinds: i64) -> bool {
    let (which, rate) = (m.get(v, 0).clamp(0, 1 << 20), m.get(v, 1));
    m.state.campaign.price_rates.insert((of_kinds, which), rate);
    true
}

fn name(m: &mut Machine, v: Given, which: impl Fn(&Item) -> String) -> bool {
    let name = item(m, v, 1).map(which).unwrap_or_default();
    m.put_text(v, 0, name);
    true
}
