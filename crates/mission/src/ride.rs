//! Horses: how they gallop and turn, what happens to whom they run into, and how somebody fights from them.
//!
//! `item_kinds1.txt` has the speed, the maneuver and the charge of each horse. How the original makes metres a
//! second and radians out of them is not known.

use crate::{
    AgentId, Blow, CONFIG, Control, Defence, Hurts, ItemType, Kind, Mission, Start, Way, damage,
    fight::How,
    step::{each_hard, for_who, those, wrap},
};
use glam::{Vec2, Vec3, Vec3Swizzles};
use openwarband_table::{Origin, Parameter, Parameters, say};
use std::f32::consts::PI;

pub static RIDING: [Parameter; 12] = [
    Parameter::number("horse.speed", 0.25, [0.0, 10.0], Origin::Unknown, || {
        say!(
            "Metres a second for each point of speed that a horse has.",
            "马的速度每一点是每秒多少米。"
        )
    }),
    Parameter::number("horse.speed_by_riding", 0.03, [0.0, 10.0], Origin::Unknown, || {
        say!(
            "The share by which each level of riding makes a horse faster and quicker to turn.",
            "骑术每一级让马快几成、转得快几成。"
        )
    }),
    Parameter::number("horse.gains", 4.0, [0.1, 1000.0], Origin::Unknown, || {
        say!("Metres a second that a horse gets faster in a second.", "马每秒快多少米每秒。")
    }),
    Parameter::number("horse.loses", 7.0, [0.1, 1000.0], Origin::Unknown, || {
        say!("The same for getting slower.", "马每秒慢多少米每秒。")
    }),
    Parameter::number("horse.turns", 0.055, [0.0, 10.0], Origin::Unknown, || {
        say!(
            "Radians a second that a standing horse turns for each point of maneuver.",
            "站着的马转身，灵活度每一点是每秒多少弧度。"
        )
    }),
    Parameter::number("horse.turns_by_speed", 0.12, [0.0, 10.0], Origin::Unknown, || {
        say!(
            "How much each metre a second divides that by: 0.12 halves it at about 8.",
            "速度每一米每秒把它除小多少：0.12 是到 8 左右减半。"
        )
    }),
    Parameter::number("horse.radius", 0.6, [0.0, 10.0], Origin::Unknown, || {
        say!(
            "Metres around the middle of a horse that belong to it.",
            "马身中间往外多少米是它占的地方。"
        )
    }),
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
    pub speed: f32,
    pub speed_by_riding: f32,
    pub gains: f32,
    pub loses: f32,
    pub turns: f32,
    pub turns_by_speed: f32,
    pub radius: f32,
    pub runs_down: f32,
    pub stopped_from: f32,
    pub stopped_by: f32,
    pub charge: f32,
    pub couched: f32,
}

impl Horses {
    pub fn of(parameters: &Parameters) -> Self {
        let number = |name| parameters.value(name) as f32;
        Self {
            speed: number("horse.speed"),
            speed_by_riding: number("horse.speed_by_riding"),
            gains: number("horse.gains"),
            loses: number("horse.loses"),
            turns: number("horse.turns"),
            turns_by_speed: number("horse.turns_by_speed"),
            radius: number("horse.radius"),
            runs_down: number("horse.runs_down"),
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

/// Metres that a horse goes for each round of its legs, in each of its four paces. They are inferred from how
/// long the movements take.
const STRIDES: [f32; 4] = [1.8, 3.0, 3.9, 5.0];
/// Metres a second at which it goes backwards.
const BACKWARDS: f32 = 1.5;
/// Seconds until the same horse runs into somebody again.
const AGAIN: f64 = 0.5;
/// Metres from the middle of a horse to its breast, and around that whom it runs into.
const BREAST: f32 = 0.8;
const WIDE: f32 = 0.7;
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
/// Radians a second in which he does so.
const TWISTS: f32 = 8.0;

/// The pace of a horse at a speed: `hws_` counts walk, trot, canter and gallop.
pub(crate) fn pace(speed: &Vec3) -> i32 {
    match speed.y {
        v if v < -0.1 => -1,
        v if v < 0.1 => 0,
        v if v < 2.5 => 1,
        v if v < 5.0 => 2,
        v if v < 8.0 => 3,
        _ => 4,
    }
}

/// Rounds a second of its legs.
pub(crate) fn rounds(speed: &Vec3) -> f32 {
    let pace = pace(speed).unsigned_abs().clamp(1, 4) as usize;
    speed.y.abs() / STRIDES[pace - 1]
}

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
    /// How good the rider of a horse is, as a factor.
    fn ridden(&self, horse: AgentId) -> f32 {
        let riding =
            self.agents.riding[horse].rider.map_or(0, |rider| self.agents.able[rider].riding);
        1.0 + riding.max(0) as f32 * self.horses.speed_by_riding
    }

    /// Metres a second of a horse at full gallop.
    pub(crate) fn gallop(&self, horse: AgentId) -> f32 {
        let kind = self.agents.gear[horse].items[8].and_then(|item| item.of(&self.rules.items));
        let points = kind.map_or(0, |kind| kind.missile_speed.max(0)) as f32;
        points * self.horses.speed * self.ridden(horse) * self.agents.factors[horse].horse_speed
    }

    /// What a horse whose full speed is this does with what its rider wants: how fast it goes ahead, how far it turns in this time, and by
    /// how much its speed changes at most.
    pub(crate) fn rein(
        &self,
        horse: AgentId,
        control: &Control,
        full: f32,
        seconds: f32,
    ) -> (f32, f32, f32) {
        let body = &self.agents.bodies[horse];
        let kind = self.agents.gear[horse].items[8].and_then(|item| item.of(&self.rules.items));
        let maneuver = kind.map_or(40, |kind| kind.speed.max(1)) as f32;
        let slows = 1.0 + body.speed.y.abs() * self.horses.turns_by_speed;
        let most = maneuver * self.horses.turns * self.ridden(horse) / slows * seconds;
        // Whoever has no direction in mind pulls to a side.
        let wanted = control.heading.map(|yaw| wrap(yaw - body.yaw));
        let turned =
            wanted.map_or(-control.go.x.clamp(-1.0, 1.0) * most, |off| off.clamp(-most, most));
        // It cannot gallop around a corner.
        let around = wanted.map_or(1.0, |off| (1.2 - off.abs() * 0.6).clamp(0.25, 1.0));
        let speed = match control.go.y {
            ahead if ahead < -0.1 => -BACKWARDS,
            ahead => full * ahead.clamp(0.0, 1.0) * around,
        };
        let gains = speed.abs() > body.speed.y.abs();
        let change = if gains { self.horses.gains } else { self.horses.loses } * seconds;
        (speed, turned, change)
    }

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

    /// Metres around the middle of somebody that belong to him.
    pub(crate) fn radius(&self, id: AgentId) -> f32 {
        match self.agents.kinds[id] {
            Kind::Human => {
                let own = self.agents.extras(id).and_then(|own| own.radius);
                own.unwrap_or(self.walking.radius)
            }
            Kind::Horse => self.horses.radius,
        }
    }

    /// Whether a horse stands on its hind legs, and goes nowhere.
    pub(crate) fn is_rearing(&self, horse: AgentId) -> bool {
        let legs = self.agents.doing[horse].channels[0].action();
        legs.is_some() && legs == self.rules.moves.rears()
    }

    /// Lets a horse rear that has run into the thrust of a long weapon at this speed.
    pub(crate) fn stop_by_pike(&mut self, blow: &Blow, fast: f32) {
        let kind = blow.weapon.and_then(|item| item.of(&self.rules.items));
        let is_long = kind.is_some_and(|kind| {
            kind.what == ItemType::Polearm && kind.length as f32 >= self.horses.stopped_by * 100.0
        });
        let is_thrust = blow.way == Way::Thrust && blow.missile.is_none();
        let Some(rears) = self.rules.moves.rears() else { return };
        if is_long && is_thrust && fast >= self.horses.stopped_from {
            self.agents.bodies[blow.to].speed = Vec3::ZERO;
            let start = Start { blend: self.walking.blend, forced: true, ..Start::default() };
            self.agents.doing[blow.to].channels[0].start(&self.rules.actions, rears, &start);
        }
    }

    /// Whether this is a horse that is too fast to push anybody aside.
    pub(crate) fn runs_down(&self, id: AgentId) -> bool {
        self.agents.kinds[id] == Kind::Horse
            && self.agents.bodies[id].speed.y >= self.horses.runs_down
    }

    /// Finds whom horses run into.
    pub(crate) fn ride_down(&mut self) {
        let horses = those(&self.who_does(|does| does.gallops), |id| {
            self.runs_down(id)
                && self.agents.there[id]
                && self.agents.is_alive(id)
                && self.time - self.agents.doing[id].charged_at >= AGAIN
        });
        if horses.is_empty() {
            return;
        }
        let rules = self.rules.clone();
        let squares = self.gather(BREAST + WIDE);
        let met = each_hard(&horses, |&horse| {
            let rider = self.agents.riding[horse].rider?;
            let frame = self.agents.frame(horse);
            let breast = frame.at + frame.axes * Vec3::Y * BREAST;
            // Of several, it is the one in the first square of this size around the breast, and there the one who came first.
            let square = |at: Vec3| (at.xy() / (BREAST + WIDE)).floor().as_ivec2();
            let near = squares.near_with_places(breast).filter(|(id, at)| {
                at.distance(breast) < WIDE
                    && self.agents.kinds[*id] == Kind::Human
                    && self.agents.riding[*id].horse.is_none()
                    && self.relation(rider, *id) < 0
            });
            let first = near.min_by_key(|(id, at)| (square(*at).to_array(), *id));
            first.map(|(to, _)| (horse, rider, frame.at, to))
        });
        for (horse, rider, at, to) in met.into_iter().flatten() {
            self.agents.doing[horse].charged_at = self.time;
            let raw = (rules.laws.charge.run)(self, horse, to);
            let damage = self.hurts(to, 8, (raw, Hurts::Blunt), None);
            let theirs = self.agents.bodies[to].at;
            let from = (at - theirs).with_z(0.0).normalize_or(Vec3::Y);
            self.blows.push(Blow {
                by: rider,
                to,
                weapon: None,
                missile: None,
                horse: Some(horse),
                way: Way::Thrust,
                hurts: Hurts::Blunt,
                raw,
                damage,
                at: theirs + Vec3::Z,
                from,
                along: -from,
                bone: 8,
                blocked: false,
                beyond: damage,
                met: Defence::None,
                pierces: false,
                how: How { charges: true, ..How::default() },
            });
        }
        self.lists.people = squares;
    }

    /// Lets riders turn their upper body to where they look, as long as their hands do something.
    pub(crate) fn twist(&mut self, who: &[AgentId], seconds: f32) {
        let (agents, actions) = (&mut self.agents, &self.rules.actions);
        let (riding, bodies, extras) = (&agents.riding, &agents.bodies, &agents.extras);
        for_who(who, &mut agents.doing, |_, id, doing| {
            let Some(horse) = riding[id].horse else {
                doing.twist = 0.0;
                return;
            };
            let off = wrap(bodies[id].look.x - bodies[horse].yaw);
            let action = doing.channels[1].action().and_then(|action| actions.get(action));
            let kind = action.map_or(0, |action| action.master.rider_turn() as usize);
            let own = extras.get(&id).and_then(|own| own.twists.as_deref());
            let [right, left] = own.unwrap_or(&TWIST)[kind].map(|most| most.max(0.0));
            let wanted = off.clamp(-right, left);
            let most = TWISTS * seconds;
            doing.twist += (wanted - doing.twist).clamp(-most, most);
        });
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
