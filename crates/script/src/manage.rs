//! What the player decides about himself, his things and his people: he spends points, moves things from one place to
//! another, and orders his party. Each function does it, or says why it cannot be and changes nothing. Screens,
//! plugins and an AI all go through these.

use crate::{
    campaign::{AT_HAND, Item, Stack, Thing},
    dealing::{Dealing, GoodsKind, People, PeopleKind},
    machine::Machine,
    online::Role,
    talks::{Asked, MEMBER_CHAT, PRISONER_CHAT},
    trade::{CONSUMABLE, GOODS, no_room},
    troops::{CLASSES, SKILLED, WEAPON_MASTER, WORN},
};
use openwarband_words::{Words, say};

/// Something about a troop that points are spent on, by its number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ability {
    /// Strength, agility, intelligence and charisma.
    Attribute(usize),
    Skill(usize),
    Proficiency(usize),
}

/// A place of somebody for a thing. The first ones are at hand, see [`AT_HAND`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub troop: i64,
    pub at: usize,
}

/// A stack of a party, or of its prisoners.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rank {
    pub party: i64,
    pub prisoners: bool,
    pub at: usize,
}

const AGILITY: usize = 1;
const INTELLIGENCE: usize = 2;

/// `sf_base_att_…` and `sf_inactive` in `header_skills.py`.
const BASE_ATTRIBUTE: i64 = 0xf;
const INACTIVE_SKILL: i64 = 0x100;

/// Places for what is held in the hands.
const HANDS: usize = 4;
const FOOD: usize = 9;
/// `itp_food` in `header_items.py`.
const IS_FOOD: i64 = 0x8_0000;
/// Kinds of items that go into the hands.
const HELD: [i64; 12] = [2, 3, 4, 5, 6, 7, 8, 9, 10, 16, 17, 18];
/// `itp_type_horse`, and `itp_type_pistol` and `itp_type_musket`.
const IS_HORSE: i64 = 1;
const FIREARMS: [i64; 2] = [16, 17];

/// What a modifier adds to what an item needs of its owner, by `imod_`: of everything but horses, and of horses.
const NEEDS_MORE: [(i64, i64); 3] = [(17, 4), (18, 1), (19, 2)];
const HORSE_NEEDS_MORE: [(i64, i64); 3] = [(32, 1), (33, -1), (36, 2)];

pub(crate) fn nobody(number: i64) -> Words {
    say!("there is no troop {number}", "没有 {number} 号兵种")
}

fn no_such_place() -> Words {
    say!("there is no such place", "没有这一格")
}

impl Machine {
    fn attribute(&self, troop: i64, which: usize) -> i64 {
        let troop = self.state.campaign.troop(troop);
        troop.and_then(|troop| troop.attributes.get(which)).copied().unwrap_or(0)
    }

    /// Why nobody could learn more of this now, however many points he had.
    pub fn limit_on(&self, troop: i64, ability: Ability) -> Result<(), Words> {
        let own = self.state.campaign.troop(troop).ok_or_else(|| nobody(troop))?;
        match ability {
            Ability::Attribute(which) => {
                own.attributes.get(which).map(|_| ()).ok_or_else(no_such_place)
            }
            Ability::Skill(which) => {
                let skill = self.data().skills.get(which);
                let skill = skill.filter(|skill| skill.flags & INACTIVE_SKILL == 0);
                let skill = skill.ok_or_else(|| say!("there is no such skill", "没有这项技能"))?;
                let level = own.skills.get(which).copied().unwrap_or(0);
                let base = self.attribute(troop, (skill.flags & BASE_ATTRIBUTE) as usize);
                let share = self.rules.attribute_by_skill.max(1);
                if level >= skill.most {
                    Err(say!("it is as high as it gets", "已经到最高一级"))
                } else if level >= base / share {
                    let needed = (level + 1).saturating_mul(share);
                    Err(say!(
                        "the attribute behind it has to be {needed}, and is {base}",
                        "它靠的属性要有 {needed}，现在是 {base}"
                    ))
                } else {
                    Ok(())
                }
            }
            Ability::Proficiency(which) => {
                let now = *own.proficiencies.get(which).ok_or_else(no_such_place)?;
                let limit = self.proficiency_limit(troop);
                if now >= limit {
                    return Err(say!(
                        "weapon master allows no more than {limit}",
                        "以现在的武器掌握，最高 {limit}"
                    ));
                }
                Ok(())
            }
        }
    }

    /// Whether somebody can spend points on this now, and if not, why.
    pub fn may_raise(&self, troop: i64, ability: Ability) -> Result<(), Words> {
        self.limit_on(troop, ability)?;
        let own = self.state.campaign.troop(troop).ok_or_else(|| nobody(troop))?;
        let (points, cost) = match ability {
            Ability::Attribute(_) => (own.points[0], 1),
            Ability::Skill(_) => (own.points[1], 1),
            Ability::Proficiency(which) => {
                (own.points[2], self.rules.proficiency_cost(own.proficiencies[which]))
            }
        };
        if points < cost { Err(say!("not enough points", "点数不够")) } else { Ok(()) }
    }

    /// A skill of somebody as it counts, with what scripts add for books and the like.
    pub fn skill_of(&mut self, troop: i64, skill: i64) -> i64 {
        let own = usize::try_from(skill).ok();
        let own = own.and_then(|at| self.state.campaign.troop(troop)?.skills.get(at).copied());
        let more = self.consult("game_get_skill_modifier_for_troop", &[troop, skill]);
        own.unwrap_or(0) + more.unwrap_or(0)
    }

    /// Gives the player what he can spend on a new character, beside what his levels have brought.
    pub(crate) fn give_first_points(&mut self) {
        let [attributes, proficiencies] = self.rules.first_points;
        let player = self.state.campaign.player_troop;
        let skills = self.attribute(player, INTELLIGENCE);
        if let Some(own) = self.state.campaign.troop_mut(player) {
            for (points, more) in own.points.iter_mut().zip([attributes, skills, proficiencies]) {
                *points = points.saturating_add(more);
            }
        }
    }

    /// How high points can raise the proficiencies of somebody.
    pub fn proficiency_limit(&self, troop: i64) -> i64 {
        let skills = self.state.campaign.troop(troop).map(|troop| &troop.skills);
        let master = skills.and_then(|skills| skills.get(WEAPON_MASTER)).copied().unwrap_or(0);
        self.rules.proficiency + self.rules.proficiency_by_skill * master
    }

    /// Spends points on something, and says how much there is of it now.
    pub fn raise(&mut self, troop: i64, ability: Ability) -> Result<i64, Words> {
        self.may_raise(troop, ability)?;
        let rules = self.rules;
        let cost = match ability {
            Ability::Proficiency(which) => {
                let own = self.state.campaign.troop(troop);
                self.rules.proficiency_cost(own.map_or(0, |own| own.proficiencies[which]))
            }
            _ => 1,
        };
        let own = self.state.campaign.troop_mut(troop).ok_or_else(|| nobody(troop))?;
        let (points, values, which) = match ability {
            Ability::Attribute(which) => (0, &mut own.attributes, which),
            Ability::Skill(which) => (1, &mut own.skills, which),
            Ability::Proficiency(which) => (2, &mut own.proficiencies, which),
        };
        if values.len() <= which {
            values.resize(which + 1, 0);
        }
        values[which] += 1;
        let now = values[which];
        own.points[points] -= cost;
        match ability {
            Ability::Attribute(INTELLIGENCE) => own.points[1] += rules.skills_by_intelligence,
            Ability::Attribute(AGILITY) => own.points[2] += rules.proficiencies_by_agility,
            _ => {}
        }
        Ok(now)
    }

    /// What the table says about an item.
    pub(crate) fn item(&self, item: i64) -> Option<&Item> {
        self.data().items.get(usize::try_from(item).ok()?)
    }

    /// What a thing needs of whoever uses it, how much of that somebody has, and which skill it is. Without one it is
    /// strength. Only his own level counts. Nothing makes anybody able to use a firearm that needs something.
    pub fn demand(&self, troop: i64, thing: Thing) -> (i64, i64, Option<usize>) {
        let Some(item) = self.item(thing.item) else { return (0, 0, None) };
        let skill = SKILLED.iter().find(|(of, _)| *of == item.kind()).map(|(_, skill)| *skill);
        let own = self.state.campaign.troop(troop);
        let able = match skill {
            Some(skill) => own.and_then(|own| own.skills.get(skill)).copied().unwrap_or(0),
            None if FIREARMS.contains(&item.kind()) => 0,
            None => self.attribute(troop, 0),
        };
        let more = if item.kind() == IS_HORSE { HORSE_NEEDS_MORE } else { NEEDS_MORE };
        let more = more.iter().find(|(modifier, _)| *modifier == thing.modifier);
        // What needs nothing needs nothing with any modifier.
        let more = more.filter(|_| item.difficulty > 0).map_or(0, |(_, more)| *more);
        (item.difficulty + more, able, skill)
    }

    /// Whether the player can put a horse to his food: while a window is open that asks about it when it closes.
    fn may_slaughter(&self) -> bool {
        use GoodsKind::{Chest, Loot, Own};
        matches!(&self.dealing, Some(Dealing::Goods(own)) if matches!(own.kind, Own | Loot | Chest))
    }

    /// Whether somebody could have this thing in this place.
    pub fn may_lie(&self, thing: Thing, slot: Slot) -> Result<(), Words> {
        let own = self.state.campaign.troop(slot.troop).ok_or_else(|| nobody(slot.troop))?;
        if slot.at >= own.places(&self.rules) {
            return Err(no_such_place());
        }
        if slot.at >= AT_HAND {
            return Ok(());
        }
        let item = self.item(thing.item);
        let item = item.ok_or_else(|| say!("there is no such item", "没有这种物品"))?;
        let kind = item.kind();
        let belongs = match slot.at {
            0..HANDS => HELD.contains(&kind),
            FOOD => {
                let is_food = kind == GOODS && item.flags & IS_FOOD != 0;
                let eats = slot.troop == self.state.campaign.player_troop && self.feeds();
                eats && (is_food || kind == IS_HORSE && self.may_slaughter())
            }
            at => WORN.contains(&(kind, at)),
        };
        if !belongs {
            return Err(say!("it does not belong there", "这东西不能放在那里"));
        }
        // Nobody asks what soldiers can do.
        if !own.is_hero() || slot.at == FOOD {
            return Ok(());
        }
        let (needed, able, skill) = self.demand(slot.troop, thing);
        if able < needed {
            let what = match skill {
                Some(skill) => self.data().skills.get(skill).map(|s| Words::same(s.name.clone())),
                None => Some(say!("strength", "力量")),
            };
            let what = what.unwrap_or_default();
            return Err(say!(
                "it needs {needed} of {what}, and there is only {able}",
                "要有 {needed} 的{what}，现在只有 {able}",
                what = what
            ));
        }
        Ok(())
    }

    /// How much is left of a thing. What nobody has touched is whole.
    pub(crate) fn left(&self, thing: Thing) -> i64 {
        if thing.amount == 0 { self.whole(thing) } else { thing.amount.max(0) }
    }

    /// Two quivers of the same kind as one that is as full as it gets, and what is left of the other. Nothing if they
    /// cannot be joined, or if there is no room in the one that lies there.
    fn joined(&self, carried: Thing, lies: Thing) -> Option<(Thing, Option<Thing>)> {
        let item = self.item(carried.item).filter(|item| item.flags & CONSUMABLE != 0)?;
        let is_same = (carried.item, carried.modifier) == (lies.item, lies.modifier);
        let whole = self.whole(lies);
        let (more, there) = (self.left(carried), self.left(lies));
        if !is_same || item.kind() == GOODS || there >= whole || more == 0 {
            return None;
        }
        let moved = more.min(whole - there);
        let rest = (more > moved).then(|| Thing { amount: more - moved, ..carried });
        Some((Thing { amount: there + moved, ..lies }, rest))
    }

    /// Puts something into a place, or empties it.
    pub(crate) fn put_thing(&mut self, slot: Slot, thing: Option<Thing>) {
        if let Some(troop) = self.state.campaign.troop_mut(slot.troop) {
            troop.things.resize(troop.things.len().max(slot.at + 1), None);
            troop.things[slot.at] = thing;
        }
    }

    /// Moves a thing to another place. What lies there comes to the place of the first one, but ammunition of the same
    /// kind is put together. Between the two sides of an open trade it is bought or sold.
    pub fn move_thing(&mut self, from: Slot, to: Slot) -> Result<(), Words> {
        if self.crosses_counter(from, to.troop) {
            return self.trade(from, Some(to.at)).map(drop);
        }
        let own = |slot: Slot| {
            let troop = self.state.campaign.troop(slot.troop).ok_or_else(|| nobody(slot.troop))?;
            Ok::<_, Words>(troop.things.get(slot.at).copied().flatten())
        };
        let Some(thing) = own(from)? else {
            return Err(say!("there is nothing there", "那一格是空的"));
        };
        let other = own(to)?;
        self.may_lie(thing, to)?;
        if from == to {
            return Ok(());
        }
        let (rest, now) = match other.and_then(|other| self.joined(thing, other)) {
            Some((full, rest)) => (rest, full),
            None => {
                other.map_or(Ok(()), |other| self.may_lie(other, from))?;
                (other, thing)
            }
        };
        self.put_thing(from, rest);
        self.put_thing(to, Some(now));
        Ok(())
    }

    /// Puts a thing into the first empty place of somebody's baggage, or of what a companion wears while the window for
    /// that is open.
    pub fn pass_thing(&mut self, from: Slot, to: i64) -> Result<(), Words> {
        if self.crosses_counter(from, to) {
            return self.trade(from, None).map(drop);
        }
        let own = self.state.campaign.troop(to).ok_or_else(|| nobody(to))?;
        let empty = |at: &usize| own.things.get(*at).copied().flatten().is_none();
        let places = match &self.dealing {
            Some(Dealing::Goods(goods)) if goods.other == to => self.other_places(),
            _ => AT_HAND..own.places(&self.rules),
        };
        let wears = places.start < AT_HAND;
        let thing = self.thing(from.troop, from.at)?;
        let mut why = no_room();
        for at in places.filter(empty) {
            let to = Slot { troop: to, at };
            match self.may_lie(thing, to) {
                Ok(()) => return self.move_thing(from, to),
                // Only the place where it belongs says something that is worth telling.
                Err(reason) if wears && self.belongs(thing, at) => why = reason,
                Err(_) => {}
            }
        }
        Err(why)
    }

    /// Whether this is a place for things of this kind, whoever has it.
    fn belongs(&self, thing: Thing, at: usize) -> bool {
        let kind = self.item(thing.item).map_or(0, Item::kind);
        if at < HANDS { HELD.contains(&kind) } else { WORN.contains(&(kind, at)) }
    }

    fn stacks(&self, party: i64, prisoners: bool) -> Option<&Vec<Stack>> {
        let party = self.state.campaign.party(party)?;
        Some(if prisoners { &party.prisoners } else { &party.members })
    }

    pub(crate) fn stacks_mut(&mut self, party: i64, prisoners: bool) -> Option<&mut Vec<Stack>> {
        let party = self.state.campaign.party_mut(party)?;
        Some(if prisoners { &mut party.prisoners } else { &mut party.members })
    }

    /// The stack, which has to have so many in it.
    pub(crate) fn rank(&self, rank: Rank, count: i64) -> Result<Stack, Words> {
        let stack = self.stacks(rank.party, rank.prisoners).and_then(|own| own.get(rank.at));
        let stack = *stack.ok_or_else(|| say!("there is no such stack", "没有这一组人"))?;
        if count <= 0 || count > stack.count {
            let there = stack.count;
            return Err(say!("there are {there} of them", "那里只有 {there} 个"));
        }
        Ok(stack)
    }

    fn is_player(&self, rank: Rank, troop: i64) -> bool {
        let campaign = &self.state.campaign;
        !rank.prisoners && rank.party == campaign.main_party && troop == campaign.player_troop
    }

    /// Moves a stack up or down so many places, and says where it is then. The player stays at the head of his party.
    pub fn move_rank(&mut self, rank: Rank, down: i64) -> Result<usize, Words> {
        let stack = self.rank(rank, 1)?;
        let led = usize::from(!rank.prisoners && rank.party == self.state.campaign.main_party);
        if self.is_player(rank, stack.troop) {
            return Err(say!("you lead the party", "你是队长"));
        }
        let Some(stacks) = self.stacks_mut(rank.party, rank.prisoners) else {
            return Err(no_such_place());
        };
        let last = stacks.len() - 1;
        let to = (rank.at as i64).saturating_add(down).clamp(led as i64, last.max(led) as i64);
        let (from, to) = (rank.at, to as usize);
        if from < to {
            stacks[from..=to].rotate_left(1);
        } else {
            stacks[to..=from].rotate_right(1);
        }
        Ok(to)
    }

    /// Begins a talk with somebody of a stack in the player's party, in the state of the dialogs for that.
    pub fn talk_with(&mut self, rank: Rank) -> Result<(), Words> {
        let stack = self.rank(rank, 1)?;
        if rank.party != self.state.campaign.main_party || self.is_player(rank, stack.troop) {
            return Err(say!("nobody is there to talk to", "没有可以交谈的人"));
        }
        if self.mission.is_some() {
            return Err(say!("that has to wait until the scene is over", "离开场景以后才能交谈"));
        }
        let state = if rank.prisoners { PRISONER_CHAT } else { MEMBER_CHAT };
        let asked = Asked { troop: stack.troop, dna: 0, state, on_map: true };
        self.state.campaign.shown.ask_talk(asked);
        Ok(())
    }

    /// Puts all of a troop into another division, from 0 to 8.
    pub fn classify(&mut self, troop: i64, class: i64) -> Result<(), Words> {
        if !(0..CLASSES).contains(&class) {
            return Err(say!("divisions have the numbers 0 to 8", "兵团的编号是 0 到 8"));
        }
        self.state.campaign.troop_mut(troop).ok_or_else(|| nobody(troop))?.class = class;
        Ok(())
    }

    /// Sends members of the player's party away, or lets prisoners go. The answer is how many have gone.
    pub fn dismiss(&mut self, rank: Rank, count: i64) -> Result<i64, Words> {
        if rank.party != self.state.campaign.main_party {
            return Err(say!(
                "only the player's own people can be sent away",
                "只能遣散自己队伍里的人"
            ));
        }
        let people = self.people_for(PeopleKind::Own, People::NOBODY);
        Ok(self.lead_over(&people, rank, count)?.0)
    }

    /// Members or prisoners go over from the player's party to another one, or the other way, one after the other for
    /// as long as they can. The answer is how many have gone.
    pub fn exchange(&mut self, rank: Rank, to: i64, count: i64) -> Result<i64, Words> {
        let main = self.state.campaign.main_party;
        let other = if rank.party == main { to } else { rank.party };
        let is_between = (rank.party == main) != (to == main);
        if self.state.campaign.party(other).is_none() || !is_between {
            return Err(say!("there is no such party", "没有这支队伍"));
        }
        let people = self.people_for(PeopleKind::Exchange, other);
        Ok(self.lead_over(&people, rank, count)?.0)
    }
}

/// Something that the player can decide, by name and with whole numbers.
pub struct Deed {
    pub name: &'static str,
    /// What each number means.
    pub takes: &'static [&'static str],
    /// What it does, and what the answer is.
    pub says: fn() -> Words,
    does: fn(&mut Machine, &[i64]) -> Result<i64, Words>,
}

impl std::fmt::Debug for Deed {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}({})", self.name, self.takes.join(", "))
    }
}

fn at(number: i64) -> usize {
    usize::try_from(number).unwrap_or(usize::MAX)
}

fn slot(v: &[i64]) -> Slot {
    Slot { troop: v[0], at: at(v[1]) }
}

fn rank(v: &[i64], prisoners: bool) -> Rank {
    Rank { party: v[0], prisoners, at: at(v[1]) }
}

pub static DEEDS: [Deed; 26] = [
    Deed {
        name: "raise_attribute",
        takes: &["troop", "attribute"],
        says: || {
            say!(
                "Spends a point on strength, agility, intelligence or charisma, which are 0 to 3. The answer is its new value.",
                "用一点属性点加力量、敏捷、智力或魅力，依次是 0 到 3。答的是加完以后的数。"
            )
        },
        does: |m, v| m.raise(v[0], Ability::Attribute(at(v[1]))),
    },
    Deed {
        name: "raise_skill",
        takes: &["troop", "skill"],
        says: || {
            say!(
                "Spends a point on a skill. The answer is its new level.",
                "用一点技能点加一项技能。答的是加完以后的级数。"
            )
        },
        does: |m, v| m.raise(v[0], Ability::Skill(at(v[1]))),
    },
    Deed {
        name: "raise_proficiency",
        takes: &["troop", "proficiency"],
        says: || {
            say!(
                "Spends weapon points on one more of a proficiency, which is 0 to 6 by `wpt_`. The answer is its new value.",
                "用武器点把一种熟练度加一，编号按 `wpt_` 是 0 到 6。答的是加完以后的数。"
            )
        },
        does: |m, v| m.raise(v[0], Ability::Proficiency(at(v[1]))),
    },
    Deed {
        name: "move_thing",
        takes: &["troop", "place", "to_troop", "to_place"],
        says: || {
            say!(
                "Moves a thing to another place. What lies there comes back, and two quivers of the same kind are put together. Places 0 to 9 are at hand, and the baggage is behind them. Between both sides of an open trade it is bought or sold.",
                "把一件东西搬到另一格，那一格里的换过来，同种的弹药会合成一份。0 到 9 格是穿戴在身上的，后面是背包。正在买卖时，在两边之间搬就是买或者卖。"
            )
        },
        does: |m, v| m.move_thing(slot(v), slot(&v[2..])).map(|()| 0),
    },
    Deed {
        name: "pass_thing",
        takes: &["troop", "place", "to_troop"],
        says: || {
            say!(
                "Puts a thing into the first empty place of somebody's baggage. While the window of a companion is open, it goes where he wears it.",
                "把一件东西放进某人背包的第一个空格。打开着同伴的装备窗口时，放到他身上该放的那一格。"
            )
        },
        does: |m, v| m.pass_thing(slot(v), v[2]).map(|()| 0),
    },
    Deed {
        name: "move_members",
        takes: &["party", "stack", "down"],
        says: || {
            say!(
                "Moves a stack of a party so many places down, or up with a number below 0. The answer is its new place.",
                "把队伍里的一组人往下挪几位，负数是往上。答的是新的位置。"
            )
        },
        does: |m, v| m.move_rank(rank(v, false), v[2]).map(|at| at as i64),
    },
    Deed {
        name: "move_prisoners",
        takes: &["party", "stack", "down"],
        says: || say!("The same with prisoners.", "挪的是俘虏。"),
        does: |m, v| m.move_rank(rank(v, true), v[2]).map(|at| at as i64),
    },
    Deed {
        name: "talk_with_member",
        takes: &["party", "stack"],
        says: || {
            say!(
                "Begins a talk with somebody of a stack in the player's party.",
                "和玩家队伍里一组人中的一个交谈。"
            )
        },
        does: |m, v| m.talk_with(rank(v, false)).map(|()| 0),
    },
    Deed {
        name: "talk_with_prisoner",
        takes: &["party", "stack"],
        says: || say!("The same with a prisoner.", "和俘虏交谈。"),
        does: |m, v| m.talk_with(rank(v, true)).map(|()| 0),
    },
    Deed {
        name: "classify",
        takes: &["troop", "division"],
        says: || {
            say!(
                "Puts all soldiers of a troop into another division, from 0 to 8. The first three are infantry, archers and cavalry.",
                "把一个兵种的人都编进另一个兵团，编号是 0 到 8，前三个是步兵、射手和骑兵。"
            )
        },
        does: |m, v| m.classify(v[0], v[1]).map(|()| 0),
    },
    Deed {
        name: "dismiss_members",
        takes: &["party", "stack", "count"],
        says: || {
            say!(
                "Sends soldiers of the player's party away for good. Heroes stay. The answer is how many have gone.",
                "遣散玩家队伍里的士兵，英雄不能遣散。答的是走了几个。"
            )
        },
        does: |m, v| m.dismiss(rank(v, false), v[2]),
    },
    Deed {
        name: "free_prisoners",
        takes: &["party", "stack", "count"],
        says: || say!("The same with prisoners.", "放走的是俘虏。"),
        does: |m, v| m.dismiss(rank(v, true), v[2]),
    },
    Deed {
        name: "exchange_members",
        takes: &["party", "stack", "to_party", "count"],
        says: || {
            say!(
                "Members go over from the player's party to another one, or the other way. The wounded go first. The answer is how many have gone.",
                "在玩家的队伍和另一支之间转人，受伤的先走。答的是转了几个。"
            )
        },
        does: |m, v| m.exchange(rank(v, false), v[2], v[3]),
    },
    Deed {
        name: "exchange_prisoners",
        takes: &["party", "stack", "to_party", "count"],
        says: || say!("The same with prisoners.", "转的是俘虏。"),
        does: |m, v| m.exchange(rank(v, true), v[2], v[3]),
    },
    Deed {
        name: "promote",
        takes: &["stack", "way", "count"],
        says: || {
            say!(
                "Soldiers of the player's party become something better, by the first or second way, 0 or 1. The answer is what that has cost.",
                "让玩家队伍里的士兵升级，走第一条或第二条路，写 0 或 1。答的是花了多少钱。"
            )
        },
        does: |m, v| m.promote(at(v[0]), at(v[1]), v[2]),
    },
    Deed {
        name: "hire",
        takes: &["from_party", "troop", "count"],
        says: || {
            say!(
                "The player hires people of another party, as many of them as he can pay and has room for. The answer is what they have cost.",
                "玩家从另一支队伍雇人，付得起、放得下几个就雇几个。答的是花了多少钱。"
            )
        },
        does: |m, v| m.hire(v[0], v[1], v[2]),
    },
    Deed {
        name: "sell_prisoners",
        takes: &["troop", "count"],
        says: || {
            say!(
                "The player sells prisoners. The answer is what they have brought.",
                "玩家卖俘虏。答的是卖了多少钱。"
            )
        },
        does: |m, v| m.sell_prisoners(v[0], v[1]),
    },
    Deed {
        name: "buy",
        takes: &["merchant", "place"],
        says: || {
            say!(
                "The player buys what a merchant has in this place. The answer is the price. While the window for trading with him is open, it is paid when that closes.",
                "玩家买下商人这一格里的东西。答的是价钱。正打开着和他买卖的窗口时，关窗才付钱。"
            )
        },
        does: |m, v| m.buy(v[0], at(v[1]), false),
    },
    Deed {
        name: "sell",
        takes: &["merchant", "place"],
        says: || {
            say!(
                "The player sells a merchant what he has in this place himself. The answer is the price.",
                "玩家把自己这一格里的东西卖给商人。答的是价钱。"
            )
        },
        does: |m, v| m.sell(v[0], at(v[1]), false),
    },
    Deed {
        name: "take_back",
        takes: &["merchant", "place"],
        says: || {
            say!(
                "The player takes back what he has just sold, for the same money.",
                "玩家收回刚卖掉的东西，按卖出的价钱。"
            )
        },
        does: |m, v| m.buy(v[0], at(v[1]), true),
    },
    Deed {
        name: "give_back",
        takes: &["merchant", "place"],
        says: || {
            say!(
                "The player returns what he has just bought, for the same money.",
                "玩家退掉刚买的东西，按买进的价钱。"
            )
        },
        does: |m, v| m.sell(v[0], at(v[1]), true),
    },
    Deed {
        name: "wear_best",
        takes: &["troop"],
        says: || {
            say!(
                "Somebody puts on the best that he has, as `troop_equip_items` does.",
                "让某人穿上自己最好的东西，和 `troop_equip_items` 一样。"
            )
        },
        does: |m, v| {
            m.equip(v[0]);
            Ok(0)
        },
    },
    Deed {
        name: "open_goods",
        takes: &["kind", "troop"],
        says: || {
            say!(
                "Opens the window of things: 0 with the player's own, 1 with what was found, 2 to trade, 3 with a chest, 4 with what a companion wears. The troop is whose things are on the other side. For 0 it does not matter.",
                "打开物品窗口：0 自己的，1 战利品，2 买卖，3 箱子，4 同伴的装备。兵种是另一边东西的主人，开 0 时写什么都行。"
            )
        },
        does: |m, v| m.open_goods_by_number(v[0], v[1]).map(|()| 0),
    },
    Deed {
        name: "open_people",
        takes: &["kind", "party"],
        says: || {
            say!(
                "Opens the window of the party: 0 with the player's own, 1 to exchange people with another party, 2 to sell prisoners, 3 to hire, 4 with those who were freed or caught, 5 as 0 in a scene, 6 as 1 with heroes and leaders, 7 only to give. For 0, 2 and 5 the party does not matter.",
                "打开部队窗口：0 自己的，1 和另一支队伍交换成员，2 卖俘虏，3 雇人，4 获救的人和抓到的俘虏，5 场景里的 0，6 同 1 但英雄和队长也能走，7 只交出。开 0、2、5 时队伍写什么都行。"
            )
        },
        does: |m, v| m.open_people_by_number(v[0], v[1]).map(|()| 0),
    },
    Deed {
        name: "restore_people",
        takes: &[],
        says: || {
            say!(
                "Brings back both parties and the money of both sides as they were when the window of the party opened.",
                "把双方的队伍和钱恢复成部队窗口打开时的样子。"
            )
        },
        does: |m, _| m.restore_people().map(|()| 0),
    },
    Deed {
        name: "close_window",
        takes: &["agrees"],
        says: || {
            say!(
                "Closes the window of things or of the party, and pays for what was traded. With 0 it stays open if something has to be answered first, such as whether things may be lost, and the reason is given. With 1 all of that is agreed to.",
                "关掉物品或部队窗口，买卖在这时付钱。写 0 时，要先回答什么（例如丢掉的东西要不要）就不关，并给出原因；写 1 就全都同意。"
            )
        },
        does: |m, v| m.leave_window(v[0] != 0).map(|()| 0),
    },
];

impl Machine {
    /// Does something of [`DEEDS`] by its name.
    pub fn manage(&mut self, name: &str, values: &[i64]) -> Result<i64, Words> {
        let Some(deed) = DEEDS.iter().find(|deed| deed.name == name) else {
            let hint = openwarband_table::meant(name, DEEDS.iter().map(|deed| deed.name));
            return Err(say!("nobody can do `{name}`. {hint}", "没有 `{name}` 这件事。{hint}"));
        };
        if values.len() != deed.takes.len() {
            let (takes, given) = (deed.takes.join(", "), values.len());
            return Err(say!(
                "{name} takes {takes}, and there are {given} numbers",
                "{name} 要 {takes}，这里给了 {given} 个数"
            ));
        }
        // What guests change would be theirs alone.
        if self.online.role == Role::Guest {
            return Err(say!("only the server decides here", "这里只有服务器能决定"));
        }
        let done = (deed.does)(self, values);
        self.has_managed = true;
        // Nobody else runs what the scripts have asked for meanwhile.
        self.settle();
        done
    }
}
