//! What the player decides about himself, his things and his people: he spends points, moves things from one place to
//! another, and orders his party. Each function does it, or says why it cannot be and changes nothing. Screens,
//! plugins and an AI all go through these.

use crate::{
    campaign::{AT_HAND, Party, Stack, Thing},
    machine::Machine,
    troops::{SKILLED, WEAPON_MASTER, WORN},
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

fn nobody(number: i64) -> Words {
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

    /// Whether somebody could have this thing in this place.
    pub fn may_lie(&self, thing: Thing, slot: Slot) -> Result<(), Words> {
        let own = self.state.campaign.troop(slot.troop).ok_or_else(|| nobody(slot.troop))?;
        if slot.at >= own.places(&self.rules) {
            return Err(no_such_place());
        }
        if slot.at >= AT_HAND {
            return Ok(());
        }
        let item = usize::try_from(thing.item).ok().and_then(|at| self.data().items.get(at));
        let item = item.ok_or_else(|| say!("there is no such item", "没有这种物品"))?;
        let kind = item.kind();
        let belongs = match slot.at {
            0..HANDS => HELD.contains(&kind),
            FOOD => item.flags & IS_FOOD != 0,
            at => WORN.contains(&(kind, at)),
        };
        if !belongs {
            return Err(say!("it does not belong there", "这东西不能放在那里"));
        }
        let skill = SKILLED.iter().find(|(of, _)| *of == kind).map(|(_, skill)| *skill);
        let (able, what) = match skill {
            Some(skill) => {
                let name = self.data().skills.get(skill).map(|skill| skill.name.clone());
                (own.skills.get(skill).copied().unwrap_or(0), name.map(Words::same))
            }
            None => (self.attribute(slot.troop, 0), Some(say!("strength", "力量"))),
        };
        let (needed, what) = (item.difficulty, what.unwrap_or_default());
        if able < needed {
            return Err(say!(
                "it needs {needed} of {what}, and there is only {able}",
                "要有 {needed} 的{what}，现在只有 {able}",
                what = what
            ));
        }
        Ok(())
    }

    /// Moves a thing to another place. What lies there comes to the place of the first one.
    pub fn move_thing(&mut self, from: Slot, to: Slot) -> Result<(), Words> {
        let own = |slot: Slot| {
            let troop = self.state.campaign.troop(slot.troop).ok_or_else(|| nobody(slot.troop))?;
            Ok::<_, Words>(troop.things.get(slot.at).copied().flatten())
        };
        let Some(thing) = own(from)? else {
            return Err(say!("there is nothing there", "那一格是空的"));
        };
        let other = own(to)?;
        self.may_lie(thing, to)?;
        if let Some(other) = other {
            self.may_lie(other, from)?;
        }
        for (slot, thing) in [(from, other), (to, Some(thing))] {
            if let Some(troop) = self.state.campaign.troop_mut(slot.troop) {
                troop.things.resize(troop.things.len().max(slot.at + 1), None);
                troop.things[slot.at] = thing;
            }
        }
        Ok(())
    }

    /// Puts a thing into the first empty place of somebody's baggage.
    pub fn pass_thing(&mut self, from: Slot, to: i64) -> Result<(), Words> {
        let own = self.state.campaign.troop(to).ok_or_else(|| nobody(to))?;
        let empty = |at: &usize| own.things.get(*at).copied().flatten().is_none();
        let at = (AT_HAND..own.places(&self.rules)).find(empty);
        let at = at.ok_or_else(|| say!("there is no room for it", "放不下"))?;
        self.move_thing(from, Slot { troop: to, at })
    }

    fn stacks(&self, party: i64, prisoners: bool) -> Option<&Vec<Stack>> {
        let party = self.state.campaign.party(party)?;
        Some(if prisoners { &party.prisoners } else { &party.members })
    }

    fn stacks_mut(&mut self, party: i64, prisoners: bool) -> Option<&mut Vec<Stack>> {
        let party = self.state.campaign.party_mut(party)?;
        Some(if prisoners { &mut party.prisoners } else { &mut party.members })
    }

    /// The stack, which has to have so many in it.
    fn rank(&self, rank: Rank, count: i64) -> Result<Stack, Words> {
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

    /// Sends members of a party away, or lets prisoners go.
    pub fn dismiss(&mut self, rank: Rank, count: i64) -> Result<(), Words> {
        let stack = self.rank(rank, count)?;
        let is_hero = self.state.campaign.troop(stack.troop).is_some_and(|troop| troop.is_hero());
        if is_hero && !rank.prisoners {
            return Err(say!("nobody can send a hero away like that", "英雄不能这样遣散"));
        }
        if let Some(stacks) = self.stacks_mut(rank.party, rank.prisoners) {
            _ = lift(stacks, rank.at, count);
        }
        Ok(())
    }

    /// Members or prisoners go over to another party. The healthy ones go first.
    pub fn exchange(&mut self, rank: Rank, to: i64, count: i64) -> Result<(), Words> {
        let stack = self.rank(rank, count)?;
        if self.is_player(rank, stack.troop) {
            return Err(say!("you lead the party", "你是队长"));
        }
        if self.state.campaign.party(to).is_none() || to == rank.party {
            return Err(say!("there is no such party", "没有这支队伍"));
        }
        // The script of the module only knows the limits of the player's party.
        if to == self.state.campaign.main_party && self.room(to, rank.prisoners) < count {
            return Err(say!("there is no room for them", "队伍容不下"));
        }
        // It may have changed the party.
        self.rank(rank, count)?;
        let gone = self.stacks_mut(rank.party, rank.prisoners).map(|own| lift(own, rank.at, count));
        let Some((gone, stacks)) = gone.zip(self.stacks_mut(to, rank.prisoners)) else {
            return Ok(());
        };
        Party::add(stacks, gone.troop, gone.count);
        if let Some(own) = stacks.iter_mut().find(|own| own.troop == gone.troop) {
            own.wounded += gone.wounded;
            own.experience = own.experience.saturating_add(gone.experience);
        }
        Ok(())
    }
}

/// Takes so many out of a stack that has them, with their share of the experience.
fn lift(stacks: &mut Vec<Stack>, at: usize, count: i64) -> Stack {
    let own = &mut stacks[at];
    let wounded = (count - (own.count - own.wounded)).max(0);
    let experience = i128::from(own.experience) * i128::from(count) / i128::from(own.count);
    let gone = Stack { troop: own.troop, count, wounded, experience: experience as i64 };
    own.count -= count;
    own.wounded -= gone.wounded;
    own.experience -= gone.experience;
    if own.count == 0 {
        stacks.remove(at);
    }
    gone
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

pub static DEEDS: [Deed; 19] = [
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
                "Moves a thing to another place. What lies there comes back. Places 0 to 9 are at hand, and the baggage is behind them.",
                "把一件东西搬到另一格，那一格里的换过来。0 到 9 格是穿戴在身上的，后面是背包。"
            )
        },
        does: |m, v| m.move_thing(slot(v), slot(&v[2..])).map(|()| 0),
    },
    Deed {
        name: "pass_thing",
        takes: &["troop", "place", "to_troop"],
        says: || {
            say!(
                "Puts a thing into the first empty place of somebody's baggage.",
                "把一件东西放进某人背包的第一个空格。"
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
        name: "dismiss_members",
        takes: &["party", "stack", "count"],
        says: || say!("Sends soldiers away for good.", "遣散士兵。"),
        does: |m, v| m.dismiss(rank(v, false), v[2]).map(|()| 0),
    },
    Deed {
        name: "free_prisoners",
        takes: &["party", "stack", "count"],
        says: || say!("Lets prisoners go.", "放走俘虏。"),
        does: |m, v| m.dismiss(rank(v, true), v[2]).map(|()| 0),
    },
    Deed {
        name: "exchange_members",
        takes: &["party", "stack", "to_party", "count"],
        says: || {
            say!(
                "Members go over to another party. The healthy ones go first.",
                "把人转到另一支队伍，没受伤的先走。"
            )
        },
        does: |m, v| m.exchange(rank(v, false), v[2], v[3]).map(|()| 0),
    },
    Deed {
        name: "exchange_prisoners",
        takes: &["party", "stack", "to_party", "count"],
        says: || say!("The same with prisoners.", "转的是俘虏。"),
        does: |m, v| m.exchange(rank(v, true), v[2], v[3]).map(|()| 0),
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
                "The player hires people of another party. The answer is what they have cost.",
                "玩家从另一支队伍雇人。答的是花了多少钱。"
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
                "The player buys what a merchant has in this place. The answer is the price.",
                "玩家买下商人这一格里的东西。答的是价钱。"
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
        let done = (deed.does)(self, values);
        // Nobody else runs what the scripts have asked for meanwhile.
        self.settle();
        done
    }
}
