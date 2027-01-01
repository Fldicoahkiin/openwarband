//! What things and people cost, and what happens when the player pays. The module decides on every price with a
//! script, and hears of what is bought and sold. Without a script, the prices are those of the original program.

use crate::{
    campaign::{AT_HAND, Party, Stack, Thing, Troop},
    dealing::{People, PeopleKind},
    machine::Machine,
    manage::{Rank, Slot},
};
use openwarband_words::{Words, say};

/// `itp_type_goods` and `itp_consumable` in `header_items.py`.
pub(crate) const GOODS: i64 = 11;
pub(crate) const CONSUMABLE: i64 = 0x200_0000;

/// The place of `skl_trade` in the table of skills.
const TRADE: i64 = 0;

/// The faction that the program takes for that of the player.
const PLAYERS: i64 = 0;

/// More than this costs as much as this.
const DEAREST: f64 = 1e15;

pub(crate) fn too_dear(price: i64, gold: i64) -> Words {
    say!("it costs {price}, and there are only {gold}", "要 {price}，只有 {gold}")
}

pub(crate) fn no_room() -> Words {
    say!("there is no room for it", "放不下")
}

fn nothing_there(place: usize) -> Words {
    say!("there is nothing in place {place}", "第 {place} 格是空的")
}

impl Machine {
    pub(crate) fn gold(&self, troop: i64) -> i64 {
        self.state.campaign.troop(troop).map_or(0, |troop| troop.gold)
    }

    /// Nobody looks at how much somebody has. Whoever pays too much owes the rest.
    pub(crate) fn pay(&mut self, from: i64, to: i64, price: i64) {
        for (troop, amount) in [(from, price.saturating_neg()), (to, price)] {
            if let Some(troop) = self.state.campaign.troop_mut(troop) {
                troop.gold = troop.gold.saturating_add(amount);
            }
        }
    }

    /// What a thing is worth without anybody's profit, by its modifier and by how much of it is left.
    pub fn worth(&self, thing: Thing) -> f64 {
        let whole = self.whole(thing);
        let is_used = thing.amount > 0 && thing.amount < whole;
        let is_used = is_used && self.item(thing.item).is_some_and(|i| i.flags & CONSUMABLE != 0);
        let share = if is_used { thing.amount as f64 / whole as f64 } else { 1.0 };
        self.data().price(thing) * share
    }

    /// Nobody trades what is worth nothing.
    pub(crate) fn may_be_traded(&self, thing: Thing) -> Result<(), Words> {
        if self.data().price(thing) < 1.0 {
            return Err(say!("it is worth nothing", "这东西不值钱，不能买卖"));
        }
        Ok(())
    }

    /// The price of a thing between the player and a merchant.
    fn price(&mut self, merchant: i64, thing: Thing, buys: bool) -> i64 {
        let worth = self.worth(thing);
        let script = match buys {
            true => "game_get_item_buy_price_factor",
            false => "game_get_item_sell_price_factor",
        };
        let price = match self.consult(script, &[thing.item, worth as i64]) {
            Some(factor) => (worth * factor as f64 / 100.0).floor(),
            None => self.price_of_the_program(merchant, thing, worth, buys),
        };
        // Nothing is for free.
        price.clamp(1.0, DEAREST) as i64
    }

    fn price_of_the_program(&mut self, merchant: i64, thing: Thing, worth: f64, buys: bool) -> f64 {
        let campaign = &self.state.campaign;
        let kind = self.item(thing.item).map_or(0, |item| item.kind());
        let rates = &campaign.price_rates;
        let rate = |key: (i64, i64)| rates.get(&key).copied().unwrap_or(100).max(0) as f64 / 100.0;
        let worth = worth * rate((0, thing.item)) * rate((1, kind));
        let faction = campaign.troop(merchant).map_or(-1, |troop| troop.faction);
        let liked = (campaign.relation(faction, PLAYERS) as f64 / 100.0).clamp(-1.0, 1.0);
        let skill = self.party_skill(self.state.campaign.main_party, TRADE).unwrap_or(0) as f64;
        let rules = self.rules.trade;
        let margin = match kind {
            GOODS => rules.goods[0] - rules.goods[1] * skill,
            _ => {
                let times = if buys { 1.0 } else { rules.selling };
                rules.margin[0] * (1.0 - rules.margin[1] * skill) * times
            }
        };
        let share = if liked < 0.0 { rules.disliked } else { rules.liked };
        let margin = (margin * (1.0 - share * liked)).max(0.0);
        if buys { worth * (1.0 + margin) } else { worth / (1.0 + margin) }.round()
    }

    pub fn buying_price(&mut self, merchant: i64, thing: Thing) -> i64 {
        self.price(merchant, thing, true)
    }

    pub fn selling_price(&mut self, merchant: i64, thing: Thing) -> i64 {
        self.price(merchant, thing, false)
    }

    pub(crate) fn thing(&self, troop: i64, place: usize) -> Result<Thing, Words> {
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
    /// same money. The answer is the price. While the window for trading with him is open, it is paid when that closes.
    pub fn buy(&mut self, merchant: i64, place: usize, back: bool) -> Result<i64, Words> {
        if self.trades_with(merchant) {
            return self.trade(Slot { troop: merchant, at: place }, None);
        }
        let thing = self.thing(merchant, place)?;
        self.may_be_traded(thing)?;
        let price = self.price(merchant, thing, !back);
        self.hand_over([merchant, self.state.campaign.player_troop], (place, thing), price)?;
        self.tell_module("game_event_buy_item", &[thing.item, back.into()]);
        Ok(price)
    }

    /// The player sells what he has in this place. With `back` he returns what he has just bought.
    pub fn sell(&mut self, merchant: i64, place: usize, back: bool) -> Result<i64, Words> {
        let player = self.state.campaign.player_troop;
        if self.trades_with(merchant) {
            return self.trade(Slot { troop: player, at: place }, None);
        }
        let thing = self.thing(player, place)?;
        self.may_be_traded(thing)?;
        let price = self.price(merchant, thing, back);
        self.hand_over([player, merchant], (place, thing), price)?;
        self.tell_module("game_event_sell_item", &[thing.item, back.into()]);
        Ok(price)
    }

    /// The things that a merchant offers, each with its place and price.
    pub fn offers(&mut self, merchant: i64) -> Vec<(usize, Thing, i64)> {
        let things = self.state.campaign.troop(merchant).map(|troop| troop.things.clone());
        let baggage = things.unwrap_or_default().into_iter().enumerate().skip(AT_HAND);
        baggage
            .filter_map(|(place, thing)| Some((place, thing?)))
            .map(|(place, thing)| (place, thing, self.buying_price(merchant, thing)))
            .collect()
    }

    /// What a soldier of a party costs in a week.
    pub fn wage(&mut self, troop: i64, party: i64) -> i64 {
        let said = self.consult("game_get_troop_wage", &[troop, party]);
        said.unwrap_or_else(|| {
            let rules = self.rules.people;
            let own = self.state.campaign.troop(troop).filter(|own| !own.is_hero());
            let squared = |own: &Troop| own.level.saturating_mul(own.level);
            own.map_or(0, |own| {
                (squared(own) / rules.wage_by_level.max(1)).saturating_add(rules.wage)
            })
        })
    }

    /// What the party of the player costs in a week.
    pub fn total_wage(&mut self) -> i64 {
        if let Some(said) = self.consult("game_get_total_wage", &[]) {
            return said;
        }
        let main = self.state.campaign.main_party;
        let rows = self.state.campaign.main().map_or(vec![], |party| party.members.clone());
        let cost = |(troop, count)| self.wage(troop, main).saturating_mul(count);
        let costs = rows.iter().skip(1).map(|row| (row.troop, row.count)).map(cost);
        costs.fold(0, i64::saturating_add)
    }

    pub fn join_cost(&mut self, troop: i64) -> i64 {
        let said = self.consult("game_get_join_cost", &[troop]);
        let cost = said.unwrap_or_else(|| {
            let [wages, more] = self.rules.people.join;
            let wage = self.wage(troop, self.state.campaign.main_party);
            wage.saturating_mul(wages).saturating_add(more)
        });
        cost.max(0)
    }

    pub fn upgrade_cost(&mut self, troop: i64) -> i64 {
        self.consult("game_get_upgrade_cost", &[troop]).unwrap_or(0).max(0)
    }

    /// How good the morale of a troop is in the player's party: what the module says of it, or that of the party.
    pub fn morale_of(&mut self, troop: i64) -> i64 {
        let said = self.consult("game_get_morale_of_troops_from_faction", &[troop]);
        said.unwrap_or_else(|| self.state.campaign.main().map_or(0, |party| party.morale as i64))
    }

    /// What somebody pays for a prisoner. Nothing if nobody wants this one.
    pub fn prisoner_price(&mut self, troop: i64) -> Option<i64> {
        let wanted = self.consult("game_check_prisoner_can_be_sold", &[troop]).unwrap_or(1) != 0;
        let usual = self.rules.people.prisoner_price;
        wanted.then(|| self.consult("game_get_prisoner_price", &[troop]).unwrap_or(usual).max(0))
    }

    /// The stack of a troop in a party, by its place.
    fn stack_of(&self, party: i64, prisoners: bool, troop: i64) -> Result<Rank, Words> {
        let own = self.state.campaign.party(party);
        let stacks = own.map(|own| if prisoners { &own.prisoners } else { &own.members });
        let is_it = |stack: &Stack| stack.troop == troop;
        let at = stacks.and_then(|stacks| stacks.iter().position(is_it));
        let at = at.ok_or_else(|| say!("there are 0 of them", "那里只有 0 个"))?;
        Ok(Rank { party, prisoners, at })
    }

    /// The player hires people of another party, one after the other, for as long as he can pay and has room. The
    /// answer is what they have cost.
    pub fn hire(&mut self, from: i64, troop: i64, count: i64) -> Result<i64, Words> {
        let rank = self.stack_of(from, false, troop)?;
        let people = self.people_for(PeopleKind::Hire, from);
        Ok(self.lead_over(&people, rank, count)?.1)
    }

    /// The player sells prisoners of his. The answer is what they have brought.
    pub fn sell_prisoners(&mut self, troop: i64, count: i64) -> Result<i64, Words> {
        let rank = self.stack_of(self.state.campaign.main_party, true, troop)?;
        let people = self.people_for(PeopleKind::SellPrisoners, People::NOBODY);
        Ok(self.lead_over(&people, rank, count)?.1)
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
        let (ready, needed) = self.upgradeable(self.state.campaign.main_party, stack);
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
        let (player, gold) = {
            let player = self.state.campaign.player_troop;
            (player, self.gold(player))
        };
        if gold < price {
            return Err(too_dear(price, gold));
        }
        if let Some(party) = self.state.campaign.main_mut() {
            let has_row = party.members.iter().any(|stack| stack.troop == better);
            if count == there && !has_row {
                // All of them at once: the stack becomes the new troop where it stands.
                let own = &mut party.members[stack];
                (own.troop, own.experience) = (better, 0);
            } else if has_row || party.has_room_for_a_row() {
                party.rise(stack, better, count, needed);
                party.members.retain(|stack| stack.count > 0);
            } else {
                return Err(say!("the party has no room for another row", "部队放不下新的一行"));
            }
        }
        self.pay(player, People::NOBODY, price);
        Ok(price)
    }
}

impl Party {
    /// So many of a stack become another troop, for so much experience each: the healthy ones first, and whoever is
    /// wounded stays wounded. An empty stack stays, so that the others keep their places.
    pub(crate) fn rise(&mut self, stack: usize, better: i64, count: i64, needed: i64) {
        let Some(own) = self.members.get_mut(stack) else { return };
        let count = count.clamp(0, own.count);
        let wounded = (count - (own.count - own.wounded)).max(0);
        own.count -= count;
        own.wounded -= wounded;
        own.experience = own.experience.saturating_sub(needed.saturating_mul(count)).max(0);
        Self::add(&mut self.members, better, count);
        if let Some(risen) = self.members.iter_mut().find(|own| own.troop == better) {
            risen.wounded = risen.wounded.saturating_add(wounded).min(risen.count);
        }
    }
}
