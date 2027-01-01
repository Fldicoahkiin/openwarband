//! Who comes into a mission: when, how many, from which party, and what a battle does to these parties. The rules and
//! their numbers are those of the original.

use crate::{
    battle::{Comes, MOST_ITEMS_OF_RECORD, Record},
    campaign::{Stack, Visiting},
    looks::{self, Looks},
    machine::{Does, Given, Machine},
    online::Role,
    points::POINTS,
};
use openwarband_mission::{AgentId, Kind, MOST_AGENTS, Status, TEAMS};
use openwarband_words::{Words, say};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

/// `mtef_`.
const ENEMY_PARTY: i64 = 0x1;
const ALLY_PARTY: i64 = 0x2;
const SCENE_SOURCE: i64 = 0x4;
const CONVERSATION_SOURCE: i64 = 0x8;
const VISITOR_SOURCE: i64 = 0x10;
const DEFENDERS: i64 = 0x40;
const ATTACKERS: i64 = 0x80;
const NO_LEADER: i64 = 0x100;
const NO_COMPANIONS: i64 = 0x200;
const NO_REGULARS: i64 = 0x400;
const INFANTRY_FIRST: i64 = 0x1_0000;
pub(crate) const NO_AUTO_RESET: i64 = 0x8_0000;
const REVERSE_ORDER: i64 = 0x100_0000;
const USE_EXACT_NUMBER: i64 = 0x200_0000;

/// `af_override_horse`, and `tf_guarantee_ranged` and `tf_guarantee_horse` in `header_troops.py`.
const NO_HORSE: i64 = 0x100;
const SURE_RANGED: i64 = 0x400_0000;
const SURE_HORSE: i64 = 0x100_0000;

/// `sf_no_horses`.
const NO_HORSES: i64 = 0x800;

/// The party of the player.
const OWN: i64 = 0;

/// Scripts can put any number into a stack. More than so many count as this many.
const MOST_IN_STACK: i64 = 1_000_000;

/// The number of a record has this many bits, and another one that lets chance change it.
const NUMBER: i64 = 0xfff_ffff;
const VARIES: i64 = 0x2000_0000;

/// What the player is told when reinforcements come: those of his side, and those of his enemies.
const ARRIVED: [(&str, &str); 2] = [
    ("ui_reinforcements_have_arrived", "Reinforcements have arrived."),
    ("ui_new_enemies_have_arrived", "New enemies have arrived."),
];
/// How often everybody who waits gets a turn in one step, and what one who comes costs in steps of scripts.
const ROUNDS: usize = 100;
const COSTS: usize = 100;

/// How much an advantage changes the numbers of both sides, and between which limits.
const EVEN: f64 = 15.0;
const LIMITS: [f64; 2] = [0.2, 2.5];
/// People on the field for each one in a record, with the smallest battle size and by the slider.
const LEAST_SIZE: f64 = 1.25;
const BY_SIZE: f64 = 4.0;
/// The advantage that numbers and tactics give, at most, and `skl_tactics` in `header_skills.py`.
const MOST_ADVANTAGE: i64 = 6;
const TACTICS: i64 = 15;

/// Where the people of a record come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    /// Whoever scripts have named for it.
    Visitors,
    /// The player at the place that he enters by, and those who live there.
    Residents,
    /// Only the party of the player.
    Player,
    /// All parties on his side, or on the other one.
    Friends,
    Enemies,
}

impl Record {
    /// Whether it says that its people defend themselves, or that they attack.
    fn is_of_side(&self) -> bool {
        self.flags & (DEFENDERS | ATTACKERS) != 0
    }

    fn source(&self, player_defends: bool) -> Source {
        match self.flags {
            flags if flags & VISITOR_SOURCE != 0 => Source::Visitors,
            flags if flags & SCENE_SOURCE != 0 => Source::Residents,
            flags if self.is_of_side() => match (flags & DEFENDERS != 0) == player_defends {
                true => Source::Friends,
                false => Source::Enemies,
            },
            flags if flags & ENEMY_PARTY != 0 => Source::Enemies,
            flags if flags & ALLY_PARTY != 0 => Source::Friends,
            _ => Source::Player,
        }
    }

    /// The team of its people, or -1. `mtef_team_0` and the others only count where the side does not say it already.
    fn team(&self, source: Source) -> i32 {
        let usual = match source {
            Source::Visitors | Source::Residents => -1,
            Source::Player | Source::Friends => 0,
            Source::Enemies => 1,
        };
        let own = (self.flags >> 12 & 7) as i32 - 1;
        let can_choose = self.is_of_side() || usual < 0;
        if can_choose && own >= 0 { own } else { usual }
    }
}

/// Those of one troop in a party who can fight.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Fit {
    /// Its place in the party.
    row: usize,
    troop: i64,
    /// How many there were at the beginning, and how many have not come yet.
    all: i64,
    left: i64,
    is_hero: bool,
    /// `tf_`, and whether a hero has a horse.
    flags: i64,
    rides: bool,
}

impl Fit {
    /// Whether a record leaves them out. The player comes all the same.
    fn is_left_out(&self, record: &Record) -> bool {
        let flag = match (self.is_hero, self.row) {
            (true, 0) => NO_LEADER,
            (true, _) => NO_COMPANIONS,
            _ => NO_REGULARS,
        };
        record.flags & flag != 0
    }

    /// 0 for infantry, 1 for archers, and 2 for cavalry.
    fn class(&self, record: &Record) -> i64 {
        let rides = if self.is_hero { self.rides } else { self.flags & SURE_HORSE != 0 };
        match () {
            () if rides && record.leaves & NO_HORSE == 0 => 2,
            () if !self.is_hero && self.flags & SURE_RANGED != 0 => 1,
            () => 0,
        }
    }
}

/// A party that fights, stack by stack.
#[derive(Clone, Debug, Default, PartialEq)]
struct Waiting {
    party: i64,
    stacks: Vec<Fit>,
}

impl Waiting {
    /// How many of them can fight, apart from heroes if only soldiers count.
    fn count(&self, only_soldiers: bool) -> i64 {
        let counts = |own: &&Fit| !only_soldiers || !own.is_hero;
        self.stacks.iter().filter(counts).map(|own| own.all).sum()
    }
}

/// What a record of the mission still brings.
#[derive(Clone, Debug, Default, PartialEq)]
struct Line {
    waits: i64,
    /// Nobody is left who could come by it.
    is_exhausted: bool,
    /// How many have come by it.
    came: i64,
    /// Those who live there and have not come yet, the last one first.
    residents: Vec<i64>,
}

/// Those who fight, while the battle goes on.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Armies {
    /// The parties on the side of the player, his own one among them, and those on the other side.
    sides: [Vec<Waiting>; 2],
    /// Whether the player is among the defenders.
    defends: bool,
    /// The player has come in.
    has_player: bool,
    /// The other heroes who have. Nobody comes twice, although he lives there and is in a party as well.
    heroes: BTreeSet<i64>,
    /// The records of the mission, as scripts have changed them, and what becomes of each.
    records: Rc<[Record]>,
    lines: Vec<Line>,
    /// For both sides, whether the player is told when the next one comes.
    announces: [bool; 2],
    /// The numbers from which the faces of the player's soldiers come, as they were at the beginning.
    looks: Looks,
    /// Those of them who have fallen, and whether they are dead.
    fallen: BTreeMap<AgentId, bool>,
}

/// Somebody who comes next, and his party.
struct Taken {
    troop: i64,
    party: i64,
    dna: Option<i64>,
    team: Option<i32>,
    group: Option<i32>,
}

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

    /// Those of a stack who can fight. The player comes however badly he is hurt.
    fn fit(&self, row: usize, stack: &Stack) -> Option<Fit> {
        let own = self.state.campaign.troop(stack.troop)?;
        let is_hero = own.is_hero();
        let is_player = stack.troop == self.state.campaign.player_troop;
        let count = match is_hero {
            true if !is_player && own.is_wounded(stack.troop, &self.rules) => 0,
            true => stack.count,
            false => stack.count.saturating_sub(stack.wounded),
        };
        let all = count.clamp(0, MOST_IN_STACK);
        let rides = own.things.get(crate::troops::HORSE).is_some_and(Option::is_some);
        Some(Fit { row, troop: stack.troop, all, left: all, is_hero, flags: own.flags, rides })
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
            let stacks = campaign.party(party)?.members.iter().enumerate();
            let stacks = stacks.filter_map(|(row, own)| self.fit(row, own));
            Some(Waiting { party, stacks: stacks.filter(|own| own.all > 0).collect() })
        };
        let waiting: Vec<Waiting> = group.into_iter().filter_map(waiting).collect();
        self.look(waiting.iter().map(|own| own.stacks.len()).sum());
        waiting
    }

    /// Who fights whom: whether the player defends himself, a party of his side that he has joined if there is one, and
    /// the one against him.
    fn opposed(&self) -> (bool, Option<i64>, i64) {
        let met = self.state.campaign.shown.met;
        let battle = self.battle_of(met.party).filter(|_| met.party > OWN);
        let battle = battle.and_then(|at| self.state.campaign.battles.get(at)).copied();
        let (defends, enemy, friend) = match battle {
            // The player joins others who fight already. He has said whom he is against.
            Some(battle) if met.enemy == 0 => (false, battle.defender, Some(battle.attacker)),
            Some(battle) => (true, battle.attacker, Some(battle.defender)),
            None => (met.attacks, met.party, None),
        };
        (defends, friend.filter(|friend| *friend != OWN), enemy)
    }

    /// The parties on the side of the player, and those against him.
    fn both_sides(&mut self) -> [Vec<Waiting>; 2] {
        let (_, friend, enemy) = self.opposed();
        let mut own = self.waiting(OWN);
        own.extend(friend.map_or(vec![], |friend| self.waiting(friend)));
        [own, if enemy > OWN { self.waiting(enemy) } else { vec![] }]
    }

    /// Works out what the numbers and the tactics of both sides give the player in the next battle.
    pub(crate) fn weigh_sides(&mut self) {
        let (_, _, enemy) = self.opposed();
        if enemy <= OWN {
            return;
        }
        let [own, theirs] = self.both_sides();
        let campaign = &self.state.campaign;
        let is_hero = |own: &&Stack| campaign.troop(own.troop).is_some_and(|troop| troop.is_hero());
        // Heroes of his own party count although they are wounded.
        let heroes = campaign.party(OWN).into_iter().flat_map(|own| &own.members);
        let heroes: i64 = heroes.filter(is_hero).map(|own| own.count).sum();
        let count = |party: &Waiting| match party.party {
            OWN => heroes + party.count(true),
            _ => party.count(false),
        };
        let [own, theirs] = [own, theirs].map(|side| side.iter().map(count).sum::<i64>() as f64);
        let [ours, others] =
            [OWN, enemy].map(|party| self.party_skill(party, TACTICS).unwrap_or(0) / 2);
        let more = if own >= theirs {
            own / theirs.max(f64::MIN_POSITIVE) - 1.0
        } else {
            1.0 - theirs / own.max(f64::MIN_POSITIVE)
        };
        let weight = ((own + theirs) / 50.0).clamp(0.5, 1.0);
        let more = (more * weight).clamp(-1000.0, 1000.0).round() as i64;
        let advantage = (more + ours - others).clamp(-20, 20).min(MOST_ADVANTAGE);
        self.state.campaign.advantage = advantage;
    }

    /// People on the field for each one in a record, on one of the sides.
    fn crowd(&self, is_enemy: bool) -> f64 {
        let advantage = self.mission.as_ref().map_or(0, |mission| mission.advantage) as f64;
        let advantage = if is_enemy { -advantage } else { advantage };
        let size = self.options.battle_size.clamp(0, 10_000) as f64 / 1000.0;
        let share = ((EVEN + advantage) / EVEN).clamp(LIMITS[0], LIMITS[1]);
        share * (LEAST_SIZE + BY_SIZE * size)
    }

    /// How many come by a record that says so many.
    fn number_of(&mut self, line: usize, record: &Record, number: i64) -> i64 {
        let count = number & NUMBER;
        let source = record.source(self.armies.defends);
        let count = match record.flags {
            flags if flags & (SCENE_SOURCE | USE_EXACT_NUMBER) != 0 => count,
            flags if flags & CONVERSATION_SOURCE != 0 => 1,
            flags if flags & VISITOR_SOURCE != 0 => {
                let scene = self.mission.as_ref().map_or(-1, |mission| mission.scene);
                let queue = self.state.campaign.visitors.get(&(scene, line as i64));
                let groups = queue.map_or(0, |queue| queue.groups.len());
                let waits = queue.map_or(0, |queue| {
                    queue.groups.iter().fold(0, |all: i64, own| all.saturating_add(own.count))
                });
                self.look(groups);
                waits
            }
            _ if count == 0 => 0,
            _ => {
                let count = count as f64 * self.crowd(source == Source::Enemies);
                (count.round() as i64).max(1)
            }
        };
        let count = match number & VARIES != 0 {
            true => (count as f64 * (0.6 + 0.8 * self.state.dice())).round() as i64,
            false => count,
        };
        count.clamp(0, MOST_AGENTS as i64)
    }

    /// Finds out how many come by each record, before the triggers of the mission run.
    pub(crate) fn muster(&mut self, records: Rc<[Record]>) {
        let (defends, ..) = self.opposed();
        self.armies = Armies { defends, records: records.clone(), ..Armies::default() };
        let player = self.mission.as_ref().map(|mission| mission.scene);
        for (at, record) in records.iter().enumerate() {
            let waits = self.number_of(at, record, record.most);
            let residents = match record.source(defends) {
                Source::Residents => self.residents(player.unwrap_or(-1), record.entry),
                _ => vec![],
            };
            self.armies.lines.push(Line { waits, residents, ..Line::default() });
            let team = record.team(record.source(defends));
            if let (Ok(team), Some(mission)) = (usize::try_from(team), &mut self.mission) {
                mission.defenders[team] |= record.flags & DEFENDERS != 0;
            }
        }
    }

    /// The troops that live at an entry point of a scene, from the first to the last.
    fn residents(&mut self, scene: i64, entry: i64) -> Vec<i64> {
        self.look(self.data.sites.len());
        let homes = &self.state.campaign.homes;
        let home = |(troop, home): (i64, &i64)| (troop, *homes.get(&troop).unwrap_or(home));
        let lives = |(_, home): &(i64, i64)| home & 0xffff == scene && home >> 16 & 0xff == entry;
        let all = (0..).zip(&self.data.sites).map(home).filter(lives);
        all.map(|(troop, _)| troop).collect()
    }

    /// Takes the parties as they are now. Scripts may have changed them until the first one comes.
    pub(crate) fn call_up(&mut self) {
        self.armies.sides = self.both_sides();
        self.armies.looks = self.state.looks().clone();
    }

    /// Visitors of troops that do not exist never come. The answer says which ones these are.
    pub(crate) fn send_away_nobodies(&mut self, scene: i64, template: &str) -> Vec<Words> {
        let troops = self.state.campaign.troops.len();
        let mut why = vec![];
        for ((of, line), queue) in &mut self.state.campaign.visitors {
            queue.groups.retain(|own| {
                let number = own.troop;
                let is_there = usize::try_from(number).is_ok_and(|number| number < troops);
                if !is_there && *of == scene {
                    why.push(say!(
                        "record {line} of the mission template `{template}` brings visitors of troop {number}, which does not exist",
                        "mission template `{template}` 的第 {line} 条要带进来的兵种 {number} 不存在"
                    ));
                }
                is_there || *of != scene
            });
        }
        self.state.campaign.visitors.retain(|_, queue| !queue.groups.is_empty());
        why
    }

    /// Whether somebody still waits for his turn to come by a record.
    fn is_awaited(&self, scene: i64, line: usize) -> bool {
        let (own, record) = (&self.armies.lines[line], &self.armies.records[line]);
        match record.flags & VISITOR_SOURCE != 0 {
            // A queue without anybody is not kept.
            true => self.state.campaign.visitors.contains_key(&(scene, line as i64)),
            false => own.waits > 0 && !own.is_exhausted,
        }
    }

    /// Lets one come by each record in turn, as long as somebody comes and there is time for it. `is_first` is for the
    /// moment when the mission begins. False if there is no room for somebody.
    pub(crate) fn bring_waiting(&mut self, is_first: bool) -> bool {
        // Only the server lets somebody come.
        let Some(scene) = self.mission.as_ref().map(|mission| mission.scene) else { return true };
        if self.online.role == Role::Guest {
            return true;
        }
        let (begun, records) = (self.count(), self.armies.records.clone());
        if !is_first {
            self.reset_points(&records);
        }
        for _ in 0..ROUNDS {
            let mut has_come = false;
            for (line, record) in records.iter().enumerate() {
                if !self.is_awaited(scene, line) {
                    continue;
                }
                let source = record.source(self.armies.defends);
                let Some(next) = self.next_of(line, record, source, is_first) else { continue };
                let point = record.entry.clamp(0, POINTS as i64 - 1) as usize;
                let who = Comes {
                    troop: next.troop,
                    at: self.place_at_point(point),
                    team: next.team.unwrap_or(record.team(source)),
                    entry: line as i64,
                    point: point as i64,
                    dna: next.dna,
                    record: Some(record),
                    player: None,
                    party: next.party,
                    group: next.group,
                };
                if self.state.campaign.troop(next.troop).is_some_and(|troop| troop.is_hero()) {
                    self.armies.heroes.insert(next.troop);
                }
                let own = &mut self.armies.lines[line];
                (own.waits, own.came, has_come) = (own.waits - 1, own.came + 1, true);
                self.look(COSTS);
                let left = self.most.saturating_sub(self.count() - begun);
                self.move_point(point, left);
                let is_enemy = usize::from(source == Source::Enemies);
                if !self.bring(&who) {
                    return false;
                }
                if std::mem::take(&mut self.armies.announces[is_enemy]) {
                    self.say_in_words(ARRIVED[is_enemy], Some(0xff_ffff));
                }
                // The triggers of all who come may together take as long as one run.
                if self.count() - begun > self.most {
                    return true;
                }
            }
            if !has_come {
                break;
            }
        }
        true
    }

    /// Nobody else comes, since there is no room for more.
    pub(crate) fn turn_away(&mut self) {
        let Some(scene) = self.mission.as_ref().map(|mission| mission.scene) else { return };
        self.state.campaign.visitors.retain(|(of, _), _| *of != scene);
        self.armies.lines.iter_mut().for_each(|own| own.waits = 0);
    }

    /// Who comes next by a record.
    fn next_of(
        &mut self,
        line: usize,
        record: &Record,
        source: Source,
        is_first: bool,
    ) -> Option<Taken> {
        let of_nobody =
            |troop: i64, dna: Option<i64>| Taken { troop, party: -1, dna, team: None, group: None };
        match source {
            Source::Visitors => {
                let (next, dna) = self.next_visitor(line)?;
                Some(Taken { team: next.team, group: next.group, ..of_nobody(next.troop, dna) })
            }
            Source::Residents => {
                let player = self.state.campaign.player_troop;
                let enters = self.state.campaign.next.entry == record.entry;
                if !is_first {
                    self.armies.lines[line].is_exhausted = true;
                    return None;
                }
                let armies = &mut self.armies;
                let next = match enters && !armies.has_player {
                    true => Some(player),
                    false => {
                        let mut others = armies.lines[line].residents.drain(..).rev();
                        let next = others.find(|troop| !armies.heroes.contains(troop));
                        let left: Vec<i64> = others.rev().collect();
                        armies.lines[line].residents = left;
                        next
                    }
                };
                self.armies.lines[line].is_exhausted = next.is_none();
                next.map(|troop| of_nobody(troop, None))
            }
            _ => self.next_of_parties(line, record, source),
        }
    }

    /// The one whom a script has named last, and the number that his face and his things come from. Nobody has said it if
    /// it is the same each time that the player comes there.
    fn next_visitor(&mut self, line: usize) -> Option<(Visiting, Option<i64>)> {
        let scene = self.mission.as_ref()?.scene;
        let (campaign, came) = (&mut self.state.campaign, self.armies.lines[line].came);
        let place = (scene, line as i64);
        let queue = campaign.visitors.get_mut(&place)?;
        let next = queue.groups.last_mut().map(|own| {
            own.count -= 1;
            *own
        });
        // Nobody of a group is left, or of all of them.
        if next.is_some_and(|own| own.count <= 0) {
            queue.groups.pop();
        }
        if queue.groups.is_empty() {
            campaign.visitors.remove(&place);
        }
        let next = next?;
        let dna = campaign.visitor_dna.get(&place).copied();
        let usual = 147 * campaign.seed + 79 * scene + 37 * line as i64 + 19 * came;
        let is_hero = campaign.troop(next.troop).is_some_and(|troop| troop.is_hero());
        Some((next, dna.or((!is_hero).then_some(usual))))
    }

    /// Takes the next one out of a party of a side: one of them by chance, and in it the first stack that chance agrees
    /// with. The player goes before everybody else.
    fn next_of_parties(&mut self, line: usize, record: &Record, source: Source) -> Option<Taken> {
        let (flags, player) = (record.flags, self.state.campaign.player_troop);
        let (is_enemy, has_player) = (source == Source::Enemies, self.armies.has_player);
        let side = &self.armies.sides[usize::from(is_enemy)];
        let is_own = |party: &Waiting| !is_enemy && party.party == OWN;
        let only_own = source == Source::Player || record.is_of_side() && !is_enemy && !has_player;
        let party = match side.iter().position(is_own).filter(|_| only_own) {
            Some(own) => own,
            None => self.state.random_between(0, side.len() as i64) as usize,
        };
        let heroes = &self.armies.heroes;
        let can_come =
            |own: &Fit| own.left > 0 && !own.is_left_out(record) && !heroes.contains(&own.troop);
        let parties = side.iter().filter(|party| source != Source::Player || is_own(party));
        let all: Vec<&Fit> =
            parties.flat_map(|own| &own.stacks).filter(|own| can_come(own)).collect();
        let first = (0..3).find(|class| flags & (INFANTRY_FIRST << class) != 0);
        let first = first.filter(|first| all.iter().any(|own| own.class(record) == *first));
        let is_exhausted = all.is_empty();
        let chosen = side.get(party);
        let soldiers = chosen.map_or(0, |own| own.count(true)).max(1) as f64;
        let comes = |own: &Fit, dice: f64| {
            let is_wanted = first.is_none_or(|first| own.class(record) == first);
            let share = own.all as f64 / soldiers + 0.25;
            can_come(own) && is_wanted && (own.is_hero || dice <= share)
        };
        let stacks = chosen.map_or(0, |own| own.stacks.len());
        let seen: usize = side.iter().map(|own| own.stacks.len()).sum();
        let is_player = |own: &Fit| own.troop == player && own.left > 0;
        let player = chosen
            .filter(|own| is_own(own) && !has_player)
            .and_then(|own| own.stacks.iter().position(is_player));
        let place = player.or_else(|| {
            (0..stacks).find_map(|n| {
                let place = if flags & REVERSE_ORDER != 0 { stacks - 1 - n } else { n };
                let dice = self.state.dice();
                comes(&self.armies.sides[usize::from(is_enemy)][party].stacks[place], dice)
                    .then_some(place)
            })
        });
        self.look(seen + stacks);
        let Some(place) = place else {
            self.armies.lines[line].is_exhausted = is_exhausted;
            return None;
        };
        let party = &mut self.armies.sides[usize::from(is_enemy)][party];
        let (number, own) = (party.party, &mut party.stacks[place]);
        own.left -= 1;
        let taken = *own;
        let dna = match taken.is_hero || number != OWN {
            true => None,
            false => {
                let place = usize::try_from(taken.all - taken.left - 1).ok();
                place.and_then(|place| self.armies.looks.get(taken.row, place)).map(i64::from)
            }
        };
        Some(Taken { troop: taken.troop, party: number, dna, team: None, group: None })
    }

    /// Lets so many more come by a record, as if it had begun with this number. They come in at its first place again.
    fn reinforce(&mut self, line: usize, number: i64) {
        let Some(record) = self.armies.records.get(line).cloned() else { return };
        let count = self.number_of(line, &record, number);
        let is_enemy = record.source(self.armies.defends) == Source::Enemies;
        let Some(own) = self.armies.lines.get_mut(line) else { return };
        own.waits = own.waits.max(0).saturating_add(count).min(MOST_AGENTS as i64);
        own.is_exhausted = false;
        self.armies.announces[usize::from(is_enemy)] = true;
        self.return_point(record.entry.clamp(0, POINTS as i64 - 1) as usize);
    }

    /// How many people of a team and of its friends are on the field and can still fight, and whether they are enemies of
    /// the player.
    fn standing_with(&self, team: i64) -> (usize, bool) {
        let Some(mission) = &self.mission else { return (0, false) };
        let Ok(team) = i32::try_from(team) else { return (0, false) };
        let agents = &mission.agents;
        let is_friend = |own: i32| own == team || mission.relation_of_teams(team, own) > 0;
        let stands = |id: &AgentId| {
            agents.kinds[*id] == Kind::Human
                && agents.is_alive(*id)
                && is_friend(agents.sides[*id].team)
        };
        let own = mission.player.map_or(0, |player| agents.sides[player].team);
        (agents.iter().filter(stands).count(), mission.relation_of_teams(own, team) < 0)
    }

    fn no_record(&mut self, line: i64) {
        self.wrong(say!("the mission has no record {line}", "这场任务没有第 {line} 条记录"));
    }

    /// Whoever has fallen is missing in his party from here on, or is wounded there.
    pub fn count_fallen(&mut self, agent: AgentId) {
        let Some(mission) = &self.mission else { return };
        let (origin, status) = (mission.agents.origins[agent], mission.agents.lives[agent].status);
        let campaign = &mut self.state.campaign;
        if let Some(hero) = campaign.troop_mut(origin.troop).filter(|troop| troop.is_hero()) {
            hero.hurt = 100;
            return;
        }
        let is_dead = status == Status::Dead;
        let counts = self.state.change_party(origin.party, looks::NONE, |party| {
            let mut stacks = party.members.iter_mut();
            let Some(stack) = stacks.find(|own| own.troop == origin.troop && own.count > 0) else {
                return false;
            };
            if is_dead {
                stack.count -= 1;
                stack.wounded = stack.wounded.min(stack.count);
                party.members.retain(|own| own.count > 0);
            } else {
                stack.wounded = (stack.wounded + 1).min(stack.count);
            }
            true
        });
        if counts == Some(true) && origin.party == self.state.campaign.main_party {
            self.armies.fallen.insert(agent, is_dead);
        }
    }

    /// The soldiers of the player who have fallen leave their places in the stacks to the others.
    fn close_ranks(&mut self) {
        let fallen = std::mem::take(&mut self.armies.fallen);
        let Some(mission) = self.mission.as_ref().filter(|_| !fallen.is_empty()) else { return };
        let (main, mut came) = (self.state.campaign.main_party, BTreeMap::new());
        let mut places = vec![];
        for (agent, origin) in mission.agents.origins.iter().enumerate() {
            if origin.party == main {
                let place: &mut usize = came.entry(origin.troop).or_default();
                places.extend(fallen.get(&agent).map(|is_dead| (origin.troop, *place, *is_dead)));
                *place += 1;
            }
        }
        self.state.sort_fallen(&places);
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
        self.close_ranks();
        self.armies = Armies::default();
        self.give_back();
        self.refill();
    }

    /// Notes that the player is there, and says whether he was before.
    pub(crate) fn player_comes(&mut self) -> bool {
        std::mem::replace(&mut self.armies.has_player, true)
    }
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("add_reinforcements_to_entry", |m, v| {
        let (line, number) = (m.get(v, 0), m.get(v, 1).max(0));
        match usize::try_from(line).ok().filter(|line| *line < m.armies.lines.len()) {
            Some(line) => m.reinforce(line, number),
            None => m.no_record(line),
        }
        true
    }),
    // The other way around: so many in a record would bring those who still stand.
    ("store_normalized_team_count", |m, v| {
        let team = m.get(v, 1);
        crate::teams::look_at_all(m);
        let (count, is_enemy) = m.standing_with(team);
        let count = match count {
            0 => 0,
            count => ((count as f64 / m.crowd(is_enemy)).round() as i64).max(1),
        };
        m.put(v, 0, count);
        true
    }),
    ("add_visitors_to_current_scene", |m, v| {
        let [line, troop, count] = [0, 1, 2].map(|n| m.get(v, n));
        if usize::try_from(line).ok().is_none_or(|line| line >= m.armies.records.len()) {
            m.no_record(line);
            return true;
        }
        // The other two only count when several people play.
        let is_shared = m.online.role != Role::Alone;
        let given = |n: usize| {
            let own = (is_shared && v.count > n).then(|| m.get(v, n));
            own.and_then(|own| i32::try_from(own).ok())
        };
        let team = given(3).filter(|team| (0..TEAMS as i32).contains(team));
        let visiting =
            Visiting { troop, count: count.clamp(0, MOST_AGENTS as i64), team, group: given(4) };
        let scene = m.mission.as_ref().map(|mission| mission.scene);
        if let Some(scene) = scene.filter(|_| m.state.campaign.troop(troop).is_some()) {
            m.invite((scene, line), visiting);
            m.state.campaign.visitor_dna.remove(&(scene, line));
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
    ("mission_tpl_are_all_agents_spawned", |m, _| {
        let (scene, lines) =
            (m.mission.as_ref().map(|mission| mission.scene), m.armies.lines.len());
        m.look(lines);
        scene.is_some_and(|scene| (0..lines).all(|line| !m.is_awaited(scene, line)))
    }),
];
