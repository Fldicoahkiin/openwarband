//! The hours of the day, and what each of them brings on the map.

use crate::{
    campaign::{Party, Thing},
    items::ItemPart,
    machine::Machine,
};

/// A skill by `skills.txt`.
const WOUND_TREATMENT: i64 = 11;

/// Points of health that a hero gets back in an hour without any skill, in the middle.
const HEALS: f64 = 0.33;
/// The chance that a wounded soldier is well again behind an hour, and the share of it that goes if everybody is
/// wounded.
const RECOVERS: f64 = 0.02;
const CROWDED: f64 = 0.75;
const BY_SKILL: f64 = 0.2;
/// Wounded of one stack that are looked at one by one.
const MOST_WOUNDED: i64 = 10_000;

/// `imod_lame` in `header_item_modifiers.py`, and the chance for each level of the skill that such a horse gets well.
const LAME: i64 = 30;
const LAME_HEALS: f64 = 0.001;

/// The place of the food among the things of the player.
const FOOD: usize = 9;
/// The chance for each soldier that he eats a portion in an hour, and how much faster that goes with hunger.
const EATS: f64 = 0.02;
const HUNGRY_EATS: f64 = 3.0;
/// How far hunger comes and goes in an hour, how far more a meal helps the hungry, and where hunger begins to count.
const HUNGER: f64 = 0.03;
const MEAL: f64 = 0.1;
const HUNGRY: f64 = 0.1;
/// What an hour adds to the morale for each point of the quality of the food, and what hunger takes away.
const TASTE: f64 = 0.0008;
const HUNGRY_MORALE: f64 = 0.2;

impl Machine {
    /// The hour of the day, from 0 up to below 24.
    pub fn hour_of_day(&self) -> f64 {
        (self.state.campaign.hours + f64::from(self.rules.map.begins)).rem_euclid(24.0)
    }

    pub fn is_night(&self) -> bool {
        let hour = self.hour_of_day();
        !(f64::from(self.rules.map.dawn)..f64::from(self.rules.map.dusk)).contains(&hour)
    }

    /// Another hour has begun.
    pub(crate) fn begin_hour(&mut self) {
        for number in 0..self.state.campaign.parties.len() as i64 {
            self.heal(number);
        }
        if self.feeds() {
            self.eat();
        }
        self.change_weather();
    }

    /// Clouds and haze after another hour. Haze comes in the morning and goes in the afternoon, and there is more of it
    /// below many clouds.
    fn change_weather(&mut self) {
        let hour = self.hour_of_day() as i64;
        let [changes, drifts, varies, gathers] = [(); 4].map(|()| self.state.dice());
        let campaign = &mut self.state.campaign;
        let clouds = campaign.clouds / 100.0 + (changes - 0.5) * 0.1;
        let mut haze = campaign.haze / 100.0;
        let faster = |is_so: bool| if is_so { 1.5 } else { 1.0 };
        let drift = (drifts - 0.1) * 0.05;
        match hour {
            1..=7 if haze < 0.9 => haze += drift * faster(clouds > 0.4),
            11..=17 if haze > 0.1 => haze -= drift * faster(clouds < 0.6),
            _ => {}
        }
        haze += (varies - 0.5) * 0.1 + gathers * (clouds - 0.55) * 0.01;
        campaign.clouds = clouds.clamp(0.0, 1.0) * 100.0;
        campaign.haze = haze.clamp(0.0, 1.0) * 100.0;
    }

    /// Whether soldiers eat what the player has in the place for food. Many modules leave that to their scripts.
    pub(crate) fn feeds(&self) -> bool {
        let off = self.data().settings.get("disable_food_slot");
        off.and_then(|text| text.trim().parse::<f64>().ok()).unwrap_or(0.0) == 0.0
    }

    /// The party of the player eats for an hour, or gets hungry.
    fn eat(&mut self) {
        let campaign = &self.state.campaign;
        let player = campaign.player_troop;
        let mut hunger = campaign.hunger;
        let mut morale = campaign.main().map_or(0.0, |party| party.morale);
        if campaign.rest.is_some_and(|rest| !rest.attackable) {
            self.state.campaign.hunger = (hunger - HUNGER).clamp(0.0, 1.0);
            return;
        }
        let food = campaign.troop(player).and_then(|own| own.things.get(FOOD).copied().flatten());
        if let Some(food) = food {
            let people = campaign.main().map_or(0, |party| Party::size(&party.members));
            let faster = if hunger > HUNGRY { HUNGRY_EATS } else { 1.0 };
            let quality = self.item_part(food.item, ItemPart::HeadArmor);
            let mut left = if food.amount > 0 { food.amount } else { self.whole(food) };
            // Whole portions for sure, and by chance one more. A module can say any number of people and of portions.
            let chance = EATS * people as f64 * faster;
            let eaten = left.min(chance as i64);
            left -= eaten;
            left -= i64::from(left > 0 && self.state.dice() < chance - eaten as f64);
            let rest = (left > 0).then_some(Thing { amount: left, ..food });
            let own = self.state.campaign.troop_mut(player);
            if let Some(place) = own.and_then(|own| own.things.get_mut(FOOD)) {
                *place = rest;
            }
            hunger -= HUNGER;
            hunger -= if hunger > HUNGRY { MEAL } else { 0.0 };
            morale += quality as f64 * TASTE;
        } else {
            hunger += HUNGER;
        }
        morale -= if hunger > HUNGRY { HUNGRY_MORALE } else { 0.0 };
        let campaign = &mut self.state.campaign;
        campaign.hunger = hunger.clamp(0.0, 1.0);
        if let Some(party) = campaign.party_mut(campaign.main_party) {
            party.morale = morale.clamp(0.0, 100.0);
        }
    }

    /// An hour of rest for the wounds of a party that does not fight.
    fn heal(&mut self, number: i64) {
        let is_main = number == self.state.campaign.main_party;
        let Some(party) = self.state.campaign.party(number) else { return };
        if !is_main && !(party.is_enabled() && party.flags & NO_LABEL == 0)
            || self.battle_of(number).is_some()
        {
            return;
        }
        let hides = is_main && self.state.campaign.rest.is_some_and(|rest| !rest.attackable);
        let skill = self.party_skill(number, WOUND_TREATMENT).unwrap_or(0).max(0) as f64;
        let rate = (1.0 + BY_SKILL * skill) * if hides { 2.0 } else { 1.0 };
        self.heal_heroes(number, rate);
        let easier = self.options.campaign_ai as f64;
        let rate = if is_main { rate * (0.75 + 0.25 * easier) } else { rate };
        self.heal_soldiers(number, rate);
        if is_main {
            let rests = self.state.campaign.rest.is_some();
            self.heal_horses(LAME_HEALS * skill * if rests { 1.0 } else { 1.5 });
        }
    }

    fn heal_heroes(&mut self, number: i64, rate: f64) {
        let members = self.state.campaign.party(number).into_iter().flat_map(|p| &p.members);
        let troops: Vec<_> = members.map(|stack| stack.troop).collect();
        for troop in troops {
            let hurt = self.state.campaign.troop(troop).filter(|own| own.is_hero() && own.hurt > 0);
            let Some(most) = hurt.map(|own| own.most_health(&self.rules).max(1)) else { continue };
            let [more, rest] = [(); 2].map(|()| self.state.dice());
            // Health is kept in hundredths, so chance decides about what is left of one.
            let is_player = troop == self.state.campaign.player_troop;
            let eased = if is_player { 3 - self.options.difficulty() } else { 1 } as f64;
            let healed = (more + 0.5) * HEALS * rate * eased * 100.0 / most as f64 + rest;
            if let Some(own) = self.state.campaign.troop_mut(troop) {
                own.hurt = (own.hurt - healed as i64).max(0);
            }
        }
    }

    fn heal_soldiers(&mut self, number: i64, rate: f64) {
        let Some(party) = self.state.campaign.party(number) else { return };
        let is_hero = |troop: i64| self.state.campaign.troop(troop).is_some_and(|t| t.is_hero());
        let mut lists = [&party.members, &party.prisoners].map(|stacks| {
            let wounded = stacks.iter().map(|stack| (stack.wounded, is_hero(stack.troop)));
            wounded.collect::<Vec<_>>()
        });
        let (wounded, people) = (
            party.members.iter().map(|stack| stack.wounded).fold(0, i64::saturating_add),
            Party::size(&party.members).max(1),
        );
        if lists.iter().flatten().all(|(wounded, _)| *wounded <= 0) {
            return;
        }
        let chance = RECOVERS * rate * (1.0 - CROWDED * wounded as f64 / people as f64);
        for (wounded, is_hero) in lists.iter_mut().flatten().filter(|(wounded, _)| *wounded > 0) {
            let tries = if *is_hero { 0 } else { (*wounded).min(MOST_WOUNDED) };
            *wounded -= (0..tries).filter(|_| self.state.dice() < chance).count() as i64;
        }
        if let Some(party) = self.state.campaign.party_mut(number) {
            for (stacks, left) in [&mut party.members, &mut party.prisoners].into_iter().zip(lists)
            {
                for (stack, (wounded, _)) in stacks.iter_mut().zip(left) {
                    stack.wounded = wounded;
                }
            }
        }
    }

    fn heal_horses(&mut self, chance: f64) {
        if chance <= 0.0 {
            return;
        }
        let members = self.state.campaign.main().into_iter().flat_map(|party| &party.members);
        let troops: Vec<_> = members.map(|stack| stack.troop).collect();
        for troop in troops {
            let own = self.state.campaign.troop(troop).filter(|own| own.is_hero());
            let things = own.into_iter().flat_map(|own| own.things.iter().zip(0..));
            let lame = things.filter(|(thing, _)| thing.is_some_and(|t| t.modifier == LAME));
            let lame: Vec<usize> = lame.map(|(_, at)| at).collect();
            for at in lame {
                let heals = self.state.dice() < chance;
                let own = self.state.campaign.troop_mut(troop).filter(|_| heals);
                if let Some(Some(thing)) = own.and_then(|own| own.things.get_mut(at)) {
                    thing.modifier = 0;
                }
            }
        }
    }
}

/// `pf_no_label` in `header_parties.py`.
const NO_LABEL: i64 = 0x8_0000;
