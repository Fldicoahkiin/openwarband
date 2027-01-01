//! The windows of things and of people, as far as they are rules: what lies on the other side, what may go over to it,
//! what is owed, and what has to be answered before one closes. Whoever shows the game draws the one that is open, and
//! has everything that happens in it done here.

use crate::{
    campaign::{AT_HAND, Party, Stack, Thing},
    looks::{self, Looks},
    machine::Machine,
    manage::{Rank, Slot, nobody},
    online::Role,
    trade::{GOODS, no_room, too_dear},
};
use openwarband_words::{Words, say};
use std::ops::Range;

/// The troop and the party that the program takes for the other side if nobody else is there.
pub(crate) const TEMP_TROOP: i64 = 1;
const TEMP_PARTY: i64 = 1;

/// Places for things that are thrown away.
const DUMP: usize = 9;
/// What is worn or held, without the place for food, which only the player has.
const WORN: usize = AT_HAND - 1;
const FOOD: usize = 9;

/// What a slaughtered horse becomes, whatever the module has there.
const MEAT: i64 = 1;

/// Troops up to this number do not dress by themselves when the player has looked at their equipment.
const LAST_UNDRESSED: i64 = 2;

/// `tf_is_merchant` and `tf_unmoveable_in_party_window` in `header_troops.py`.
pub(crate) const IS_MERCHANT: i64 = 0x1000;
const UNMOVEABLE: i64 = 0x1000_0000;
/// `pf_limit_members` in `header_parties.py`.
const LIMITED: i64 = 0x10_0000;

/// Templates of parties for those whom the player leaves behind after a battle: who is free, and who is not.
const RESCUED: i64 = 1;
const ENEMY: i64 = 2;

/// People who go over at one press, at most.
const MOST_AT_ONCE: i64 = 1 << 16;

/// The numbers of both windows for `wse_window_opened`.
const GOODS_WINDOW: i64 = 7;
const PEOPLE_WINDOW: i64 = 8;

/// What lies on the other side in the window of things. The numbers are those of the original.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoodsKind {
    /// Places for what the player throws away.
    Own = 0,
    /// Things that were found.
    Loot = 1,
    Trade = 2,
    Chest = 3,
    /// What somebody else wears.
    Companion = 4,
}

/// What people go over for in the window of the party. The numbers are those of the original.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeopleKind {
    /// The player sends people away.
    Own = 0,
    Exchange = 1,
    SellPrisoners = 2,
    Hire = 3,
    /// Those who were freed or caught in a battle.
    ExchangeWithParty = 4,
    /// The same as the first one, while the player is in a scene.
    OwnInScene = 5,
    /// An exchange in which heroes and whoever leads can go as well.
    ExchangeLeaders = 6,
    Give = 7,
}

impl PeopleKind {
    /// Whether the other side is nobody's party, and only for this window.
    fn has_no_party(self) -> bool {
        matches!(self, Self::Own | Self::OwnInScene | Self::SellPrisoners)
    }
}

/// Something that the player has to answer before the window of things closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asks {
    /// Whether this item in the place for food is to become meat.
    Slaughter(i64),
    /// Whether so many things may be lost.
    Lose(usize),
    /// Whether the merchant, who owes so much and has less, may pay what he has.
    TakeLess { owes: i64, has: i64 },
}

impl Asks {
    fn says(self) -> Words {
        match self {
            Self::Slaughter(_) => {
                say!(
                    "a horse lies with the food: is it to be slaughtered?",
                    "食物栏里有马，要宰掉吗？"
                )
            }
            Self::Lose(count) => {
                say!("{count} things would be lost for good", "有 {count} 件东西会永远丢掉")
            }
            Self::TakeLess { owes, has } => say!(
                "the merchant owes {owes} and has only {has}",
                "商人该付 {owes}，身上只有 {has}"
            ),
        }
    }
}

/// The window of things.
#[derive(Clone, Debug, PartialEq)]
pub struct Goods {
    pub kind: GoodsKind,
    /// The troop whose things are on the other side.
    pub other: i64,
    /// What the player has to pay in the end. He gets it if it is below 0.
    owed: i64,
    /// What has changed hands, each with the price for which it goes back.
    bought: Vec<(Thing, i64)>,
    sold: Vec<(Thing, i64)>,
    asked: Option<Asks>,
    /// The player has agreed to lose things, and to get less than he should.
    agreed: [bool; 2],
}

impl Goods {
    pub fn owed(&self) -> i64 {
        self.owed
    }

    /// What has to be answered now.
    pub fn asked(&self) -> Option<Asks> {
        self.asked
    }
}

/// The window of the party.
#[derive(Clone, Debug, PartialEq)]
pub struct People {
    pub kind: PeopleKind,
    /// The party on the other side.
    pub other: i64,
    /// Whoever pays for prisoners, and is paid for soldiers.
    pub partner: i64,
    /// Members and prisoners of parties, and the money of troops, as they were.
    parties: Vec<(i64, [Vec<Stack>; 2])>,
    gold: Vec<(i64, i64)>,
    /// The numbers from which the faces of the player's people come, as they were.
    looks: Option<Looks>,
}

impl People {
    /// No troop and no party.
    pub(crate) const NOBODY: i64 = -1;
}

/// The window that is open.
#[derive(Clone, Debug, PartialEq)]
pub enum Dealing {
    Goods(Goods),
    People(People),
}

/// Whether somebody in the window of the party would go if the player wants that, and what it costs.
pub type Going = Result<i64, Words>;

impl Party {
    /// Members and prisoners have so many rows together, at most.
    pub(crate) fn has_room_for_a_row(&self) -> bool {
        self.members.len() + self.prisoners.len() < crate::campaign::MOST_STACKS
    }
}

impl Machine {
    /// The window of things or of the party that is open.
    pub fn dealing(&self) -> Option<&Dealing> {
        self.dealing.as_ref()
    }

    fn goods(&self) -> Option<&Goods> {
        match &self.dealing {
            Some(Dealing::Goods(goods)) => Some(goods),
            _ => None,
        }
    }

    /// Why no window can open. There is no campaign as long as others are here.
    fn may_deal(&self) -> Result<(), Words> {
        match self.online.role {
            Role::Alone if self.dealing.is_none() => Ok(()),
            Role::Alone => Err(say!("another window is open", "另一个窗口还开着")),
            _ => Err(say!("there is no campaign here", "这里没有战役")),
        }
    }

    /// Opens the window of things. The module may show something else for it.
    pub fn open_goods(&mut self, kind: GoodsKind, other: i64) -> Result<(), Words> {
        self.may_deal()?;
        let player = self.state.campaign.player_troop;
        let other = if kind == GoodsKind::Own { TEMP_TROOP } else { other };
        // A small module may have nobody to take what is thrown away.
        self.state.campaign.troop(other).ok_or_else(|| nobody(other))?;
        if other == player {
            return Err(say!("both sides are the player", "两边都是玩家自己"));
        }
        let about = if kind == GoodsKind::Own { player } else { other };
        if !self.may_open(GOODS_WINDOW, kind as i64, about) {
            return Ok(());
        }
        if kind == GoodsKind::Own {
            self.empty_dump();
        }
        self.take_from_scene();
        let (bought, sold) = (vec![], vec![]);
        let goods = Goods { kind, other, owed: 0, bought, sold, asked: None, agreed: [false; 2] };
        self.dealing = Some(Dealing::Goods(goods));
        Ok(())
    }

    pub(crate) fn open_goods_by_number(&mut self, kind: i64, other: i64) -> Result<(), Words> {
        use GoodsKind::{Chest, Companion, Loot, Own, Trade};
        let kinds = [Own, Loot, Trade, Chest, Companion];
        let kind = kinds.into_iter().find(|known| *known as i64 == kind);
        self.open_goods(kind.ok_or_else(|| say!("the kinds are 0 to 4", "种类是 0 到 4"))?, other)
    }

    /// The places of the other side that the window of things shows.
    pub fn other_places(&self) -> Range<usize> {
        let Some(goods) = self.goods() else { return 0..0 };
        match goods.kind {
            GoodsKind::Own => AT_HAND..AT_HAND + DUMP,
            GoodsKind::Companion => 0..WORN,
            _ => {
                let other = self.state.campaign.troop(goods.other);
                AT_HAND..other.map_or(AT_HAND, |own| own.places(&self.rules))
            }
        }
    }

    /// Whether the player has a place for food. Many modules leave it to their scripts what soldiers eat.
    pub fn has_food_place(&self) -> bool {
        self.feeds()
    }

    fn empty_dump(&mut self) {
        let Some(own) = self.state.campaign.troop_mut(TEMP_TROOP) else { return };
        own.things.iter_mut().skip(AT_HAND).for_each(|place| *place = None);
    }

    /// Puts what a merchant wears into his baggage, as far as there is room, so that it is for sale.
    pub(crate) fn undress(&mut self, merchant: i64) {
        let rules = self.rules;
        let Some(own) = self.state.campaign.troop_mut(merchant) else { return };
        if own.is_hero() && own.flags & IS_MERCHANT != 0 {
            return;
        }
        for at in 0..AT_HAND.min(own.things.len()) {
            if let Some(thing) = own.things[at]
                && own.pack(thing, &rules)
            {
                own.things[at] = None;
            }
        }
    }

    pub(crate) fn trades_with(&self, merchant: i64) -> bool {
        self.goods().is_some_and(|own| own.kind == GoodsKind::Trade && own.other == merchant)
    }

    /// Whether a thing that goes from here to somebody is bought or sold by that.
    pub(crate) fn crosses_counter(&self, from: Slot, to: i64) -> bool {
        let player = self.state.campaign.player_troop;
        from.troop != to
            && [[from.troop, to], [to, from.troop]]
                .iter()
                .any(|[own, other]| *own == player && self.trades_with(*other))
    }

    /// What a thing costs that goes over the counter of an open trade, and whether it only goes back.
    pub fn price_over(&mut self, thing: Thing, buys: bool) -> Result<(i64, bool), Words> {
        let Some(goods) = self.goods().filter(|own| own.kind == GoodsKind::Trade) else {
            return Err(say!("nobody trades now", "现在没有在买卖"));
        };
        let gone = if buys { &goods.sold } else { &goods.bought };
        if let Some((_, price)) = gone.iter().rfind(|(own, _)| *own == thing) {
            return Ok((*price, true));
        }
        let has_gone = gone.iter().any(|(own, _)| own.item == thing.item);
        let merchant = goods.other;
        // Otherwise somebody could turn his rotten goods into fresh ones.
        if has_gone && self.item(thing.item).is_some_and(|item| item.kind() == GOODS) {
            let words = match buys {
                true => say!(
                    "the goods that were sold have to be taken back first",
                    "要先赎回卖掉的同种货物"
                ),
                false => say!(
                    "the goods that were bought have to be given back first",
                    "要先退回买来的同种货物"
                ),
            };
            return Err(words);
        }
        self.may_be_traded(thing)?;
        let price = match buys {
            true => self.buying_price(merchant, thing),
            false => self.selling_price(merchant, thing),
        };
        Ok((price, false))
    }

    /// Moves a thing over the counter of the open trade: to this place if it is empty, and otherwise into the
    /// baggage. It is paid for when the window closes. The answer is the price.
    pub(crate) fn trade(&mut self, from: Slot, to: Option<usize>) -> Result<i64, Words> {
        let player = self.state.campaign.player_troop;
        let merchant = self.goods().map_or(People::NOBODY, |goods| goods.other);
        let buys = from.troop == merchant;
        let whose = if buys { player } else { merchant };
        let thing = self.thing(from.troop, from.at)?;
        let (price, back) = self.price_over(thing, buys)?;
        // The script that has said the price may have done anything.
        if self.thing(from.troop, from.at)? != thing || !self.trades_with(merchant) {
            return Err(say!("it is gone", "东西已经不在了"));
        }
        let rules = self.rules;
        let to = to.map(|at| Slot { troop: whose, at });
        match to.filter(|slot| self.thing(whose, slot.at).is_err()) {
            Some(slot) => {
                self.may_lie(thing, slot)?;
                self.put_thing(slot, Some(thing));
            }
            None => {
                let own = self.state.campaign.troop_mut(whose);
                if !own.is_some_and(|own| own.pack(thing, &rules)) {
                    return Err(no_room());
                }
            }
        }
        self.put_thing(from, None);
        if let Some(Dealing::Goods(goods)) = &mut self.dealing {
            let (gone, new) = match buys {
                true => (&mut goods.sold, &mut goods.bought),
                false => (&mut goods.bought, &mut goods.sold),
            };
            match gone.iter().rposition(|(own, _)| back && *own == thing) {
                Some(at) => _ = gone.remove(at),
                None => new.push((thing, price)),
            }
            let owed = if buys { price } else { price.saturating_neg() };
            goods.owed = goods.owed.saturating_add(owed);
            // Whatever was asked about the sum before counts no more.
            (goods.asked, goods.agreed) = (None, [false; 2]);
        }
        let script = if buys { "game_event_buy_item" } else { "game_event_sell_item" };
        self.tell_module(script, &[thing.item, back.into()]);
        Ok(price)
    }

    /// Whether the player may leave a trade without having looked at what is owed.
    pub fn owes_nothing(&self) -> bool {
        self.goods().is_none_or(|goods| goods.owed == 0)
    }

    /// Stays in the window, whatever has been asked.
    pub fn stay(&mut self) {
        if let Some(Dealing::Goods(goods)) = &mut self.dealing {
            (goods.asked, goods.agreed) = (None, [false; 2]);
        }
    }

    /// Closes the open window, and pays for what was traded. If something has to be answered first, it stays open and
    /// that is the answer. `agrees` says yes to what has been asked last.
    pub fn close_dealing(&mut self, agrees: bool) -> Result<Option<Asks>, Words> {
        match self.dealing.clone() {
            None => return Ok(None),
            Some(Dealing::Goods(goods)) => {
                if agrees {
                    self.agree();
                } else if goods.asked.is_some() {
                    self.stay();
                }
                let asks = self.unanswered();
                if let Some(Dealing::Goods(own)) = &mut self.dealing {
                    own.asked = asks;
                }
                if asks.is_some() {
                    return Ok(asks);
                }
                self.settle_goods(&goods)?;
                self.dealing = None;
                self.dress_scene(&goods);
            }
            Some(Dealing::People(people)) => {
                self.dealing = None;
                self.leave_people(&people);
            }
        }
        if self.state.campaign.shown.leaves && !self.leads_on() {
            self.jump(None);
        }
        self.back();
        Ok(None)
    }

    /// Closes the open window, with an answer to everything.
    pub(crate) fn leave_window(&mut self, agrees: bool) -> Result<(), Words> {
        if self.dealing.is_none() {
            return Err(say!("no such window is open", "没有打开这样的窗口"));
        }
        let mut asks = self.close_dealing(false)?;
        while let Some(asked) = asks {
            if !agrees {
                self.stay();
                return Err(asked.says());
            }
            asks = self.close_dealing(true)?;
        }
        Ok(())
    }

    /// Does what the player has agreed to.
    fn agree(&mut self) {
        let player = self.state.campaign.player_troop;
        let Some(Dealing::Goods(goods)) = &mut self.dealing else { return };
        match goods.asked.take() {
            Some(Asks::Slaughter(_)) => {
                let meat = Thing { item: MEAT, modifier: 0, amount: 0 };
                let meat = Some(meat).filter(|meat| self.item(meat.item).is_some());
                self.put_thing(Slot { troop: player, at: FOOD }, meat);
            }
            Some(Asks::Lose(_)) => goods.agreed[0] = true,
            Some(Asks::TakeLess { .. }) => goods.agreed[1] = true,
            None => {}
        }
    }

    /// What the player still has to answer before the window of things can close.
    fn unanswered(&self) -> Option<Asks> {
        let goods = self.goods()?;
        let player = self.state.campaign.player_troop;
        let food = self.thing(player, FOOD).ok().map(|thing| thing.item);
        let horse = food.filter(|food| self.item(*food).is_some_and(|item| item.kind() == 1));
        if let Some(horse) = horse {
            return Some(Asks::Slaughter(horse));
        }
        if goods.kind == GoodsKind::Own && !goods.agreed[0] {
            let other = self.state.campaign.troop(goods.other)?;
            let thrown = other.things.iter().skip(AT_HAND).take(DUMP).flatten().count();
            if thrown > 0 {
                return Some(Asks::Lose(thrown));
            }
        }
        let (owes, has) = (goods.owed.saturating_neg(), self.gold(goods.other).max(0));
        (owes > has && !goods.agreed[1]).then_some(Asks::TakeLess { owes, has })
    }

    fn settle_goods(&mut self, goods: &Goods) -> Result<(), Words> {
        let player = self.state.campaign.player_troop;
        match goods.kind {
            GoodsKind::Own => self.empty_dump(),
            GoodsKind::Trade => {
                let gold = self.gold(player);
                if gold < goods.owed {
                    return Err(too_dear(goods.owed, gold));
                }
                // He gives no more than he has.
                let paid = goods.owed.max(self.gold(goods.other).max(0).saturating_neg());
                self.pay(player, goods.other, paid);
            }
            GoodsKind::Companion => {
                let own = self.state.campaign.troop(goods.other);
                let keeps = own.is_some_and(|own| own.is_hero() && own.flags & IS_MERCHANT != 0);
                if goods.other > LAST_UNDRESSED && !keeps {
                    self.equip(goods.other);
                }
            }
            GoodsKind::Loot | GoodsKind::Chest => {}
        }
        Ok(())
    }

    /// Opens the window of the party. The module may show something else for it.
    pub fn open_people(&mut self, kind: PeopleKind, other: i64) -> Result<(), Words> {
        self.may_deal()?;
        let campaign = &self.state.campaign;
        let main = campaign.main_party;
        // The number 0 stands for the party that belongs to nobody.
        let other = if kind.has_no_party() || other == 0 { TEMP_PARTY } else { other };
        if campaign.main().is_none() || other == main || campaign.party(other).is_none() {
            return Err(say!("there is no party {other}", "没有 {other} 号队伍"));
        }
        let partner = campaign.shown.talk.as_ref().map_or(People::NOBODY, |talk| talk.with.troop);
        if !self.may_open(PEOPLE_WINDOW, kind as i64, partner) {
            return Ok(());
        }
        let campaign = &mut self.state.campaign;
        if kind.has_no_party()
            && let Some(nobodys) = campaign.party_mut(other)
        {
            nobodys.members.clear();
            nobodys.prisoners.clear();
        }
        let rows = |number: i64| {
            let party = campaign.party(number)?;
            Some((number, [party.members.clone(), party.prisoners.clone()]))
        };
        let parties = [main, other].into_iter().filter_map(rows).collect();
        let gold = |troop: i64| Some((troop, campaign.troop(troop)?.gold));
        let gold = [campaign.player_troop, partner].into_iter().filter_map(gold).collect();
        let looks = Some(self.state.looks().clone());
        self.dealing = Some(Dealing::People(People { kind, other, partner, parties, gold, looks }));
        Ok(())
    }

    pub(crate) fn open_people_by_number(&mut self, kind: i64, other: i64) -> Result<(), Words> {
        use PeopleKind::{
            Exchange, ExchangeLeaders, ExchangeWithParty, Give, Hire, Own, OwnInScene,
            SellPrisoners,
        };
        let kinds = [
            Own,
            Exchange,
            SellPrisoners,
            Hire,
            ExchangeWithParty,
            OwnInScene,
            ExchangeLeaders,
            Give,
        ];
        let kind = kinds.into_iter().find(|known| *known as i64 == kind);
        self.open_people(kind.ok_or_else(|| say!("the kinds are 0 to 7", "种类是 0 到 7"))?, other)
    }

    /// What counts for people who go over: the open window if it is about this, or else this kind with this party.
    pub(crate) fn people_for(&self, kind: PeopleKind, other: i64) -> People {
        if let Some(Dealing::People(open)) = &self.dealing {
            use PeopleKind::{
                Exchange, ExchangeLeaders, ExchangeWithParty, Give, Hire, Own, OwnInScene,
                SellPrisoners,
            };
            let is_it = match kind {
                Own => matches!(open.kind, Own | OwnInScene),
                SellPrisoners => open.kind == SellPrisoners,
                Hire => open.kind == Hire && open.other == other,
                _ => {
                    matches!(open.kind, Exchange | ExchangeLeaders | ExchangeWithParty | Give)
                        && open.other == other
                }
            };
            if is_it {
                return open.clone();
            }
        }
        let talk = self.state.campaign.shown.talk.as_ref();
        let partner = talk.map_or(People::NOBODY, |talk| talk.with.troop);
        People { kind, other, partner, parties: vec![], gold: vec![], looks: None }
    }

    /// Whether the party of the player stands on a kind of ground where the module lets nobody leave it.
    fn keeps_everybody(&self) -> bool {
        let ground = self.data().settings.get("disable_disband_on_terrain_type");
        let ground = ground.and_then(|text| text.trim().parse::<i64>().ok());
        let Some(ground) = ground.filter(|ground| *ground >= 0) else { return false };
        let place = self.state.campaign.main().map(|party| [party.place[0], party.place[1]]);
        let here = place.and_then(|place| self.data().map.ground(place));
        here.is_some_and(|here| here.terrain == ground)
    }

    /// Why somebody of a stack stays where he is, whatever it costs.
    fn may_go(&self, people: &People, rank: Rank) -> Result<Stack, Words> {
        use PeopleKind::{
            Exchange, ExchangeLeaders, ExchangeWithParty, Give, Hire, Own, OwnInScene,
            SellPrisoners,
        };
        let stack = self.rank(rank, 1)?;
        let campaign = &self.state.campaign;
        let ours = rank.party == campaign.main_party;
        if !ours && rank.party != people.other {
            return Err(say!("that party is not here", "那支队伍不在这里"));
        }
        let troop = campaign.troop(stack.troop).ok_or_else(|| nobody(stack.troop))?;
        if troop.flags & UNMOVEABLE != 0 {
            return Err(say!("these people do not leave", "这些人不能离开"));
        }
        if ours && troop.is_hero() && people.kind != ExchangeLeaders {
            return Err(say!("heroes do not leave like that", "英雄不能这样离开"));
        }
        let leads = !rank.prisoners && rank.at == 0;
        let may_lead_away = match ours {
            true => matches!(people.kind, ExchangeWithParty | ExchangeLeaders),
            false => people.kind != Exchange,
        };
        if leads && !may_lead_away {
            return Err(say!("whoever leads the party stays", "队长要留下"));
        }
        let refused = match (people.kind, ours, rank.prisoners) {
            (Give, false, _) => say!("nobody comes back from there", "交出去的人不能收回"),
            (Give, true, true) => say!("prisoners stay here", "俘虏不能交出去"),
            (SellPrisoners, true, false) => say!("only prisoners are sold", "只能卖俘虏"),
            (SellPrisoners, false, _) => say!("whoever is sold is gone", "卖掉的俘虏收不回来"),
            (Hire, true, _) => say!("here people are only hired", "这里只能雇人"),
            (Hire, false, true) => say!("nobody hires prisoners", "不能雇俘虏"),
            (Own | OwnInScene, true, _) if self.keeps_everybody() => {
                say!("nobody can leave the party here", "在这里不能遣散任何人")
            }
            _ => return Ok(stack),
        };
        Err(refused)
    }

    /// What it costs or brings that one of a stack goes over now, or why he does not.
    fn price_of_going(&mut self, people: &People, rank: Rank) -> Result<(Stack, i64), Words> {
        let stack = self.may_go(people, rank)?;
        let price = match people.kind {
            PeopleKind::Hire => {
                let price = self.join_cost(stack.troop);
                let gold = self.gold(self.state.campaign.player_troop);
                if gold < price {
                    return Err(too_dear(price, gold));
                }
                price
            }
            PeopleKind::SellPrisoners => self
                .prisoner_price(stack.troop)
                .ok_or_else(|| say!("nobody buys these prisoners", "没有人买这种俘虏"))?,
            _ => 0,
        };
        let main = self.state.campaign.main_party;
        let to = if rank.party == main { people.other } else { main };
        let receives = self.state.campaign.party(to);
        if receives.is_some_and(|party| party.flags & LIMITED != 0)
            && self.room(to, rank.prisoners) < 1
        {
            return Err(say!("there is no room for them", "队伍容不下"));
        }
        if let Some(party) = self.state.campaign.party(to) {
            let rows = if rank.prisoners { &party.prisoners } else { &party.members };
            let has_row = rows.iter().any(|own| own.troop == stack.troop);
            if !has_row && !party.has_room_for_a_row() {
                return Err(say!("there is no room for another row", "放不下新的一行"));
            }
        }
        Ok((stack, price))
    }

    /// Whether the player could let one of a stack go over in the open window, and what that costs or brings.
    pub fn going(&mut self, rank: Rank) -> Going {
        match self.dealing.clone() {
            Some(Dealing::People(people)) => self.price_of_going(&people, rank).map(|(_, p)| p),
            _ => Err(say!("the window of the party is not open", "没有打开部队窗口")),
        }
    }

    /// Lets so many of a stack go over in the open window, as far as that can be. The answer is how many have gone.
    pub fn go_over(&mut self, rank: Rank, count: i64) -> Result<i64, Words> {
        match self.dealing.clone() {
            Some(Dealing::People(people)) => Ok(self.lead_over(&people, rank, count)?.0),
            _ => Err(say!("the window of the party is not open", "没有打开部队窗口")),
        }
    }

    /// One of a stack goes over to the other side: a wounded one first. What the stack has learned stays with it, and
    /// is gone with the last one.
    fn pass_one(&mut self, people: &People, rank: Rank) -> Result<i64, Words> {
        let (stack, price) = self.price_of_going(people, rank)?;
        // Scripts have run since then.
        if self.may_go(people, rank)?.troop != stack.troop {
            return Err(say!("they are not there any more", "他们已经不在了"));
        }
        let campaign = &self.state.campaign;
        let (main, player) = (campaign.main_party, campaign.player_troop);
        let to = if rank.party == main { people.other } else { main };
        let is_wounded = self.state.change_party(rank.party, looks::NONE, |party| {
            let rows = party.stacks_mut(rank.prisoners);
            let own = &mut rows[rank.at];
            let is_wounded = own.wounded > 0;
            own.count -= 1;
            own.wounded -= i64::from(is_wounded);
            if own.count == 0 {
                rows.remove(rank.at);
            }
            is_wounded
        });
        let Some(is_wounded) = is_wounded else { return Ok(0) };
        self.state.change_party(to, looks::BY_HAND, |party| {
            let rows = party.stacks_mut(rank.prisoners);
            Party::add(rows, stack.troop, 1);
            let own = rows.iter_mut().find(|own| own.troop == stack.troop);
            own.into_iter().for_each(|own| own.wounded += i64::from(is_wounded));
        });
        match people.kind {
            PeopleKind::Hire => self.pay(player, people.partner, price),
            PeopleKind::SellPrisoners => self.pay(people.partner, player, price),
            _ => {}
        }
        Ok(price)
    }

    /// Lets one after the other go over, each of them looked at and paid for on his own, until so many have gone or
    /// one cannot. If that is the first one, the answer is why. Otherwise it is how many have gone, and for how much.
    pub(crate) fn lead_over(
        &mut self,
        people: &People,
        rank: Rank,
        count: i64,
    ) -> Result<(i64, i64), Words> {
        let troop = self.rank(rank, 1)?.troop;
        if count <= 0 {
            return Err(say!("somebody has to go", "至少要有一个人"));
        }
        // Scripts say the price and the limit for each of them, and there may be as many as a module likes.
        let (begun, most) = (self.count(), self.most);
        let (mut gone, mut money) = (0, 0i64);
        while gone < count.min(MOST_AT_ONCE) && self.count() - begun <= most {
            if gone > 0 && self.rank(rank, 1).is_ok_and(|stack| stack.troop != troop) {
                break;
            }
            match self.pass_one(people, rank) {
                Ok(price) => money = money.saturating_add(price),
                Err(why) if gone == 0 => return Err(why),
                Err(_) => break,
            }
            gone += 1;
        }
        Ok((gone, money))
    }

    /// Brings back both parties and the money of both sides as they were when the window opened.
    pub fn restore_people(&mut self) -> Result<(), Words> {
        let Some(Dealing::People(people)) = self.dealing.clone() else {
            return Err(say!("the window of the party is not open", "没有打开部队窗口"));
        };
        for (number, [members, prisoners]) in people.parties {
            if let Some(party) = self.state.campaign.party_mut(number) {
                (party.members, party.prisoners) = (members, prisoners);
            }
        }
        if let Some(looks) = people.looks {
            self.state.campaign.own_dna = looks;
        }
        for (troop, gold) in people.gold {
            self.state.campaign.troop_mut(troop).into_iter().for_each(|own| own.gold = gold);
        }
        Ok(())
    }

    /// The window of the party is closed: whoever was sent away or sold is gone, and after a battle whoever stays
    /// behind goes his own way.
    fn leave_people(&mut self, people: &People) {
        let kind = people.kind;
        if kind == PeopleKind::ExchangeWithParty && !self.has_menu_to_come() {
            self.leave_behind();
        } else if kind.has_no_party()
            && let Some(nobodys) = self.state.campaign.party_mut(people.other)
        {
            nobodys.members.clear();
            nobodys.prisoners.clear();
        }
    }

    /// Everybody whom the player has not taken along after a battle goes his own way: those who are free in one party,
    /// and each hero in another one of his own. Other prisoners are let go. A free hero is in both, as in the
    /// original, unless a script has taken him out before.
    fn leave_behind(&mut self) {
        let Some(nobodys) = self.state.campaign.party_mut(TEMP_PARTY) else { return };
        let (free, caught) =
            (std::mem::take(&mut nobodys.members), std::mem::take(&mut nobodys.prisoners));
        if !free.is_empty() {
            self.send_off(RESCUED, None, free.clone());
        }
        for (rows, template) in [(free, RESCUED), (caught, ENEMY)] {
            for row in rows {
                let hero = self.state.campaign.troop(row.troop).filter(|own| own.is_hero());
                if let Some(name) = hero.map(|own| own.name.clone()) {
                    self.send_off(template, Some(name), vec![Stack { count: 1, ..row }]);
                }
            }
        }
    }

    /// Makes a party of these people next to that of the player.
    fn send_off(&mut self, template: i64, name: Option<String>, members: Vec<Stack>) {
        let (main, kept) = (self.state.campaign.main_party, self.state.registers[0]);
        let is_made = self.spawn(main, template);
        let number = std::mem::replace(&mut self.state.registers[0], kept);
        if !is_made {
            let why = self.take_reason();
            return self.complain(why);
        }
        if let Some(party) = self.state.campaign.party_mut(number) {
            (party.members, party.prisoners) = (members, vec![]);
            party.name = name.unwrap_or_else(|| std::mem::take(&mut party.name));
        }
    }

    /// The player wants to see what a troop can become, which some modules show. Nothing happens in others.
    pub fn show_upgrades(&mut self, troop: i64) {
        self.tell_module("game_troop_upgrades_button_clicked", &[troop]);
        self.settle();
    }

    /// Gives a division of the player's army another name.
    pub fn rename_class(&mut self, class: i64, name: &str) -> Result<(), Words> {
        if !(0..crate::troops::CLASSES).contains(&class) {
            return Err(say!("divisions have the numbers 0 to 8", "兵团的编号是 0 到 8"));
        }
        let name = crate::text::within(name.trim(), crate::machine::MOST_NAME).to_owned();
        match name.is_empty() {
            true => drop(self.state.campaign.class_names.remove(&class)),
            false => drop(self.state.campaign.class_names.insert(class, name)),
        }
        Ok(())
    }
}
