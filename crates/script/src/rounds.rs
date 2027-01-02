//! Battles among others on the map. The engine only says when a round is due; what happens in it is for the scripts of
//! the module.

use crate::{
    campaign::{Party, Troop},
    looks,
    machine::Machine,
    travel::{Battle, behaviour},
    triggers::Place,
};

/// `ti_simulate_battle` in `header_triggers.py`.
const SIMULATE: i64 = -5;

/// Hours after a battle until the attacker thinks again of what he wants, and until the defender does.
const RECOVER: [f64; 2] = [0.4, 0.1];

/// Blows that one operation deals at most.
const MOST_BLOWS: i64 = 10_000;

/// A blow fells one of so many beginners, and fewer of those with a higher level. Heroes stand like others with more.
const STANDS: i64 = 15;
const STANDS_BY_LEVEL: f64 = 0.75;
const HERO_STANDS: i64 = 10;
/// Of a hundred who fall, so many are dead.
const DEAD: f64 = 0.65;
/// Points of health that a hero loses who falls.
const FALLS_BY: i64 = 15;

/// `tf_allways_fall_dead` in `header_troops.py`.
pub(crate) const ALWAYS_DIES: i64 = 0x80;

/// Somebody who can still fall.
struct Able {
    party: i64,
    troop: i64,
    count: i64,
    /// The chance that a blow fells him.
    chance: f64,
    is_hero: bool,
    always_dies: bool,
}

impl Machine {
    /// Fights a round of each battle that is due.
    pub(crate) fn fight(&mut self, now: f64) {
        let is_due = |battle: &&Battle| battle.next <= now;
        let due: Vec<_> = self.state.campaign.battles.iter().filter(is_due).copied().collect();
        for Battle { attacker, defender, .. } in due {
            let sides = [defender, attacker];
            let told = self.event(Place::Map, SIMULATE, &sides).unwrap_or(0);
            let ends = match told {
                0 => self.told_by("game_event_simulate_battle", &sides).unwrap_or(0),
                told => told,
            };
            let Some(at) = self.battle_of(attacker) else { continue };
            if ends == 0 {
                let rules = self.rules.map;
                let next =
                    f64::from(rules.round) + f64::from(rules.round_varies) * self.state.dice();
                self.state.campaign.battles[at].next = now + next;
                continue;
            }
            self.end_battle(attacker);
            for (side, recovers) in [attacker, defender].into_iter().zip(RECOVER) {
                let Some(party) = self.state.campaign.party_mut(side) else { continue };
                party.thinks_at = now + recovers;
                let empty = Party::size(&party.members) + Party::size(&party.prisoners) <= 0;
                if empty && !party.is_static() && side != self.state.campaign.main_party {
                    self.count_loss(side, false);
                    self.remove_party(side);
                }
            }
            if let Some(script) = self.program().named("game_event_battle_end") {
                self.run(script, &sides);
            }
        }
    }

    /// The battle of a party is over. Those who came to help go their own way again.
    pub(crate) fn end_battle(&mut self, party: i64) {
        self.look(self.state.campaign.battles.len());
        let Some(at) = self.battle_of(party) else { return };
        let campaign = &mut self.state.campaign;
        let battle = campaign.battles.remove(at);
        let sides = [battle.attacker, battle.defender];
        for (party, number) in campaign.parties.iter_mut().zip(0i64..).filter(|(p, _)| p.active) {
            let helps = party.helps && party.attached_to.is_some_and(|host| sides.contains(&host));
            if helps {
                (party.attached_to, party.helps) = (None, false);
            }
            if helps || sides.contains(&number) {
                party.turn_to(Some((behaviour::HOLD, -1)));
            }
        }
    }

    /// Blows fall on a party and all that are attached to it. Whoever falls is counted in another party.
    pub(crate) fn wound_group(&mut self, party: i64, blows: i64, fallen: i64) {
        if let Some(fallen) = self.state.campaign.party_mut(fallen) {
            fallen.members.clear();
            fallen.prisoners.clear();
        }
        self.look(self.state.campaign.parties.len());
        let group = self.with_guests(party);
        let stacks = group.iter().filter_map(|number| self.state.campaign.party(*number));
        self.look(stacks.map(|party| party.members.len()).sum());
        let mut able = vec![];
        for number in group {
            let campaign = &self.state.campaign;
            let stacks = campaign.party(number).into_iter().flat_map(|party| &party.members);
            able.extend(stacks.filter(|stack| stack.troop != campaign.player_troop).map(|stack| {
                let own = campaign.troop(stack.troop);
                let hero = own.filter(|own| own.is_hero());
                let level = own.map_or(1, |own| own.level).max(0) as f64;
                let stands = (STANDS_BY_LEVEL * level) as i64
                    + STANDS
                    + if hero.is_some() { HERO_STANDS } else { 0 };
                let count = match hero {
                    Some(hero) => i64::from(!hero.is_wounded(stack.troop, &self.rules)),
                    None => stack.count - stack.wounded,
                };
                Able {
                    party: number,
                    troop: stack.troop,
                    count: count.max(0),
                    chance: f64::from(self.rules.map.falls) / stands as f64,
                    is_hero: hero.is_some(),
                    always_dies: own.is_some_and(|own| own.flags & ALWAYS_DIES != 0),
                }
            }));
        }
        let mut left = able.iter().fold(0i64, |sum, able| sum.saturating_add(able.count));
        for _ in 0..blows.clamp(0, MOST_BLOWS) {
            if left == 0 {
                return;
            }
            self.look(able.len());
            let mut which = self.state.random_between(0, left);
            let met = able.iter_mut().find(|able| {
                which -= able.count;
                which < 0
            });
            let Some(met) = met else { return };
            if self.state.dice() >= met.chance {
                continue;
            }
            (met.count, left) = (met.count - 1, left - 1);
            let dies = !met.is_hero && (self.state.dice() < DEAD || met.always_dies);
            self.fell(met, dies, fallen);
        }
    }

    fn fell(&mut self, able: &Able, dies: bool, fallen: i64) {
        let rules = self.rules;
        let campaign = &mut self.state.campaign;
        // Whoever falls has this much less than somebody who could just not stand any more.
        let hurt = |own: &mut Troop| {
            let most = own.most_health(&rules).max(1);
            let left = (most * (100 - own.hurt) / 100).min(rules.wounded_player) - FALLS_BY;
            own.hurt = 100 - left.max(0) * 100 / most;
        };
        if able.is_hero {
            campaign.troop_mut(able.troop).into_iter().for_each(hurt);
        } else {
            self.state.change_party(able.party, looks::NONE, |party| {
                if dies {
                    Party::take(&mut party.members, able.troop, 1);
                } else {
                    let mut stacks = party.members.iter_mut();
                    let stack = stacks.find(|s| s.troop == able.troop && s.wounded < s.count);
                    stack.into_iter().for_each(|stack| stack.wounded += 1);
                }
            });
        }
        if let Some(party) = self.state.campaign.party_mut(fallen) {
            Party::add(&mut party.members, able.troop, 1);
            let stack = party.members.iter_mut().find(|stack| stack.troop == able.troop);
            stack.into_iter().for_each(|stack| stack.wounded += i64::from(!dies));
        }
    }

    /// Counts a party of its template that was beaten.
    pub(crate) fn count_loss(&mut self, party: i64, by_player: bool) {
        let campaign = &mut self.state.campaign;
        let Some(template) = campaign.party(party).map(|party| party.template) else { return };
        if (0..1 << 16).contains(&template) {
            let counts = campaign.template_counts.entry(template).or_default();
            counts[1] += 1;
            counts[2] += i64::from(by_player);
        }
    }
}
