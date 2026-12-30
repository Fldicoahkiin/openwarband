//! Experience: which level it makes, and what somebody learns on the way.

use crate::{
    campaign::{Party, Stack},
    machine::Machine,
    parameters::Rules,
};

pub(crate) const HIGHEST: i64 = 63;

impl Rules {
    /// The experience that a level needs.
    pub fn boundary(&self, level: i64) -> i64 {
        let at = usize::try_from(level - 1).unwrap_or(0).min(self.boundaries.len() - 1);
        self.boundaries[at].saturating_mul(self.experience) / 100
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

    /// Shares experience out over a party: each stack gets as much as it has people. This is a guess: how the
    /// original does it is not known.
    pub(crate) fn teach_party(&mut self, party: i64, more: i64) {
        let Some(party_now) = self.state.campaign.party(party) else { return };
        let (size, stacks) = (Party::size(&party_now.members).max(1), party_now.members.len());
        for at in 0..stacks {
            let count = self.state.campaign.party(party).map_or(0, |party| party.members[at].count);
            let share = (i128::from(more) * i128::from(count) / i128::from(size)) as i64;
            self.teach_stack(party, at, share);
        }
    }

    pub(crate) fn teach_stack(&mut self, party: i64, at: usize, more: i64) {
        let stack = self.state.campaign.party(party).and_then(|party| party.members.get(at));
        let Some(troop) = stack.map(|stack| stack.troop) else { return };
        if self.state.campaign.troop(troop).is_some_and(|troop| troop.is_hero()) {
            return self.teach(troop, more);
        }
        if let Some(party) = self.state.campaign.party_mut(party) {
            let experience = &mut party.members[at].experience;
            *experience = experience.saturating_add(more).max(0);
        }
    }

    /// How many of a stack have enough experience to become something better.
    pub(crate) fn upgradeable(&mut self, party: i64, at: usize) -> i64 {
        let stack = self.state.campaign.party(party).and_then(|p| p.members.get(at)).copied();
        let Some(Stack { troop, count, experience, .. }) = stack else { return 0 };
        let rises = |troop: i64| {
            self.state.campaign.troop(troop).is_some_and(|t| !t.is_hero() && t.upgrades[0] > 0)
        };
        if !rises(troop) || count == 0 {
            return 0;
        }
        let needed = self.consult("game_get_upgrade_xp", &[troop]).unwrap_or(0);
        if needed <= 0 { count } else { (experience / needed).min(count) }
    }

    /// Makes something better of everybody who has enough experience. The way is the first one, the second
    /// one, or 0 for one by chance.
    pub(crate) fn upgrade_party(&mut self, party: i64, way: i64) {
        let stacks = self.state.campaign.party(party).map_or(0, |party| party.members.len());
        for at in 0..stacks {
            let count = self.upgradeable(party, at);
            let stack = self.state.campaign.party(party).and_then(|p| p.members.get(at)).copied();
            let Some(stack) = stack.filter(|_| count > 0) else { continue };
            let ways =
                self.state.campaign.troop(stack.troop).map_or([0; 2], |troop| troop.upgrades);
            let way = match way {
                1 => 0,
                2 => 1,
                _ => self.state.random_between(0, 2) as usize,
            };
            let better = if ways[way] > 0 { ways[way] } else { ways[0] };
            let needed = self.consult("game_get_upgrade_xp", &[stack.troop]).unwrap_or(0).max(0);
            let Some(party) = self.state.campaign.party_mut(party) else { return };
            // The script may have changed the party.
            let now = party.members.get_mut(at).filter(|now| now.troop == stack.troop);
            let Some(stack) = now else { continue };
            let count = count.min(stack.count);
            stack.count -= count;
            stack.wounded = stack.wounded.min(stack.count);
            stack.experience = stack.experience.saturating_sub(needed.saturating_mul(count));
            Party::add(&mut party.members, better, count);
        }
        if let Some(party) = self.state.campaign.party_mut(party) {
            party.members.retain(|stack| stack.count > 0);
        }
    }
}
