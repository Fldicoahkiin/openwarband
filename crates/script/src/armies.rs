//! Who comes into a battle from the parties that fight it, and what the battle does to these parties.
//!
//! What the flags of a record mean is known from `header_mission_templates.py`. How the original shares the
//! places on a battlefield out is not: here both sides have as large a part of them as they have people who can
//! fight, each party of a side gives as large a part as it has, and the first stacks of a party come first.

use crate::{
    battle::{Comes, MOST_ITEMS_OF_RECORD, Record, Stage},
    campaign::Stack,
    machine::{Does, Given, Machine},
    online::Role,
    scenes::in_group,
};
use glam::Vec2;
use openwarband_mission::{AgentId, Frame, Kind, MOST_AGENTS, Status, TEAMS};
use openwarband_words::say;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, f32::consts::PI, rc::Rc};

/// `mtef_`.
const ENEMY_PARTY: i64 = 0x1;
const ALLY_PARTY: i64 = 0x2;
pub(crate) const SCENE_SOURCE: i64 = 0x4;
const CONVERSATION_SOURCE: i64 = 0x8;
pub(crate) const VISITOR_SOURCE: i64 = 0x10;
const DEFENDERS: i64 = 0x40;
const ATTACKERS: i64 = 0x80;
const NO_LEADER: i64 = 0x100;
const NO_COMPANIONS: i64 = 0x200;
const NO_REGULARS: i64 = 0x400;
const INFANTRY_FIRST: i64 = 0x1_0000;
const REVERSE_ORDER: i64 = 0x100_0000;
const USE_EXACT_NUMBER: i64 = 0x200_0000;

/// `sf_auto_entry_points` in `header_scenes.py`.
const AUTO_ENTRY_POINTS: i64 = 0x400;
/// `sf_no_horses`.
const NO_HORSES: i64 = 0x800;

/// The party of the player.
const OWN: i64 = 0;

/// Metres that an entry point may be in the ground and still be meant to be on it.
const SUNK: f32 = 0.5;

/// Scripts can put any number into a stack. More than so many count as this many.
const MOST_IN_STACK: i64 = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    /// The party of the player and those attached to it, wherever they stand in the battle.
    Own,
    Defenders,
    Attackers,
}

impl Record {
    /// Whether its people come from parties.
    pub(crate) fn is_of_parties(&self) -> bool {
        self.flags & (SCENE_SOURCE | CONVERSATION_SOURCE | VISITOR_SOURCE) == 0
    }

    /// How many it brings, or how large a part.
    fn count(&self) -> i64 {
        self.most.clamp(0, MOST_AGENTS as i64)
    }

    /// Whether its number counts as it is. Otherwise it only says how large a part of its side comes here.
    fn is_exact(&self) -> bool {
        self.flags & (DEFENDERS | ATTACKERS) == 0 || self.flags & USE_EXACT_NUMBER != 0
    }
}

/// Those of one troop in a party who can fight and have not come yet.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Fit {
    troop: i64,
    count: i64,
    is_hero: bool,
    class: i64,
}

/// A party that fights, stack by stack.
#[derive(Clone, Debug, Default, PartialEq)]
struct Waiting {
    party: i64,
    stacks: Vec<Fit>,
    /// How many they were at the beginning.
    all: i64,
}

impl Waiting {
    fn left(&self) -> i64 {
        self.stacks.iter().map(|own| own.count).sum()
    }
}

/// One side of a battle.
#[derive(Clone, Debug, Default, PartialEq)]
struct Army {
    parties: Vec<Waiting>,
    /// How many of it may be on the field at once.
    most: i64,
    /// What the numbers of its records are together.
    parts: i64,
    /// How many came at the beginning.
    came: i64,
}

/// Those who fight, while the battle goes on: the defenders and the attackers.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Armies {
    sides: [Army; 2],
    /// Whether the player is among the defenders.
    defends: bool,
    /// The player has come in.
    has_player: bool,
    /// The records of the mission, as scripts have changed them.
    records: Rc<[Record]>,
    /// Those whom scripts have called into the mission that goes on. They come when the scripts have ended.
    called: Vec<Called>,
}

impl Armies {
    /// Nobody waits for the mission before any more.
    pub(crate) fn dismiss(&mut self) {
        self.called.clear();
    }
}

/// Visitors who are to come in by a record.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Called {
    line: i64,
    troop: i64,
    count: i64,
    /// Another team and another group than those of the record.
    team: Option<i32>,
    group: Option<i32>,
    /// How many of them have come.
    came: i64,
}

/// Calls that wait at most, people who come in one step, and what one of them costs in steps of scripts.
const MOST_CALLED: usize = 1024;
const MOST_AT_ONCE: usize = 64;
const COSTS: usize = 100;

/// What a script has set for a record of a template until the template is chosen anew.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Override {
    /// `af_`
    pub leaves: Option<i64>,
    pub items: Option<Vec<i64>>,
}

impl Override {
    fn over(&self, record: &Record) -> Record {
        let mut record = record.clone();
        record.leaves = self.leaves.unwrap_or(record.leaves);
        record.items = self.items.clone().unwrap_or(record.items);
        record
    }
}

impl Machine {
    /// Lets those come whom scripts have called. A script goes on behind `add_visitors_to_current_scene` before
    /// anybody comes: the multiplayer missions of Native count on that.
    ///
    /// In one step only so many come, and their triggers together may take as long as one run. The others wait for the
    /// next step.
    pub(crate) fn bring_called(&mut self) {
        let mut waiting = std::mem::take(&mut self.armies.called);
        // Only the server lets somebody come.
        if waiting.is_empty() || self.online.role == Role::Guest {
            return;
        }
        let (begun, records) = (self.count(), self.armies.records.clone());
        let mut left = MOST_AT_ONCE;
        while let Some(own) = waiting.first_mut() {
            let record = usize::try_from(own.line).ok().and_then(|line| records.get(line));
            let has_troop = self.state.campaign.troop(own.troop).is_some();
            let Some(record) = record.filter(|_| own.came < own.count && has_troop) else {
                waiting.remove(0);
                continue;
            };
            if left == 0 || self.count() - begun > self.most {
                break;
            }
            let Some(at) = self.entry_place(record.entry, own.came) else {
                waiting.remove(0);
                continue;
            };
            let who = Comes {
                troop: own.troop,
                at,
                team: own.team.unwrap_or(record.team()),
                entry: own.line,
                dna: None,
                record: Some(record),
                player: None,
                party: -1,
                group: own.group,
            };
            (own.came, left) = (own.came + 1, left - 1);
            self.look(COSTS);
            if !self.bring(&who) {
                // There is no room for anybody else either.
                let why = self.take_reason();
                self.complain(why);
                return;
            }
        }
        // Triggers of those who have come may have called others.
        waiting.append(&mut self.armies.called);
        waiting.truncate(MOST_CALLED);
        self.armies.called = waiting;
    }

    /// The records of a template, with what scripts have changed.
    pub(crate) fn records(&self, template: i64) -> Rc<[Record]> {
        let own = usize::try_from(template).ok().and_then(|n| self.data.missions.get(n));
        let overrides = &self.state.campaign.overrides;
        let changed = |(line, record): (i64, &Record)| match overrides.get(&(template, line)) {
            Some(own) => own.over(record),
            None => record.clone(),
        };
        own.map(|own| (0..).zip(&own.records).map(changed).collect()).unwrap_or_default()
    }

    /// Changes what a record of a template says. The mission that goes on now takes it as well.
    fn change_record(&mut self, v: Given, change: impl FnOnce(&Record, &mut Override)) -> bool {
        let (template, line) = (self.get(v, 0), self.get(v, 1));
        let own = usize::try_from(template).ok().and_then(|n| self.data.missions.get(n));
        let record = own.zip(usize::try_from(line).ok()).and_then(|(own, n)| own.records.get(n));
        let Some(record) = record.cloned() else {
            self.wrong(say!(
                "there is no record {line} in mission template {template}",
                "{template} 号 mission template 没有第 {line} 条记录"
            ));
            return true;
        };
        let own = self.state.campaign.overrides.entry((template, line)).or_default();
        change(&record, own);
        let is_now = self.mission.as_ref().is_some_and(|own| i64::from(own.template) == template);
        let records = Rc::make_mut(&mut self.armies.records);
        if let Some(place) = records.get_mut(line as usize).filter(|_| is_now) {
            *place = own.over(&record);
        }
        true
    }

    /// Where people of a record come in if the scene has no such entry point. Where the original puts those that
    /// it makes itself is not known: here both sides look at each other across the middle.
    pub(crate) fn made_entry(&self, stage: &Stage, record: &Record, scene: i64) -> Frame {
        let [low, high] = stage.bounds;
        let flags = self.scene_flags(scene);
        let far = self.rules.apart.min((high.y - low.y) * 0.8) / 2.0;
        let (off, yaw) = match record.flags {
            _ if flags.is_none_or(|flags| flags & AUTO_ENTRY_POINTS == 0) => (0.0, 0.0),
            flags if flags & DEFENDERS != 0 => (-far, 0.0),
            flags if flags & ATTACKERS != 0 => (far, PI),
            _ => (0.0, 0.0),
        };
        let at = (low + high) / 2.0 + Vec2::Y * off;
        let ground = self.ground.as_ref().and_then(|ground| {
            // From high above, where nothing is in the way yet.
            ground.terrain(at)
        });
        Frame::upright(at.extend(ground.unwrap_or(0.0)), yaw)
    }

    /// Those of a stack who can fight.
    fn fit(&self, stack: &Stack) -> Option<Fit> {
        let own = self.state.campaign.troop(stack.troop)?;
        let is_hero = own.is_hero();
        let count = match is_hero {
            true if own.is_wounded(stack.troop, &self.rules) => 0,
            true => stack.count,
            false => stack.count.saturating_sub(stack.wounded),
        };
        let count = count.clamp(0, MOST_IN_STACK);
        Some(Fit { troop: stack.troop, count, is_hero, class: own.class })
    }

    /// A party with those that are attached to it.
    fn waiting(&mut self, root: i64) -> Vec<Waiting> {
        self.look(self.state.campaign.parties.len());
        let campaign = &self.state.campaign;
        let parties = campaign.parties.iter().zip(0i64..);
        let attached = parties
            .filter(|(party, at)| party.active && *at != root && party.attached_to == Some(root));
        let group: Vec<i64> = [root].into_iter().chain(attached.map(|(_, at)| at)).collect();
        let waiting = |party: i64| {
            let stacks = campaign.party(party)?.members.iter();
            let stacks = stacks.filter_map(|own| self.fit(own)).filter(|own| own.count > 0);
            let mut waiting = Waiting { party, stacks: stacks.collect(), all: 0 };
            waiting.all = waiting.left();
            Some(waiting)
        };
        let waiting = group.into_iter().filter_map(waiting).filter(|own| own.all > 0);
        let waiting: Vec<Waiting> = waiting.collect();
        self.look(waiting.iter().map(|own| own.stacks.len()).sum());
        waiting
    }

    /// Finds out who fights whom, before anybody comes.
    pub(crate) fn muster(&mut self, records: Rc<[Record]>) {
        let met = self.state.campaign.shown.met;
        let battle = self.battle_of(met.party).filter(|_| met.party > OWN);
        let battle = battle.and_then(|at| self.state.campaign.battles.get(at)).copied();
        let (defends, enemy, friend) = match battle {
            // The player joins others who fight already. He has said whom he is against.
            Some(battle) if met.enemy == 0 => (false, battle.defender, Some(battle.attacker)),
            Some(battle) => (true, battle.attacker, Some(battle.defender)),
            None => (met.attacks, met.party, None),
        };
        let mut own = self.waiting(OWN);
        if let Some(friend) = friend.filter(|friend| *friend != OWN) {
            own.extend(self.waiting(friend));
        }
        let theirs = if enemy > OWN { self.waiting(enemy) } else { vec![] };
        let parties = if defends { [own, theirs] } else { [theirs, own] };
        let [least, most] = self.rules.battle;
        let field =
            least + (most - least).max(0) * self.options.battle_size.clamp(0, 10_000) / 1000;
        let count = |army: &[Waiting]| army.iter().map(|own| own.all).sum::<i64>();
        let counts = [count(&parties[0]), count(&parties[1])];
        let all = counts[0] + counts[1];
        let mut parties = parties.into_iter();
        let sides = [DEFENDERS, ATTACKERS].map(|flag| {
            let parties = parties.next().unwrap_or_default();
            let own = count(&parties);
            // Nobody has to wait if there is room for all.
            let most = if all <= field { own } else { (field * own / all).max(own.min(1)) };
            let records = records.iter().filter(|own| own.is_of_parties() && !own.is_exact());
            let parts = records.filter(|own| own.flags & flag != 0).map(|own| own.count());
            Army { parties, most, parts: parts.sum(), came: 0 }
        });
        let called = std::mem::take(&mut self.armies.called);
        self.armies = Armies { sides, defends, has_player: false, records, called };
    }

    /// Which side a record brings.
    fn side_of(&self, record: &Record) -> Side {
        let [own, other] = match self.armies.defends {
            true => [Side::Defenders, Side::Attackers],
            false => [Side::Attackers, Side::Defenders],
        };
        match record.flags {
            flags if flags & DEFENDERS != 0 => Side::Defenders,
            flags if flags & ATTACKERS != 0 => Side::Attackers,
            flags if flags & ENEMY_PARTY != 0 => other,
            flags if flags & ALLY_PARTY != 0 => own,
            _ => Side::Own,
        }
    }

    fn army(&mut self, side: Side) -> &mut Army {
        let defends = match side {
            Side::Own => self.armies.defends,
            side => side == Side::Defenders,
        };
        &mut self.armies.sides[usize::from(!defends)]
    }

    /// The next one of a side who fits a record, taken from his party.
    fn next_of(&mut self, record: &Record) -> Option<(i64, i64)> {
        let (side, flags) = (self.side_of(record), record.flags);
        let player = self.state.campaign.player_troop;
        let first = (0..3).find(|class| flags & (INFANTRY_FIRST << class) != 0);
        let is_wanted = |own: &Fit| first.is_none_or(|first| own.class == first);
        let parties = self.army(side).parties.iter_mut();
        let mut seen = 0;
        let mut best: Option<(bool, f32, &mut Waiting, usize)> = None;
        for party in parties.filter(|own| side != Side::Own || own.party == OWN) {
            let good = |at: &usize| {
                let own = &party.stacks[*at];
                let leads = own.troop == player || (*at == 0 && own.is_hero);
                let left_out = match (leads, own.is_hero) {
                    (true, _) => NO_LEADER,
                    (_, true) => NO_COMPANIONS,
                    _ => NO_REGULARS,
                };
                own.count > 0 && flags & left_out == 0
            };
            seen += party.stacks.len();
            let mut places: Vec<usize> = (0..party.stacks.len()).filter(good).collect();
            if flags & REVERSE_ORDER != 0 {
                places.reverse();
            }
            let place = places.iter().copied().find(|at| is_wanted(&party.stacks[*at]));
            let Some(place) = place.or(places.first().copied()) else { continue };
            let left = party.left() as f32 / party.all.max(1) as f32;
            let is_wanted = is_wanted(&party.stacks[place]);
            if best.as_ref().is_none_or(|own| (is_wanted, left) > (own.0, own.1)) {
                best = Some((is_wanted, left, party, place));
            }
        }
        let next = best.map(|(_, _, party, place)| {
            party.stacks[place].count -= 1;
            (party.party, party.stacks[place].troop)
        });
        self.look(seen);
        next
    }

    /// How many a record brings when the battle begins.
    pub(crate) fn first_of(&mut self, record: &Record) -> i64 {
        if record.is_exact() {
            return record.count();
        }
        let army = self.army(self.side_of(record));
        let count = army.most * record.count();
        let count = (count + army.parts / 2).checked_div(army.parts).unwrap_or(0);
        count.min(army.most - army.came)
    }

    /// Lets so many come by a record of the template. False if there is no room for them in the mission.
    pub(crate) fn march(&mut self, line: i64, record: &Record, count: i64) -> bool {
        let side = self.side_of(record);
        for n in 0..count.max(0) {
            let Some(at) = self.entry_place(record.entry, n) else { return true };
            let Some((party, troop)) = self.next_of(record) else { return true };
            let team = record.team();
            let who = Comes {
                troop,
                at,
                team,
                entry: line,
                dna: None,
                record: Some(record),
                player: None,
                party,
                group: None,
            };
            if !self.bring(&who) {
                return false;
            }
            self.army(side).came += i64::from(!record.is_exact());
        }
        true
    }

    /// The people of a side who are on the field and can still fight.
    fn standing(&self, team: i64) -> i64 {
        let Some(mission) = &self.mission else { return 0 };
        let agents = &mission.agents;
        let stands = |id: &AgentId| {
            i64::from(agents.sides[*id].team) == team
                && agents.kinds[*id] == Kind::Human
                && agents.is_alive(*id)
        };
        agents.iter().filter(stands).count() as i64
    }

    /// Whoever has fallen is missing in his party from here on, or is wounded there.
    pub fn count_fallen(&mut self, agent: AgentId) {
        let Some(mission) = &self.mission else { return };
        let (origin, status) = (mission.agents.origins[agent], mission.agents.lives[agent].status);
        let campaign = &mut self.state.campaign;
        let is_hero = campaign.troop(origin.troop).is_some_and(|troop| troop.is_hero());
        if is_hero {
            campaign.troop_mut(origin.troop).into_iter().for_each(|troop| troop.hurt = 100);
        }
        let Some(party) = campaign.party_mut(origin.party) else { return };
        let mut stacks = party.members.iter_mut();
        let Some(stack) = stacks.find(|own| own.troop == origin.troop && own.count > 0) else {
            return;
        };
        if status == Status::Dead && !is_hero {
            stack.count -= 1;
            stack.wounded = stack.wounded.min(stack.count);
            party.members.retain(|own| own.count > 0);
        } else if !is_hero {
            stack.wounded = (stack.wounded + 1).min(stack.count);
        }
    }

    /// Heroes who still stand keep the health that they have when a mission is over, and so do those who have
    /// fallen and got some back from a script.
    pub(crate) fn come_home(&mut self) {
        let Some(mission) = &self.mission else { return };
        let agents = &mission.agents;
        let people = agents.iter().filter(|id| agents.kinds[*id] == Kind::Human);
        let healthy = people.filter(|id| agents.is_alive(*id) || agents.lives[*id].health > 0.0);
        let health = healthy.map(|id| {
            let life = &agents.lives[id];
            (agents.origins[id].troop, 100.0 - life.health / life.most.max(1.0) * 100.0)
        });
        for (troop, hurt) in health.collect::<Vec<_>>() {
            if let Some(troop) = self.state.campaign.troop_mut(troop).filter(|own| own.is_hero()) {
                troop.hurt = (hurt.round() as i64).clamp(0, 100);
            }
        }
        self.armies = Armies::default();
        self.give_back();
        self.refill();
    }

    /// Notes that the player is there, and says whether he was before.
    pub(crate) fn player_comes(&mut self) -> bool {
        std::mem::replace(&mut self.armies.has_player, true)
    }

    pub(crate) fn player_is_there(&self) -> bool {
        self.armies.has_player
    }

    /// Where the one with this number stands who comes in at an entry point: the first one on it, and the others
    /// beside and behind him. Where a slope rises there, he stands on it, unless the entry point is below the ground itself.
    pub(crate) fn entry_place(&mut self, entry: i64, n: i64) -> Option<Frame> {
        let first = self.mission.as_ref()?.entry(entry)?.frame;
        let mut place = in_group(first, n);
        if let (Some(below), Some(ground)) = (self.terrain(first.at), self.terrain(place.at))
            && first.at.z > below - SUNK
        {
            place.at.z = place.at.z.max(ground);
        }
        Some(place)
    }
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("add_reinforcements_to_entry", |m, v| {
        let (line, wave) = (m.get(v, 0), m.get(v, 1).clamp(0, 1000));
        let records = m.armies.records.clone();
        let record = usize::try_from(line).ok().and_then(|line| records.get(line));
        let Some(record) = record.filter(|record| record.is_of_parties()) else {
            m.wrong(say!(
                "the mission has no record {line} that brings people from parties",
                "这场任务没有第 {line} 条从队伍里带人的记录"
            ));
            return true;
        };
        crate::teams::look_at_all(m);
        let stands = m.standing(record.team().into());
        let army = m.army(m.side_of(record));
        // The numbers of a wave count as those of the records do.
        let count = (army.most * wave + army.parts / 2).checked_div(army.parts).unwrap_or(wave);
        let count = count.min(army.most - stands);
        m.march(line, record, count)
    }),
    ("store_normalized_team_count", |m, v| {
        let team = m.get(v, 1);
        crate::teams::look_at_all(m);
        let stands = m.standing(team);
        let defends = m.mission.as_ref().is_some_and(|mission| {
            usize::try_from(team).is_ok_and(|n| mission.defenders.get(n).copied().unwrap_or(false))
        });
        let army = &m.armies.sides[usize::from(!defends)];
        // As many as the records say stand for all who came at the beginning.
        let count = (stands * army.parts).checked_div(army.came).unwrap_or(stands);
        m.put(v, 0, count);
        true
    }),
    ("add_visitors_to_current_scene", |m, v| {
        let [line, troop, count] = [0, 1, 2].map(|n| m.get(v, n));
        if usize::try_from(line).ok().is_none_or(|line| line >= m.armies.records.len()) {
            m.wrong(say!("the mission has no record {line}", "这场任务没有第 {line} 条记录"));
            return true;
        }
        // The other two only count when several people play.
        let is_shared = m.online.role != Role::Alone;
        let given = |n: usize| {
            let own = (is_shared && v.count > n).then(|| m.get(v, n));
            own.and_then(|own| i32::try_from(own).ok())
        };
        let team = given(3).filter(|team| (0..TEAMS as i32).contains(team));
        let count = count.clamp(0, MOST_AGENTS as i64);
        let called = Called { line, troop, count, team, group: given(4), came: 0 };
        if m.armies.called.len() < MOST_CALLED {
            m.armies.called.push(called);
        } else {
            m.wrong(say!(
                "{MOST_CALLED} calls for visitors wait already",
                "已经有 {MOST_CALLED} 批 visitors 等着进场"
            ));
        }
        true
    }),
    ("num_active_teams_le", |m, v| {
        crate::teams::look_at_all(m);
        let most = m.get(v, 0);
        m.mission.as_ref().is_some_and(|mission| {
            let agents = &mission.agents;
            let alive = agents.iter().filter(|id| agents.is_alive(*id));
            let people = alive.filter(|id| agents.kinds[*id] == Kind::Human);
            let teams: BTreeSet<i32> = people.map(|id| agents.sides[id].team).collect();
            teams.into_iter().filter(|team| *team >= 0).count() as i64 <= most
        })
    }),
    // Everybody whom the records name is there as soon as a mission has begun.
    ("mission_tpl_entry_set_override_flags", |m, v| {
        let leaves = m.get(v, 2);
        m.change_record(v, |_, own| own.leaves = Some(leaves))
    }),
    ("mission_tpl_entry_clear_override_items", |m, v| {
        m.change_record(v, |_, own| own.items = Some(vec![]))
    }),
    ("mission_tpl_entry_add_override_item", |m, v| {
        let item = m.get(v, 2);
        m.change_record(v, |record, own| {
            let items = own.items.get_or_insert_with(|| record.items.clone());
            if items.len() < MOST_ITEMS_OF_RECORD {
                items.push(item);
            }
        })
    }),
    ("scene_allows_mounted_units", |m, _| {
        let scene = m.mission.as_ref().map(|own| own.scene);
        let flags = scene.and_then(|scene| m.scene_flags(scene));
        flags.is_some_and(|flags| flags & NO_HORSES == 0)
    }),
    ("mission_tpl_are_all_agents_spawned", |m, _| m.mission.is_some()),
];
