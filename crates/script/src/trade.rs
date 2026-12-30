//! What things and people cost, and what happens when the player pays. The module decides on every price with a
//! script, and hears of what is bought and sold.

use crate::{
    campaign::{AT_HAND, Party, Thing},
    machine::Machine,
};
use openwarband_words::{Words, say};

/// The player as a troop.
const PLAYER: i64 = 0;

fn too_dear(price: i64, gold: i64) -> Words {
    say!("it costs {price}, and there are only {gold}", "要 {price}，只有 {gold}")
}

fn no_room() -> Words {
    say!("there is no room for it", "放不下")
}

fn nothing_there(place: usize) -> Words {
    say!("there is nothing in place {place}", "第 {place} 格是空的")
}

impl Machine {
    fn gold(&self, troop: i64) -> i64 {
        self.state.campaign.troop(troop).map_or(0, |troop| troop.gold)
    }

    fn pay(&mut self, from: i64, to: i64, price: i64) {
        for (troop, amount) in [(from, price.saturating_neg()), (to, price)] {
            if let Some(troop) = self.state.campaign.troop_mut(troop) {
                troop.gold = troop.gold.saturating_add(amount).max(0);
            }
        }
    }

    /// What a thing is worth without anybody's profit, by its modifier and the rates that scripts have set.
    pub fn worth(&self, thing: Thing) -> i64 {
        let data = self.data();
        let kind = usize::try_from(thing.item).ok().and_then(|item| data.items.get(item));
        let kind = kind.map_or(0, |item| item.kind());
        let rates = &self.state.campaign.price_rates;
        let rate = |key: (i64, i64)| rates.get(&key).copied().unwrap_or(100) as f64 / 100.0;
        let worth = data.price(thing) * rate((0, thing.item)) * rate((1, kind));
        worth as i64
    }

    fn price(&mut self, thing: Thing, script: &str) -> i64 {
        let factor = self.consult(script, &[thing.item]).unwrap_or(100).max(0);
        // Nothing is for free.
        (i128::from(self.worth(thing)) * i128::from(factor) / 100).clamp(1, i128::from(i64::MAX))
            as i64
    }

    pub fn buying_price(&mut self, thing: Thing) -> i64 {
        self.price(thing, "game_get_item_buy_price_factor")
    }

    pub fn selling_price(&mut self, thing: Thing) -> i64 {
        self.price(thing, "game_get_item_sell_price_factor")
    }

    fn thing(&self, troop: i64, place: usize) -> Result<Thing, Words> {
        let things = self.state.campaign.troop(troop).map(|troop| &troop.things);
        things.and_then(|things| *things.get(place)?).ok_or_else(|| nothing_there(place))
    }

    /// Moves a thing from one to the other for a price. Nothing changes if that cannot be, or if the script that
    /// has said the price has put something else in this place.
    fn hand_over(
        &mut self,
        [from, to]: [i64; 2],
        (place, thing): (usize, Thing),
        price: i64,
    ) -> Result<(), Words> {
        if self.thing(from, place)? != thing {
            return Err(nothing_there(place));
        }
        let gold = self.gold(to);
        if gold < price {
            return Err(too_dear(price, gold));
        }
        let rules = self.rules;
        let packed =
            self.state.campaign.troop_mut(to).is_some_and(|troop| troop.pack(thing, &rules));
        if !packed {
            return Err(no_room());
        }
        if let Some(place) =
            self.state.campaign.troop_mut(from).and_then(|troop| troop.things.get_mut(place))
        {
            *place = None;
        }
        self.pay(to, from, price);
        Ok(())
    }

    /// The player buys what a merchant has in this place. With `back` he takes back what he has just sold, for the
    /// same money. The answer is the price.
    pub fn buy(&mut self, merchant: i64, place: usize, back: bool) -> Result<i64, Words> {
        let thing = self.thing(merchant, place)?;
        let price = if back { self.selling_price(thing) } else { self.buying_price(thing) };
        self.hand_over([merchant, PLAYER], (place, thing), price)?;
        self.tell_module("game_event_buy_item", &[thing.item, back.into()]);
        Ok(price)
    }

    /// The player sells what he has in this place. With `back` he returns what he has just bought.
    pub fn sell(&mut self, merchant: i64, place: usize, back: bool) -> Result<i64, Words> {
        let thing = self.thing(PLAYER, place)?;
        let price = if back { self.buying_price(thing) } else { self.selling_price(thing) };
        self.hand_over([PLAYER, merchant], (place, thing), price)?;
        self.tell_module("game_event_sell_item", &[thing.item, back.into()]);
        Ok(price)
    }

    /// The things that a merchant offers, each with its place and price.
    pub fn offers(&mut self, merchant: i64) -> Vec<(usize, Thing, i64)> {
        let things = self.state.campaign.troop(merchant).map(|troop| troop.things.clone());
        let baggage = things.unwrap_or_default().into_iter().enumerate().skip(AT_HAND);
        baggage
            .filter_map(|(place, thing)| Some((place, thing?)))
            .map(|(place, thing)| (place, thing, self.buying_price(thing)))
            .collect()
    }

    /// What a soldier of a party costs in a week.
    pub fn wage(&mut self, troop: i64, party: i64) -> i64 {
        self.consult("game_get_troop_wage", &[troop, party]).unwrap_or(0)
    }

    /// What the party of the player costs in a week.
    pub fn total_wage(&mut self) -> i64 {
        self.consult("game_get_total_wage", &[]).unwrap_or(0)
    }

    pub fn join_cost(&mut self, troop: i64) -> i64 {
        self.consult("game_get_join_cost", &[troop]).unwrap_or(0).max(0)
    }

    pub fn upgrade_cost(&mut self, troop: i64) -> i64 {
        self.consult("game_get_upgrade_cost", &[troop]).unwrap_or(0).max(0)
    }

    /// What the people of a faction think of the player, in hundredths of their morale.
    pub fn morale_from_faction(&mut self, troop: i64) -> i64 {
        self.consult("game_get_morale_of_troops_from_faction", &[troop]).unwrap_or(0)
    }

    /// What somebody pays for a prisoner. Nothing if nobody wants this one.
    pub fn prisoner_price(&mut self, troop: i64) -> Option<i64> {
        let wanted = self.consult("game_check_prisoner_can_be_sold", &[troop]).unwrap_or(1) != 0;
        wanted.then(|| self.consult("game_get_prisoner_price", &[troop]).unwrap_or(0).max(0))
    }

    /// The player hires people of another party.
    pub fn hire(&mut self, from: i64, troop: i64, count: i64) -> Result<i64, Words> {
        // Both of these run scripts, so the party is looked at only behind them.
        let (each, room) =
            (self.join_cost(troop), self.room(self.state.campaign.main_party, false));
        let people = |party: &Party| {
            party.members.iter().find(|stack| stack.troop == troop).map_or(0, |stack| stack.count)
        };
        let there = self.state.campaign.party(from).map_or(0, people);
        if count <= 0 || there < count {
            return Err(say!("there are {there} of them", "那里只有 {there} 个"));
        }
        let (price, gold) = (each.saturating_mul(count), self.gold(PLAYER));
        if gold < price {
            return Err(too_dear(price, gold));
        }
        if room < count {
            return Err(no_room());
        }
        if let Some(from) = self.state.campaign.party_mut(from) {
            Party::take(&mut from.members, troop, count);
        }
        if let Some(own) = self.state.campaign.main_mut() {
            Party::add(&mut own.members, troop, count);
        }
        self.pay(PLAYER, -1, price);
        Ok(price)
    }

    /// The player sells prisoners of his.
    pub fn sell_prisoners(&mut self, troop: i64, count: i64) -> Result<i64, Words> {
        let price = self.prisoner_price(troop);
        let Some(price) = price else {
            return Err(say!("nobody buys these prisoners", "没有人买这种俘虏"));
        };
        let own = self.state.campaign.main_mut();
        let sold = own.map_or(0, |own| Party::take(&mut own.prisoners, troop, count.max(0)));
        let price = price.saturating_mul(sold);
        self.pay(-1, PLAYER, price);
        Ok(price)
    }

    /// The player lets people of a stack in his party become something better, if they have the experience and he
    /// has the money. `way` is 0 or 1.
    pub fn promote(&mut self, stack: usize, way: usize, count: i64) -> Result<i64, Words> {
        let own = |machine: &Self| {
            let party = machine.state.campaign.main()?;
            party.members.get(stack).map(|stack| (stack.troop, stack.count))
        };
        let Some((troop, _)) = own(self) else { return Err(nothing_there(stack)) };
        let ways = self.state.campaign.troop(troop).map_or([0; 2], |troop| troop.upgrades);
        let better = ways.get(way).copied().filter(|better| *better > 0);
        let ready = self.upgradeable(self.state.campaign.main_party, stack);
        let needed = self.consult("game_get_upgrade_xp", &[troop]).unwrap_or(0).max(0);
        let price = self.upgrade_cost(troop).saturating_mul(count.max(0));
        // The scripts may have changed the party, so it is looked at once more.
        let there = own(self).filter(|(now, _)| *now == troop).map_or(0, |(_, there)| there);
        let Some(better) = better else {
            return Err(say!("they cannot become anything better", "没有更高一级的兵种"));
        };
        let ready = ready.min(there);
        if count <= 0 || ready < count {
            return Err(say!("{ready} of them are ready for that", "能升级的有 {ready} 个"));
        }
        let gold = self.gold(PLAYER);
        if gold < price {
            return Err(too_dear(price, gold));
        }
        if let Some(party) = self.state.campaign.main_mut() {
            party.rise(stack, better, count, needed);
            party.members.retain(|stack| stack.count > 0);
        }
        self.pay(PLAYER, -1, price);
        Ok(price)
    }
}

impl Party {
    /// So many of a stack become another troop, for so much experience each. An empty stack stays, so that the
    /// others keep their places.
    pub(crate) fn rise(&mut self, stack: usize, better: i64, count: i64, needed: i64) {
        let Some(own) = self.members.get_mut(stack) else { return };
        let count = count.clamp(0, own.count);
        own.count -= count;
        own.wounded = own.wounded.min(own.count);
        own.experience = own.experience.saturating_sub(needed.saturating_mul(count)).max(0);
        Self::add(&mut self.members, better, count);
    }
}
