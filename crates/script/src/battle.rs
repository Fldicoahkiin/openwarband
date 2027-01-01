//! A mission from its beginning to its end: who comes in by the records of `mission_templates.txt`, and what
//! the triggers are told of what happens.

use crate::{
    Position,
    armies::{SCENE_SOURCE, VISITOR_SOURCE},
    campaign::{AT_HAND, open},
    decide::rule_scripts,
    machine::Machine,
    online::Role,
    scenes::SceneState,
    sight::ON_INIT_ITEM,
    state::Kind as Kinds,
    triggers::{Happened, Place},
};
use glam::{Mat3, Vec2, Vec3};
use openwarband_mission::{
    AgentId, Arrival, Blow, Defence, Entry, Frame, Gear, Ground, Handled, Item, Kind, MOST_AGENTS,
    Mission, Origin, Paths, Rulebook, STEP, Side, Standing, Status, TEAMS,
};
use openwarband_module::{Folder, Problem, Row};
use openwarband_words::{Words, say};
use std::{collections::BTreeMap, rc::Rc, sync::Arc};

/// `ti_` in `header_triggers.py`.
const BEFORE_MISSION_START: i64 = -19;
const AFTER_MISSION_START: i64 = -20;
const ON_INVENTORY_KEY: i64 = -22;
const ON_ESCAPE: i64 = -23;
const ON_BATTLE_WINDOW: i64 = -24;
pub(crate) const ON_AGENT_SPAWN: i64 = -25;
pub(crate) const ON_AGENT_KILLED_OR_WOUNDED: i64 = -26;
const ON_AGENT_KNOCKED_DOWN: i64 = -27;
const ON_AGENT_HIT: i64 = -28;
const ON_SHIELD_HIT: i64 = -80;
pub(crate) const ON_WEAPON_ATTACK: i64 = -51;
pub(crate) const ON_MISSILE_HIT: i64 = -52;
const ON_ITEM_PICKED_UP: i64 = -53;
const ON_ITEM_DROPPED: i64 = -54;
const ON_AGENT_MOUNT: i64 = -55;
const ON_AGENT_DISMOUNT: i64 = -56;
const ON_ITEM_WIELDED: i64 = -57;
const ON_ITEM_UNWIELDED: i64 = -58;
/// Those that WSE2 has besides, by `header_triggers_addon.py`.
const ON_AGENT_TURN: i64 = -102;
const ON_AGENT_BLOCKED: i64 = -103;
const ON_START_RELOADING: i64 = -105;
const ON_END_RELOADING: i64 = -106;
const ON_SHIELD_PENETRATED: i64 = -107;
const ON_FILL_MOVEMENT_CAPSULE: i64 = -110;
const ON_BLOCK_CRUSHED: i64 = -111;
const ON_AGENT_ROUTED: i64 = -112;

/// Keys of the player that a trigger of a mission can hear.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pressed {
    Inventory,
    Escape,
    /// The window with the orders.
    Battle,
}

/// `mtef_` and `aif_` in `header_mission_templates.py`.
const DEFENDERS: i64 = 0x40;
const ATTACKERS: i64 = 0x80;
const START_ALARMED: i64 = 0x10;

/// Metres between those who come in beside each other, and between their rows, and how many are in a row.
pub(crate) const APART: f32 = 1.2;
pub(crate) const ROWS_APART: f32 = 1.8;
pub(crate) const ROW: i64 = 11;
/// Metres from the feet of somebody to the top of the body that walks.
const HIGH: f32 = 1.635;

/// A mission template.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Template {
    pub id: String,
    /// `mtf_`.
    pub flags: i64,
    pub records: Vec<Record>,
}

/// Who comes in at one entry point.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Record {
    pub entry: i64,
    /// `mtef_`.
    pub flags: i64,
    /// `af_`: which of their own things they do not bring.
    pub leaves: i64,
    /// `aif_`.
    pub mind: i64,
    pub most: i64,
    /// What they get instead.
    pub items: Vec<i64>,
}

impl Record {
    /// The team that it says, or -1.
    pub(crate) fn team(&self) -> i32 {
        match (self.flags >> 12 & 7) as i32 - 1 {
            -1 if self.flags & DEFENDERS != 0 => 0,
            -1 if self.flags & ATTACKERS != 0 => 1,
            team => team,
        }
    }
}

/// Items that a record may give to those who come by it. The original has room for as many.
pub(crate) const MOST_ITEMS_OF_RECORD: usize = 10;
/// Records of one template.
const MOST_RECORDS: usize = 4096;

/// Reads the templates of a module. One that has no such file has none.
pub(crate) fn templates(folder: &Folder) -> Result<Vec<Template>, Problem> {
    const FILE: &str = "mission_templates.txt";
    if !folder.has(FILE) {
        return Ok(vec![]);
    }
    let record = |row: &Row| Record {
        entry: row.whole("entry").unwrap_or(0),
        flags: row.whole("flags").unwrap_or(0),
        leaves: row.whole("override").unwrap_or(0),
        mind: row.whole("ai").unwrap_or(0),
        most: row.whole("count").unwrap_or(0),
        items: (row.rows("items").iter().filter_map(|item| item.whole("item")))
            .take(MOST_ITEMS_OF_RECORD)
            .collect(),
    };
    let template = |row: &Row| Template {
        id: row.text("id").map(|id| id.show().into_owned()).unwrap_or_default(),
        flags: row.whole("flags").unwrap_or(0),
        records: row.rows("entries").iter().take(MOST_RECORDS).map(record).collect(),
    };
    Ok(open(folder, FILE)?.rows("templates").iter().map(template).collect())
}

/// What a mission needs to know about its scene.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stage {
    /// The entry points by their numbers.
    pub entries: BTreeMap<i64, Frame>,
    /// Its corners.
    pub bounds: [Vec2; 2],
    /// Where soldiers can walk.
    pub paths: Arc<Paths>,
    /// What stands in it, in the order of its file.
    pub things: Vec<Standing>,
}

/// Somebody who is to come.
#[derive(Clone, Debug)]
pub(crate) struct Comes<'a> {
    pub troop: i64,
    pub at: Frame,
    pub team: i32,
    pub entry: i64,
    pub dna: Option<i64>,
    pub record: Option<&'a Record>,
    /// Whoever leads him, in a game that several people play.
    pub player: Option<i64>,
    /// The party that he belongs to, or -1.
    pub party: i64,
    /// His group, if it is not that of his team.
    pub group: Option<i32>,
}

fn on_four_legs(mission: &Mission, item: Item, at: Frame) -> Arrival {
    let mut gear = Gear::default();
    gear.items[8] = Some(item);
    Arrival {
        kind: Kind::Horse,
        origin: Origin { troop: -1, party: -1, entry: -1, dna: 0 },
        able: Default::default(),
        at,
        health: item.most_hit_points(&mission.rules.items) as f32,
        side: Side { team: -1, group: -1, ..Side::default() },
        gear,
        scale: 1.0,
    }
}

impl Machine {
    /// Begins the mission that scripts have named with `set_jump_mission` and `jump_to_scene`: runs its
    /// triggers and lets those come whom its template and `set_visitors` name. The answer is who could not
    /// come, and why.
    pub fn begin_mission(
        &mut self,
        rules: Arc<Rulebook>,
        stage: &Stage,
    ) -> Result<Vec<Words>, Words> {
        let next = self.state.campaign.next;
        let data = self.data.clone();
        let template = usize::try_from(next.mission).ok().and_then(|n| data.missions.get(n));
        let records = self.records(next.mission);
        let Some(template) = template else {
            let number = next.mission;
            return Err(say!(
                "there is no mission template {number}",
                "没有编号是 {number} 的 mission template"
            ));
        };
        self.keys.disabled.clear();
        let mut mission = Mission::new(rules, next.mission as u32, next.scene);
        mission.advantage = std::mem::take(&mut self.state.campaign.advantage);
        mission.seed = self.state.random_between(0, i64::MAX) as u64;
        mission.bounds = stage.bounds;
        mission.water =
            self.scene_water(next.scene).map_or(f32::NEG_INFINITY, |level| level as f32);
        mission.paths = stage.paths.clone();
        mission.meets_props = self.touching.of_props();
        for (number, frame) in &stage.entries {
            mission.set_entry(*number, Entry { frame: *frame, generated: false });
        }
        for record in records.iter() {
            if mission.entry(record.entry).is_none() {
                let frame = self.made_entry(stage, record, next.scene);
                mission.set_entry(record.entry, Entry { frame, generated: true });
            }
            if let Ok(team) = usize::try_from(record.team()) {
                mission.defenders[team] |= record.flags & DEFENDERS != 0;
            }
        }
        self.mission = Some(Box::new(mission));
        self.missions += 1;
        self.struck.clear();
        self.armies.dismiss();
        // Those of the mission before are gone.
        self.online.players().for_each(|player| player.agent = None);
        self.scene = SceneState::default();
        self.offers.clear();
        // What the mission before has kept with its people and its teams is gone.
        self.state.slots_mut(Kinds::Agent).room(0);
        self.state.slots_mut(Kinds::Team).room(0);
        self.state.slots_mut(Kinds::Team).room(TEAMS);
        let mut lacking: Vec<_> = self.furnish(&stage.things).into_iter().collect();
        // One that was stopped in the mission before gets another try.
        self.rule_scripts = rule_scripts(self.program());
        self.sight.begin(self.weather());
        let place = Place::Mission(next.mission as u32);
        self.rearm(place);
        self.event(place, BEFORE_MISSION_START, &[]);
        self.sight.light_up();
        // Scripts may have put other props in the places of some.
        self.init_props();
        // On a server somewhere else, that one says who comes.
        let records = match self.online.role {
            Role::Guest => Rc::default(),
            // The first triggers may have changed them.
            _ => self.records(next.mission),
        };
        self.muster(records.clone());
        for (line, record) in records.iter().enumerate() {
            let line = line as i64;
            let came = match record {
                own if own.is_of_parties() => {
                    let count = self.first_of(record);
                    self.march(line, record, count)
                }
                own if own.flags & SCENE_SOURCE != 0 => self.bring_locals(line, record),
                _ => true,
            };
            if !came {
                self.mission = None;
                return Err(self.take_reason());
            }
            if record.flags & VISITOR_SOURCE == 0 {
                continue;
            }
            let visitors = &self.state.campaign.visitors;
            let Some(visitor) = visitors.get(&(next.scene, line)).copied() else {
                continue;
            };
            let troop = usize::try_from(visitor.troop).ok();
            if troop.is_none_or(|troop| troop >= self.state.campaign.troops.len()) {
                let number = visitor.troop;
                let own = &template.id;
                lacking.push(say!(
                    "record {line} of the mission template `{own}` brings visitors of troop {number}, which does not exist",
                    "mission template `{own}` 的第 {line} 条要带进来的兵种 {number} 不存在"
                ));
                continue;
            }
            for n in 0..visitor.count.clamp(0, MOST_AGENTS as i64) {
                let Some(at) = self.entry_place(record.entry, n) else { break };
                let who = Comes {
                    troop: visitor.troop,
                    at,
                    team: record.team(),
                    entry: line,
                    dna: visitor.dna,
                    record: Some(record),
                    player: None,
                    party: -1,
                    group: None,
                };
                if !self.bring(&who) {
                    self.mission = None;
                    return Err(self.take_reason());
                }
            }
        }
        if !self.bring_residents(next.scene, &records) {
            self.mission = None;
            return Err(self.take_reason());
        }
        self.event(place, AFTER_MISSION_START, &[]);
        Ok(lacking)
    }

    /// How many missions have begun, to notice another one.
    pub fn missions_begun(&self) -> u64 {
        self.missions
    }

    /// Lets those come whom `troops.txt` has where a record stands. The player comes in at the entry point that a script has
    /// named with `set_jump_entry`, if no other record brings him.
    fn bring_locals(&mut self, line: i64, record: &Record) -> bool {
        let next = self.state.campaign.next;
        let player = self.state.campaign.player_troop;
        let enters = next.entry == record.entry && !self.player_is_there();
        let lives = |site: &i64| site & 0xffff == next.scene && site >> 16 == record.entry;
        let sites = self.data.sites.iter().zip(0i64..);
        // Whoever has no home has the scene 0.
        let residents =
            sites.filter(|(site, _)| **site != 0 && lives(site)).map(|(_, troop)| troop);
        let all: Vec<i64> = enters.then_some(player).into_iter().chain(residents).collect();
        self.look(self.data.sites.len());
        let mut left = record.most.max(1);
        for (troop, n) in all.into_iter().zip(0..) {
            let Some(at) = self.entry_place(record.entry, n) else { return true };
            left -= 1;
            if left < 0 {
                return true;
            }
            let (team, record) = (record.team(), Some(record));
            let who = Comes {
                troop,
                at,
                team,
                entry: line,
                dna: None,
                record,
                player: None,
                party: -1,
                group: None,
            };
            if !self.bring(&who) {
                return false;
            }
        }
        true
    }

    /// Lets the mission go on by [`STEP`], and its triggers hear of what happened. False once it is over.
    pub fn go_on(&mut self, ground: &dyn Ground) -> bool {
        self.step_mission(ground) && self.tell_mission()
    }

    /// The first half of [`Self::go_on`]: everybody does what he does. No script runs meanwhile.
    pub fn step_mission(&mut self, ground: &dyn Ground) -> bool {
        self.say_who_decides();
        let Some(mission) = &mut self.mission else { return false };
        if mission.ends.is_some_and(|ends| mission.time >= ends) {
            self.come_home();
            self.mission = None;
            return false;
        }
        let place = Place::Mission(mission.template);
        if self.sleeps[1] > 0.0 {
            self.sleeps[1] -= f64::from(STEP) * 1000.0;
            return true;
        }
        if self.scene.stands_still {
            return true;
        }
        self.shape_people(place);
        let Some(mission) = &mut self.mission else { return false };
        let begun = mission.time;
        mission.step(ground);
        self.state.mission_milliseconds += (mission.time - begun) * 1000.0;
        true
    }

    /// Lets triggers say how fast somebody turns and how much room he takes in the next step.
    fn shape_people(&mut self, place: Place) {
        let [turns, fills] =
            [ON_AGENT_TURN, ON_FILL_MOVEMENT_CAPSULE].map(|kind| self.listens(place, kind));
        if !turns && !fills {
            return;
        }
        let Some(mission) = &self.mission else { return };
        let agents = &mission.agents;
        let walks = |id: &usize| agents.is_alive(*id) && agents.kinds[*id] == Kind::Human;
        let all: Vec<_> = agents.iter().filter(walks).map(|id| (id, agents.frame(id).at)).collect();
        let (usual, begun) = (mission.walking, self.count());
        for (id, at) in all {
            if self.count() - begun > self.most {
                break;
            }
            let unit = self.state.multiplier.max(1) as f64;
            // As the original does it, only for those whom people play.
            let is_played = self.online.players().any(|own| own.agent == Some(id as i64));
            let mut ask = |kind: i64, usual: f32, positions: Vec<(usize, Position)>| {
                let values = vec![id as i64, (f64::from(usual) * unit).round() as i64];
                let told = Happened { kind, values, positions, ..Happened::default() };
                let answer = self.happen(place, &told).filter(|answer| *answer >= 0);
                answer.map(|answer| (answer as f64 / unit) as f32).filter(|own| own.is_finite())
            };
            let turn = match turns && is_played {
                true => Some(ask(ON_AGENT_TURN, usual.turns, vec![])),
                false => None,
            };
            let ends = [usual.radius, HIGH - usual.radius];
            let ends = ends.map(|up| Position::from(Frame::upright(at + Vec3::Z * up, 0.0)));
            let radius = match fills {
                true => {
                    let ends = vec![(0, ends[0]), (1, ends[1])];
                    Some(ask(ON_FILL_MOVEMENT_CAPSULE, usual.radius, ends))
                }
                false => None,
            };
            let Some(mission) = &mut self.mission else { return };
            let own = mission.agents.extras_mut(id);
            if let Some(turn) = turn {
                own.turns = turn.map(|turn| turn.clamp(0.0, 1000.0));
            }
            if let Some(radius) = radius {
                own.radius = radius.map(|radius| radius.clamp(0.01, 10.0));
            }
        }
    }

    /// Lets the triggers of the mission hear that the player has pressed a key.
    pub fn tell_key(&mut self, pressed: Pressed) {
        let Some(mission) = &self.mission else { return };
        let kind = match pressed {
            Pressed::Inventory => ON_INVENTORY_KEY,
            Pressed::Escape => ON_ESCAPE,
            Pressed::Battle => ON_BATTLE_WINDOW,
        };
        self.event(Place::Mission(mission.template), kind, &[]);
    }

    /// The second half: the triggers hear of it, and blows have their effect. A trigger may end the mission.
    pub fn tell_mission(&mut self) -> bool {
        self.answer_questions();
        if self.scene.stands_still && self.mission.is_some() {
            return true;
        }
        self.bring_called();
        let Some(mission) = &mut self.mission else { return false };
        let (mut blows, speed) = (mission.take_blows(), mission.time_speed);
        // What comes of a blow is decided on the server, and guests hear of it.
        if self.online.role == Role::Guest {
            blows.clear();
        }
        let (shots, dives) = (mission.take_shots(), mission.take_dives());
        let lands = mission.take_lands();
        let place = Place::Mission(mission.template);
        self.tell_handled(place);
        shots.iter().for_each(|missile| self.tell_shot(missile));
        dives.iter().for_each(|missile| self.tell_dive(missile));
        lands.iter().for_each(|missile| self.tell_landing(missile));
        for mut blow in blows {
            self.weigh(&mut blow);
            self.tell_blow(place, &blow);
        }
        self.tell_props();
        self.tell_steps();
        self.pass(place, f64::from(STEP * speed));
        self.mission.is_some()
    }

    /// Tells the triggers what people have done with their things.
    fn tell_handled(&mut self, place: Place) {
        let handled = self.mission.as_mut().map(|mission| mission.take_handled());
        for (id, what) in handled.unwrap_or_default() {
            let (kind, values) = match what {
                Handled::PickedUp(item, thing) => {
                    (ON_ITEM_PICKED_UP, vec![item.into(), thing as i64])
                }
                Handled::Dropped(item, thing) => (ON_ITEM_DROPPED, vec![item.into(), thing as i64]),
                Handled::Wielded(item) => (ON_ITEM_WIELDED, vec![item.into()]),
                Handled::PutAway(item) => (ON_ITEM_UNWIELDED, vec![item.into()]),
                Handled::Mounted(horse) => (ON_AGENT_MOUNT, vec![horse as i64]),
                Handled::Dismounted(horse) => (ON_AGENT_DISMOUNT, vec![horse as i64]),
                Handled::Reloads(true) => (ON_START_RELOADING, vec![]),
                Handled::Reloads(false) => (ON_END_RELOADING, vec![]),
                Handled::Routed => {
                    self.tell_routed(place, id);
                    continue;
                }
            };
            let values: Vec<i64> = [id as i64].into_iter().chain(values).collect();
            self.event(place, kind, &values);
        }
    }

    /// Somebody has fled from the field. A trigger may say that he is dead or wounded instead.
    fn tell_routed(&mut self, place: Place, id: AgentId) {
        let status = match self.event(place, ON_AGENT_ROUTED, &[id as i64]) {
            Some(1) => Status::Dead,
            Some(2) => Status::Wounded,
            _ => return,
        };
        if let Some(mission) = &mut self.mission {
            mission.agents.lives[id].status = status;
        }
    }

    /// Asks the triggers whether a blow has gone through a shield or a parry that it has gone through by the rules.
    /// If not, it is held off.
    fn weigh_through(&mut self, place: Place, blow: &mut Blow) {
        let (to, by, damage) = (blow.to as i64, blow.by as i64, blow.damage.round() as i64);
        let item = |item: Option<Item>| {
            item.map_or([-1, -1], |own| [i64::from(own.kind), i64::from(own.modifier)])
        };
        let ([item, modifier], [missile, own]) = (item(blow.weapon), item(blow.missile));
        let answer = match blow.through {
            Defence::None => return,
            Defence::Parrying => {
                self.event(place, ON_BLOCK_CRUSHED, &[to, by, damage, item, modifier])
            }
            Defence::Blocking => {
                let shield = self.mission.as_ref().and_then(|mission| mission.shield(blow.to));
                let Some(shield) = shield else { return };
                let values = [to, by, damage, item, modifier, missile, own];
                self.event(Place::Item(shield.kind), ON_SHIELD_PENETRATED, &values)
            }
        };
        if answer == Some(0) {
            (blow.blocked, blow.damage, blow.through) = (true, 0.0, Defence::None);
        }
    }

    /// Asks the triggers what a blow does, lets it do that, and tells them if somebody has fallen.
    pub(crate) fn tell_blow(&mut self, place: Place, blow: &Blow) {
        let blow = &mut { *blow };
        self.weigh_through(place, blow);
        let (to, by) = (blow.to as i64, blow.by as i64);
        let (item, modifier) = match blow.weapon {
            Some(item) => (i64::from(item.kind), i64::from(item.modifier)),
            None => (-1, 0),
        };
        let (missile, own) = match blow.missile {
            Some(item) => (i64::from(item.kind), i64::from(item.modifier)),
            None => (-1, -1),
        };
        if let Some(item) = blow.missile {
            let at = Frame { at: blow.at, axes: Mat3::IDENTITY };
            let told = Happened {
                kind: ON_MISSILE_HIT,
                values: vec![by],
                positions: vec![(1, Position::from(at))],
                ..Happened::default()
            };
            self.happen(Place::Item(item.kind), &told);
        }
        let raw = blow.raw.round() as i64;
        if blow.blocked {
            self.event(place, ON_AGENT_BLOCKED, &[to, by, item, missile]);
        }
        let damage = if blow.blocked {
            let shield = self.mission.as_ref().and_then(|mission| mission.shield(blow.to));
            let Some(shield) = shield else { return self.strike(place, blow, 0.0) };
            let values = vec![to, by, raw, item, missile, raw, modifier, own];
            let told = Happened { kind: ON_SHIELD_HIT, values, ..Happened::default() };
            self.happen(Place::Item(shield.kind), &told).filter(|result| *result >= 0)
        } else {
            let way = -blow.from;
            let axes = Mat3::from_cols(way.cross(Vec3::Z), way, Vec3::Z);
            let bone = blow.bone as i64;
            let damage = blow.damage.round() as i64;
            let hurts = blow.hurts as i64;
            let told = Happened {
                kind: ON_AGENT_HIT,
                values: vec![to, by, damage, bone, missile, raw, modifier, own, hurts],
                registers: vec![(0, item)],
                positions: vec![(0, Position::from(Frame { at: blow.at, axes }))],
                ..Happened::default()
            };
            self.happen(place, &told).filter(|result| *result >= 0)
        };
        let usual = if blow.blocked { blow.raw } else { blow.damage };
        self.strike(place, blow, damage.map_or(usual, |damage| damage as f32));
    }

    pub(crate) fn strike(&mut self, place: Place, blow: &Blow, damage: f32) {
        let Some(mission) = &mut self.mission else { return };
        let effect = mission.strike(blow, damage);
        self.note_struck(blow, damage, effect.falls);
        if effect.down {
            self.event(place, ON_AGENT_KNOCKED_DOWN, &[blow.to as i64, blow.by as i64]);
        }
        if effect.falls {
            self.count_fallen(blow.to);
            let wounded = i64::from(!effect.dies);
            let values = [blow.to as i64, blow.by as i64, wounded];
            self.event(place, ON_AGENT_KILLED_OR_WOUNDED, &values);
        }
    }

    /// Lets somebody of a troop come with his things and his horse. False if there is no room for more.
    pub(crate) fn bring(&mut self, who: &Comes) -> bool {
        let number = who.troop;
        if number == self.state.campaign.player_troop {
            self.player_comes();
        }
        // A hero whom no script has dressed yet has all of his things in his baggage.
        let hero = self.state.campaign.troop(number).filter(|troop| troop.is_hero());
        if hero.is_some_and(|troop| troop.things.iter().take(AT_HAND).all(Option::is_none)) {
            self.equip(number);
        }
        let troops = &self.state.campaign.troops;
        let troop = usize::try_from(number).ok().and_then(|number| troops.get(number)).cloned();
        let Some(troop) = troop else {
            self.wrong(say!("there is no troop {number}", "没有编号是 {number} 的兵种"));
            return true;
        };
        let Some(rules) = self.mission.as_ref().map(|mission| mission.rules.clone()) else {
            return true;
        };
        let thing = |thing: &Option<crate::Thing>| {
            thing.and_then(|t| Some((u32::try_from(t.item).ok()?, t.modifier as i32)))
        };
        let things: Vec<_> = troop.things.iter().map(thing).collect();
        let state = &mut self.state;
        let mut gear = match troop.is_hero() {
            true => Gear::worn(&rules.items, &things),
            false => {
                let random = &mut |low, high| state.random_between(low, high);
                Gear::picked(&rules.items, &things, troop.flags, random)
            }
        };
        if let Some(record) = who.record {
            gear.leave(record.leaves);
            for kind in record.items.iter().filter_map(|item| u32::try_from(*item).ok()) {
                gear.put_on(&rules.items, Item::new(&rules.items, kind, 0));
            }
        }
        if let Some(own) = who.player.and_then(|player| self.dress_player(player, &rules.items)) {
            gear = own;
        }
        let dna = who.dna.unwrap_or_else(|| self.state.random_between(0, 1 << 31)) as u32;
        let class = gear.class(&rules.items);
        let health = troop.most_health(&self.rules) as f32;
        let horse = gear.items[8].take();
        let division = troop.class as i32;
        let team = who.team;
        let arrival = Arrival {
            kind: Kind::Human,
            origin: Origin { troop: number, party: who.party, entry: who.entry, dna },
            able: troop.able(),
            at: who.at,
            health: health * 100i64.saturating_sub(troop.hurt).clamp(1, 100) as f32 / 100.0,
            side: Side {
                team,
                group: who.group.unwrap_or(team),
                class,
                division,
                own_division: division,
            },
            gear,
            scale: 1.0,
        };
        let alarmed = who.record.is_some_and(|record| record.mind & START_ALARMED != 0);
        let is_player = who.player.is_none() && number == self.state.campaign.player_troop;
        let is_online = who.player.is_some();
        self.let_come(arrival, horse, who.player, |mission, id| {
            mission.agents.minds[id].alarmed = alarmed;
            // Nobody else has anything in his hands until he takes it.
            if alarmed || is_online {
                mission.draw_weapon(id);
            }
            if is_player && mission.player.is_none() {
                mission.player = Some(id);
                if let Some(team) = mission.team_mut(team.into()) {
                    team.leader = Some(id);
                }
            }
        })
    }

    /// Tells the triggers of an item that somebody has it now, by its place among his things.
    pub(crate) fn tell_item(&mut self, id: AgentId, place: usize) {
        let Some(mission) = &self.mission else { return };
        let item = mission.agents.gear.get(id).and_then(|gear| gear.items.get(place)?.as_ref());
        let (Some(item), troop) = (item, mission.agents.origins[id].troop) else { return };
        let item = Place::Item(item.kind);
        if self.listens(item, ON_INIT_ITEM) {
            self.event(item, ON_INIT_ITEM, &[id as i64, troop]);
        }
    }

    /// Lets a horse without a rider come.
    pub(crate) fn bring_horse(&mut self, item: Item, at: Frame) -> bool {
        match &self.mission {
            Some(mission) => self.let_come(on_four_legs(mission, item, at), None, None, |_, _| ()),
            None => true,
        }
    }

    /// Lets somebody come, says more about him, and then tells the triggers. The number of the agent goes into
    /// the first register.
    fn let_come(
        &mut self,
        who: Arrival,
        horse: Option<Item>,
        player: Option<i64>,
        says: impl FnOnce(&mut Mission, AgentId),
    ) -> bool {
        // Only the server lets somebody come. Guests hear of it.
        if self.online.role == Role::Guest {
            return true;
        }
        let Some(mission) = &mut self.mission else { return true };
        let template = mission.template;
        let at = who.at;
        let arrived = mission.arrive(who).and_then(|id| {
            says(mission, id);
            let Some(item) = horse else { return Ok((id, None)) };
            let ridden = mission.arrive(on_four_legs(mission, item, at))?;
            mission.agents.mount(id, Some(ridden));
            Ok((id, Some(ridden)))
        });
        let (id, horse) = match arrived {
            Ok(arrived) => arrived,
            Err(why) => return self.stop_for(why),
        };
        if let Some(player) = player {
            self.lead(player, id as i64);
        }
        for place in 0..self.mission.as_ref().map_or(0, |m| m.agents.gear[id].items.len()) {
            self.tell_item(id, place);
        }
        let count = horse.unwrap_or(id).max(id) + 1;
        for id in [Some(id), horse].into_iter().flatten() {
            self.state.slots_mut(Kinds::Agent).begin(id, count);
            self.event(Place::Mission(template), ON_AGENT_SPAWN, &[id as i64]);
        }
        // Triggers use the register, too.
        if let Some(register) = self.state.registers.first_mut() {
            *register = id as i64;
        }
        true
    }
}
