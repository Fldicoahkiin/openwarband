//! Horses: how they gallop and turn, what happens to whom they run into, and how somebody fights from them.
//!
//! `item_kinds1.txt` has the speed, the maneuver and the charge of each horse. [`crate::horses`] says what comes of them.

use crate::{
    AgentId, Attack, Blow, CONFIG, ItemType, Kind, Mission, Start, Way, damage, horses,
    step::{each, wrap},
};
use glam::{Vec2, Vec3, Vec3Swizzles};
use openwarband_table::{Origin, Parameter, Parameters, say};
use std::f32::consts::PI;

pub static RIDING: [Parameter; 7] = [
    Parameter::number(
        "horse.jumps_again",
        4.0,
        [0.0, 60.0],
        Origin::File(CONFIG, "fHorseJumpCooldown"),
        || {
            say!(
                "Seconds from the beginning of a jump until a horse can jump again.",
                "马起跳以后过多少秒才能再跳。"
            )
        },
    ),
    Parameter::number(
        "horse.runs_down",
        3.5,
        [0.0, 1000.0],
        Origin::File(CONFIG, "fHorseBumpMinSpeed"),
        || {
            say!(
                "Metres a second from which on a horse runs into people instead of pushing them aside.",
                "马跑到每秒多少米起会撞人，不再把人挤开。"
            )
        },
    ),
    Parameter::number(
        "horse.charge",
        1.0,
        [0.0, 1000.0],
        Origin::File("module.ini", "horse_charge_damage_multiplier"),
        || {
            say!(
                "The damage of a horse that runs into somebody, as a factor.",
                "马撞人的伤害乘多少。"
            )
        },
    ),
    Parameter::number(
        "horse.couched",
        0.65,
        [0.0, 1000.0],
        Origin::File("module.ini", "couched_lance_damage_multiplier"),
        || {
            say!(
                "The damage of a lance under the arm of a rider, as a factor.",
                "夹枪冲刺的伤害乘多少。"
            )
        },
    ),
    Parameter::number(
        "horse.rears",
        1.0,
        [0.0, 1.0],
        Origin::File("module.ini", "horses_rear_with_attack"),
        || {
            say!(
                "With 1, a horse rears that runs into the thrust of a long weapon.",
                "写 1 时，马撞上长杆武器的刺会立起来。"
            )
        },
    ),
    Parameter::number(
        "horse.stopped_from",
        3.0,
        [0.0, 1000.0],
        Origin::File("module.ini", "lance_pike_effect_speed"),
        || {
            say!(
                "Metres a second from which on a horse rears that runs into the thrust of a long weapon.",
                "马跑到每秒多少米起，撞上长杆武器的刺会立起来停下。"
            )
        },
    ),
    Parameter::number(
        "horse.stopped_by",
        1.3,
        [0.0, 100.0],
        Origin::File(CONFIG, "fLancePikeEffectMinLength"),
        || say!("Metres that such a weapon is long at least.", "这样的武器至少多少米长。"),
    ),
];

/// [`RIDING`] at present.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Horses {
    pub jumps_again: f32,
    pub runs_down: f32,
    pub rears: bool,
    pub stopped_from: f32,
    pub stopped_by: f32,
    pub charge: f32,
    pub couched: f32,
}

impl Horses {
    pub fn of(parameters: &Parameters) -> Self {
        let number = |name| parameters.value(name) as f32;
        Self {
            jumps_again: number("horse.jumps_again"),
            runs_down: number("horse.runs_down"),
            rears: parameters.is_on("horse.rears"),
            stopped_from: number("horse.stopped_from"),
            stopped_by: number("horse.stopped_by"),
            charge: number("horse.charge"),
            couched: number("horse.couched"),
        }
    }
}

impl Default for Horses {
    fn default() -> Self {
        Self::of(&Parameters::of(&RIDING))
    }
}

/// Radians that a rider can turn his upper body to the right and to the left, for each kind of movement in the order
/// of `amf_rider_rot_`. The first one is for those without any.
pub const TWIST: [[f32; 2]; crate::TURNS] = [
    [0.0, 0.0],
    [0.5, PI],
    [1.3, 2.8],
    [1.5, 2.5],
    [3.0, 1.0],
    [2.0, 2.0],
    [1.5, 2.4],
    [2.0, 2.0],
    [2.0, 2.0],
    [0.65, 0.75],
    [1.3, 3.0],
    [2.0, 2.0],
];
/// The share of the way in a second by which the limits of that go to those of another movement.
const REACHES: f32 = 2.0;

/// What a horse does to somebody whom it runs into, without armor: the usual rule for [`crate::Laws`].
pub(crate) fn charge(mission: &Mission, horse: AgentId, to: AgentId) -> f32 {
    let Some(item) = mission.agents.gear[horse].items[8] else { return 0.0 };
    let bodies = &mission.agents.bodies;
    let way = (bodies[to].at - bodies[horse].at).with_z(0.0).normalize_or_zero();
    let nears = (mission.over_ground(horse) - mission.over_ground(to)).dot(way);
    let (charge, speed) = (item.charge(&mission.rules.items), bodies[horse].speed.y);
    damage::charge(charge, speed, nears, mission.horses.charge)
}

impl Mission {
    /// How large somebody is, compared with others. Horses have their sizes from `item_kinds1.txt`, in hundredths.
    pub fn size(&self, id: AgentId) -> f32 {
        let own = self.agents.bodies[id].scale;
        if self.agents.kinds[id] == Kind::Human {
            return own;
        }
        let kind = self.agents.gear[id].items[8].and_then(|item| item.of(&self.rules.items));
        let size = kind.map(|kind| kind.length).filter(|size| *size > 0);
        own * size.map_or(1.0, |size| size as f32 / 100.0)
    }

    /// Whether a horse stands on its hind legs, and goes nowhere.
    pub(crate) fn is_rearing(&self, horse: AgentId) -> bool {
        let legs = self.agents.doing[horse].channels[0].action();
        legs.is_some() && legs == self.rules.moves.rears()
    }

    /// Lets a horse rear that has run into the thrust of a long weapon at this speed, in the hand of somebody on foot before it.
    pub(crate) fn stop_by_pike(&mut self, blow: &Blow, fast: f32) {
        /// Metres ahead of the middle of a horse from which on somebody is before it.
        const BEFORE: f32 = 0.5;
        let (horse, by) = (blow.to, blow.by);
        let kind = blow.weapon.and_then(|item| item.of(&self.rules.items));
        let is_long = kind.is_some_and(|kind| {
            kind.what == ItemType::Polearm && kind.length as f32 > self.horses.stopped_by * 100.0
        });
        let is_thrust = blow.way == Way::Thrust && blow.missile.is_none();
        let ahead =
            (self.agents.at(by) - self.agents.at(horse)).dot(self.agents.frame(horse).axes.y_axis);
        let is_there = self.agents.riding[by].horse.is_none() && ahead > BEFORE;
        let Some(rears) = self.rules.moves.rears() else { return };
        if self.horses.rears && is_long && is_thrust && is_there && fast > self.horses.stopped_from
        {
            self.agents.bodies[horse].speed = Vec3::ZERO;
            let start = Start { blend: self.walking.blend, forced: true, ..Start::default() };
            self.agents.doing[horse].channels[0].start(&self.rules.actions, rears, &start);
        }
    }

    /// Lets riders turn their upper body to where they look, and get their lances ready.
    pub(crate) fn twist(&mut self, riders: &[AgentId], seconds: f32) {
        let all = each(riders, |id| (self.twisted(*id, seconds), self.lance_after(*id, seconds)));
        for (&id, ((twist, reach), lance)) in riders.iter().zip(all) {
            self.agents.doing[id].twist = twist;
            let own = &mut self.agents.strides[id];
            (own.reach, own.lance) = (reach, lance);
        }
    }

    /// How far to the left the upper body of a rider is turned after this time, and how far what he does with his hands lets him
    /// turn it to both sides.
    fn twisted(&self, id: AgentId, seconds: f32) -> (f32, [f32; 2]) {
        let (agents, doing) = (&self.agents, &self.agents.doing[id]);
        let Some(horse) = agents.riding[id].horse else { return (0.0, [0.0; 2]) };
        let action = doing.channels[1].action().and_then(|action| self.rules.actions.get(action));
        let kind = action.map_or(0, |action| action.master.rider_turn() as usize);
        let given = agents.extras(id).and_then(|own| own.twists.as_deref());
        let most = given.unwrap_or(&TWIST)[kind];
        let reach = std::array::from_fn(|side| {
            let before = agents.strides[id].reach[side];
            before + (most[side].max(0.0) - before) * (REACHES * seconds).min(1.0)
        });
        let strikes = match (doing.attack, doing.strikes) {
            (Attack::Releasing, Some((way, _))) => Some(matches!(way, Way::Left | Way::Right)),
            _ => None,
        };
        let held = self.held(id).and_then(|item| item.of(&self.rules.items));
        let shoots = held.is_some_and(|kind| kind.what.is_ranged());
        let [share, most] = horses::twists(self.is_couching(id), strikes, shoots);
        let [right, left] = reach;
        let off = wrap(agents.bodies[id].look.x - agents.bodies[horse].yaw).clamp(-right, left);
        let turn = (off - doing.twist) * (share * seconds).min(1.0);
        (doing.twist + turn.clamp(-most * seconds, most * seconds), reach)
    }

    /// The direction from a rider to somebody, seen from the head of his horse: 0 is ahead, and more to the left.
    pub(crate) fn aside(&self, id: AgentId, other: AgentId) -> f32 {
        let (own, theirs) = (self.agents.frame(id), self.agents.frame(other));
        let way = theirs.at - own.at;
        wrap((-way.x).atan2(way.y) - own.yaw())
    }
}

/// Where somebody on a horse goes next who charges: beside his enemy, and past him.
pub(crate) fn past(
    at: Vec3,
    target: Vec3,
    before: Option<Vec3>,
    side: f32,
) -> (Vec3, Option<Vec3>) {
    /// Metres that he rides on, and from an enemy at which he only thinks of that.
    const ON: f32 = 22.0;
    const CLOSE: f32 = 3.0;
    if let Some(beyond) = before.filter(|beyond| beyond.xy().distance(at.xy()) > 5.0) {
        return (beyond, Some(beyond));
    }
    let way = (target - at).with_z(0.0);
    let ahead = way.normalize_or(Vec3::Y);
    if way.length() < CLOSE {
        let beyond = at + ahead * ON;
        return (beyond, Some(beyond));
    }
    // He keeps the enemy on his right, as far as his weapon is there.
    let left = Vec3::new(-ahead.y, ahead.x, 0.0);
    (target + left * side, None)
}

/// The two numbers that a pose needs to turn with the look.
pub(crate) fn look(twist: f32, up: f32) -> Vec2 {
    Vec2::new(twist, up)
}
