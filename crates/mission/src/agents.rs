//! Everybody in a mission, people and horses alike: an agent for each. Scripts know them by their numbers,
//! which are never given to anybody else.
//!
//! What belongs together is kept together for all of them, one behind the other, so that a step that only
//! needs places does not touch anything else.

use crate::{
    Carry, Channel, Control, Extras, Happens, Item, ItemKind, Paces, PutsAway, Thought, Using, Way,
    damage::Falls, melee::Guard, onward::Stride, rules::Told,
};
use glam::{Mat3, Vec2, Vec3};
use std::collections::BTreeMap;

/// The number of an agent.
pub type AgentId = usize;

/// Weapons, then head, body, feet and hands, as `agent_get_item_slot` counts them, a horse and food.
pub const ITEM_SLOTS: usize = 10;
pub const WEAPON_SLOTS: usize = 4;

/// A place and the directions right, ahead and up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub at: Vec3,
    pub axes: Mat3,
}

impl Default for Frame {
    fn default() -> Self {
        Self { at: Vec3::ZERO, axes: Mat3::IDENTITY }
    }
}

impl Frame {
    /// Upright, and looking this many radians to the left of Y.
    pub fn upright(at: Vec3, yaw: f32) -> Self {
        Self { at, axes: Mat3::from_rotation_z(yaw) }
    }

    /// How far its Y axis lies to the left of that of the world, on the ground.
    pub fn yaw(&self) -> f32 {
        let ahead = self.axes.y_axis;
        (-ahead.x).atan2(ahead.y)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Human,
    Horse,
}

/// How it is with somebody. The numbers are those of `agent_status`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    #[default]
    Alive = 1,
    /// Has fled to the edge of the scene.
    Routed = 3,
    Wounded = 4,
    Dead = 5,
}

/// Where somebody is and how he moves.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Body {
    /// Between the feet.
    pub at: Vec3,
    /// Radians to the left of Y.
    pub yaw: f32,
    /// Where he looks: to the left of Y, and upwards.
    pub look: Vec2,
    /// Metres a second, to his right, ahead and up.
    pub speed: Vec3,
    /// Whether he keeps to the place where he has been put: `agent_set_no_dynamics`.
    pub fixed: bool,
    pub scale: f32,
    /// Metres a second upwards while he is in the air.
    pub lifts: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Life {
    pub status: Status,
    pub health: f32,
    pub most: f32,
    /// What `most` was when he came.
    pub begun: f32,
    /// When he fell or fled, in seconds of the mission.
    pub until: Option<f64>,
    /// He falls down instead of dying, and gets up again.
    pub cannot_die: bool,
    /// Whether he dies, if he falls.
    pub falls: Falls,
    pub kills: u32,
    pub wounds: u32,
    /// The same, for those of his own side.
    pub own_kills: u32,
    pub own_wounds: u32,
}

/// To whom somebody belongs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Side {
    /// 0 to 7, or -1 for none.
    pub team: i32,
    pub group: i32,
    /// `grc_`: infantry, archers, cavalry.
    pub class: i32,
    pub division: i32,
    /// The division that he came in, and goes back to with its orders.
    pub own_division: i32,
}

/// Who somebody is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Origin {
    pub troop: i64,
    pub party: i64,
    pub entry: i64,
    /// A number that decides about his face and other things that differ between people.
    pub dna: u32,
}

/// Who rides whom.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Riding {
    pub horse: Option<AgentId>,
    pub rider: Option<AgentId>,
}

/// What somebody has and holds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gear {
    pub items: [Option<Item>; ITEM_SLOTS],
    /// The places of what is in the right and the left hand.
    pub held: [Option<u8>; 2],
    /// Which weapons are used in their other way: `itp_next_item_as_melee`.
    pub other_way: [bool; WEAPON_SLOTS],
    pub shield_holds: bool,
}

/// What he is about to do with what he holds. The numbers are those of `agent_get_attack_action`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Attack {
    #[default]
    None,
    Readying,
    Releasing,
    AfterHit,
    Parried,
    Reloading,
    AfterRelease,
    Cancelling,
}

/// The numbers of `agent_get_defend_action`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Defence {
    #[default]
    None,
    Parrying,
    Blocking,
}

/// What somebody does.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Doing {
    pub channels: [Channel; 2],
    /// What has come about in each of them in the last step.
    pub happens: [Happens; 2],
    pub paces: Paces,
    pub attack: Attack,
    pub defence: Defence,
    /// -1 for none, 0 thrust, 1 from the right, 2 from the left, 3 from above, and 5 for a shield.
    pub direction: i32,
    /// Movements that a script has given him instead of his own.
    pub stands: Option<u16>,
    pub walks: Option<u16>,
    pub crouches: bool,
    /// The strike that he readies or releases, and how he holds the weapon for it.
    pub strikes: Option<(Way, u8)>,
    /// When he has chosen from where it comes, and the seconds for which he has held it since it was ready.
    pub chosen_at: f64,
    pub held: f32,
    /// What is left of it: 1 at first, and less once it has gone through something.
    pub left: f32,
    /// Whether it meets nothing else any more, and whether it has gone through a horse.
    pub has_hit: bool,
    pub through_horse: bool,
    /// He begins no strike before then: one of his was stopped, or he has held one off.
    pub recovers: f64,
    /// How many strikes he has begun so far.
    pub begun: u32,
    /// The thing that he uses.
    pub uses: Option<Using>,
    /// How far a rider has turned his upper body to the left.
    pub twist: f32,
    /// When this horse last ran into somebody, or the lance under his arm last hit somebody.
    pub charged_at: f64,
    /// From when on he can jump or kick again, and use his weapon in another way.
    pub leaps_again: f64,
    pub switches_again: f64,
    /// Where the weapon was in the step before, or the hand, in the scene.
    pub blade: Option<[Vec3; 2]>,
    /// What he holds up, and the movements that belong to it.
    pub guard: Option<(Guard, u8)>,
    /// Seconds for which he has held it up, for which he has wanted to, and since he has not wanted to any more.
    pub guards_for: f32,
    pub wants_guard: f32,
    pub lets_go: f32,
    /// He cannot control himself before then, because something has pushed him.
    pub balance: f64,
    /// What he is putting away, and what he wants to do with his things as soon as he can, until when.
    pub puts_away: Option<PutsAway>,
    pub wants: Option<(Carry, f64)>,
    /// Whether his kick has met somebody.
    pub has_kicked: bool,
    /// It is known that he loads his weapon.
    pub loads: bool,
}

impl Doing {
    /// He does not hold anything up any more.
    pub(crate) fn end_guard(&mut self) {
        if self.guard.take().is_some() {
            (self.defence, self.direction) = (Defence::None, -1);
        }
        (self.guards_for, self.lets_go) = (0.0, 0.0);
    }
}

/// What a script makes somebody do with his hands, whatever he wants himself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    /// He strikes or shoots. With `holds` he stays ready until he is told something else. If he cannot begin,
    /// he gives up after `until`.
    Strike { way: Way, holds: bool, until: f64 },
    /// He parries strikes from this side, until then.
    Parry { way: Way, until: f64 },
}

/// What a script has told somebody, and what he wants himself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mind {
    /// `aisb_` in `header_mission_templates.py`.
    pub behavior: i32,
    pub combat_state: i32,
    pub alarmed: bool,
    /// The level of his troop: the higher it is, the sooner he notices an enemy.
    pub level: i32,
    /// Where a script sends him, and whether he fights on the way.
    pub goes: Option<Frame>,
    pub fights: bool,
    pub flees: bool,
    pub flees_to: Option<Vec3>,
    pub always_attacks: bool,
    pub aggressiveness: i32,
    /// Kilometres an hour.
    pub speed_limit: Option<f32>,
    pub looks_at: Option<AgentId>,
    pub looks_to: Option<Vec3>,
    pub behavior_target: Option<AgentId>,
    pub move_target: Option<AgentId>,
    pub look_target: Option<AgentId>,
    pub with_player: bool,
    pub can_crouch: bool,
    pub can_kick: bool,
    /// Somebody else sets his controls: a player, or a program that plays for him. Otherwise he decides by
    /// himself.
    pub steered: bool,
    /// He thinks anew in the next step.
    pub rethinks: bool,
    pub acts: Option<Act>,
}

impl Default for Mind {
    fn default() -> Self {
        Self {
            behavior: 0,
            combat_state: 0,
            alarmed: false,
            level: 0,
            goes: None,
            fights: true,
            flees: false,
            flees_to: None,
            always_attacks: false,
            aggressiveness: 100,
            speed_limit: None,
            looks_at: None,
            looks_to: None,
            behavior_target: None,
            move_target: None,
            look_target: None,
            with_player: true,
            can_crouch: true,
            can_kick: true,
            steered: false,
            rethinks: false,
            acts: None,
        }
    }
}

/// What somebody can do: the attributes, skills and proficiencies of his troop that count in a mission.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Able {
    pub strength: i32,
    pub agility: i32,
    pub power_strike: i32,
    pub power_throw: i32,
    pub power_draw: i32,
    pub athletics: i32,
    pub shield: i32,
    pub riding: i32,
    pub horse_archery: i32,
    /// `wpt_` in `header_troops.py`: one-handed, two-handed, polearms, archery, crossbows, throwing, firearms.
    pub proficiencies: [i32; 7],
}

/// Factors that scripts have set, in the order of the original.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Factors {
    pub damage: f32,
    pub ranged_damage: f32,
    pub accuracy: f32,
    pub speed: f32,
    pub reload: f32,
    pub use_speed: f32,
    pub horse_speed: f32,
}

impl Default for Factors {
    fn default() -> Self {
        Self {
            damage: 1.0,
            ranged_damage: 1.0,
            accuracy: 1.0,
            speed: 1.0,
            reload: 1.0,
            use_speed: 1.0,
            horse_speed: 1.0,
        }
    }
}

/// Props of the scene that somebody can carry at once.
pub const CARRIES: usize = 4;

/// A scene prop that somebody carries.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Carried {
    pub prop: i64,
    /// Metres from the bone that it goes with, to the right, ahead and up of whoever carries it.
    pub offset: Vec3,
    pub bone: usize,
    /// It turns with the bone, and not only with whoever carries it.
    pub turns: bool,
}

/// Everybody. All lists are equally long.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Agents {
    pub kinds: Vec<Kind>,
    /// False once he has been taken away. His number stays his.
    pub there: Vec<bool>,
    pub bodies: Vec<Body>,
    pub lives: Vec<Life>,
    pub sides: Vec<Side>,
    pub origins: Vec<Origin>,
    pub riding: Vec<Riding>,
    pub gear: Vec<Gear>,
    pub doing: Vec<Doing>,
    pub strides: Vec<Stride>,
    pub minds: Vec<Mind>,
    pub able: Vec<Able>,
    /// What everybody wants to do in the next step.
    pub controls: Vec<Control>,
    pub thoughts: Vec<Thought>,
    pub(crate) told: Vec<Told>,
    /// The points that he goes to one after the other, the next one last. Nothing if he goes straight.
    pub ways: Vec<Vec<Vec3>>,
    pub factors: Vec<Factors>,
    /// What those carry who have anything to carry.
    pub carried: BTreeMap<AgentId, [Option<Carried>; CARRIES]>,
    pub(crate) extras: BTreeMap<AgentId, Extras>,
    /// When it was found out who the enemies near somebody are, for those whom a script has asked about.
    pub(crate) enemies: BTreeMap<AgentId, (f64, Vec<AgentId>)>,
}

/// Somebody who comes into a mission.
#[derive(Clone, Debug, PartialEq)]
pub struct Arrival {
    pub kind: Kind,
    pub origin: Origin,
    pub able: Able,
    pub at: Frame,
    pub health: f32,
    pub side: Side,
    pub gear: Gear,
    pub scale: f32,
}

impl Gear {
    /// What he carries, without a horse.
    pub fn weight(&self, kinds: &[ItemKind]) -> f32 {
        let own = self.items.iter().take(8).flatten().filter_map(|item| item.of(kinds));
        own.map(|kind| kind.weight).filter(|weight| weight.is_finite()).sum::<f32>().max(0.0)
    }
}

impl Agents {
    pub fn len(&self) -> usize {
        self.kinds.len()
    }

    pub fn is_empty(&self) -> bool {
        self.kinds.is_empty()
    }

    /// The agent of a number that a script gives, if there is one.
    pub fn find(&self, number: i64) -> Option<AgentId> {
        usize::try_from(number).ok().filter(|id| self.there.get(*id) == Some(&true))
    }

    /// Whether somebody has something that scripts have given him and that is such. Nobody else is looked at.
    pub fn has_extras(&self, is_such: impl Fn(&Extras) -> bool) -> bool {
        self.extras.values().any(is_such)
    }

    /// The first one with a higher number.
    pub fn after(&self, last: Option<AgentId>) -> Option<AgentId> {
        (last.map_or(0, |last| last + 1)..self.len()).find(|id| self.there[*id])
    }

    pub fn iter(&self) -> impl Iterator<Item = AgentId> {
        (0..self.len()).filter(|id| self.there[*id])
    }

    pub fn is_alive(&self, id: AgentId) -> bool {
        self.lives[id].status == Status::Alive
    }

    /// What somebody carries of the scene.
    pub fn carries(&self, id: AgentId) -> [Option<Carried>; CARRIES] {
        self.carried.get(&id).copied().unwrap_or_default()
    }

    pub(crate) fn add(&mut self, who: Arrival) -> AgentId {
        let id = self.len();
        let yaw = who.at.yaw();
        // A troop may have no health at all, but whoever comes is alive.
        let health = if who.health.is_finite() { who.health.max(1.0) } else { 1.0 };
        self.kinds.push(who.kind);
        self.there.push(true);
        self.bodies.push(Body {
            at: who.at.at,
            yaw,
            look: Vec2::new(yaw, 0.0),
            scale: who.scale,
            ..Body::default()
        });
        self.lives.push(Life {
            status: Status::Alive,
            health,
            most: health,
            begun: health,
            until: None,
            cannot_die: false,
            falls: Falls::default(),
            kills: 0,
            wounds: 0,
            own_kills: 0,
            own_wounds: 0,
        });
        self.sides.push(who.side);
        self.origins.push(who.origin);
        self.riding.push(Riding::default());
        self.gear.push(who.gear);
        let charged_at = f64::NEG_INFINITY;
        self.strides.push(Stride::default());
        self.doing.push(Doing { direction: -1, charged_at, ..Doing::default() });
        self.minds.push(Mind::default());
        self.able.push(who.able);
        self.thoughts.push(Thought::default());
        self.told.push(Told::default());
        self.ways.push(vec![]);
        self.controls.push(Control { look: Vec2::new(yaw, 0.0), ..Control::default() });
        self.factors.push(Factors::default());
        id
    }

    /// The horse that somebody rides, or himself.
    pub fn carrier(&self, id: AgentId) -> AgentId {
        self.riding[id].horse.unwrap_or(id)
    }

    /// The place of somebody. A rider is where his horse is.
    pub(crate) fn at(&self, id: AgentId) -> Vec3 {
        self.bodies[self.carrier(id)].at
    }

    /// The same, and where he points.
    pub fn frame(&self, id: AgentId) -> Frame {
        let body = &self.bodies[self.carrier(id)];
        Frame::upright(body.at, body.yaw)
    }

    /// The same as it is drawn. On stairs that goes up and down without the jump from step to step.
    pub fn drawn(&self, id: AgentId) -> Frame {
        let Frame { at, axes } = self.frame(id);
        Frame { at: at + Vec3::Z * self.strides[self.carrier(id)].offset, axes }
    }

    /// Puts him somewhere, together with whom he rides or who rides him.
    pub fn put(&mut self, id: AgentId, frame: Frame) {
        let yaw = frame.yaw();
        let Riding { horse, rider } = self.riding[id];
        for id in [Some(id), horse, rider].into_iter().flatten() {
            let body = &mut self.bodies[id];
            (body.at, body.yaw, body.look.x) = (frame.at, yaw, yaw);
            self.controls[id].look.x = yaw;
        }
    }

    /// Whether this is somebody who can sit on that one: a person, and a horse, which are both there and alive.
    pub fn can_mount(&self, id: AgentId, horse: AgentId) -> bool {
        let is = |id: AgentId, kind: Kind| {
            self.there.get(id) == Some(&true) && self.kinds[id] == kind && self.is_alive(id)
        };
        is(id, Kind::Human) && is(horse, Kind::Horse)
    }

    /// Lets somebody sit on this horse, and on no other one. Whoever sat there does not any more.
    pub fn mount(&mut self, id: AgentId, horse: Option<AgentId>) {
        if let Some(old) = self.riding[id].horse.take() {
            self.riding[old].rider = None;
        }
        let Some(horse) = horse else { return };
        if let Some(rider) = self.riding[horse].rider.replace(id) {
            self.riding[rider].horse = None;
        }
        self.riding[id].horse = Some(horse);
    }
}
