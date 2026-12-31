//! How fast parties are on the map.

use crate::{
    campaign::{AT_HAND, Item, Party, Stack, Troop},
    machine::Machine,
};

/// Skills by `skills.txt`.
pub(crate) const PATHFINDING: i64 = 14;
const RIDING: usize = 24;
const ATHLETICS: usize = 25;

/// What a soldier on foot makes with each level of athletics, and somebody who rides with riding.
const STEP: f64 = 6.9;
const STEP_BY_SKILL: f64 = 0.04;
/// The same without any skill, for soldiers and heroes, on foot and on a horse.
const ON_FOOT: [f64; 2] = [1.0, 1.05];
const ON_A_HORSE: [f64; 2] = [1.2, 1.25];
/// The slowest of them count for so much, and the average for the rest.
const SLOWEST: f64 = 0.2;
/// A party is as slow as if it had so many people more.
const CROWD: f64 = 16.0;
/// Each spare horse carries as much as so many people, and there are a few hands more than people.
const HORSE_CARRIES: f64 = 4.0;
const HANDS: f64 = 3.0;
/// What the best morale adds to the usual one of 50, and the worst takes away.
const MORALE: f64 = 0.025;
/// The share of its speed that a party loses when it starves.
const HUNGER: f64 = 0.1;

/// Kinds of items by `header_items.py`.
const HORSE: i64 = 1;
const GOODS: i64 = 11;
/// Kilograms that each unit of cargo in the flags of a party weighs, and where that stands.
const CARGO: f64 = 50.0;
const CARGO_BITS: u32 = 48;

/// What makes a party fast or slow.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Load {
    /// Everybody, prisoners as well, and how fast they are together.
    people: i64,
    paces: f64,
    slowest: f64,
    prisoners: i64,
    /// Kilograms of goods.
    goods: f64,
    horses: i64,
    morale: f64,
    /// From 0 to 1.
    hunger: f64,
}

impl Load {
    fn add(&mut self, stack: Stack, troop: &Troop) {
        let hero = usize::from(troop.is_hero());
        let (base, skill) = match troop.goes_on_horse() {
            true => (ON_A_HORSE[hero], RIDING),
            false => (ON_FOOT[hero], ATHLETICS),
        };
        let pace = STEP * (base + STEP_BY_SKILL * troop.skill(skill) as f64);
        self.slowest = if self.people == 0 { pace } else { self.slowest.min(pace) };
        self.people = self.people.saturating_add(stack.count);
        self.paces += pace * stack.count as f64;
    }

    /// Units an hour, without path-finding.
    fn speed(&self, speed: f64, weighs: f64) -> f64 {
        if self.people <= 0 {
            return 0.0;
        }
        let people = self.people as f64;
        let average = self.paces / people;
        let free = (self.people - self.prisoners) as f64;
        let hands = people + HANDS + HORSE_CARRIES * self.horses as f64;
        let load = 1.0 + weighs * self.goods / hands;
        let crowd = CROWD + free + (self.prisoners / 2) as f64 + (self.horses / 2) as f64;
        let morale = 1.0 + 2.0 * MORALE * (self.morale / 100.0 - 0.5);
        let pace = (1.0 - SLOWEST) * average + SLOWEST * self.slowest;
        speed * pace * morale * (1.0 - HUNGER * self.hunger) / load / crowd.ln()
    }
}

impl Party {
    /// Units of cargo that its flags say it has.
    pub(crate) fn cargo(&self) -> i64 {
        self.flags >> CARGO_BITS & 0xff
    }
}

impl Machine {
    /// Works out anew how fast a party is by itself, and asks the module what it makes of that.
    pub(crate) fn pace_party(&mut self, number: i64) {
        let rules = self.rules.map;
        let skill = self.party_skill(number, PATHFINDING).unwrap_or(0).max(0);
        let share = self.told_by("game_get_party_speed_multiplier", &[number]).unwrap_or(100);
        let mut load = Load::default();
        let campaign = &self.state.campaign;
        load.morale = campaign.party(number).map_or(0.0, |party| party.morale);
        load.hunger = if number == campaign.main_party { campaign.hunger } else { 0.0 };
        for party in self.with_guests(number).iter().filter_map(|one| campaign.party(*one)) {
            load.goods += party.cargo() as f64 * CARGO;
            load.prisoners += Party::size(&party.prisoners);
            for (stack, is_free) in (party.members.iter().map(|stack| (stack, true)))
                .chain(party.prisoners.iter().map(|stack| (stack, false)))
            {
                let Some(troop) = campaign.troop(stack.troop).filter(|_| stack.count > 0) else {
                    continue;
                };
                load.add(*stack, troop);
                if is_free && troop.is_hero() {
                    let baggage = troop.things.iter().take(troop.places(&self.rules)).skip(AT_HAND);
                    let items = baggage.flatten().filter_map(|thing| self.item_of(thing.item));
                    for item in items {
                        match item.kind() {
                            HORSE => load.horses += 1,
                            GOODS => load.goods += item.weight,
                            _ => {}
                        }
                    }
                }
            }
        }
        let speed = load.speed(rules.speed.into(), rules.load.into());
        let speed = speed * (1.0 + skill as f64 * f64::from(rules.pathfinding));
        if let Some(party) = self.state.campaign.party_mut(number) {
            (party.speed, party.share) = (speed as f32, share);
        }
    }

    fn item_of(&self, item: i64) -> Option<&Item> {
        self.data().items.get(usize::try_from(item).ok()?)
    }

    /// Units that a party goes in an hour now, on this kind of ground.
    pub(crate) fn speed_on(&self, party: &Party, terrain: i64) -> f32 {
        let rules = &self.rules.map;
        let share = party.share.max(0) as f32 / 100.0;
        if party.is_ship() {
            return rules.ship * share;
        }
        let ground = usize::try_from(terrain).ok().and_then(|at| rules.ground.get(at));
        let night = if self.is_night() { rules.night } else { 1.0 };
        party.speed * share * night * ground.copied().unwrap_or(1.0)
    }

    /// Units that a party goes in an hour now on good ground.
    pub fn speed_of(&mut self, number: i64) -> f32 {
        self.pace_party(number);
        let party = self.state.campaign.party(number);
        party.map_or(0.0, |party| self.speed_on(party, PLAIN))
    }
}

/// `rt_plain` in `header_terrain_types.py`.
const PLAIN: i64 = 3;
