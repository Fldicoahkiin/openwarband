//! A scene in which something goes on: a battle, a visit to a town, a talk.

use crate::{
    Actions, Attack, Blow, Blows, Draws, Fighting, Figure, Handled, Horses, ItemKind, ItemType,
    Laws, Leaps, Missile, Mounts, Moves, Paths, PropKind, Shooting, Things, Thinking, Walking,
    agents::{AgentId, Agents, Arrival, Frame, Kind, Side, Status, WEAPON_SLOTS},
    mind::{Field, Glance},
    onward::{Around, Onward, Stride},
    past::Past,
    rules::Asks,
    step::{Does, Squares},
};
use glam::{Mat3, Vec2, Vec3};
use openwarband_table::{Parameters, Words, say};
use std::{collections::BTreeMap, sync::Arc};

/// People and horses in one mission, over all of its time.
pub const MOST_AGENTS: usize = 60_000;
/// Places to come in, and what single people are to each other, in one mission.
const MOST_ENTRIES: i64 = 1024;
const MOST_RELATIONS: usize = 1 << 16;
pub const TEAMS: usize = 8;
pub const DIVISIONS: usize = 9;

/// The orders that a division follows. All numbers are those of `header_mission_templates.py`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orders {
    /// `mordr_`.
    pub movement: i32,
    /// `rordr_`.
    pub riding: i32,
    /// `wordr_`.
    pub weapons: i32,
    /// `aordr_`.
    pub hold_fire: i32,
    /// The place to hold, once somebody has said one.
    pub at: Option<Frame>,
    /// How often it has been told to spread out, less how often to stand closer.
    pub apart: i32,
    pub rows: i32,
    /// Whether it does what the player says.
    pub listens: bool,
}

impl Default for Orders {
    /// Scripts of the original give the custom battle no orders, and everybody charges.
    fn default() -> Self {
        Self {
            movement: crate::mind::mordr::CHARGE,
            riding: 0,
            weapons: 0,
            hold_fire: 0,
            at: None,
            apart: 0,
            rows: 0,
            listens: false,
        }
    }
}

/// `mordr_` that change something else than where to go.
mod mordr {
    pub const MOUNT: i64 = 3;
    pub const DISMOUNT: i64 = 4;
    pub const STAND_CLOSER: i64 = 7;
    pub const SPREAD_OUT: i64 = 8;
    pub const USE_BLUNT_WEAPONS: i64 = 9;
    pub const USE_ANY_WEAPON: i64 = 10;
    pub const HOLD_FIRE: i64 = 12;
    pub const FIRE_AT_WILL: i64 = 13;
    pub const USE_MELEE_WEAPONS: i64 = 15;
    pub const USE_RANGED_WEAPONS: i64 = 16;
    pub const FIRE_AT_MY_COMMAND: i64 = 17;
    pub const RIGHT_FIRE_NOW: i64 = 21;
    pub const FORM_1_ROW: i64 = 22;
    pub const FORM_5_ROW: i64 = 26;
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Team {
    /// To each team: below 0 are enemies, above it friends.
    pub relations: [i32; TEAMS],
    pub leader: Option<AgentId>,
    pub divisions: [Orders; DIVISIONS],
}

/// What is left of what a hit costs somebody, as a share, as the player has chosen it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eases {
    /// For the player and his horse.
    pub player: f32,
    /// For all others of his party and theirs.
    pub party: f32,
}

impl Default for Eases {
    fn default() -> Self {
        Self { player: 1.0, party: 1.0 }
    }
}

/// Where people come into the scene.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Entry {
    pub frame: Frame,
    /// The scene has none of this number, so one was made up.
    pub generated: bool,
}

/// Blows that may wait for their effect at once, when scripts add some.
pub const MOST_BLOWS: usize = 1 << 13;

/// What a mission needs to know about its module. All of them share it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rulebook {
    pub actions: Actions,
    pub items: Vec<ItemKind>,
    pub props: Vec<PropKind>,
    pub moves: Moves,
    pub blows: Blows,
    pub draws: Draws,
    pub leaps: Leaps,
    pub mounts: Mounts,
    pub laws: Laws,
    /// The body of people. Without it, no weapon touches anybody.
    pub figure: Option<Figure>,
    /// The body of horses.
    pub mount: Option<Figure>,
}

impl Rulebook {
    /// The body that weapons hit.
    pub fn body(&self, kind: Kind) -> Option<&Figure> {
        match kind {
            Kind::Human => self.figure.as_ref(),
            Kind::Horse => self.mount.as_ref(),
        }
    }

    /// Where the first bone of a movement has got to after some seconds, seen from where it was before. Nothing once the
    /// movement is over, or if its clip is not there.
    pub fn film(&self, action: u16, passed: f32) -> Option<Frame> {
        let part = self.actions.get(action)?.parts.first()?;
        let clip = self.figure.as_ref()?.clips.get(&part.clip)?;
        let share = Some(passed / part.seconds.max(1e-3)).filter(|share| *share < 1.0)?;
        let [first, last] = part.frames.map(|frame| frame as f32);
        let frame = first + (last - first) * share;
        let turn = clip.turn(0, frame).filter(|turn| turn.is_finite()).unwrap_or_default();
        let at = Some(clip.shift(frame)).filter(|at| at.is_finite()).unwrap_or_default();
        Some(Frame { at, axes: Mat3::from_quat(turn) })
    }

    /// The rules of the original with the actions and items of a module.
    pub fn new(actions: Actions, items: Vec<ItemKind>) -> Self {
        Self {
            moves: Moves::new(&actions),
            blows: Blows::new(&actions),
            draws: Draws::new(&actions),
            leaps: Leaps::new(&actions),
            mounts: Mounts::new(&actions),
            actions,
            items,
            props: vec![],
            laws: Laws::default(),
            figure: None,
            mount: None,
        }
    }
}

/// Everything about it that can change.
#[derive(Clone, Debug, PartialEq)]
pub struct Mission {
    pub rules: Arc<Rulebook>,
    pub walking: Walking,
    pub fighting: Fighting,
    pub thinking: Thinking,
    pub shooting: Shooting,
    pub horses: Horses,
    pub template: u32,
    pub scene: i64,
    pub agents: Agents,
    pub teams: [Team; TEAMS],
    pub player: Option<AgentId>,
    /// What the numbers for the decisions of everybody are drawn from.
    pub seed: u64,
    /// Teams that defend. The others attack.
    pub defenders: [bool; TEAMS],
    /// Seconds since it began.
    pub time: f64,
    /// When each of the three clocks for scripts was set to 0.
    pub clocks: [f64; 3],
    pub time_speed: f32,
    /// It rains, which is bad for bows and crossbows, and whoever goes gets on more slowly.
    pub rains: bool,
    /// The time of the day, from 0 to 24, and how far one can see in the fog: 0 if there is none.
    pub hour: f32,
    pub fog: f32,
    /// The player sees through his own eyes, so that his body points to where he looks.
    pub sees_as_player: bool,
    /// The speed that it goes to, and how much it changes in a second.
    pub(crate) slows: Option<(f32, f32)>,
    pub(crate) entries: BTreeMap<i64, Entry>,
    /// What single people are to each other, whatever their teams are.
    relations: BTreeMap<(AgentId, AgentId), i32>,
    /// Where the next one comes that a script calls: `set_spawn_position`.
    pub spawns_at: Frame,
    /// The corners of the scene.
    pub bounds: [Vec2; 2],
    /// Where soldiers can walk in it.
    pub paths: Arc<Paths>,
    /// Between which shares of a strike it meets props, for each way of it, where a script has said so.
    pub meets_props: [Option<[f32; 2]>; 4],
    pub advantage: i64,
    /// Several people play, and some rules are other ones.
    pub online: bool,
    /// Nobody dies in it: `mtf_arena_fight`.
    pub arena: bool,
    /// How well the party of the player heals. It keeps some of his side from dying.
    pub surgery: Option<i32>,
    /// How fast weapons are, from 0 to 4, by `combat_speed`. 2 is the usual.
    pub tempo: i32,
    /// What is left of the damage to the player and to his party.
    pub eases: Eases,
    /// How poorly those fight whom nobody steers, as the player has chosen: 0 is good, 1 is average, and 2 is poor.
    pub ease: i32,
    /// When it ends, once somebody has said so.
    pub ends: Option<f64>,
    pub can_talk: bool,
    pub cheers: bool,
    pub duels: bool,
    /// Those that have touched somebody in the last step and have had no effect yet.
    pub(crate) blows: Vec<Blow>,
    /// The kind of the props beside which the players of each team come in rather than elsewhere.
    pub draws: [Option<i64>; TEAMS],
    /// What others decide.
    pub(crate) asks: Asks,
    /// What stands in the scene.
    pub things: Things,
    /// What flies, and what lies around.
    pub missiles: Vec<Missile>,
    /// How high the water stands.
    pub water: f32,
    /// How many there have been.
    pub(crate) shot_count: u32,
    /// Those that were shot, and those that fell into the water, since somebody asked.
    pub(crate) shots: Vec<Missile>,
    pub(crate) dives: Vec<Missile>,
    pub(crate) lands: Vec<Missile>,
    /// What people have done with their things since somebody asked.
    pub(crate) handled: Vec<(AgentId, Handled)>,
    /// Somebody goes through what he has done already: nothing comes of it for the others.
    pub(crate) replays: bool,
    /// Whose turn it is next to look around for an enemy.
    pub(crate) looks_next: AgentId,
    /// A server somewhere else decides what comes of it. Here nothing is shot, dropped or picked up; whoever follows
    /// the server does that.
    pub follows: bool,
    pub(crate) past: Past,
    pub(crate) lists: Lists,
}

/// Lists that a step fills anew, kept so that it does not ask for memory each time. They say nothing about a mission: a copy
/// begins without them, and two missions are the same whatever is in them.
#[derive(Debug, Default)]
pub(crate) struct Lists {
    /// Where everybody wants to get who walks by himself, who is around him, and what he keeps of it.
    pub onward: Vec<Onward>,
    pub around: Around,
    pub strides: Vec<Stride>,
    /// Where everybody stands who has not gone anywhere, and the [`crate::Ground::changes`] with which that was found out. He stays
    /// there as long as they are the same.
    pub rests: Vec<Option<Vec3>>,
    pub rested: Option<u64>,
    /// The numbers of everybody, what is known about each of them, and who is alive.
    pub numbers: Vec<AgentId>,
    pub glances: Vec<Glance>,
    pub alive: Vec<AgentId>,
    /// What everybody does behind his movements, and who rides.
    pub does: Vec<Does>,
    pub riders: Vec<AgentId>,
    /// How many go for whom.
    pub taken: Vec<u32>,
    /// Everybody who is alive in the squares of the ground, to find enemies.
    pub field: Field,
    /// Everybody who is alive, and how wide the squares are, or 0 once people have moved.
    pub people: Squares,
    pub gathered: f32,
}

impl Clone for Lists {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl PartialEq for Lists {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Mission {
    pub fn new(rules: Arc<Rulebook>, template: u32, scene: i64) -> Self {
        // Scripts of the original say which teams are friends, or that they do nothing to each other.
        let friends_of = |team: usize| {
            let mut relations = [-1; TEAMS];
            relations[team] = 1;
            Team { relations, ..Team::default() }
        };
        Self {
            rules,
            walking: Walking::default(),
            fighting: Fighting::default(),
            thinking: Thinking::default(),
            shooting: Shooting::default(),
            horses: Horses::default(),
            template,
            scene,
            agents: Agents::default(),
            teams: std::array::from_fn(friends_of),
            player: None,
            seed: 0,
            defenders: [false; TEAMS],
            time: 0.0,
            clocks: [0.0; 3],
            time_speed: 1.0,
            rains: false,
            hour: 12.0,
            fog: 0.0,
            sees_as_player: false,
            slows: None,
            entries: BTreeMap::new(),
            relations: BTreeMap::new(),
            spawns_at: Frame::default(),
            bounds: [Vec2::ZERO; 2],
            paths: Arc::default(),
            meets_props: [None; 4],
            advantage: 0,
            online: false,
            arena: false,
            surgery: None,
            tempo: 2,
            eases: Eases::default(),
            ease: 2,
            ends: None,
            can_talk: true,
            cheers: true,
            duels: false,
            blows: vec![],
            draws: [None; TEAMS],
            asks: Asks::default(),
            things: Things::default(),
            missiles: vec![],
            water: f32::NEG_INFINITY,
            shot_count: 0,
            shots: vec![],
            dives: vec![],
            lands: vec![],
            handled: vec![],
            replays: false,
            follows: false,
            looks_next: 0,
            past: Past::default(),
            lists: Lists::default(),
        }
    }

    /// Goes by the present values of a list that has all of [`crate::parameters`].
    pub fn follow(&mut self, parameters: &Parameters) {
        self.walking = Walking::of(parameters);
        self.fighting = Fighting::of(parameters);
        self.thinking = Thinking::of(parameters);
        self.shooting = Shooting::of(parameters);
        self.horses = Horses::of(parameters);
    }

    /// Lets somebody come. The error says why there is no room for him.
    pub fn arrive(&mut self, who: Arrival) -> Result<AgentId, Words> {
        if self.agents.len() >= MOST_AGENTS {
            return Err(say!(
                "a mission has room for {MOST_AGENTS} agents",
                "一场任务最多 {MOST_AGENTS} 个 agent"
            ));
        }
        Ok(self.agents.add(who))
    }

    pub fn team(&self, number: i64) -> Option<&Team> {
        usize::try_from(number).ok().and_then(|number| self.teams.get(number))
    }

    pub fn team_mut(&mut self, number: i64) -> Option<&mut Team> {
        usize::try_from(number).ok().and_then(|number| self.teams.get_mut(number))
    }

    /// What two teams are to each other. Each of them has the same opinion.
    pub fn set_relation(&mut self, one: i64, other: i64, value: i32) {
        let numbers = [one, other].map(|n| usize::try_from(n).ok().filter(|n| *n < TEAMS));
        if let [Some(one), Some(other)] = numbers {
            self.teams[one].relations[other] = value.signum();
            self.teams[other].relations[one] = value.signum();
        }
    }

    /// For whom an agent fights: himself, or for a horse whoever rides it.
    fn fights_as(&self, id: AgentId) -> (AgentId, i32) {
        if self.agents.kinds[id] == Kind::Human {
            return (id, self.agents.sides[id].team);
        }
        match self.agents.riding[id].rider.filter(|rider| self.agents.is_alive(*rider)) {
            Some(rider) => (rider, self.agents.sides[rider].team),
            None => (id, -1),
        }
    }

    /// Below 0 for an enemy, above it for a friend. What single people are to each other goes before what
    /// their teams are.
    pub fn relation(&self, one: AgentId, other: AgentId) -> i32 {
        let ((one, own_team), (other, team)) = (self.fights_as(one), self.fights_as(other));
        if let Some(value) = self.relations.get(&(one, other)) {
            return *value;
        }
        self.relation_of_teams(own_team, team)
    }

    pub fn relation_of_teams(&self, one: i32, other: i32) -> i32 {
        let relations = self.team(one.into()).map(|own| own.relations);
        let to = usize::try_from(other).ok();
        relations.zip(to).and_then(|(own, to)| own.get(to).copied()).unwrap_or(0)
    }

    /// Whether single people are something else to each other than their teams are.
    pub(crate) fn has_relations(&self) -> bool {
        !self.relations.is_empty()
    }

    /// Says what somebody is to one single other one. The error says why there is no room for it.
    pub fn relate(&mut self, one: AgentId, other: AgentId, value: i32) -> Result<(), Words> {
        let key = (one, other);
        if self.relations.len() >= MOST_RELATIONS && !self.relations.contains_key(&key) {
            return Err(say!(
                "single agents have {MOST_RELATIONS} relations to each other, and there is no room for more",
                "单个 agent 之间的关系已有 {MOST_RELATIONS} 条，放不下更多"
            ));
        }
        self.relations.insert(key, value.signum());
        Ok(())
    }

    /// Lets his team decide again what everybody is to him. Gives how many there were.
    pub fn unrelate(&mut self, one: AgentId) -> usize {
        let own: Vec<_> =
            self.relations.range((one, 0)..=(one, usize::MAX)).map(|(k, _)| *k).collect();
        own.iter().for_each(|key| _ = self.relations.remove(key));
        own.len()
    }

    pub fn entry(&self, number: i64) -> Option<Entry> {
        self.entries.get(&number).copied()
    }

    /// Puts a place where people come in. False if there can be none of this number.
    pub fn set_entry(&mut self, number: i64, entry: Entry) -> bool {
        let good = (0..MOST_ENTRIES).contains(&number);
        if good {
            self.entries.insert(number, entry);
        }
        good
    }

    /// Whether somebody is on the side of the player.
    pub fn is_ally(&self, id: AgentId) -> bool {
        self.player.is_some_and(|player| id == player || self.relation(id, player) > 0)
    }

    pub fn defends(&self, id: AgentId) -> bool {
        let team = usize::try_from(self.fights_as(id).1).ok();
        team.is_some_and(|team| self.defenders.get(team) == Some(&true))
    }

    /// Seconds since one of the clocks was set to 0.
    pub fn clock(&self, which: usize) -> f64 {
        self.time - self.clocks[which]
    }

    /// Gives an order to a division, or to all of them with 9. Those who were in it when they came go
    /// back to it.
    pub fn order(&mut self, team: i64, division: i64, order: i64) {
        use mordr::*;
        let Some(orders) = self.orders_mut(team, division) else { return };
        for orders in orders {
            match order {
                MOUNT => orders.riding = 1,
                DISMOUNT => orders.riding = 2,
                STAND_CLOSER => orders.apart = orders.apart.saturating_sub(1),
                SPREAD_OUT => orders.apart = orders.apart.saturating_add(1),
                USE_ANY_WEAPON => orders.weapons = 0,
                USE_BLUNT_WEAPONS => orders.weapons = 1,
                USE_MELEE_WEAPONS => orders.weapons = 2,
                USE_RANGED_WEAPONS => orders.weapons = 3,
                HOLD_FIRE | FIRE_AT_MY_COMMAND => orders.hold_fire = 1,
                FIRE_AT_WILL..=RIGHT_FIRE_NOW if order != 14 => orders.hold_fire = 0,
                FORM_1_ROW..=FORM_5_ROW => orders.rows = (order - FORM_1_ROW + 1) as i32,
                _ => orders.movement = order as i32,
            }
        }
        for side in &mut self.agents.sides {
            if i64::from(side.team) == team && division_is(division, side.own_division) {
                side.division = side.own_division;
            }
        }
    }

    /// The orders of one division, or of all with 9.
    pub fn orders_mut(
        &mut self,
        team: i64,
        division: i64,
    ) -> Option<impl Iterator<Item = &mut Orders>> {
        let divisions = &mut self.team_mut(team)?.divisions;
        let wanted = move |(n, _): &(usize, &mut Orders)| division_is(division, *n as i32);
        Some(divisions.iter_mut().enumerate().filter(wanted).map(|(_, orders)| orders))
    }

    /// Moves somebody into another team, and into its group of the same number.
    pub fn set_team(&mut self, id: AgentId, team: i32) {
        let side = &mut self.agents.sides[id];
        *side = Side { team, group: team, ..*side };
    }

    /// Lets somebody hold what is in one of his places, or nothing. What needs both hands leaves the left
    /// one empty, and a shield goes into it.
    pub fn hold(&mut self, id: AgentId, place: Option<usize>) {
        // Whatever he was doing with the other one ends.
        if self.agents.gear[id].held[0].map(usize::from) != place {
            let doing = &mut self.agents.doing[id];
            if doing.attack != Attack::None {
                doing.channels[1].stop();
            }
            (doing.attack, doing.strikes) = (Attack::None, None);
            doing.end_guard();
        }
        let items = &self.rules.items;
        let gear = &mut self.agents.gear[id];
        let own = *gear;
        let kind = |place: usize| own.kind_at(items, place);
        let Some(place) = place.filter(|place| *place < WEAPON_SLOTS) else {
            gear.held = [None; 2];
            return;
        };
        let Some(wanted) = kind(place) else { return };
        if wanted.what == ItemType::Shield {
            gear.held[1] = Some(place as u8);
            return;
        }
        gear.held[0] = Some(place as u8);
        let is_shield = |n: &usize| kind(*n).is_some_and(|kind| kind.what == ItemType::Shield);
        let shield = (0..WEAPON_SLOTS).find(is_shield).filter(|_| !wanted.takes_both());
        gear.held[1] = shield.map(|n| n as u8);
    }

    /// Takes somebody away, whatever he does. His number stays his. Whoever rides stands there without his horse,
    /// and a horse without its rider.
    pub fn remove(&mut self, id: AgentId) {
        if !self.agents.there.get(id).copied().unwrap_or(false) {
            return;
        }
        let riding = std::mem::take(&mut self.agents.riding[id]);
        if let Some(horse) = riding.horse {
            self.agents.riding[horse].rider = None;
        }
        if let Some(rider) = riding.rider {
            self.agents.riding[rider].horse = None;
        }
        self.agents.there[id] = false;
        if self.agents.is_alive(id) {
            self.agents.lives[id].status = Status::Routed;
            self.agents.lives[id].until = Some(self.time);
        }
        self.player = self.player.filter(|player| *player != id);
        for team in &mut self.teams {
            team.leader = team.leader.filter(|leader| *leader != id);
        }
    }

    /// Adds a blow to those of this step. False if there are too many already.
    pub fn add_blow(&mut self, blow: Blow) -> bool {
        let has_room = self.blows.len() < MOST_BLOWS;
        if has_room {
            self.blows.push(blow);
        }
        has_room
    }

    /// The blows of the last step. Whoever takes them asks the scripts, and then lets each one
    /// [`Self::strike`].
    pub fn take_blows(&mut self) -> Vec<Blow> {
        std::mem::take(&mut self.blows)
    }

    /// Takes health away, or gives it. True if he has fallen from it. He dies or is only wounded, as is
    /// said, and gets up again if he cannot die.
    pub fn hurt(&mut self, id: AgentId, points: f32, wounded: bool) -> bool {
        let time = self.time;
        let life = &mut self.agents.lives[id];
        if life.status != Status::Alive {
            return false;
        }
        life.health = (life.health - points).min(life.most).max(0.0);
        if life.health >= 1.0 {
            return false;
        }
        if life.cannot_die {
            life.health = 1.0;
            return false;
        }
        life.health = 0.0;
        life.status = if wounded { Status::Wounded } else { Status::Dead };
        life.until = Some(time);
        self.agents.mount(id, None);
        if let Some(rider) = self.agents.riding[id].rider {
            self.agents.mount(rider, None);
        }
        true
    }
}

/// Whether an order to a division counts for this one. 9 are all.
fn division_is(wanted: i64, own: i32) -> bool {
    wanted == DIVISIONS as i64 || wanted == i64::from(own)
}
