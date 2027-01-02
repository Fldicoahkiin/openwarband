//! What a mission does by itself in a sixtieth of a second: everybody turns, walks and is in nobody else's
//! place, and his body does what belongs to that.
//!
//! In each part, everybody only reads what the others were before and only writes what is his own, so it
//! plays no part who comes first.

use crate::{
    AgentId, Attack, CONFIG, Carry, Flags, Flight, Hurts, Kind, Mission, Paces, Rule, Rulebook,
    Start, Status, Swing, ThingId, Way,
    agents::{Agents, Doing},
    extras, fight,
    law::Law,
    moves::{self, Going},
    ride, shoot,
};
use glam::{Vec2, Vec3, Vec3Swizzles};
use openwarband_table::{Origin, Parameter, Parameters, say};
use rayon::prelude::*;
use std::f32::consts::PI;

/// Seconds between two steps.
pub const STEP: f32 = 1.0 / 60.0;

/// What somebody wants to do: the keys of a player, or the decision of somebody else.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Control {
    /// To the right and ahead, each from -1 to 1.
    pub go: Vec2,
    /// He walks instead of running.
    pub walks: bool,
    /// Where he looks: radians to the left of Y, and upwards. He turns there.
    pub look: Vec2,
    /// The strike that he readies. Once it is none any more, he releases it.
    pub attack: Option<Way>,
    /// The way that he parries, for as long as he does.
    pub parry: Option<Way>,
    /// Whether he wants to use what is in front of him: a door, a ladder, a winch.
    pub uses: bool,
    /// Where he wants his horse to go: radians to the left of Y. Without it, it turns to the side of `go`.
    pub heading: Option<f32>,
    pub jumps: bool,
    pub kicks: bool,
    /// What he wants to do with his things. It is done once.
    pub carries: Option<Carry>,
}

/// Something upright that is moved along a way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walk {
    pub foot: Vec3,
    pub radius: f32,
    pub way: Vec3,
}

/// The ground and the walls of a scene.
pub trait Ground {
    /// Moves something upright with this radius along a way, up steps and along walls. The answer is where
    /// its foot is then.
    fn walk(&self, foot: Vec3, radius: f32, way: Vec3) -> Vec3;

    /// The same for many, none of whom is in the way of another.
    fn walk_all(&self, walks: &[Walk]) -> Vec<Vec3> {
        walks.iter().map(|walk| self.walk(walk.foot, walk.radius, walk.way)).collect()
    }

    /// A number that is another one as soon as anything has changed on which or against which somebody walks. Nothing if nobody
    /// knows.
    fn changes(&self) -> Option<u64> {
        None
    }

    /// The first surface between two places.
    fn touches(&self, from: Vec3, to: Vec3) -> Option<Touch>;

    /// The same for many at once, which may take less time.
    fn touch_all(&self, lines: &[[Vec3; 2]]) -> Vec<Option<Touch>> {
        lines.iter().map(|[from, to]| self.touches(*from, *to)).collect()
    }

    /// The height of the bare ground, whatever stands on it. Rooms have none.
    fn terrain(&self, at: Vec2) -> Option<f32>;

    /// Whether the surfaces of two things of a mission cut each other. Without the second one, whether anything
    /// near cuts the first one. It looks at `most` triangles and boxes at most, and says at how many it has.
    fn meets(
        &self,
        _: &Mission,
        _one: ThingId,
        _other: Option<ThingId>,
        _most: u64,
    ) -> (bool, u64) {
        (false, 0)
    }

    /// How much all questions together have looked at so far, so that scripts can be told what one costs.
    fn looked(&self) -> u64 {
        0
    }
}

/// Where something touches the scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    pub at: Vec3,
    /// Away from the surface.
    pub normal: Vec3,
    /// What the surface belongs to, if it is a thing of the mission.
    pub thing: Option<ThingId>,
}

/// Level ground without an end.
pub struct Level;

impl Ground for Level {
    fn changes(&self) -> Option<u64> {
        Some(0)
    }

    fn walk(&self, foot: Vec3, _: f32, way: Vec3) -> Vec3 {
        (foot + way).with_z(0.0)
    }

    fn touches(&self, from: Vec3, to: Vec3) -> Option<Touch> {
        let at = from.lerp(to, from.z / (from.z - to.z));
        (to.z < 0.0 && from.z >= 0.0).then_some(Touch { at, normal: Vec3::Z, thing: None })
    }

    fn terrain(&self, _: Vec2) -> Option<f32> {
        Some(0.0)
    }
}

pub static WALKING: [Parameter; 23] = [
    Parameter::number("agent.speed", 2.62, [0.0, 100.0], Origin::Measured, || {
        say!(
            "Metres a second that everybody runs, whatever he can and carries.",
            "跑步的底数，每秒多少米，和属性、负重都无关。"
        )
    }),
    Parameter::number("agent.speed_light", 0.815, [0.0, 100.0], Origin::Measured, || {
        say!("What comes to that for somebody who carries nothing.", "什么都不带时再加多少。")
    }),
    Parameter::number("agent.speed_by_agility", 0.0204, [0.0, 10.0], Origin::Measured, || {
        say!("What each point of agility adds to it.", "敏捷每一点再加多少。")
    }),
    Parameter::number("agent.speed_by_athletics", 0.0873, [0.0, 10.0], Origin::Measured, || {
        say!("What each level of athletics adds to it.", "跑动每一级再加多少。")
    }),
    Parameter::number("agent.weight", 80.0, [0.1, 10000.0], Origin::Measured, || {
        say!(
            "The weight of his things that takes half of the last three away.",
            "身上的东西多重时，上面三项减半。"
        )
    }),
    Parameter::number("agent.uses", 2.5, [0.0, 100.0], Origin::Unknown, || {
        say!(
            "Metres from which somebody can use a door, a ladder or a winch.",
            "门、梯子、绞盘这些东西，离多少米以内能用。"
        )
    }),
    Parameter::number(
        "agent.dropped",
        180.0,
        [1.0, 86400.0],
        Origin::File("module.ini", "mission_object_prune_time"),
        || {
            say!(
                "Seconds for which a weapon stays on the ground that somebody has dropped.",
                "丢下的武器在地上留多少秒。"
            )
        },
    ),
    Parameter::number("agent.jumps", 4.44, [0.0, 100.0], Origin::Measured, || {
        say!("Metres a second upwards with which a jump begins.", "起跳时每秒向上多少米。")
    }),
    Parameter::number(
        "agent.jumps_again",
        2.0,
        [0.0, 60.0],
        Origin::File(CONFIG, "fJumpCooldown"),
        || {
            say!(
                "Seconds from the beginning of a jump until the next jump or kick.",
                "从起跳开始，隔多少秒才能再跳或再踢。"
            )
        },
    ),
    Parameter::number(
        "agent.switches_again",
        1.0,
        [0.0, 60.0],
        Origin::File(CONFIG, "fToggleItemModeCooldown"),
        || {
            say!(
                "Seconds until somebody can use his weapon in yet another way.",
                "换过武器的用法以后，隔多少秒才能再换。"
            )
        },
    ),
    Parameter::number(
        "agent.dropped_by_all",
        500.0,
        [0.0, 4096.0],
        Origin::File(CONFIG, "iMaxNumPrunableMissionObjects"),
        || {
            say!(
                "Things that people have dropped which lie in a scene at most. The oldest goes first.",
                "人丢下的东西，一个场景里最多留多少件。先丢的先没。"
            )
        },
    ),
    Parameter::number("agent.walks", 0.67, [0.0, 1.0], Origin::Measured, || {
        say!("The share of it for whoever walks.", "走路是跑步的多少。")
    }),
    Parameter::number("agent.aslant", 0.85, [0.0, 1.0], Origin::Measured, || {
        say!("The share for running ahead and aside.", "斜着向前跑是多少。")
    }),
    Parameter::number("agent.aside", 0.83, [0.0, 1.0], Origin::Measured, || {
        say!("The share for running to the side.", "向左右跑是多少。")
    }),
    Parameter::number("agent.backwards", 0.75, [0.0, 1.0], Origin::Measured, || {
        say!("The share for going backwards.", "倒着走是多少。")
    }),
    Parameter::number("agent.first", 0.83, [0.0, 1.0], Origin::Measured, || {
        say!("The share for the first two seconds on the way.", "上路头两秒是多少。")
    }),
    Parameter::number("agent.gains", 7.3, [0.1, 1000.0], Origin::Measured, || {
        say!("Metres a second that he gets faster in a second.", "加速：每秒快多少米每秒。")
    }),
    Parameter::number("agent.loses", 7.0, [0.1, 1000.0], Origin::Measured, || {
        say!("The same for getting slower.", "减速：每秒慢多少米每秒。")
    }),
    Parameter::number("agent.turns", 4.5, [0.0, 1000.0], Origin::Measured, || {
        say!("Radians a second that he turns at most.", "转身最快每秒多少弧度。")
    }),
    Parameter::number("agent.radius", 0.355, [0.0, 10.0], Origin::Measured, || {
        say!(
            "Metres around his middle that belong to him. Walls and other people stay outside.",
            "身体中间往外多少米是他占的地方，墙和别人都进不来。"
        )
    }),
    Parameter::number("agent.stride", 1.48, [0.1, 10.0], Origin::Measured, || {
        say!("Metres for each round of the legs of somebody who walks.", "走路时腿每一轮走多少米。")
    }),
    Parameter::number("agent.run_rounds", 0.5, [0.0, 10.0], Origin::Measured, || {
        say!(
            "Rounds a second of the legs of somebody who runs, however slowly.",
            "跑步时不管多慢，腿每秒至少转几轮。"
        )
    }),
    Parameter::number("agent.run_rounds_by_speed", 0.25, [0.0, 10.0], Origin::Measured, || {
        say!("More of them for each metre a second.", "速度每多一米每秒，每秒多转几轮。")
    }),
];

/// [`WALKING`] at present.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walking {
    pub uses: f32,
    pub jumps: f32,
    pub jumps_again: f32,
    pub switches_again: f32,
    pub dropped_by_all: f32,
    pub dropped: f32,
    pub speed: f32,
    pub speed_light: f32,
    pub speed_by_agility: f32,
    pub speed_by_athletics: f32,
    pub weight: f32,
    pub walks: f32,
    pub aslant: f32,
    pub aside: f32,
    pub backwards: f32,
    pub first: f32,
    pub gains: f32,
    pub loses: f32,
    pub turns: f32,
    pub radius: f32,
    pub stride: f32,
    pub run_rounds: f32,
    pub run_rounds_by_speed: f32,
    pub blend: f32,
}

impl Walking {
    pub fn of(parameters: &Parameters) -> Self {
        let number = |name| parameters.value(name) as f32;
        Self {
            uses: number("agent.uses"),
            jumps: number("agent.jumps"),
            jumps_again: number("agent.jumps_again"),
            switches_again: number("agent.switches_again"),
            dropped_by_all: number("agent.dropped_by_all"),
            dropped: number("agent.dropped"),
            speed: number("agent.speed"),
            speed_light: number("agent.speed_light"),
            speed_by_agility: number("agent.speed_by_agility"),
            speed_by_athletics: number("agent.speed_by_athletics"),
            weight: number("agent.weight"),
            walks: number("agent.walks"),
            aslant: number("agent.aslant"),
            aside: number("agent.aside"),
            backwards: number("agent.backwards"),
            first: number("agent.first"),
            gains: number("agent.gains"),
            loses: number("agent.loses"),
            turns: number("agent.turns"),
            radius: number("agent.radius"),
            stride: number("agent.stride"),
            run_rounds: number("agent.run_rounds"),
            run_rounds_by_speed: number("agent.run_rounds_by_speed"),
            blend: number("action.blend"),
        }
    }
}

impl Default for Walking {
    fn default() -> Self {
        let mut all = Parameters::of(&WALKING);
        all.add(&crate::PARAMETERS);
        Self::of(&all)
    }
}

/// The share of his speed that somebody loses in a second who slides because something has pushed him.
const SLIDES: f32 = 0.75;

/// Seconds on his way for which somebody has only the first share of his speed, and in which he gets the
/// rest.
const FIRST: f32 = 2.0;
const THEN: f32 = 1.0;

/// Metres a second that somebody runs straight ahead. What he can adds to it, and what he carries takes from
/// what that adds.
pub(crate) fn run(mission: &Mission, id: AgentId) -> f32 {
    let (walking, agents) = (&mission.walking, &mission.agents);
    let (kinds, gear, able) = (&mission.rules.items, &agents.gear[id], &agents.able[id]);
    if agents.kinds[id] == Kind::Horse {
        return mission.gallop(id);
    }
    let light = walking.speed_light
        + able.agility.max(0) as f32 * walking.speed_by_agility
        + able.athletics.max(0) as f32 * walking.speed_by_athletics;
    walking.speed + light / (1.0 + gear.weight(kinds) / walking.weight.max(0.1))
}

/// Metres a second that somebody can go this way: the usual rule for [`crate::Laws`].
pub(crate) fn speed(mission: &Mission, id: AgentId) -> f32 {
    let (walking, agents) = (&mission.walking, &mission.agents);
    let control = &agents.controls[agents.riding[id].rider.unwrap_or(id)];
    let (right, ahead) = (control.go.x.abs() > 0.5, control.go.y);
    let way = match () {
        () if ahead < -0.5 => walking.backwards,
        () if control.walks => walking.walks,
        () if right && ahead > 0.5 => walking.aslant,
        () if right => walking.aside,
        () => 1.0,
    };
    let on_way = agents.doing[id].goes_for;
    let begun = walking.first + (1.0 - walking.first) * ((on_way - FIRST) / THEN).clamp(0.0, 1.0);
    run(mission, id) * way * begun * agents.factors[id].speed
}

pub(crate) fn wrap(angle: f32) -> f32 {
    (angle + PI).rem_euclid(2.0 * PI) - PI
}

/// Lets this thread work on what is divided among the cores, as one of them. Otherwise it only waits while the others
/// work, and has to be woken up each time. It counts for the thread that says so before anything has been divided.
pub fn take_part() {
    // Somebody else may have begun already, and then everything is as it would have been.
    let _ = rayon::ThreadPoolBuilder::new().use_current_thread().build_global();
}

/// The largest whole number that is no larger than this. It takes less time than [`f32::floor`], which not every processor has.
pub(crate) fn whole(v: f32) -> i32 {
    let near = v as i32;
    near.saturating_sub(i32::from(v < near as f32))
}

/// As many as one core gets at least. Fewer are done sooner than another one is woken up.
const SHARE: usize = 64;

/// What `find` says of each of many, in their order. A crowd is divided among the cores.
pub fn each<T: Sync, R: Send>(all: &[T], find: impl Fn(&T) -> R + Sync) -> Vec<R> {
    if all.len() < 4 * SHARE {
        return all.iter().map(find).collect();
    }
    all.par_iter().with_min_len(SHARE).map(&find).collect()
}

/// The same where each of them takes long, such as finding out where all bones of somebody are. A few are enough to divide.
pub fn each_hard<T: Sync, R: Send>(all: &[T], find: impl Fn(&T) -> R + Sync) -> Vec<R> {
    const SHARE: usize = 4;
    if all.len() < 2 * SHARE {
        return all.iter().map(find).collect();
    }
    all.par_iter().with_min_len(SHARE).map(&find).collect()
}

/// The same, into a list that is there already.
pub(crate) fn each_into<T: Sync, R: Send>(
    all: &[T],
    out: &mut Vec<R>,
    find: impl Fn(&T) -> R + Sync,
) {
    if all.len() < 4 * SHARE {
        out.clear();
        return out.extend(all.iter().map(find));
    }
    all.par_iter().with_min_len(SHARE).map(&find).collect_into_vec(out);
}

/// People that one core looks at before it takes others, where that is soon done.
pub(crate) const SOME: usize = 128;

/// What `find` says of those of many of whom it says anything, in their order. They should be few.
pub(crate) fn each_some<T: Sync, R: Send>(
    all: &[T],
    find: impl Fn(&T) -> Option<R> + Sync,
) -> Vec<R> {
    if all.len() < 2 * SOME {
        return all.iter().filter_map(find).collect();
    }
    let some = all.par_chunks(SOME).map(|some| some.iter().filter_map(&find).collect::<Vec<R>>());
    some.collect::<Vec<_>>().into_iter().flatten().collect()
}

/// Those of many for whom something holds, in their order.
pub(crate) fn those(all: &[AgentId], is: impl Fn(AgentId) -> bool + Sync) -> Vec<AgentId> {
    each_some(all, |id| is(*id).then_some(*id))
}

/// The numbers below this one for which something holds, in their order.
pub(crate) fn among(count: usize, is: impl Fn(AgentId) -> bool + Sync) -> Vec<AgentId> {
    if count < 2 * SOME {
        return (0..count).filter(|id| is(*id)).collect();
    }
    let some = (0..count.div_ceil(SOME)).into_par_iter().map(|n| {
        let some = n * SOME..((n + 1) * SOME).min(count);
        some.filter(|id| is(*id)).collect::<Vec<AgentId>>()
    });
    some.collect::<Vec<_>>().concat()
}

/// Does something to what these people have in a list, with their places in `who` and their numbers. `who` is either
/// everybody in order, who are divided among the cores, or a few.
pub(crate) fn for_who<T: Send>(
    who: &[AgentId],
    all: &mut [T],
    does: impl Fn(usize, AgentId, &mut T) + Sync,
) {
    if who.len() == all.len() {
        return each_mut(all, |id, own| does(id, id, own));
    }
    who.iter().enumerate().for_each(|(n, id)| does(n, *id, &mut all[*id]));
}

/// Does something to each of many, with the number that it has. A crowd is divided among the cores.
pub fn each_mut<T: Send>(all: &mut [T], does: impl Fn(usize, &mut T) + Sync) {
    if all.len() < 4 * SHARE {
        return all.iter_mut().enumerate().for_each(|(n, one)| does(n, one));
    }
    all.par_iter_mut().with_min_len(SHARE).enumerate().for_each(|(n, one)| does(n, one));
}

/// A list of people in order, in which each of the others is for whom something holds now, and none for whom it does not.
pub(crate) fn with(
    all: Vec<AgentId>,
    others: &[AgentId],
    is: impl Fn(AgentId) -> bool,
) -> Vec<AgentId> {
    if others.is_empty() {
        return all;
    }
    let mut others = others.to_vec();
    others.sort_unstable();
    let mut all: Vec<AgentId> =
        all.into_iter().filter(|id| others.binary_search(id).is_err()).collect();
    all.extend(others.into_iter().filter(|id| is(*id)));
    all.sort_unstable();
    all
}

/// Goes from one number to another by no more than so much.
fn towards(from: Vec2, to: Vec2, most: f32) -> Vec2 {
    from + (to - from).clamp_length_max(most)
}

/// Everybody by the square of the ground that he is in.
#[derive(Debug, Default)]
pub(crate) struct Squares {
    wide: f32,
    /// By the slots of their squares, and in each slot in the order in which they came, with their places.
    all: Vec<([i32; 2], AgentId, Vec3)>,
    /// Where each slot begins in that, and where the last one ends. There is a power of two of them.
    slots: Vec<u32>,
    /// The same as they came.
    came: Vec<([i32; 2], AgentId, Vec3)>,
}

impl Squares {
    pub fn new(who: &[AgentId], wide: f32, at: impl Fn(AgentId) -> Vec3 + Sync) -> Self {
        let mut out = Self::default();
        out.fill(who, wide, at);
        out
    }

    /// Takes in these instead of those that were there.
    pub fn fill(&mut self, who: &[AgentId], wide: f32, at: impl Fn(AgentId) -> Vec3 + Sync) {
        self.wide = wide.max(0.1);
        let mut came = std::mem::take(&mut self.came);
        each_into(who, &mut came, |id| {
            let at = at(*id);
            (self.square(at), *id, at)
        });
        self.sort_out(came);
    }

    /// The same, but only with those of them who have a place.
    pub fn fill_some(
        &mut self,
        who: &[AgentId],
        wide: f32,
        at: impl Fn(AgentId) -> Option<Vec3> + Sync,
    ) {
        self.wide = wide.max(0.1);
        let came = each_some(who, |id| {
            let at = at(*id)?;
            Some((self.square(at), *id, at))
        });
        self.sort_out(came);
    }

    fn sort_out(&mut self, came: Vec<([i32; 2], AgentId, Vec3)>) {
        self.slots.clear();
        self.slots.resize((came.len() * 2).next_power_of_two() + 1, 0);
        for (square, ..) in &came {
            let slot = self.slot(*square);
            self.slots[slot + 1] += 1;
        }
        for slot in 1..self.slots.len() {
            self.slots[slot] += self.slots[slot - 1];
        }
        self.all.clear();
        self.all.resize(came.len(), ([0; 2], 0, Vec3::ZERO));
        // Each slot is filled from its end, so that the last one of them stands where it begins.
        for own in came.iter().rev() {
            let slot = self.slot(own.0) + 1;
            self.slots[slot] -= 1;
            self.all[self.slots[slot] as usize] = *own;
        }
        self.slots.rotate_left(1);
        let end = self.slots.len() - 1;
        self.slots[end] = came.len() as u32;
        self.came = came;
    }

    /// Squares beside each other have slots beside each other, so that those who are near are so in memory as well. Squares that
    /// are far apart may have the same one.
    fn slot(&self, [x, y]: [i32; 2]) -> usize {
        let count = self.slots.len() - 1;
        let high = 1 << (count.trailing_zeros() / 2);
        (x as usize).wrapping_mul(high).wrapping_add(y as usize & (high - 1)) & (count - 1)
    }

    fn square(&self, at: Vec3) -> [i32; 2] {
        [at.x, at.y].map(|v| whole(v / self.wide))
    }

    /// Those in the squares around, always in the same order. Nobody within `wide` is left out.
    pub fn near(&self, at: Vec3) -> impl Iterator<Item = AgentId> {
        self.near_with_places(at).map(|(id, _)| id)
    }

    /// The same with the places where they are.
    pub fn near_with_places(&self, at: Vec3) -> impl Iterator<Item = (AgentId, Vec3)> {
        let [x, y] = self.square(at);
        let around = (-1..=1).flat_map(move |i| (-1..=1).map(move |j| [i, j]));
        around.flat_map(move |[i, j]| {
            let square = [x.saturating_add(i), y.saturating_add(j)];
            let slot = self.slot(square);
            let own = &self.all[self.slots[slot] as usize..self.slots[slot + 1] as usize];
            own.iter().filter(move |(other, ..)| *other == square).map(|(_, id, at)| (*id, *at))
        })
    }
}

impl Mission {
    /// Goes on by a sixtieth of a second.
    pub fn step(&mut self, ground: &dyn Ground) {
        self.change_speed();
        let seconds = STEP * self.time_speed;
        self.time += f64::from(seconds);
        // Whoever wanted to answer has done so.
        self.asks.forget();
        (self.replays, self.asks.quiet) = (self.follows, self.follows);
        let known = self.lists.numbers.len().min(self.agents.len());
        self.lists.numbers.truncate(known);
        self.lists.numbers.extend(known..self.agents.len());
        let plans = self.think(ground);
        let all = std::mem::take(&mut self.lists.numbers);
        self.move_people(&all, plans, ground, seconds);
        self.lists.numbers = all;
        // From here on nobody goes anywhere before all have struck, ridden and shot.
        self.lists.gathered = 0.0;
        self.find_blows(ground);
        self.find_kicks(ground);
        self.find_lances();
        self.use_things(ground);
        self.ride_down();
        self.fly(ground, seconds);
        self.keep_hardest();
        self.carry_things();
        self.move_things(ground);
        self.let_go();
        (self.replays, self.asks.quiet) = (false, false);
        self.remember();
    }

    /// Lets somebody, with his horse, do once more what his controls say, while time stands still for all others.
    /// Nobody is hit by it, and nothing flies or falls to the ground. So a guest on a server gets from where the
    /// server had him to where he is.
    pub fn replay(&mut self, id: AgentId, ground: &dyn Ground) {
        if !self.agents.there.get(id).copied().unwrap_or(false) {
            return;
        }
        let riding = self.agents.riding[id];
        let mut who: Vec<AgentId> =
            [Some(id), riding.horse, riding.rider].into_iter().flatten().collect();
        who.sort_unstable();
        // Somebody may have come or gone since the last step, in which everybody had his turn.
        let agents = &self.agents;
        self.lists.alive = among(agents.len(), |id| agents.there[id] && agents.is_alive(id));
        (self.replays, self.asks.quiet) = (true, true);
        let plans = self.plans_of(&who);
        self.move_people(&who, plans, ground, STEP * self.time_speed);
        (self.replays, self.asks.quiet) = (false, false);
    }

    fn move_people(&mut self, who: &[AgentId], plans: Plans, ground: &dyn Ground, seconds: f32) {
        let Plans { floats, handles, fights, gets_off } = plans;
        self.go(who, floats, ground, seconds);
        self.make_room(who, ground);
        // Whoever has taken or put away something may do more with his hands than he has planned.
        self.handle(&handles, ground);
        let fights = with(fights, &handles, |id| self.changes_hands(id, &self.agents.controls[id]));
        self.fight(&fights, seconds);
        let legs = with(gets_off, &handles, |id| self.gets_off(id));
        self.act(who, seconds);
        self.dismount(&legs, ground);
        self.twist(who, seconds);
        self.note_loading(who);
    }

    /// What these do in the present step that not everybody does.
    pub(crate) fn plans_of(&self, who: &[AgentId]) -> Plans {
        let some = each_some(who, |id| {
            let plan = self.plan(*id, &self.agents.controls[*id]);
            plan.contains(&true).then_some((*id, plan))
        });
        let mut plans = Plans::default();
        some.into_iter().for_each(|(id, plan)| plans.add(id, plan));
        plans
    }

    /// Whether somebody who wants to do this is in the air or leaps, has something to handle, does something new with his
    /// hands, and is getting off his horse.
    pub(crate) fn plan(&self, id: AgentId, control: &Control) -> [bool; 4] {
        [
            self.agents.bodies[id].lifts.is_some() || control.jumps || control.kicks,
            self.handles(id),
            self.changes_hands(id, control),
            self.gets_off(id),
        ]
    }

    /// Everybody who walks by himself: people on foot, and horses with a rider or without.
    fn goes_by_himself(&self, id: AgentId) -> bool {
        let agents = &self.agents;
        agents.there[id]
            && agents.lives[id].status == Status::Alive
            && agents.riding[id].horse.is_none()
            && !agents.bodies[id].fixed
    }

    fn go(&mut self, who: &[AgentId], mut floats: Vec<AgentId>, ground: &dyn Ground, seconds: f32) {
        // Few leap or are in the air, and they do so one after the other.
        floats.retain(|&id| {
            if self.agents.bodies[id].lifts.is_none() && self.goes_by_himself(id) {
                self.leap(id);
            }
            self.agents.there[id] && self.agents.bodies[id].lifts.is_some()
        });
        for (id, falls) in floats.iter().zip(self.falls(&floats, ground, seconds)) {
            self.float(*id, falls);
        }
        floats.sort_unstable();
        let mut lists = std::mem::take(&mut self.lists);
        // Whoever has stood in the same place before stays there, as long as nothing has changed.
        let radius = self.walking.radius;
        let changes = ground.changes().map(|changes| (changes, radius));
        if changes.is_none() || lists.rested != changes {
            lists.rests.clear();
            lists.rested = changes;
        }
        let (gaits, rests) = (&mut lists.gaits, &mut lists.rests);
        rests.resize(self.agents.len(), None);
        gaits.resize(who.len(), Gait::Stands);
        // Each core makes a list of those who walk. Behind one another, they are all of them.
        let some = who.par_chunks(SOME).zip(gaits.par_chunks_mut(SOME)).map(|(who, gaits)| {
            let mut walks = vec![];
            for (&id, gait) in who.iter().zip(gaits) {
                *gait = match floats.binary_search(&id) {
                    Ok(_) => Gait::Floats,
                    _ if self.goes_by_himself(id) => self.gait(id, seconds * self.agents.pace(id)),
                    _ => Gait::Stands,
                };
                let Gait::Walks { foot, way, to, .. } = gait else { continue };
                if *way != Vec2::ZERO || rests[id] != Some(*foot) {
                    *to = Some(walks.len());
                    walks.push(Walk { foot: *foot, radius, way: way.extend(0.0) });
                }
            }
            walks
        });
        let some: Vec<Vec<Walk>> = some.collect();
        let begins = some.iter().scan(0, |all, own| Some(std::mem::replace(all, *all + own.len())));
        let begins: Vec<usize> = begins.collect();
        let tos = ground.walk_all(&some.concat());
        if self.asks.has(Rule::Speed) {
            for (id, gait) in who.iter().zip(&*gaits) {
                let Gait::Walks { usual, .. } = gait else { continue };
                self.asks.ask(Rule::Speed, || vec![*id as f64, (*usual).into()]);
            }
        }
        let gaits = &*gaits;
        let gets_to = |n: usize, to: usize| tos[begins[n / SOME] + to];
        for_who(who, &mut self.agents.bodies, |n, _, body| match gaits[n] {
            Gait::Floats => (),
            Gait::Stands => body.speed = Vec3::ZERO,
            Gait::Walks { seconds, now, yaw, look, to, foot, .. } => {
                (body.yaw, body.look) = (yaw, look);
                let to = to.map_or(foot, |to| gets_to(n, to));
                body.speed = now.extend((to.z - body.at.z) / seconds.max(1e-6));
                body.at = to;
            }
        });
        for_who(who, &mut self.agents.doing, |n, _, doing| {
            let Gait::Walks { seconds, now, turned, .. } = gaits[n] else { return };
            doing.goes_for = if now.length() > 0.1 { doing.goes_for + seconds } else { 0.0 };
            doing.turns = turned / seconds.max(1e-6);
        });
        for_who(who, rests, |n, _, rests| {
            if let Gait::Walks { foot, way: Vec2::ZERO, to: Some(to), .. } = gaits[n] {
                *rests = (gets_to(n, to) == foot).then_some(foot);
            }
        });
        self.lists = lists;
    }

    /// How somebody goes on in this time who walks by himself.
    fn gait(&self, id: AgentId, seconds: f32) -> Gait {
        let body = &self.agents.bodies[id];
        // A horse does what its rider wants, and stands still while he gets on or off.
        let rider = self.agents.riding[id].rider;
        let mut control = self.agents.controls[rider.unwrap_or(id)];
        if self.is_rearing(id) || rider.is_some_and(|rider| self.is_mounting(rider)) {
            (control.go, control.heading) = (Vec2::ZERO, Some(body.yaw));
        }
        let is_horse = self.agents.kinds[id] == Kind::Horse;
        if self.is_kicking(id) {
            control.go = Vec2::ZERO;
        }
        if rider.is_none() && is_horse {
            control = Control { heading: Some(body.yaw), ..Control::default() };
        }
        // Kilometres an hour.
        let limit = self.agents.minds[rider.unwrap_or(id)].speed_limit;
        let limit = limit.map_or(f32::MAX, |limit| limit / 3.6);
        let asks = self.asks.has(Rule::Speed);
        let usual = match is_horse {
            true => self.gallop(id),
            // It plays no part for whoever stands still.
            false if control.go == Vec2::ZERO && !asks => 0.0,
            false => (self.rules.laws.speed.run)(self, id),
        };
        let told = self.agents.told[id].speed.filter(|_| asks);
        let full = told.unwrap_or(usual);
        let reins = is_horse.then(|| self.rein(id, &control, full, seconds));
        let wanted = match control.go.try_normalize() {
            _ if let Some((ahead, ..)) = reins => Vec2::Y * ahead.min(limit),
            Some(way) => way * (full * control.go.length().min(1.0)).min(limit).max(0.0),
            None => Vec2::ZERO,
        };
        let walking = &self.walking;
        let own = self.agents.extras(id);
        let pushed = self.time < self.agents.doing[id].balance;
        let slides = pushed || own.is_some_and(|own| self.time < own.slides);
        let most = own.and_then(|own| own.turns).unwrap_or(walking.turns) * seconds;
        let turned = match reins {
            Some((_, turned, _)) => turned,
            // Whoever has lost his balance cannot turn.
            None if pushed => 0.0,
            None => wrap(control.look.x - body.yaw).clamp(-most, most),
        };
        let yaw = wrap(body.yaw + turned);
        let now = body.speed.xy();
        // Whoever has been pushed goes on as he does.
        let wanted = if slides { now } else { wanted };
        let (now, wanted) = match pushed {
            true => (now * (1.0 - SLIDES * seconds), now * (1.0 - SLIDES * seconds)),
            false => (now, wanted),
        };
        let gains = wanted.length_squared() > now.length_squared();
        let change = if gains { walking.gains } else { walking.loses } * seconds;
        let change = reins.map_or(change, |(.., change)| change);
        let now = towards(now, wanted, change);
        let way = Vec2::from_angle(yaw).rotate(now) * seconds;
        let foot = body.at;
        Gait::Walks { seconds, now, turned, yaw, look: control.look, foot, way, usual, to: None }
    }

    /// Those who do something behind their movements in this step.
    pub(crate) fn who_does(&self, what: impl Fn(&Does) -> bool) -> Vec<AgentId> {
        let all = self.lists.does.iter().enumerate();
        all.filter(|(_, does)| what(does)).map(|(id, _)| id).collect()
    }

    /// The squares of all who are alive, at least so wide. They are found out once for all that is done to people where they
    /// stand now.
    pub(crate) fn gather(&mut self, wide: f32) -> Squares {
        let mut squares = std::mem::take(&mut self.lists.people);
        if self.lists.gathered < wide {
            squares.fill(&self.lists.alive, wide, |id| self.agents.at(id));
            self.lists.gathered = wide;
        }
        squares
    }

    /// Nobody is in the place of somebody else. Both of two who are too close make room, each by half.
    fn make_room(&mut self, who: &[AgentId], ground: &dyn Ground) {
        let wide = 2.0 * self.walking.radius.max(self.horses.radius);
        if wide <= 0.0 {
            return;
        }
        let counts = |id: AgentId| {
            self.agents.there[id]
                && self.agents.lives[id].status == Status::Alive
                && self.agents.riding[id].horse.is_none()
        };
        let mut lists = std::mem::take(&mut self.lists);
        let squares = &mut lists.squares;
        let bodies = &self.agents.bodies;
        squares.fill_some(&lists.alive, wide, |id| counts(id).then(|| bodies[id].at));
        // Nobody has more room than that, unless a script gives it to him.
        let widest = if self.agents.extras.is_empty() { wide } else { f32::INFINITY };
        let moved = each_some(who, |&id| {
            if !counts(id) || bodies[id].fixed || bodies[id].lifts.is_some() {
                return None;
            }
            let at = bodies[id].at;
            let mut away = Vec2::ZERO;
            for (other, theirs) in squares.near_with_places(at) {
                let apart = at - theirs;
                if other == id || apart.xy().length() >= widest || apart.z.abs() > 1.8 {
                    continue;
                }
                // A horse at a gallop pushes nobody aside, see [`Mission::ride_down`].
                let on_foot = |id: AgentId| self.agents.kinds[id] == Kind::Human;
                let runs = |id: AgentId| self.runs_down(id);
                if on_foot(id) && runs(other) || on_foot(other) && runs(id) {
                    continue;
                }
                let left = self.radius(id) + self.radius(other) - apart.xy().length();
                if left <= 0.0 {
                    continue;
                }
                // Two in the very same place go apart along X.
                let aside = if id < other { Vec2::NEG_X } else { Vec2::X };
                let share = if bodies[other].fixed { 1.0 } else { 0.5 };
                away += apart.xy().try_normalize().unwrap_or(aside) * left * share;
            }
            (away != Vec2::ZERO).then_some((id, away.clamp_length_max(wide * 0.5)))
        });
        let radius = self.walking.radius;
        let walk = |(id, away): &(AgentId, Vec2)| Walk {
            foot: self.agents.bodies[*id].at,
            radius,
            way: away.extend(0.0),
        };
        let walks: Vec<Walk> = moved.iter().map(walk).collect();
        for ((id, _), to) in moved.iter().zip(ground.walk_all(&walks)) {
            self.agents.bodies[*id].at = to;
        }
        self.lists = lists;
        // Whoever rides is where his horse is.
        for &id in who {
            if let Some(horse) = self.agents.riding[id].horse {
                let carries = self.agents.bodies[horse];
                let body = &mut self.agents.bodies[id];
                (body.at, body.yaw, body.speed) = (carries.at, carries.yaw, carries.speed);
                body.look = self.agents.controls[id].look;
            }
        }
    }

    /// Chooses what the legs do, and lets both channels go on.
    fn act(&mut self, who: &[AgentId], seconds: f32) {
        let (rules, walking, replays) = (self.rules.clone(), self.walking, self.replays);
        let fast = self.horses.runs_down;
        let Rulebook { actions, items, moves, .. } = &*rules;
        let mut riders = those(who, |id| self.agents.riding[id].horse.is_some());
        riders.sort_unstable();
        let couches = each(&riders, |id| self.couches(*id));
        let agents = &mut self.agents;
        let Agents { there, bodies, controls, riding, kinds, lives, gear, origins, .. } = agents;
        let act = |id: AgentId, doing: &mut Doing| {
            if !there[id] {
                doing.happens = Default::default();
                return;
            }
            let (body, control) = (&bodies[id], &controls[id]);
            let (kind, alive) = (kinds[id], lives[id].status == Status::Alive);
            let stance = moves::stance(items, &gear[id], doing);
            let choice = origins[id].dna;
            let fast = body.speed.xy().length();
            let runs = !control.walks && body.speed.y > -0.1;
            let rounds = match runs {
                _ if kind == Kind::Horse => ride::rounds(&body.speed),
                true => walking.run_rounds + walking.run_rounds_by_speed * fast,
                false => fast / walking.stride,
            };
            if fast > 0.1 {
                let way = if body.speed.y < -0.1 { -1.0 } else { 1.0 };
                doing.paces.walk = (doing.paces.walk + way * rounds * seconds).rem_euclid(1.0);
            }
            doing.paces.stand = (doing.paces.stand + seconds / 3.0).fract();
            if alive {
                let going = Going {
                    right: body.speed.x,
                    ahead: body.speed.y,
                    runs,
                    goes: doing.goes,
                    turns: doing.turns,
                };
                doing.goes = going.is_on_way();
                let own = match (kind, riding[id].horse) {
                    (Kind::Human, None) if !doing.goes => {
                        doing.stands.or_else(|| moves.legs(stance, &going))
                    }
                    (Kind::Human, None) => {
                        let ahead = body.speed.y > 0.1 && body.speed.x.abs() < 0.1;
                        let given = doing.walks.filter(|_| ahead);
                        given.or_else(|| moves.legs(stance, &going))
                    }
                    (Kind::Human, Some(_)) => {
                        let couches = riders.binary_search(&id).ok().and_then(|n| couches[n]);
                        couches.or_else(|| moves.rider(ride::pace(&body.speed)))
                    }
                    (Kind::Horse, _) => moves.horse(ride::pace(&body.speed)),
                };
                let start = Start { choice, blend: walking.blend, ..Start::default() };
                if let Some(own) = own.filter(|_| body.lifts.is_none()) {
                    doing.channels[0].start(actions, own, &start);
                }
            }
            let paces: Paces = doing.paces;
            let own = agents.extras.get(&id);
            let seconds = seconds * own.map_or(1.0, |own| own.time * own.acts);
            for (channel, last) in doing.channels.iter_mut().zip(&mut doing.happens) {
                if let Some(own) = own.filter(|own| !own.personal.is_empty()) {
                    extras::personal(own, channel, actions, choice);
                }
                let happens = match channel.action() {
                    Some(_) => channel.advance(actions, &paces, seconds),
                    None => Default::default(),
                };
                // Steps that are gone through once more have been heard already.
                if !replays {
                    *last = happens;
                }
            }
        };
        if who.len() == agents.doing.len() {
            let does = &mut self.lists.does;
            does.resize(who.len(), Does::default());
            let all = agents.doing.par_iter_mut().zip(does).enumerate().with_min_len(SHARE);
            all.for_each(|(id, (doing, does))| {
                act(id, doing);
                *does = Does {
                    strikes: doing.attack == Attack::Releasing && !doing.has_hit,
                    kicks: rules.leaps.is_kick(doing.channels[0].action()) && !doing.has_kicked,
                    uses: controls[id].uses || doing.uses.is_some(),
                    gallops: kinds[id] == Kind::Horse && bodies[id].speed.y >= fast,
                };
            });
        } else {
            who.iter().for_each(|id| act(*id, &mut agents.doing[*id]));
        }
        // Riders move in step with their horses.
        for &id in &riders {
            let Some(horse) = self.agents.riding[id].horse else { continue };
            let round = self.agents.doing[horse].channels[0].progress;
            let legs = &mut self.agents.doing[id].channels[0];
            let running = legs.running(actions);
            if running.is_some_and(|(action, _)| action.flags.has(Flags::SYNCH_WITH_HORSE)) {
                legs.progress = round;
            }
        }
        self.lists.riders = riders;
    }
}

/// Those who do in a step what not everybody does: who are in the air or leap, who have something to handle, who do something
/// new with their hands, and who are getting off their horses.
#[derive(Debug, Default)]
pub(crate) struct Plans {
    pub floats: Vec<AgentId>,
    pub handles: Vec<AgentId>,
    pub fights: Vec<AgentId>,
    pub gets_off: Vec<AgentId>,
}

impl Plans {
    fn all(&mut self) -> [&mut Vec<AgentId>; 4] {
        [&mut self.floats, &mut self.handles, &mut self.fights, &mut self.gets_off]
    }

    pub fn add(&mut self, id: AgentId, plan: [bool; 4]) {
        let all = self.all().into_iter().zip(plan).filter(|(_, is)| *is);
        all.for_each(|(all, _)| all.push(id));
    }

    /// Takes in what is known now of some of them, in place of what was known before, and keeps all in order.
    pub fn change(&mut self, who: &[AgentId], mut others: Plans) {
        for (own, others) in self.all().into_iter().zip(others.all()) {
            own.retain(|id| who.binary_search(id).is_err());
            own.append(others);
            own.sort_unstable();
        }
    }
}

/// What somebody does behind his movements, as far as others have to do with it.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Does {
    /// His weapon is on its way and has hit nobody, or so is his foot.
    pub strikes: bool,
    pub kicks: bool,
    /// He uses something or wants to.
    pub uses: bool,
    /// It is a horse that nobody stops.
    pub gallops: bool,
}

/// What becomes of somebody in a step who may walk.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Gait {
    /// He is in the air, and has gone on already.
    Floats,
    /// He does not walk by himself.
    Stands,
    Walks {
        seconds: f32,
        /// How fast he goes to his right and ahead, how far he turns, and where he looks then.
        now: Vec2,
        turned: f32,
        yaw: f32,
        look: Vec2,
        /// Where he stands, and metres along the ground from there.
        foot: Vec3,
        way: Vec2,
        /// How fast he could go by the usual rule.
        usual: f32,
        /// The place of his way in the list of those around him. Nothing if he stays where he is.
        to: Option<usize>,
    },
}

/// Tells how many metres a second somebody can go the way that he wants to go.
pub type SpeedLaw = dyn Fn(&Mission, AgentId) -> f32 + Send + Sync;

/// Tells what a strike of somebody does without armor, and how it hurts.
pub type DamageLaw = dyn Fn(&Mission, &Swing) -> (f32, Hurts) + Send + Sync;

/// Tells what a shot of somebody does without armor, and how it hurts.
pub type ShotLaw = dyn Fn(&Mission, &Flight) -> (f32, Hurts) + Send + Sync;

/// Tells what a horse does to somebody without armor whom it runs into.
pub type ChargeLaw = dyn Fn(&Mission, AgentId, AgentId) -> f32 + Send + Sync;

/// Rules that a game may put its own in the place of.
#[derive(Clone, Debug, PartialEq)]
pub struct Laws {
    pub speed: Law<SpeedLaw>,
    pub damage: Law<DamageLaw>,
    pub shot: Law<ShotLaw>,
    pub charge: Law<ChargeLaw>,
}

impl Default for Laws {
    fn default() -> Self {
        let usual = "native";
        Self {
            speed: Law::new(usual, std::sync::Arc::new(speed)),
            damage: Law::new(usual, std::sync::Arc::new(fight::hardness)),
            shot: Law::new(usual, std::sync::Arc::new(shoot::hardness)),
            charge: Law::new(usual, std::sync::Arc::new(ride::charge)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn those_near_a_place_are_found_in_the_order_in_which_they_came() {
        let place = |id: AgentId| Vec3::new((id % 20) as f32, (id / 20) as f32, 0.0);
        let mut squares = Squares::default();
        let many: Vec<AgentId> = (0..400).collect();
        squares.fill(&many, 2.0, place);
        let at = place(210) + Vec3::splat(0.5);
        let near: Vec<(AgentId, Vec3)> = squares.near_with_places(at).collect();
        assert!(near.iter().all(|(id, own)| *own == place(*id)));
        let within = many.iter().filter(|id| place(**id).xy().distance(at.xy()) < 2.0);
        assert!(within.clone().count() > 8);
        assert!(within.into_iter().all(|id| near.iter().any(|(own, _)| own == id)));
        // Four in each square, one after the other.
        assert!(near.chunks(4).all(|four| four.is_sorted_by_key(|(id, _)| *id)));
        // Only these are there then.
        squares.fill(&[210, 7], 2.0, place);
        assert_eq!(squares.near(at).collect::<Vec<_>>(), [210]);
    }

    #[test]
    fn whole_numbers_are_below_what_they_come_from() {
        let all = [0.0, 0.5, 1.0, 7.9, -0.0, -0.1, -1.0, -1.5, 1e-30, -1e-30, 3e9, -3e9];
        assert_eq!(all.map(whole), all.map(|v: f32| v.floor() as i32));
    }

    #[test]
    fn lists_of_people_stay_in_order_whatever_changes_in_them() {
        let many = among(1000, |id| id % 3 == 0);
        assert_eq!(many, (0..1000).step_by(3).collect::<Vec<_>>());
        assert_eq!(those(&many, |id| id > 990), [993, 996, 999]);
        // 5 comes to them, 6 is not one of them any more, and 9 stays.
        assert_eq!(with(vec![3, 6, 9], &[9, 6, 5], |id| id != 6), [3, 5, 9]);
    }
}
