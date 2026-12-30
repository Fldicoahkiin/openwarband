//! What the engine leaves to chance by itself: who is in a new party and where it stands, what merchants have,
//! and what heroes have learned before the game begins. A record of another engine takes its place, see
//! [`crate::Answers`].

use crate::{
    campaign::{Party, Stack, Thing},
    machine::Machine,
};

/// Points that every hero has beyond his level: attributes, and skills.
const ATTRIBUTES: i64 = 20;
const SKILLS: i64 = 3;

/// What merchants may have, by `header_items.py`.
const MERCHANDISE: i64 = 0x1_0000;

/// Prisoners in a template, by `header_parties.py`.
const PRISONER: i64 = 1;

/// Water, mountains and rivers, by `header_terrain_types.py`. Nobody walks there.
const WATER: [i64; 2] = [0, 8];
const MOUNTAIN: i64 = 1;

/// Places that are tried before the engine gives up.
const TRIES: usize = 200;

/// What kind of ground a place needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Needs {
    Anything,
    Land,
    Water,
}

/// What a script wants from the merchandise of the module.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Wanted {
    pub kind: i64,
    /// Only what this faction has, or everybody.
    pub faction: Option<i64>,
    pub count: i64,
}

impl Machine {
    /// A number from 0 up to below 1.
    fn share(&mut self) -> f64 {
        self.state.random_between(0, 1 << 32) as f64 / f64::from(u32::MAX)
    }

    fn is_ground(&self, place: [f32; 2], needs: Needs) -> bool {
        let Some(ground) = self.data().map.ground(place) else { return false };
        match needs {
            Needs::Anything => true,
            Needs::Land => !WATER.contains(&ground.terrain) && ground.terrain != MOUNTAIN,
            Needs::Water => WATER.contains(&ground.terrain),
        }
    }

    /// A place on the map within a circle, or nothing if there is none of this kind.
    pub(crate) fn place_around(
        &mut self,
        middle: [f32; 2],
        radius: f32,
        needs: Needs,
    ) -> Option<[f32; 3]> {
        for _ in 0..TRIES {
            // Evenly over the circle, and not more in its middle.
            let (far, way) =
                (self.share().sqrt() as f32 * radius, self.share() * std::f64::consts::TAU);
            let place = [middle[0] + far * way.cos() as f32, middle[1] + far * way.sin() as f32];
            if self.is_ground(place, needs) {
                return Some(self.data().map.stand(place));
            }
        }
        None
    }

    /// A place for a party around another place, on the same kind of ground.
    pub(crate) fn place_for_party(&mut self, middle: [f32; 3], radius: f32) -> [f32; 3] {
        let place = [middle[0], middle[1]];
        let needs = if self.is_ground(place, Needs::Water) { Needs::Water } else { Needs::Land };
        self.place_around(place, radius, needs).unwrap_or(middle)
    }

    /// Adds the people of a template to a party, so many of each as its limits allow.
    pub(crate) fn fill_party(&mut self, party: i64, template: i64, turned: bool) {
        let data = self.data.clone();
        let Some(template) = usize::try_from(template).ok().and_then(|at| data.templates.get(at))
        else {
            return;
        };
        let [low, high] = self.state.campaign.spawn_size.map(|hundredths| hundredths.clamp(0, 100));
        for &[troop, least, most, flags] in &template.members {
            let share = self.state.random_between(low, high.max(low) + 1);
            let count = least + (most - least).max(0) * share / 100;
            let Some(party) = self.state.campaign.party_mut(party) else { return };
            let of_prisoners = (flags & PRISONER != 0) != turned;
            let stacks = if of_prisoners { &mut party.prisoners } else { &mut party.members };
            Party::add(stacks, troop, count);
        }
    }

    /// Gives heroes what they have learned up to their level, and has everybody put on what he has.
    pub(crate) fn prepare_troops(&mut self) {
        for number in 0..self.state.campaign.troops.len() as i64 {
            self.learn(number);
            self.equip(number);
        }
    }

    fn learn(&mut self, number: i64) {
        // The player chooses for himself.
        let Some(troop) = self.state.campaign.troop(number).filter(|troop| troop.is_hero()) else {
            return;
        };
        let skills = troop.skills.len().min(self.data().skills.len());
        let (level, attributes) = (troop.level, troop.attributes.len());
        let experience = self.rules.boundary(level);
        let sum = |values: &[i64]| values.iter().sum::<i64>();
        let (known, able) = (sum(&troop.skills), sum(&troop.attributes));
        if let Some(troop) = self.state.campaign.troop_mut(number) {
            troop.experience = troop.experience.max(experience);
        }
        if number == 0 || attributes == 0 || skills == 0 {
            return;
        }
        for _ in able..(level + ATTRIBUTES).min(able + 1000) {
            let which = self.state.random_between(0, attributes as i64) as usize;
            if let Some(troop) = self.state.campaign.troop_mut(number) {
                troop.attributes[which] += 1;
            }
        }
        let data = self.data.clone();
        for _ in known..(level + SKILLS).min(known + 1000) {
            // One that is as high as it can be is passed over.
            for _ in 0..TRIES {
                let which = self.state.random_between(0, skills as i64) as usize;
                let most = data.skills.get(which).map_or(0, |skill| skill.most);
                let Some(troop) = self.state.campaign.troop_mut(number) else { return };
                if troop.skills[which] < most {
                    troop.skills[which] += 1;
                    break;
                }
            }
        }
    }

    /// Picks one of these weights. Nothing weighs less than 0.
    fn pick(&mut self, weights: &[f64]) -> Option<usize> {
        let all: f64 = weights.iter().sum();
        if all.is_nan() || all <= 0.0 {
            return None;
        }
        let mut left = self.share() * all;
        let picked = weights.iter().position(|weight| {
            left -= weight;
            left < 0.0
        });
        picked.or(weights.iter().rposition(|weight| *weight > 0.0))
    }

    /// Picks a modifier that an item may have. `quality` makes good ones more frequent, 100 being as usual.
    pub(crate) fn pick_modifier(&mut self, item: usize, quality: i64) -> i64 {
        let data = self.data.clone();
        let Some(item) = data.items.get(item) else { return 0 };
        let quality = quality.clamp(1, 10_000) as f64 / 100.0;
        let weights: Vec<_> = (0..64)
            .map(|bit| {
                // Without a table of them, all are alike.
                let kind = data.modifiers.get(bit).copied().unwrap_or([1.0, 1.0]);
                let [price, frequency] = kind;
                let share = if price > 1.0 {
                    quality
                } else if price < 1.0 {
                    1.0 / quality
                } else {
                    1.0
                };
                if (item.modifiers >> bit) & 1 == 1 { frequency * share } else { 0.0 }
            })
            .collect();
        self.pick(&weights).unwrap_or(0) as i64
    }

    /// Puts things for sale into the baggage of a merchant.
    pub(crate) fn stock(&mut self, troop: i64, wanted: Wanted) {
        let Wanted { kind, faction, count } = wanted;
        let data = self.data.clone();
        let campaign = &self.state.campaign;
        let (most, quality) = (campaign.dearest_goods, campaign.goods_quality);
        let weights: Vec<_> = (data.items.iter().zip(0..))
            .map(|(item, number)| {
                let theirs = |faction| item.factions.is_empty() || item.factions.contains(&faction);
                let fits = item.kind() == kind
                    && item.flags & MERCHANDISE != 0
                    && faction.is_none_or(theirs)
                    && (most <= 0 || item.value <= most);
                let offered = campaign.offered.get(number).copied().unwrap_or(100);
                if fits { (item.abundance.max(0) * offered.max(0)) as f64 } else { 0.0 }
            })
            .collect();
        for _ in 0..count.clamp(0, 4096) {
            self.spend(weights.len() * 8);
            let Some(item) = self.pick(&weights) else { return };
            let modifier = self.pick_modifier(item, quality);
            let (thing, rules) = (Thing { item: item as i64, modifier, amount: 0 }, self.rules);
            let Some(troop) = self.state.campaign.troop_mut(troop) else { return };
            if !troop.pack(thing, &rules) {
                return;
            }
        }
    }

    /// Lets somebody take things of another one, each with this chance in hundredths. The other one keeps them.
    pub(crate) fn loot(&mut self, to: i64, from: i64, chance: i64) {
        let things = self.state.campaign.troop(from).map_or(vec![], |troop| troop.things.clone());
        for thing in things.into_iter().flatten() {
            if self.state.random_between(0, 100) >= chance {
                continue;
            }
            let modifier =
                usize::try_from(thing.item).map_or(0, |item| self.pick_modifier(item, 100));
            let rules = self.rules;
            let Some(troop) = self.state.campaign.troop_mut(to) else { return };
            if !troop.pack(Thing { item: thing.item, modifier, amount: 0 }, &rules) {
                return;
            }
        }
    }

    /// Shares a party out among another one and all that are attached to it, one after the other. This is a
    /// guess: how the original does it is not known.
    pub(crate) fn share_out(&mut self, party: i64, root: i64) {
        self.look(self.state.campaign.parties.len());
        let campaign = &mut self.state.campaign;
        let group: Vec<_> = (0..campaign.parties.len() as i64)
            .filter(|at| {
                *at == root || campaign.party(*at).is_some_and(|p| p.attached_to == Some(root))
            })
            .filter(|at| *at != party && campaign.party(*at).is_some())
            .collect();
        let Some(given) = campaign.party_mut(party).filter(|_| !group.is_empty()) else { return };
        let (members, prisoners) =
            (std::mem::take(&mut given.members), std::mem::take(&mut given.prisoners));
        let mut turn = 0;
        for (stacks, of_prisoners) in [(members, false), (prisoners, true)] {
            for Stack { troop, count, .. } in stacks {
                let parties = group.len() as i64;
                for (at, number) in group.iter().enumerate() {
                    // Whoever is next gets one more if it cannot be the same for all.
                    let place = (at as i64 - turn).rem_euclid(parties);
                    let share = count / parties + i64::from(place < count % parties);
                    let Some(party) = campaign.party_mut(*number) else { continue };
                    let to = if of_prisoners { &mut party.prisoners } else { &mut party.members };
                    if share > 0 {
                        Party::add(to, troop, share);
                    }
                }
                turn = (turn + count) % parties;
            }
        }
    }
}
