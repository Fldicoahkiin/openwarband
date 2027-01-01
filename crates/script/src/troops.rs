//! Operations with troops and what they have.

use crate::{
    campaign::{AT_HAND, Data, Thing, Troop},
    chance::Wanted,
    dealing::IS_MERCHANT,
    machine::{Does, Given, Machine},
    parameters::Rules,
    shown::or,
    state::Kind,
};
use openwarband_mission::Able;

/// `imod_large_bag` in `header_item_modifiers.py`, and how much more is in it.
const LARGE_BAG: i64 = 42;
const LARGER: f64 = 0.13;

/// Kinds of items that are worn or carried in one place only: head, body, feet, hands and horse.
pub(crate) const WORN: [(i64, usize); 5] = [(12, 4), (13, 5), (14, 6), (15, 7), (1, HORSE)];
pub(crate) const HORSE: usize = 8;

/// Kinds of items for the hands: what shoots or is thrown, with its ammunition, and what one fights with.
const THROWN: i64 = 10;
const SHIELD: i64 = 7;
const SHOOTING: [i64; 5] = [8, 9, THROWN, 16, 17];
const POLEARM: [i64; 1] = [4];
const BLADES: [i64; 2] = [2, 3];
const HANDS: usize = 4;

/// `itp_unique` in `header_items.py`: it is not taken away to make room.
const UNIQUE: i64 = 0x1000;
/// `itp_two_handed` in `header_items.py`: no shield goes with it.
const TWO_HANDED: i64 = 0x20_0000;

/// Skills that say who can use something, by the kind of item. For all others it is the strength.
pub(crate) const SKILLED: [(i64, usize); 4] = [(1, 24), (SHIELD, 26), (8, 33), (THROWN, 34)];

/// A chest or something like it. It keeps its things as they are.
const INACTIVE: i64 = 0x20;

/// The kind of ammunition that belongs to a kind of weapon.
fn ammunition(kind: i64) -> Option<i64> {
    match kind {
        8 => Some(5),
        9 => Some(6),
        16 | 17 => Some(18),
        _ => None,
    }
}

/// Horses that a troop always has.
const GUARANTEED_HORSE: i64 = 0x0100_0000;
const GUARANTEED_RANGED: i64 = 0x0400_0000;
const MOUNTED: i64 = 0x400;
/// What a troop is, such as a man or a woman.
const TYPE: i64 = 0xf;

const INVENTORY_MANAGEMENT: usize = 12;
pub(crate) const WEAPON_MASTER: usize = 27;
const IRONFLESH: usize = 36;

/// Divisions that an army can have.
pub(crate) const CLASSES: i64 = 9;

/// A skill has four bits in the files.
const HIGHEST_SKILL: i64 = 15;
const MOST_PROFICIENCY: i64 = 999;

/// Places that are drawn at most when room is made in the baggage.
const MOST_DRAWS: usize = 200;

impl Troop {
    /// How many places it has, those at hand included.
    pub fn places(&self, rules: &Rules) -> usize {
        let baggage = rules.baggage + rules.baggage_by_skill * self.skill(INVENTORY_MANAGEMENT);
        let own = AT_HAND + usize::try_from(baggage).unwrap_or(0);
        own.max(self.things.iter().rposition(Option::is_some).map_or(0, |last| last + 1))
    }

    pub(crate) fn skill(&self, number: usize) -> i64 {
        self.skills.get(number).copied().unwrap_or(0).clamp(0, HIGHEST_SKILL)
    }

    /// What counts of it in a mission.
    pub fn able(&self) -> Able {
        let attribute =
            |n: usize| self.attributes.get(n).copied().unwrap_or(0).clamp(0, 1000) as i32;
        let skill = |n: usize| self.skill(n) as i32;
        let proficiency = |n: usize| self.proficiencies.get(n).copied().unwrap_or(0);
        Able {
            strength: attribute(0),
            agility: attribute(1),
            horse_archery: skill(23),
            riding: skill(24),
            athletics: skill(25),
            shield: skill(26),
            power_draw: skill(33),
            power_throw: skill(34),
            power_strike: skill(35),
            proficiencies: std::array::from_fn(|n| proficiency(n).clamp(0, 10_000) as i32),
        }
    }

    pub fn most_health(&self, rules: &Rules) -> i64 {
        let strength = self.attributes.first().copied().unwrap_or(0).min(rules.health_strength);
        rules.health + strength + rules.health_by_ironflesh * self.skill(IRONFLESH)
    }

    /// How much somebody can still take.
    fn health(&self, rules: &Rules) -> i64 {
        let most = self.most_health(rules);
        (most * (100 - self.hurt) + 50).div_euclid(100).clamp(0, most.max(0))
    }

    fn set_health(&mut self, health: i64, rules: &Rules) {
        let most = self.most_health(rules).max(1);
        self.hurt = ((most - health.min(most)) * 100 + most / 2) / most;
    }

    /// Whether the kind of soldier is said to ride.
    pub(crate) fn is_mounted(&self) -> bool {
        self.flags & MOUNTED != 0
    }

    /// Whether it rides on the map: heroes with a horse, and others by their kind.
    pub(crate) fn goes_on_horse(&self) -> bool {
        if self.is_hero() {
            self.things.get(HORSE).is_some_and(Option::is_some)
        } else {
            self.is_mounted()
        }
    }

    /// Whether it always has a horse.
    pub fn rides(&self) -> bool {
        self.flags & (GUARANTEED_HORSE | MOUNTED) != 0
    }

    /// Whether it is too weak to fight.
    pub fn is_wounded(&self, number: i64, rules: &Rules) -> bool {
        let least = if number == 0 { rules.wounded_player } else { rules.wounded_hero };
        self.is_hero() && 100 - self.hurt < least
    }

    /// Takes things out of the baggage until so many places are empty, but for those that `stays` keeps. Those for what it
    /// wears count as well, so a merchant with ten levels of inventory management has a hundred. `draw` gives one of so
    /// many places, and after too many draws the rest stays. Says whether anything had to go.
    pub(crate) fn make_room(
        &mut self,
        wanted: usize,
        places: usize,
        stays: impl Fn(&Thing) -> bool,
        mut draw: impl FnMut(i64) -> i64,
    ) -> bool {
        self.things.resize(self.things.len().max(places), None);
        for draws in 0..MOST_DRAWS {
            let empty = self.things[..places].iter().filter(|own| own.is_none()).count();
            if empty >= wanted || places <= AT_HAND {
                return draws > 0;
            }
            let place = AT_HAND + draw((places - AT_HAND) as i64) as usize;
            self.things[place] = self.things[place].filter(&stays);
        }
        true
    }

    /// The dearest things come first, and of those that cost the same the one with the lower number.
    fn sort_baggage(&mut self, data: &Data) {
        let order = |thing: &Option<Thing>| {
            let price = thing.map_or(0, |thing| data.price(thing) as i64);
            (thing.is_none(), std::cmp::Reverse(price), thing.map(|thing| thing.item))
        };
        self.things.get_mut(AT_HAND..).unwrap_or_default().sort_by_key(order);
    }

    /// Puts something into the first empty place of the baggage. False if there is none.
    pub(crate) fn pack(&mut self, thing: Thing, rules: &Rules) -> bool {
        let places = self.places(rules);
        self.things.resize(self.things.len().max(places), None);
        let empty = self.things[..places].iter().skip(AT_HAND).position(Option::is_none);
        let Some(place) = empty.map(|at| at + AT_HAND) else { return false };
        self.things[place] = Some(thing);
        true
    }
}

fn troop(m: &Machine, v: Given, at: usize) -> Option<&Troop> {
    m.state.campaign.troop(m.get(v, at))
}

fn troop_mut(m: &mut Machine, v: Given, at: usize) -> Option<&mut Troop> {
    let number = m.get(v, at);
    m.state.campaign.troop_mut(number)
}

/// The troop that a value names, or the player if it was left out.
fn troop_or_player(m: &Machine, v: Given, at: usize) -> Option<&Troop> {
    m.state.campaign.troop(if at < v.count { m.get(v, at) } else { 0 })
}

/// Stores something about a troop. Of one that is not there, it is 0.
fn store(m: &mut Machine, v: Given, value: Option<i64>) -> bool {
    m.put(v, 0, value.unwrap_or(0));
    true
}

fn list(values: &[i64], at: i64) -> i64 {
    usize::try_from(at).ok().and_then(|at| values.get(at)).copied().unwrap_or(0)
}

fn raise(values: &mut [i64], at: i64, by: i64) {
    if let Some(value) = usize::try_from(at).ok().and_then(|at| values.get_mut(at)) {
        *value = value.saturating_add(by).max(0);
    }
}

fn cap(values: &mut [i64], at: i64, highest: i64) {
    if let Some(value) = usize::try_from(at).ok().and_then(|at| values.get_mut(at)) {
        *value = (*value).min(highest);
    }
}

fn place(m: &Machine, v: Given) -> Option<Thing> {
    let at = usize::try_from(m.get(v, 2)).ok()?;
    *troop(m, v, 1)?.things.get(at)?
}

/// Changes a place that the troop has.
fn put_place(m: &mut Machine, v: Given, how: impl FnOnce(&mut Option<Thing>)) -> bool {
    let (at, rules) = (usize::try_from(m.get(v, 1)).unwrap_or(usize::MAX), m.rules);
    if let Some(troop) = troop_mut(m, v, 0)
        && at < troop.places(&rules)
    {
        troop.things.resize(troop.things.len().max(at + 1), None);
        how(&mut troop.things[at]);
    }
    true
}

fn add(m: &mut Machine, v: Given, modifier: i64, count: i64) -> bool {
    let (thing, rules) = (Thing { item: m.get(v, 1), modifier, amount: 0 }, m.rules);
    if thing.item >= 0
        && let Some(troop) = troop_mut(m, v, 0)
    {
        // Nobody has more places than this.
        (0..count.min(4096)).all(|_| troop.pack(thing, &rules));
        if troop.equips_itself {
            m.equip(m.get(v, 0));
        }
    }
    true
}

/// Changes something about the troop that the first value names.
fn change(m: &mut Machine, v: Given, how: impl FnOnce(&mut Troop)) -> bool {
    if let Some(troop) = troop_mut(m, v, 0) {
        how(troop);
    }
    true
}

/// The same for what WSE has added, which writes down that there is no such troop.
fn learns(m: &mut Machine, v: Given, how: impl FnOnce(&mut Troop)) -> bool {
    !m.has(Kind::Troop, v, 0) || change(m, v, how)
}

fn points(m: &mut Machine, v: Given, which: usize) -> bool {
    if m.has(Kind::Troop, v, 1) {
        let points = troop(m, v, 1).map(|troop| troop.points[which]);
        store(m, v, points);
    }
    true
}

fn set_points(m: &mut Machine, v: Given, which: usize) -> bool {
    // A number below 0 changes nothing.
    let points = m.get(v, 1);
    learns(m, v, |troop| {
        if points >= 0 {
            troop.points[which] = points;
        }
    })
}

fn set(values: &mut [i64], at: i64, new: i64) {
    if let Some(value) = usize::try_from(at).ok().and_then(|at| values.get_mut(at)) {
        *value = new;
    }
}

/// So many of something, by name.
pub(crate) fn counted(count: i64, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// Something that a troop could take.
#[derive(Clone, Copy, Debug)]
struct Choice {
    place: usize,
    kind: i64,
    value: i64,
    flags: i64,
}

/// Takes out the dearest thing of these kinds, and the first one of those that cost the same.
fn best(left: &mut Vec<Choice>, kinds: &[i64]) -> Option<Choice> {
    let fits = left.iter().enumerate().filter(|(_, own)| kinds.contains(&own.kind));
    let (at, _) = fits.min_by_key(|(at, own)| (std::cmp::Reverse(own.value), *at))?;
    Some(left.remove(at))
}

/// What goes into the hands, in their order. Each round takes something that shoots with its ammunition, a
/// polearm, and a sword or an axe. A shield comes with the first of them that leaves a hand free.
fn in_hands(mut left: Vec<Choice>) -> Vec<Choice> {
    let mut hands: Vec<Choice> = vec![];
    let mut take = |hands: &mut Vec<Choice>, kinds: &[i64]| {
        let own = if hands.len() < HANDS { best(&mut left, kinds) } else { None };
        hands.extend(own);
        own
    };
    let wants_shield = |hands: &[Choice], with: Option<Choice>| {
        let has_free_hand = with.is_some_and(|own| own.flags & TWO_HANDED == 0);
        has_free_hand && hands.iter().all(|own| own.kind != SHIELD)
    };
    loop {
        let before = hands.len();
        let shoots = take(&mut hands, &SHOOTING);
        if shoots.is_none_or(|own| own.kind != THROWN) {
            let kinds: Vec<_> = hands.iter().filter_map(|own| ammunition(own.kind)).collect();
            take(&mut hands, &kinds);
        } else if wants_shield(&hands, shoots) {
            take(&mut hands, &[SHIELD]);
        }
        for kinds in [&POLEARM[..], &BLADES] {
            let fights = take(&mut hands, kinds);
            if wants_shield(&hands, fights) {
                take(&mut hands, &[SHIELD]);
            }
        }
        if hands.len() == before {
            return hands;
        }
    }
}

impl Machine {
    /// How much of a thing there can be, such as arrows in a quiver or bites of bread.
    pub(crate) fn whole(&self, thing: Thing) -> i64 {
        let item = usize::try_from(thing.item).ok().and_then(|item| self.data.items.get(item));
        let most = item.map_or(0, |item| item.ammo.max(0));
        let is_larger = thing.modifier == LARGE_BAG && most > 0;
        let more = if is_larger { ((most as f64 * LARGER).round() as i64).max(1) } else { 0 };
        most.saturating_add(more)
    }

    fn kind_of_item(&self, item: i64) -> i64 {
        let item = usize::try_from(item).ok().and_then(|item| self.data.items.get(item));
        item.map_or(0, |item| item.kind())
    }

    /// Lets a troop put on the best that it has, as in WSE2 1.1.5.9: it takes everything off first, into the first
    /// free places of its baggage, and then chooses by the price. Of things that cost the same, the first one
    /// counts, and nobody takes what he is too weak or too clumsy for.
    pub(crate) fn equip(&mut self, number: i64) {
        let Some(troop) = self.state.campaign.troop_mut(number) else { return };
        if troop.flags & INACTIVE != 0 {
            return;
        }
        let mut things = std::mem::take(&mut troop.things);
        let strength = troop.attributes.first().copied().unwrap_or(0);
        let skills = SKILLED.map(|(kind, skill)| (kind, troop.skill(skill)));
        things.resize(things.len().max(AT_HAND), None);
        for at in 0..=HORSE {
            let Some(thing) = things[at].take() else { continue };
            match things[AT_HAND..].iter().position(Option::is_none) {
                Some(empty) => things[AT_HAND + empty] = Some(thing),
                None => things.push(Some(thing)),
            }
        }
        self.look(things.len());
        let data = self.data.clone();
        let mut left: Vec<Choice> = vec![];
        for (place, thing) in things.iter().enumerate().skip(AT_HAND) {
            let Some(thing) = thing else { continue };
            let item = usize::try_from(thing.item).ok().and_then(|at| data.items.get(at));
            let Some(item) = item else { continue };
            let kind = item.kind();
            let able =
                skills.iter().find(|(of, _)| *of == kind).map_or(strength, |(_, skill)| *skill);
            if able >= item.difficulty {
                let value = data.price(*thing) as i64;
                left.push(Choice { place, kind, value, flags: item.flags });
            }
        }
        let mut taken: Vec<(usize, usize)> = vec![];
        for (kind, at) in WORN {
            taken.extend(best(&mut left, &[kind]).map(|own| (own.place, at)));
        }
        taken.extend(in_hands(left).iter().enumerate().map(|(at, own)| (own.place, at)));
        for (from, to) in taken {
            things.swap(from, to);
        }
        if let Some(troop) = self.state.campaign.troop_mut(number) {
            troop.things = things;
        }
    }
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("main_party_has_troop", |m, v| {
        let troop = m.get(v, 0);
        m.state.campaign.main().is_some_and(|p| p.members.iter().any(|s| s.troop == troop))
    }),
    ("player_has_item", |m, v| {
        let item = m.get(v, 0);
        let player = m.state.campaign.troop(0);
        player.is_some_and(|troop| troop.things.iter().flatten().any(|thing| thing.item == item))
    }),
    ("troop_has_item_equipped", |m, v| {
        let item = m.get(v, 1);
        let at_hand = troop(m, v, 0).map(|troop| troop.things.iter().take(AT_HAND).flatten());
        at_hand.is_some_and(|mut things| things.any(|thing| thing.item == item))
    }),
    ("troop_is_guarantee_ranged", |m, v| {
        troop(m, v, 0).is_some_and(|troop| troop.flags & GUARANTEED_RANGED != 0)
    }),
    ("troop_is_guarantee_horse", |m, v| {
        troop(m, v, 0).is_some_and(|troop| troop.flags & GUARANTEED_HORSE != 0)
    }),
    ("troop_get_class", |m, v| store(m, v, troop(m, v, 1).map(|troop| troop.class))),
    ("troop_set_class", |m, v| {
        let class = m.get(v, 1).clamp(0, 8);
        if let Some(troop) = troop_mut(m, v, 0) {
            troop.class = class;
        }
        true
    }),
    ("troop_set_health", |m, v| {
        let hurt = 100 - m.get(v, 1).clamp(0, 100);
        if let Some(troop) = troop_mut(m, v, 0) {
            troop.hurt = hurt;
        }
        true
    }),
    ("store_troop_health", |m, v| {
        let absolute = m.get(v, 2) != 0;
        let health = |troop: &Troop| {
            let hundredths = 100 - troop.hurt;
            if absolute { troop.most_health(&m.rules) * hundredths / 100 } else { hundredths }
        };
        store(m, v, troop(m, v, 1).map(health))
    }),
    ("troop_is_mounted", |m, v| troop(m, v, 0).is_some_and(Troop::rides)),
    ("add_xp_as_reward", |m, v| {
        m.teach(0, m.get(v, 0));
        true
    }),
    ("add_xp_to_troop", |m, v| {
        m.teach(or(m, v, 1, 0), m.get(v, 0));
        true
    }),
    // Three tries in the original gave 1091, 804 and 799 for 1000.
    ("add_gold_as_xp", |m, v| {
        let [least, most] = m.rules.gold_as_experience;
        let hundredths = m.state.random_between(least, most.max(least) + 1);
        let experience = m.get(v, 0).saturating_mul(hundredths) / 100;
        m.teach(or(m, v, 1, 0), experience);
        true
    }),
    ("get_level_boundary", |m, v| {
        let boundary = m.rules.boundary(m.get(v, 1));
        m.put(v, 0, boundary);
        true
    }),
    ("troop_get_attribute_points", |m, v| points(m, v, 0)),
    ("troop_get_skill_points", |m, v| points(m, v, 1)),
    ("troop_get_proficiency_points", |m, v| points(m, v, 2)),
    ("troop_set_attribute_points", |m, v| set_points(m, v, 0)),
    ("troop_set_skill_points", |m, v| set_points(m, v, 1)),
    ("troop_set_proficiency_points", |m, v| set_points(m, v, 2)),
    ("troop_add_proficiency_points", |m, v| {
        let more = m.get(v, 1);
        change(m, v, |troop| troop.points[2] = troop.points[2].saturating_add(more).max(0))
    }),
    // What he can still take stays as much as it was, unless it is more than he can have now.
    ("troop_set_attribute", |m, v| {
        let (which, value, rules) = (m.get(v, 1), m.get(v, 2).max(0), m.rules);
        learns(m, v, |troop| {
            let health = troop.health(&rules);
            set(&mut troop.attributes, which, value);
            troop.set_health(health, &rules);
        })
    }),
    ("troop_set_skill", |m, v| {
        let (which, rules) = (m.get(v, 1), m.rules);
        let most = usize::try_from(which).ok().and_then(|at| m.data().skills.get(at));
        let value = m.get(v, 2).clamp(0, most.map_or(HIGHEST_SKILL, |skill| skill.most.max(0)));
        learns(m, v, |troop| {
            let (health, before) = (troop.health(&rules), troop.most_health(&rules));
            set(&mut troop.skills, which, value);
            // Somebody who can take more can also take it now.
            let more = (troop.most_health(&rules) - before).max(0);
            troop.set_health(health + more, &rules);
        })
    }),
    ("troop_set_proficiency", |m, v| {
        let (which, value) = (m.get(v, 1), m.get(v, 2).clamp(0, MOST_PROFICIENCY));
        learns(m, v, |troop| set(&mut troop.proficiencies, which, value))
    }),
    ("troop_has_flag", |m, v| {
        let flags = m.get(v, 1);
        !m.has(Kind::Troop, v, 0) || troop(m, v, 0).is_some_and(|own| own.flags & flags != 0)
    }),
    ("troop_set_type", |m, v| {
        let kind = m.get(v, 1) & TYPE;
        change(m, v, |troop| troop.flags = (troop.flags & !TYPE) | kind)
    }),
    ("troop_set_auto_equip", |m, v| {
        let does = m.get(v, 1) != 0;
        change(m, v, |troop| {
            troop.equips_itself = does;
            troop.flags = if does { troop.flags & !IS_MERCHANT } else { troop.flags | IS_MERCHANT };
        })
    }),
    ("troop_sort_inventory", |m, v| {
        let data = m.data.clone();
        if m.has(Kind::Troop, v, 0) {
            troop_mut(m, v, 0).into_iter().for_each(|troop| troop.sort_baggage(&data));
        }
        true
    }),
    ("troop_remove_item", |m, v| {
        let item = m.get(v, 1);
        change(m, v, |troop| {
            let is_it = |place: &&mut Option<Thing>| place.is_some_and(|thing| thing.item == item);
            troop.things.iter_mut().find(is_it).into_iter().for_each(|place| *place = None);
        })
    }),
    ("troop_inventory_slot_get_item_amount", |m, v| {
        let left = |thing: Thing| if thing.amount > 0 { thing.amount } else { m.whole(thing) };
        let amount = place(m, v).map_or(0, left);
        m.put(v, 0, amount);
        true
    }),
    ("troop_inventory_slot_get_item_max_amount", |m, v| {
        let most = place(m, v).map_or(0, |thing| m.whole(thing));
        m.put(v, 0, most);
        true
    }),
    ("troop_loot_troop", |m, v| {
        m.loot(m.get(v, 0), m.get(v, 1), m.get(v, 2));
        true
    }),
    ("store_free_inventory_capacity", |m, v| {
        let free = troop_or_player(m, v, 1).map(|troop| {
            let full = troop.things.iter().skip(AT_HAND).flatten().count();
            (troop.places(&m.rules) - AT_HAND - full) as i64
        });
        store(m, v, free)
    }),
    // How much a soldier is worth in a fight. The player has no number.
    ("store_troop_value", |m, v| {
        let number = m.get(v, 1);
        let value = |level: i64| (level * level + 10 * level + 64 + 2) / 5;
        store(m, v, troop(m, v, 1).filter(|_| number != 0).map(|troop| value(troop.level)))
    }),
    ("troop_set_note_available", |m, v| {
        let known = m.get(v, 1) != 0;
        if let Some(troop) = troop_mut(m, v, 0) {
            troop.known = known;
        }
        true
    }),
    ("troop_set_name", |m, v| {
        let name = m.short_text(v, 1);
        if let Some(troop) = troop_mut(m, v, 0) {
            troop.name = name;
        }
        true
    }),
    ("troop_set_plural_name", |m, v| {
        let name = m.short_text(v, 1);
        if let Some(troop) = troop_mut(m, v, 0) {
            troop.plural = name;
        }
        true
    }),
    ("troop_get_type", |m, v| store(m, v, troop(m, v, 1).map(|troop| troop.flags & TYPE))),
    ("troop_is_hero", |m, v| troop(m, v, 0).is_some_and(Troop::is_hero)),
    ("troop_add_merchandise", |m, v| {
        let number = m.get(v, 0);
        let bought = m.answers.as_mut().map(|answers| answers.baggage(number));
        let Some(bought) = bought else {
            let wanted = Wanted { kind: m.get(v, 1), faction: None, count: m.get(v, 2) };
            m.stock(number, wanted);
            return true;
        };
        if let Some(troop) = troop_mut(m, v, 0) {
            troop.things.fill(None);
            for (place, thing) in bought {
                troop.things.resize(troop.things.len().max(place + 1), None);
                troop.things[place] = Some(thing);
            }
        }
        true
    }),
    ("troop_add_merchandise_with_faction", |m, v| {
        let (faction, kind, count) = (Some(m.get(v, 1)), m.get(v, 2), m.get(v, 3));
        m.stock(m.get(v, 0), Wanted { kind, faction, count });
        true
    }),
    ("troop_get_xp", |m, v| store(m, v, troop(m, v, 1).map(|troop| troop.experience))),
    ("troop_ensure_inventory_space", |m, v| {
        if !m.has(Kind::Troop, v, 0) {
            return true;
        }
        let wanted = usize::try_from(m.get(v, 1)).unwrap_or(0);
        let (rules, data) = (m.rules, m.data.clone());
        let Some(mut troop) = troop_mut(m, v, 0).map(std::mem::take) else { return true };
        let stays = |thing: &Thing| {
            let item = usize::try_from(thing.item).ok().and_then(|at| data.items.get(at));
            item.is_some_and(|item| item.flags & UNIQUE != 0)
        };
        let draw = |places| m.state.random_between(0, places);
        if troop.make_room(wanted, troop.places(&rules), stays, draw) {
            troop.sort_baggage(&data);
        }
        troop_mut(m, v, 0).into_iter().for_each(|own| *own = std::mem::take(&mut troop));
        true
    }),
    ("troop_raise_attribute", |m, v| {
        let (which, by) = (m.get(v, 1), m.get(v, 2));
        troop_mut(m, v, 0).into_iter().for_each(|troop| raise(&mut troop.attributes, which, by));
        true
    }),
    ("troop_raise_skill", |m, v| {
        let (which, by, data) = (m.get(v, 1), m.get(v, 2), m.data.clone());
        let skill = usize::try_from(which).ok().and_then(|which| data.skills.get(which));
        let highest = skill.map_or(0, |skill| skill.most);
        if let Some(troop) = troop_mut(m, v, 0) {
            raise(&mut troop.skills, which, by);
            cap(&mut troop.skills, which, highest);
        }
        true
    }),
    // It gets no higher than weapon master allows, but what is higher already stays.
    ("troop_raise_proficiency", |m, v| {
        let (which, by, rules) = (m.get(v, 1), m.get(v, 2), m.rules);
        if let Some(troop) = troop_mut(m, v, 0) {
            let limit = rules.proficiency + rules.proficiency_by_skill * troop.skill(WEAPON_MASTER);
            let old = list(&troop.proficiencies, which);
            raise(&mut troop.proficiencies, which, by);
            cap(&mut troop.proficiencies, which, limit.max(old));
        }
        true
    }),
    ("troop_raise_proficiency_linear", |m, v| {
        let (which, by) = (m.get(v, 1), m.get(v, 2));
        troop_mut(m, v, 0).into_iter().for_each(|troop| raise(&mut troop.proficiencies, which, by));
        true
    }),
    ("troop_is_wounded", |m, v| {
        let number = m.get(v, 0);
        troop(m, v, 0).is_some_and(|troop| troop.is_wounded(number, &m.rules))
    }),
    ("troop_add_gold", |m, v| {
        let more = m.get(v, 1);
        if let Some(troop) = troop_mut(m, v, 0) {
            troop.gold = troop.gold.saturating_add(more);
        }
        true
    }),
    ("troop_remove_gold", |m, v| {
        let less = m.get(v, 1);
        if let Some(troop) = troop_mut(m, v, 0) {
            troop.gold = troop.gold.saturating_sub(less).max(0);
        }
        true
    }),
    ("troop_add_item", |m, v| add(m, v, m.get(v, 2), 1)),
    ("troop_clear_inventory", |m, v| {
        if let Some(troop) = troop_mut(m, v, 0) {
            troop.things.iter_mut().skip(AT_HAND).for_each(|thing| *thing = None);
        }
        true
    }),
    ("troop_equip_items", |m, v| {
        m.equip(m.get(v, 0));
        true
    }),
    ("troop_add_items", |m, v| add(m, v, 0, m.get(v, 2))),
    ("troop_remove_items", |m, v| {
        let (item, mut count) = (m.get(v, 1), m.get(v, 2));
        let index = usize::try_from(item).unwrap_or(usize::MAX);
        let value = m.data.items.get(index).map_or(0, |item| item.value);
        let mut cost = 0;
        if let Some(troop) = troop_mut(m, v, 0) {
            for place in &mut troop.things {
                if count > 0 && place.is_some_and(|thing| thing.item == item) {
                    *place = None;
                    count -= 1;
                    cost += value;
                }
            }
        }
        m.state.registers[0] = cost;
        true
    }),
    ("troop_get_inventory_capacity", |m, v| {
        store(m, v, troop(m, v, 1).map(|troop| troop.places(&m.rules) as i64))
    }),
    ("troop_get_inventory_slot", |m, v| {
        m.put(v, 0, place(m, v).map_or(-1, |thing| thing.item));
        true
    }),
    ("troop_set_inventory_slot", |m, v| {
        let item = m.get(v, 2);
        if !m.has(Kind::Troop, v, 0) || item >= 0 && !m.has(Kind::Item, v, 2) {
            return true;
        }
        let thing = Thing { item, modifier: 0, amount: 0 };
        put_place(m, v, |place| *place = (item >= 0).then_some(thing))
    }),
    ("troop_set_inventory_slot_modifier", |m, v| {
        let modifier = m.get(v, 2);
        put_place(m, v, |place| {
            place.iter_mut().for_each(|thing| thing.modifier = modifier);
        })
    }),
    ("troop_inventory_slot_set_item_amount", |m, v| {
        // More than there can be is all of it, and none of it leaves the place empty.
        let (at, left) = (m.get(v, 1), m.get(v, 2));
        let thing = troop(m, v, 0).and_then(|own| *own.things.get(usize::try_from(at).ok()?)?);
        let item = thing.and_then(|thing| m.data().items.get(usize::try_from(thing.item).ok()?));
        let most = item.map_or(i64::MAX, |item| item.ammo.max(0));
        m.has(Kind::Troop, v, 0);
        put_place(m, v, |place| match left {
            ..=0 => *place = None,
            left => place.iter_mut().for_each(|thing| thing.amount = left.min(most)),
        })
    }),
    ("troop_get_inventory_slot_modifier", |m, v| {
        m.put(v, 0, place(m, v).map_or(0, |thing| thing.modifier));
        true
    }),
    ("troop_set_faction", |m, v| {
        let faction = m.get(v, 1);
        if let Some(troop) = troop_mut(m, v, 0) {
            troop.faction = faction;
        }
        true
    }),
    ("troop_set_age", |m, v| {
        let age = m.get(v, 1).clamp(0, 99);
        m.has(Kind::Troop, v, 0);
        if let Some(troop) = troop_mut(m, v, 0) {
            troop.age = age;
        }
        true
    }),
    ("troop_get_upgrade_troop", |m, v| {
        let path = usize::try_from(m.get(v, 2)).unwrap_or(usize::MAX);
        let next = troop(m, v, 1).and_then(|troop| troop.upgrades.get(path)).copied();
        m.put(v, 0, next.filter(|next| *next > 0).unwrap_or(-1));
        true
    }),
    ("item_get_type", |m, v| store(m, v, Some(m.kind_of_item(m.get(v, 1))))),
    ("store_troop_gold", |m, v| store(m, v, troop(m, v, 1).map(|troop| troop.gold))),
    ("store_item_kind_count", |m, v| {
        let item = m.get(v, 1);
        let count = |troop: &Troop| {
            troop.things.iter().flatten().filter(|thing| thing.item == item).count() as i64
        };
        store(m, v, troop_or_player(m, v, 2).map(count))
    }),
    ("store_skill_level", |m, v| {
        if v.count > 2 && !m.has(Kind::Troop, v, 2) {
            return true;
        }
        let (skill, number) = (m.get(v, 1), if v.count > 2 { m.get(v, 2) } else { 0 });
        let own = troop_or_player(m, v, 2).map_or(0, |troop| list(&troop.skills, skill));
        let level = m.with_modifier(number, skill, own);
        store(m, v, Some(level))
    }),
    ("store_character_level", |m, v| {
        store(m, v, troop_or_player(m, v, 1).map(|troop| troop.level))
    }),
    ("store_attribute_level", |m, v| {
        let which = m.get(v, 2);
        store(m, v, troop(m, v, 1).map(|troop| list(&troop.attributes, which)))
    }),
    ("store_troop_faction", |m, v| store(m, v, troop(m, v, 1).map(|troop| troop.faction))),
    ("store_proficiency_level", |m, v| {
        let which = m.get(v, 2);
        store(m, v, troop(m, v, 1).map(|troop| list(&troop.proficiencies, which)))
    }),
    ("str_store_troop_name", |m, v| name(m, v, |troop| &troop.name)),
    ("str_store_troop_name_plural", |m, v| name(m, v, |troop| &troop.plural)),
    ("str_store_troop_name_link", |m, v| name(m, v, |troop| &troop.name)),
    ("str_store_troop_name_by_count", |m, v| {
        let count = m.get(v, 2);
        let name = troop(m, v, 1).map(|troop| counted(count, &troop.name, &troop.plural));
        m.put_text(v, 0, name.unwrap_or_default());
        true
    }),
    ("str_store_agent_name", |m, v| {
        let troop = m.troop_of(m.get(v, 1)).and_then(|troop| m.state.campaign.troop(troop));
        let name = troop.map(|troop| troop.name.clone()).unwrap_or_default();
        m.put_text(v, 0, name);
        true
    }),
    ("class_set_name", |m, v| {
        let (class, name) = (m.get(v, 0), m.short_text(v, 1));
        if (0..CLASSES).contains(&class) {
            m.state.campaign.class_names.insert(class, name);
        }
        true
    }),
    ("str_store_class_name", |m, v| {
        let class = m.get(v, 1);
        let own = m.state.campaign.class_names.get(&class).cloned();
        let usual = || match class {
            0 => "Infantry".to_owned(),
            1 => "Archers".to_owned(),
            2 => "Cavalry".to_owned(),
            // The player gives the others a name, and until then they have a number.
            _ => format!("Group {}", class + 1),
        };
        m.put_text(v, 0, own.unwrap_or_else(usual));
        true
    }),
];

fn name(m: &mut Machine, v: Given, which: fn(&Troop) -> &String) -> bool {
    let name = troop(m, v, 1).map(which).cloned().unwrap_or_default();
    m.put_text(v, 0, name);
    true
}
