//! What a mission does by itself in a sixtieth of a second: everybody turns, walks and is in nobody else's
//! place, and his body does what belongs to that.
//!
//! In each part, everybody only reads what the others were before and only writes what is his own, so it
//! plays no part who comes first.

use crate::{
    AgentId, Attack, CONFIG, Carry, Flags, Flight, Hurts, Kind, Mission, Paces, Rulebook, Start,
    Status, Swing, ThingId, Way,
    agents::{Agents, Doing},
    extras, fight, horses,
    law::Law,
    moves::{self, Going},
    ride, shoot,
    walking::{self, Gait},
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

/// Somebody who goes on for a moment, or a horse.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walk {
    pub foot: Vec3,
    /// Metres along the map, and up or down as well for whoever is in the air.
    pub way: Vec3,
    /// How large he is, compared with others.
    pub size: f32,
    /// Where a horse points: radians to the left of Y. It is as long as it is.
    pub points: Option<f32>,
    /// How fast he goes, in metres a second, and for how long.
    pub speed: f32,
    pub seconds: f32,
    pub floats: bool,
    /// How high the water stands, for somebody who rather stays where he is than go down a cliff or too deep into it.
    pub shuns: Option<f32>,
}

impl Walk {
    /// A person of the usual size who goes there at once.
    pub fn person(foot: Vec3, way: Vec3) -> Self {
        let (speed, seconds) = (0.0, 1.0);
        Self { foot, way, size: 1.0, points: None, speed, seconds, floats: false, shuns: None }
    }
}

/// Where somebody has got to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Footing {
    pub at: Vec3,
    /// The ground under his feet. Nothing in the air.
    pub under: Option<Under>,
    /// He has left the ground, and it is far below.
    pub is_deep: bool,
}

/// What somebody stands on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Under {
    /// Upwards.
    pub normal: Vec3,
    /// The thing of the mission that it belongs to, or whether it is the bare ground.
    pub thing: Option<ThingId>,
    pub is_terrain: bool,
}

impl Footing {
    /// On level ground that belongs to nothing.
    pub fn level(at: Vec3) -> Self {
        let under = Under { normal: Vec3::Z, thing: None, is_terrain: false };
        Self { at, under: Some(under), is_deep: false }
    }

    pub fn in_the_air(at: Vec3) -> Self {
        Self { at, under: None, is_deep: false }
    }
}

/// The ground and the walls of a scene.
pub trait Ground {
    /// Moves somebody along his way, up steps and along walls.
    fn walk(&self, walk: &Walk) -> Footing;

    /// The same for many, none of whom is in the way of another.
    fn walk_all(&self, walks: &[Walk]) -> Vec<Footing> {
        walks.iter().map(|walk| self.walk(walk)).collect()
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

    fn walk(&self, walk: &Walk) -> Footing {
        let to = walk.foot + walk.way;
        match walk.floats && to.z > 0.0 {
            true => Footing::in_the_air(to),
            false => Footing::level(to.with_z(0.0)),
        }
    }

    fn touches(&self, from: Vec3, to: Vec3) -> Option<Touch> {
        let at = from.lerp(to, from.z / (from.z - to.z));
        (to.z < 0.0 && from.z >= 0.0).then_some(Touch { at, normal: Vec3::Z, thing: None })
    }

    fn terrain(&self, _: Vec2) -> Option<f32> {
        Some(0.0)
    }
}

const INI: &str = "module.ini";

pub static WALKING: [Parameter; 10] = [
    Parameter::number(
        "agent.dropped",
        180.0,
        [1.0, 86400.0],
        Origin::File(INI, "mission_object_prune_time"),
        || {
            say!(
                "Seconds for which a weapon stays on the ground that somebody has dropped.",
                "丢下的武器在地上留多少秒。"
            )
        },
    ),
    Parameter::number("agent.jumps", 4.5, [0.0, 100.0], Origin::Program, || {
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
    Parameter::number("agent.radius", 0.37, [0.0, 10.0], Origin::Program, || {
        say!(
            "Metres around his middle that belong to him. Others stay outside.",
            "身体中间往外多少米是他占的地方，别人进不来。"
        )
    }),
    Parameter::number(
        "agent.runs_by_skills",
        0.0,
        [0.0, 1.0],
        Origin::File(INI, "can_run_faster_with_skills"),
        || {
            say!(
                "With 1, agility and athletics make people on foot faster than usual, and what they carry slower.",
                "写 1 时，敏捷和跑动让步行的人快得更多，负重也让他们慢得更多。"
            )
        },
    ),
    Parameter::number(
        "agent.loads_on_the_way",
        0.0,
        [0.0, 1.0],
        Origin::File(INI, "can_reload_while_moving"),
        || {
            say!(
                "With 1, whoever aims or loads a crossbow or a firearm goes on meanwhile, but slowly.",
                "写 1 时，瞄准或装填弩和枪时还能走，只是慢。"
            )
        },
    ),
    Parameter::number(
        "agent.falls",
        1.0,
        [0.0, 1000.0],
        Origin::File(INI, "fall_damage_multiplier"),
        || say!("The damage of a fall, as a factor.", "坠落的伤害乘多少。"),
    ),
    Parameter::number(
        "agent.turns_less_online",
        0.0,
        [0.0, 1.0],
        Origin::File(INI, "restrict_attacks_more_in_multiplayer"),
        || {
            say!(
                "With 1, whoever thrusts or strikes from above in multiplayer turns by 11 radians a second at most, and not by 16.",
                "写 1 时，联机中直刺和从上打的人每秒最多转 11 弧度，不是 16。"
            )
        },
    ),
];

/// [`WALKING`] at present.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walking {
    pub jumps: f32,
    pub jumps_again: f32,
    pub switches_again: f32,
    pub dropped_by_all: f32,
    pub dropped: f32,
    pub radius: f32,
    pub runs_by_skills: bool,
    pub loads_on_the_way: bool,
    pub falls: f32,
    pub turns_less_online: bool,
    pub blend: f32,
}

impl Walking {
    pub fn of(parameters: &Parameters) -> Self {
        let number = |name| parameters.value(name) as f32;
        let is_on = |name| parameters.is_on(name);
        Self {
            jumps: number("agent.jumps"),
            jumps_again: number("agent.jumps_again"),
            switches_again: number("agent.switches_again"),
            dropped_by_all: number("agent.dropped_by_all"),
            dropped: number("agent.dropped"),
            radius: number("agent.radius"),
            runs_by_skills: is_on("agent.runs_by_skills"),
            loads_on_the_way: is_on("agent.loads_on_the_way"),
            falls: number("agent.falls"),
            turns_less_online: is_on("agent.turns_less_online"),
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

/// Metres a second that somebody can go the way that he wants to go: the usual rule for [`crate::Laws`].
pub(crate) fn speed(mission: &Mission, id: AgentId) -> f32 {
    match mission.agents.kinds[id] {
        Kind::Human => mission.speed_on_foot(id),
        Kind::Horse => mission.speed_of_horse(id),
    }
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

    /// The same for a distance that may be larger than the squares are.
    pub fn within(&self, at: Vec3, far: f32) -> impl Iterator<Item = (AgentId, Vec3)> {
        self.around(at, (far / self.wide).ceil() as i32)
    }

    /// The same with the places where they are.
    pub fn near_with_places(&self, at: Vec3) -> impl Iterator<Item = (AgentId, Vec3)> {
        self.around(at, 1)
    }

    fn around(&self, at: Vec3, far: i32) -> impl Iterator<Item = (AgentId, Vec3)> {
        let [x, y] = self.square(at);
        let around = (-far..=far).flat_map(move |i| (-far..=far).map(move |j| [i, j]));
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
        let (plans, blows) = (self.plans_of(&who), self.blows.len());
        self.move_people(&who, plans, ground, STEP * self.time_speed);
        self.blows.truncate(blows);
        (self.replays, self.asks.quiet) = (false, false);
    }

    fn move_people(&mut self, who: &[AgentId], plans: Plans, ground: &dyn Ground, seconds: f32) {
        let Plans { leaps, handles, fights } = plans;
        self.go(who, &leaps, ground, seconds);
        // Whoever has taken or put away something may do more with his hands than he has planned.
        self.handle(&handles, ground);
        let fights = with(fights, &handles, |id| self.changes_hands(id, &self.agents.controls[id]));
        self.fight(&fights, seconds);
        self.act(who, seconds);
        let riders = std::mem::take(&mut self.lists.riders);
        self.twist(&riders, seconds);
        self.lists.riders = riders;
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

    /// Whether somebody who wants to do this leaps, has something to handle, and does something new with his hands.
    pub(crate) fn plan(&self, id: AgentId, control: &Control) -> [bool; 3] {
        [control.jumps || control.kicks, self.handles(id), self.changes_hands(id, control)]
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

    /// Chooses what the legs do, and lets both channels go on.
    fn act(&mut self, who: &[AgentId], seconds: f32) {
        let (rules, walking, replays) = (self.rules.clone(), self.walking, self.replays);
        let Rulebook { actions, items, moves, .. } = &*rules;
        let mut riders = those(who, |id| self.agents.riding[id].horse.is_some());
        riders.sort_unstable();
        let couches = each(&riders, |id| self.couches(*id));
        let agents = &mut self.agents;
        let Agents {
            there,
            bodies,
            controls,
            riding,
            kinds,
            lives,
            gear,
            origins,
            able,
            strides,
            ..
        } = agents;
        let sizes = |horse: AgentId| {
            let kind = gear[horse].items[8].and_then(|item| item.of(items));
            kind.map(|kind| kind.length)
                .filter(|size| *size > 0)
                .map_or(1.0, |size| size as f32 / 100.0)
        };
        let act = |id: AgentId, doing: &mut Doing| {
            if !there[id] {
                doing.happens = Default::default();
                return;
            }
            let (body, own) = (&bodies[id], &strides[id]);
            let (kind, alive) = (kinds[id], lives[id].status == Status::Alive);
            let choice = origins[id].dna;
            let (fast, back) = (body.speed.xy().length(), body.speed.y < -0.1);
            let size = body.scale * if kind == Kind::Horse { sizes(id) } else { 1.0 };
            let rounds = match kind {
                Kind::Horse => horses::rounds(own.pace, body.speed.y, size),
                Kind::Human => {
                    let athletics = able[id].athletics.max(0);
                    walking::rounds(own.gait, fast, back, size, athletics)
                }
            };
            if rounds > 0.0 {
                let way = if back { -1.0 } else { 1.0 };
                doing.paces.walk = (doing.paces.walk + way * rounds * seconds).rem_euclid(1.0);
            }
            doing.paces.stand = (doing.paces.stand + seconds / 3.0).fract();
            if alive {
                let stance = moves::stance(items, &gear[id], doing);
                let going = Going {
                    right: body.speed.x,
                    ahead: body.speed.y,
                    gait: own.gait,
                    turns: own.turns,
                };
                let legs = match (kind, riding[id].horse) {
                    (Kind::Human, None) if own.gait == Gait::Stands => {
                        doing.stands.or_else(|| moves.legs(stance, &going))
                    }
                    (Kind::Human, None) => {
                        let ahead = body.speed.y > 0.1 && body.speed.x.abs() < 0.1;
                        let given = doing.walks.filter(|_| ahead);
                        given.or_else(|| moves.legs(stance, &going))
                    }
                    (Kind::Human, Some(horse)) => moves.rider(strides[horse].pace),
                    (Kind::Horse, _) => moves.horse(own.pace, own.turns),
                };
                let start = Start { choice, blend: walking.blend, ..Start::default() };
                if let Some(legs) = legs.filter(|_| body.lifts.is_none()) {
                    doing.channels[0].start(actions, legs, &start);
                }
                // A lance under his arm takes what he does not need for anything else.
                if let Some(lance) = riders.binary_search(&id).ok().and_then(|n| couches[n]) {
                    doing.channels[1].start(actions, lance, &start);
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

/// Those who do in a step what not everybody does: who leap, who have something to handle, and who do something
/// new with their hands.
#[derive(Debug, Default)]
pub(crate) struct Plans {
    pub leaps: Vec<AgentId>,
    pub handles: Vec<AgentId>,
    pub fights: Vec<AgentId>,
}

impl Plans {
    fn all(&mut self) -> [&mut Vec<AgentId>; 3] {
        [&mut self.leaps, &mut self.handles, &mut self.fights]
    }

    pub fn add(&mut self, id: AgentId, plan: [bool; 3]) {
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
