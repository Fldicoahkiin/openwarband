//! Experience: which level it makes, and what somebody learns on the way.

use crate::{
    campaign::{Stack, Troop},
    machine::Machine,
    parameters::Rules,
};
use glam::Vec3Swizzles;
use openwarband_mission::{AgentId, Blow, Kind, Origin, damage};

pub(crate) const HIGHEST: i64 = 63;

/// How good somebody gets with a weapon at most by using it.
const MOST_PRACTISED: f32 = 1000.0;

/// Shares of the experience that a party gets: of a hero in its first row, of any other hero, and of a soldier.
const SHARES: [i64; 3] = [10, 3, 1];

impl Rules {
    /// The experience that a level needs.
    pub fn boundary(&self, level: i64) -> i64 {
        let at = usize::try_from(level - 1).unwrap_or(0).min(self.boundaries.len() - 1);
        self.boundaries[at].saturating_mul(self.experience) / 100
    }

    /// The experience with which a soldier of a level becomes something better, if no script says so.
    fn price_of_rising(&self, level: i64) -> i64 {
        let at = usize::try_from(level + 2).unwrap_or(0).min(self.boundaries.len() - 1);
        (self.boundaries[at] as f64 * 0.006 + 30.0) as i64
    }
}

impl Machine {
    /// Gives experience to somebody, or takes it. Heroes rise by it, and never sink.
    pub(crate) fn teach(&mut self, number: i64, more: i64) {
        let rules = self.rules;
        let Some(troop) = self.state.campaign.troop_mut(number) else { return };
        troop.experience = troop.experience.saturating_add(more).max(0);
        while troop.is_hero()
            && troop.level < HIGHEST
            && troop.experience >= rules.boundary(troop.level + 1)
        {
            troop.level += 1;
            for (points, by_level) in troop.points.iter_mut().zip(rules.points_by_level) {
                *points += by_level;
            }
        }
    }

    /// Whoever has hurt an enemy gets better with his weapon, if he is a hero, and learns from it if the other one falls.
    pub(crate) fn learn_by_blow(&mut self, blow: &Blow, damage: f32, falls: bool) {
        let Some(mission) = self.mission.as_ref().filter(|mission| !mission.online) else { return };
        let (by, to) = (blow.by, blow.to);
        let agents = &mission.agents;
        let people = [by, to].iter().all(|id| agents.kinds[*id] == Kind::Human);
        if !people || damage <= 0.01 || mission.relation(by, to) >= 0 {
            return;
        }
        let (level, arena) = (agents.minds[to].level, mission.arena);
        let Origin { troop, party, .. } = agents.origins[by];
        let way = (agents.frame(to).at - agents.frame(by).at).xy();
        let meets = (mission.over_ground(to) - mission.over_ground(by)).xy();
        let difficulty = blow.missile.map_or(1.0, |_| damage::difficulty(way, meets));
        let weapon = blow.weapon.filter(|_| blow.horse.is_none());
        let which = weapon.and_then(|own| mission.proficiency_for(by, own));
        let is_player = troop == self.state.campaign.player_troop;
        let is_hero = self.state.campaign.troop(troop).is_some_and(Troop::is_hero);
        let [player, hero, soldier] = self.rules.experience_by_blows;
        let factor = match (is_player, is_hero) {
            (true, _) => player,
            (_, true) => hero,
            _ => soldier,
        };
        if falls {
            let more = damage::experience(level, arena, factor);
            if is_hero || is_player {
                self.teach(troop, more);
            } else if let Some(at) = self.state.campaign.party(party).and_then(|own| {
                own.members.iter().position(|stack| stack.troop == troop && stack.count > 0)
            }) {
                self.teach_stack(party, at, more);
            }
        }
        if let Some(which) = which.filter(|_| is_hero || is_player) {
            self.practise(by, troop, which, (damage, level, arena, difficulty));
        }
    }

    fn practise(
        &mut self,
        by: AgentId,
        troop: i64,
        which: usize,
        (damage, level, arena, difficulty): (f32, i32, bool, f32),
    ) {
        let limit = self.proficiency_limit(troop) as f32;
        let Some(own) = self.state.campaign.troop_mut(troop) else { return };
        let Some(points) = own.proficiencies.get_mut(which) else { return };
        let now = *points as f32 + own.practice[which];
        let gets = damage::practice(now, limit, damage, (level, arena), difficulty);
        let now = (now + gets).min(MOST_PRACTISED);
        (*points, own.practice[which]) = (now.floor() as i64, now.fract());
        let points = *points as i32;
        if let Some(mission) = &mut self.mission {
            mission.agents.able[by].proficiencies[which] = points;
        }
    }

    /// The shares of each row of a party, and all that they are divided by.
    fn shares(&self, party: i64) -> (Vec<i64>, i64) {
        let campaign = &self.state.campaign;
        let members = campaign.party(party).map_or(&[][..], |party| &party.members);
        let is_hero = |stack: &Stack| campaign.troop(stack.troop).is_some_and(Troop::is_hero);
        let [first, hero, soldier] = SHARES;
        let share = |(at, stack): (usize, &Stack)| match (is_hero(stack), at) {
            (true, 0) => first,
            (true, _) => hero * stack.count,
            _ => soldier * stack.count,
        };
        let shares: Vec<_> = members.iter().enumerate().map(share).collect();
        let all = shares.iter().sum::<i64>().max(1);
        (shares, all)
    }

    /// Shares experience out over a party, by [`crate::CampaignLaws::teach`].
    pub(crate) fn teach_party(&mut self, party: i64, more: i64) {
        let (shares, all) = self.shares(party);
        for (at, share) in shares.into_iter().enumerate() {
            let share = (self.laws.teach.run)(more, share, all);
            self.teach_stack(party, at, share);
        }
    }

    /// The experience with which a soldier of a troop becomes something better, or nothing if he cannot.
    fn rising_price(&mut self, number: i64) -> Option<i64> {
        let troop = self.state.campaign.troop(number).filter(|own| !own.is_hero())?;
        let level = (troop.upgrades[0] > 0).then_some(troop.level)?;
        let said = self.consult("game_get_upgrade_xp", &[number]);
        Some(said.unwrap_or_else(|| self.rules.price_of_rising(level)).max(0))
    }

    /// Gives experience to a hero, or to a row of soldiers who can become something better. What they have beyond that is
    /// lost. The answer is the price for one of them.
    pub(crate) fn teach_stack(&mut self, party: i64, at: usize, more: i64) -> Option<i64> {
        let stack = self.state.campaign.party(party).and_then(|party| party.members.get(at));
        let troop = stack.map(|stack| stack.troop)?;
        if self.state.campaign.troop(troop).is_some_and(|troop| troop.is_hero()) {
            self.teach(troop, more);
            return None;
        }
        let price = self.rising_price(troop)?;
        let stack = self.state.campaign.party_mut(party)?.members.get_mut(at)?;
        let most = price.saturating_mul(stack.count);
        stack.experience = stack.experience.saturating_add(more).clamp(0, most.max(0));
        Some(price)
    }

    /// How many of a stack have enough experience to become something better, and the price for one of them.
    pub fn upgradeable(&mut self, party: i64, at: usize) -> (i64, i64) {
        let stack = self.state.campaign.party(party).and_then(|p| p.members.get(at)).copied();
        let Some(stack) = stack.filter(|stack| stack.count > 0) else { return (0, 0) };
        self.rising_price(stack.troop).map_or((0, 0), |price| (ready(&stack, price), price))
    }

    /// Shares experience out over a party, more or less by chance, and makes something better of everybody who has enough
    /// of it then. The way is the first one, the second one, or 0 for one by chance.
    pub(crate) fn raise_party(&mut self, party: i64, more: i64, way: i64) {
        let way = match way {
            1 => 0,
            2 => 1,
            _ => self.state.random_between(0, 2) as usize,
        };
        let (shares, all) = self.shares(party);
        // The large share is that of the player in the sum, whoever is first.
        let first = self.state.campaign.party(party).and_then(|own| own.members.first()).copied();
        let player = self.state.campaign.player_troop;
        let is_other = first.is_some_and(|first| first.troop != player) && shares[0] == SHARES[0];
        let all = if is_other { all - SHARES[0] + SHARES[1] } else { all };
        let prices: Vec<_> = (shares.iter().enumerate())
            .map(|(at, share)| {
                let chance = self.state.random_between(7_500, 12_501) as f64 / 10_000.0;
                let share = (self.laws.teach.run)(more, *share, all) as f64 * chance;
                self.teach_stack(party, at, share as i64)
            })
            .collect();
        for (at, price) in prices.into_iter().enumerate() {
            let stack = self.state.campaign.party(party).and_then(|p| p.members.get(at)).copied();
            let Some((stack, price)) = stack.zip(price) else { continue };
            let ways = self.state.campaign.troop(stack.troop).map_or([0; 2], |own| own.upgrades);
            let better = if ways[way] > 0 { ways[way] } else { ways[0] };
            // The numbers of the faces stay where they are, whatever becomes of the rows.
            let Some(own) = self.state.campaign.party_mut(party) else { return };
            let count = ready(&stack, price);
            let is_known = own.members.iter().any(|own| own.troop == better);
            match own.members.get_mut(at).filter(|own| own.count == count && !is_known) {
                Some(own) => (own.troop, own.experience) = (better, 0),
                None => own.rise(at, better, count, price),
            }
        }
        if let Some(own) = self.state.campaign.party_mut(party) {
            own.members.retain(|stack| stack.count > 0);
        }
    }
}

/// How many of a stack have the price.
fn ready(stack: &Stack, price: i64) -> i64 {
    if price == 0 { stack.count } else { (stack.experience / price).min(stack.count) }
}
