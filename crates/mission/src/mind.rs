//! What people do by themselves: whom they go for, where they stand, when they strike and parry.
//!
//! As in the original, everybody has clocks for what he does at all, for where he goes, and for his hands.
//! What he does at all is one of the `aisb_` in `header_mission_templates.py`. How long the clocks take, and by
//! which rules he strikes and parries, is not known. All of that is a parameter.

use crate::{
    Act, AgentId, Attack, Carry, Control, DIVISIONS, Frame, Ground, Handled, ItemType, Kind,
    Mission, Orders, Rule, Status, TEAMS, WEAPON_SLOTS, Way, horses, itp,
    mount::GETS_ON,
    ride, rules,
    shoot::{LANES, flat},
    step::{Plans, SOME, among, each, each_hard, whole, with},
    walking,
};
use glam::{Affine3A, Quat, Vec2, Vec3, Vec3Swizzles};
use openwarband_table::{Origin, Parameter, Parameters, say};
use rayon::prelude::*;
use std::{
    collections::{BTreeMap, HashMap},
    hash::{BuildHasher, Hasher},
};

/// `aisb_`: what somebody does at all.
pub mod behavior {
    pub const HOLD: i32 = 0;
    pub const GO_TO_POS: i32 = 1;
    pub const MELEE: i32 = 4;
    pub const RANGED: i32 = 5;
    pub const RANGED_HORSEBACK: i32 = 6;
    pub const CHARGE_HORSEBACK: i32 = 7;
    /// He rides away from his enemy and turns around for another charge.
    pub const RIDE_ON: i32 = 8;
    /// Nothing has alarmed him yet.
    pub const IDLE: i32 = 11;
    pub const NO_ENEMIES: i32 = 12;
}

/// `mordr_` that say where to go.
pub(crate) mod mordr {
    pub const HOLD: i32 = 0;
    pub const FOLLOW: i32 = 1;
    pub const CHARGE: i32 = 2;
    pub const RETREAT: i32 = 14;
}

pub static THINKING: [Parameter; 15] = [
    Parameter::number("ai.mounts", 20.0, [0.0, 1000.0], Origin::Unknown, || {
        say!(
            "Metres from which somebody goes to a horse without a rider when he is told to ride.",
            "听到上马的命令时，多少米以内没人骑的马他会过去骑。"
        )
    }),
    Parameter::number("ai.thinks", 0.5, [0.02, 60.0], Origin::Unknown, || {
        say!(
            "Seconds until somebody looks again for whom to fight and what to do.",
            "隔多少秒重新想一次打谁、做什么。"
        )
    }),
    Parameter::number("ai.moves", 0.2, [0.0, 60.0], Origin::Unknown, || {
        say!("Seconds until he decides again where to go.", "隔多少秒重新决定往哪里走。")
    }),
    Parameter::number("ai.guards", 6.0, [0.0, 1000.0], Origin::Unknown, || {
        say!(
            "Metres within which he goes for an enemy though he is told to hold a place.",
            "奉命守在一处时，敌人进到多少米以内他会上去打。"
        )
    }),
    Parameter::number("ai.holds", 0.18, [0.0, 60.0], Origin::Measured, || {
        say!(
            "Seconds at most that he holds a strike that is ready before he releases it.",
            "武器举好以后，最多再等多少秒挥出去。"
        )
    }),
    Parameter::number("ai.rests", 1.36, [0.0, 60.0], Origin::Measured, || {
        say!(
            "Seconds at most from the end of a strike until he readies the next one.",
            "一次出手收完以后，最多隔多少秒再举起武器。"
        )
    }),
    Parameter::number("ai.parries", 0.5, [0.0, 1.0], Origin::Unknown, || {
        say!(
            "How likely he is to parry a strike that he sees coming.",
            "看见对方出手时，有几成机会去挡。"
        )
    }),
    Parameter::number("ai.apart", 1.0, [0.1, 100.0], Origin::Unknown, || {
        say!(
            "Metres between two people of a division that holds a place.",
            "列队时两个人相隔多少米。"
        )
    }),
    Parameter::number("ai.shoots", 60.0, [0.0, 1000.0], Origin::Unknown, || {
        say!(
            "Metres from which on somebody shoots at an enemy instead of coming closer.",
            "敌人在多少米以内时，会射箭的人站住射，不再靠近。"
        )
    }),
    Parameter::number("ai.close", 4.0, [0.0, 1000.0], Origin::Unknown, || {
        say!(
            "Metres within which he takes a weapon for fighting nearby instead.",
            "敌人近到多少米时，他换成近战武器。"
        )
    }),
    Parameter::number("ai.breaks", 15.0, [0.0, 1000.0], Origin::Unknown, || {
        say!(
            "Metres from the enemy at which a division that charges breaks its rows, and each goes for his own.",
            "冲锋的分队离敌人多少米时散开队列，各找各的对手。"
        )
    }),
    Parameter::number("ai.shares", 1.5, [0.0, 1000.0], Origin::Unknown, || {
        say!(
            "Metres farther that he goes for an enemy whom nobody else fights, for each one who fights a nearer one.",
            "近的敌人每已经有一个自己人在打，他宁可多走多少米去找别人。"
        )
    }),
    Parameter::number("ai.eyes", 1.6, [0.0, 100.0], Origin::Unknown, || {
        say!(
            "Metres from the feet of somebody to his eyes and to what others see of him, if nothing is known of his bones.",
            "不知道一个人的骨骼时，他的眼睛离脚多少米，别人看他时也看这个高度。"
        )
    }),
    Parameter::whole("ai.looks", 2000.0, [1.0, 1e6], Origin::Engine, || {
        say!(
            "At how many heads all who are not alarmed look in a step, to find an enemy, if more than 1000 people are there. Whoever does not get done goes on in the next one. The original has no such limit, and there is none here either with up to 1000.",
            "人数超过 1000 时，还没有警觉的人找敌人，一步里总共看多少个头。没看完的下一步接着看。原版没有这个上限，1000 人以内这里也没有。"
        )
    }),
    Parameter::whole("ai.row", 10.0, [1.0, 1000.0], Origin::Unknown, || {
        say!("How many of them stand side by side.", "列队时一排站几个人。")
    }),
];

/// [`THINKING`] at present.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thinking {
    pub thinks: f32,
    pub mounts: f32,
    pub moves: f32,
    pub guards: f32,
    pub holds: f32,
    pub rests: f32,
    pub parries: f32,
    pub apart: f32,
    pub row: usize,
    pub shoots: f32,
    pub close: f32,
    pub breaks: f32,
    pub shares: f32,
    pub eyes: f32,
    pub looks: usize,
}

impl Thinking {
    pub fn of(parameters: &Parameters) -> Self {
        let number = |name| parameters.value(name) as f32;
        Self {
            thinks: number("ai.thinks"),
            mounts: number("ai.mounts"),
            moves: number("ai.moves"),
            guards: number("ai.guards"),
            holds: number("ai.holds"),
            rests: number("ai.rests"),
            parries: number("ai.parries"),
            apart: number("ai.apart"),
            row: parameters.value("ai.row") as usize,
            shoots: number("ai.shoots"),
            close: number("ai.close"),
            breaks: number("ai.breaks"),
            shares: number("ai.shares"),
            eyes: number("ai.eyes"),
            looks: parameters.value("ai.looks") as usize,
        }
    }
}

impl Default for Thinking {
    fn default() -> Self {
        Self::of(&Parameters::of(&THINKING))
    }
}

/// What somebody has his weapon for. He chooses one when that changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Need {
    /// He stands around, or goes somewhere.
    #[default]
    None,
    Near,
    Far,
}

impl Need {
    fn of(behavior: i32) -> Self {
        match behavior {
            behavior::MELEE | behavior::CHARGE_HORSEBACK | behavior::RIDE_ON => Self::Near,
            behavior::RANGED | behavior::RANGED_HORSEBACK => Self::Far,
            _ => Self::None,
        }
    }
}

/// Where somebody has got to with thinking.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Thought {
    /// When he thinks again of what he does at all, and of where he goes.
    thinks_at: f64,
    moves_at: f64,
    /// When he looks around again as long as nothing has alarmed him, and at how many enemies he has looked so far if he is
    /// not done with it.
    looks_at: f64,
    looked: Option<usize>,
    /// The place that he goes to, if he does not go for somebody.
    place: Option<Frame>,
    /// What he has chosen his weapon for, and when he chooses again while he goes for somebody.
    need: Need,
    chooses_at: f64,
    /// The order about his weapons that he has followed then.
    told: i32,
    /// Whether he has been in the middle of a strike, and when he may begin another one.
    strikes: bool,
    strikes_at: f64,
    /// Seconds that he holds the present one when it is ready, and since when it has been.
    holds: f32,
    ready_since: Option<f64>,
    /// The strike of somebody that he has made up his mind about, and whether he parries it.
    seen: Option<(AgentId, u32)>,
    pub(crate) parries: Option<Way>,
    /// The place behind his enemy that he gallops on to.
    beyond: Option<Vec3>,
    /// How many numbers he has drawn.
    drawn: u32,
}

/// Numbers by chance for one person.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Chance {
    seed: u64,
    /// How many there have been.
    drawn: u32,
}

impl Chance {
    pub fn draw(&mut self) -> f32 {
        self.drawn = self.drawn.wrapping_add(1);
        let mut v = self.seed ^ u64::from(self.drawn);
        for factor in [0xbf58_476d_1ce4_e5b9, 0x94d0_49bb_1331_11eb] {
            v = (v ^ (v >> 30)).wrapping_add(0x9e37_79b9_7f4a_7c15).wrapping_mul(factor);
        }
        ((v ^ (v >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// What a step has to know about somebody at its beginning, close together.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Glance {
    at: Vec3,
    team: i32,
    /// Whom he goes for, as he has decided it in this step.
    target: Option<u32>,
    /// His team and his division in it, if it charges.
    charges: Option<(usize, usize)>,
    is_alive: bool,
    /// The same of somebody who may have been taken away.
    has_lived_on: bool,
    is_human: bool,
    is_alarmed: bool,
    rides: bool,
    /// What he does is thought out here.
    thinks: bool,
    /// He looks around, decides what he does at all, takes his next steps, and does what a script has told him now.
    looks: bool,
    decides: bool,
    goes: bool,
    acts: bool,
    /// Whatever he does comes from elsewhere: from a player, from a script, or because he is dead or a horse that falls.
    is_led: bool,
}

/// What somebody decides to do at all, if `usual` is the nearest enemy.
struct Decision {
    usual: Option<AgentId>,
    behavior: i32,
    target: Option<AgentId>,
    place: Option<Frame>,
    /// Where he heads for, and whether he would go there in a row with his division if he does not shoot.
    goal: Option<Vec3>,
    keeps_row: bool,
    /// Seconds until he decides anew.
    wait: f32,
    chance: Chance,
    /// He gets on or off his horse.
    mounts: bool,
    /// What a script has told him to do is over.
    is_free: bool,
    weapon: Option<Chosen>,
}

/// The weapon that somebody chooses, if it is another one than that in his hand, what for, and seconds until he chooses again.
struct Chosen {
    takes: Option<usize>,
    need: Need,
    told: i32,
    wait: f64,
}

/// What somebody does next on his way, how many points of it he has passed, and the place behind his enemy that he gallops on
/// to.
struct Moved {
    control: Control,
    passed: usize,
    beyond: Option<Vec3>,
}

/// Where somebody looks: along this way, and so far up.
struct Look {
    way: Vec3,
    up: f32,
    aims: Option<Aims>,
}

/// What somebody knows who aims: where he is, where his shot begins and how fast it is, and where the other one is and how
/// fast he goes.
#[derive(Clone, Copy)]
struct Aims {
    at: Vec3,
    from: Vec3,
    speed: f32,
    target: Vec3,
    moves: Vec3,
}

/// What somebody does with his hands, and what he thinks of it.
struct Hands {
    attack: Option<Way>,
    parry: Option<Way>,
    thought: Thought,
    chance: Chance,
    /// He has done what somebody else has told him.
    takes: bool,
    /// What somebody else is asked about it.
    asks: Vec<(Rule, Vec<f64>)>,
}

/// How somebody goes in a row of his division.
#[derive(Clone, Copy)]
struct Lane {
    /// How far beside the middle of the division.
    beside: Vec3,
    /// Where he goes next if nothing is in the way.
    next: Vec3,
}

/// Metres on the way within which a division gets into its rows.
const SPREADS: f32 = 6.0;

/// Those of a team in a large square of the ground, and the corners of the box that they are in.
#[derive(Debug, Default)]
struct Square {
    at: [i32; 2],
    team: i32,
    people: Vec<(AgentId, Vec3)>,
    low: Vec3,
    high: Vec3,
    /// Whether anybody here is alarmed.
    is_alarmed: bool,
}

/// Everybody by these, to find who is nearest.
#[derive(Debug, Default)]
pub(crate) struct Field {
    /// Those behind `count` are empty, and kept for the next time.
    all: Vec<Square>,
    count: usize,
    /// Which one it is, by its place and its team.
    known: HashMap<([i32; 2], i32), usize, Mixes>,
}

/// Mixes whole numbers for the tables that a step looks things up in.
#[derive(Clone, Copy, Debug, Default)]
struct Mixes(u64);

impl Hasher for Mixes {
    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 32)
    }

    fn write(&mut self, bytes: &[u8]) {
        bytes.iter().for_each(|byte| self.write_u64((*byte).into()));
    }

    fn write_i32(&mut self, value: i32) {
        self.write_u64(u64::from(value as u32));
    }

    fn write_u64(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(23) ^ value).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }
}

impl BuildHasher for Mixes {
    type Hasher = Self;

    fn build_hasher(&self) -> Self {
        Self::default()
    }
}

/// What somebody looks from, and where his face points.
struct Eyes {
    at: Vec3,
    ahead: Vec3,
}

impl Eyes {
    /// Whether he looks to where something is, or it is very close.
    fn face(&self, at: Vec3) -> bool {
        let way = at - self.at;
        way.length() < FEELS || way.normalize_or_zero().dot(self.ahead) > BEHIND
    }

    /// Whether he may look to something that is anywhere within a ball.
    fn may_face(&self, middle: Vec3, radius: f32) -> bool {
        let way = middle - self.at;
        let far = way.length();
        if far <= radius + FEELS {
            return true;
        }
        // The cosine of the angle to the side of the ball that is nearest to where he looks.
        let (ahead, wide) = (way.dot(self.ahead) / far, radius / far);
        let beside = (1.0 - ahead * ahead).max(0.0).sqrt();
        ahead * (1.0 - wide * wide).sqrt() + beside * wide > BEHIND
    }
}

/// Metres on each side of one of these.
const WIDE: f32 = 16.0;

/// Somebody is alarmed by a friend who is alarmed already, so many metres away, and by an enemy whom he sees from so far
/// away. He sees what is before him, and behind him only what is this close.
const HEARS: f32 = 10.0;
const SEES: f32 = 300.0;
const BEHIND: f32 = -0.3;
const FEELS: f32 = 2.0;
/// Metres from the bone of the head to the eyes, towards the top of the head, and straight up to what others see of it.
const ABOVE: f32 = 0.2;
/// No part of somebody is farther than this from a point that is so far above his feet.
const REACHES: f32 = 2.0;
const MIDDLE: f32 = 1.6;

/// Seconds after which he looks around again: at least, how many more by chance, by his level, and for each step that
/// soldiers are worse: `reduce_combat_ai`.
const LOOKS: [f32; 4] = [0.05, 0.03, 0.2, 0.02];
/// As many people as the original has in a battle. Up to that, everybody looks at all whom he may see.
const USUAL: usize = 1000;
/// Heads that somebody looks at before he finds out whether he has seen one of them.
const MOST_AT_ONCE: usize = 512;
/// Squares of the ground of which it is known which one is nearest, for those who look for the nearest enemy.
const NEAR: usize = 12;
/// So many squares of the ground count as much as one head for those who look around.
const SQUARES: usize = 64;

/// Seconds after which he chooses his weapon again while he goes for somebody, and how many more at most by chance.
const CHOOSES: [f64; 2] = [10.0, 20.0];

/// Somebody in the order of how near he is: metres with those that come to them, and without.
#[derive(Clone, Copy, Debug)]
struct Near {
    sum: f32,
    far: f32,
    id: AgentId,
}

/// The nearest ones in their order. There are no others if there is room left.
#[derive(Clone, Copy, Debug, Default)]
struct Nearest([Option<Near>; 16]);

impl Nearest {
    /// How near the last one of them is.
    fn last(&self) -> f32 {
        self.0[self.0.len() - 1].map_or(f32::INFINITY, |near| near.sum)
    }

    fn takes(&self, sum: f32, id: AgentId) -> bool {
        self.0[self.0.len() - 1].is_none_or(|last| (sum, id) < (last.sum, last.id))
    }

    fn put(&mut self, near: Near) {
        let is_behind =
            |own: &Option<Near>| own.is_none_or(|own| (near.sum, near.id) < (own.sum, own.id));
        let Some(at) = self.0.iter().position(is_behind) else { return };
        self.0[at..].rotate_right(1);
        self.0[at] = Some(near);
    }

    fn first(&self) -> Option<AgentId> {
        self.0[0].map(|near| near.id)
    }

    /// The nearest one if so many metres come to them instead, each of which are no fewer than those by which they were
    /// found. Nothing if it may be somebody else.
    fn best(&self, more: impl Fn(AgentId) -> f32) -> Option<Option<AgentId>> {
        let sums = self.0.iter().flatten().map(|near| (near.far + more(near.id), near.id));
        let best = sums.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let is_sure = best.is_none_or(|(sum, _)| sum < self.last());
        is_sure.then(|| best.map(|(_, id)| id))
    }
}

impl Field {
    /// Takes in these people instead of those that were there. The last value of each one says whether he is alarmed.
    fn fill(&mut self, people: impl Iterator<Item = (AgentId, i32, Vec3, bool)>) {
        self.known.clear();
        self.count = 0;
        for (id, team, place, is_alarmed) in people {
            let at = [place.x, place.y].map(|v| whole(v / WIDE));
            let square = *self.known.entry((at, team)).or_insert_with(|| {
                if self.count == self.all.len() {
                    self.all.push(Square::default());
                }
                let new = &mut self.all[self.count];
                new.people.clear();
                (new.at, new.team, new.low, new.high, new.is_alarmed) =
                    (at, team, place, place, false);
                self.count += 1;
                self.count - 1
            });
            let square = &mut self.all[square];
            square.people.push((id, place));
            square.is_alarmed |= is_alarmed;
            (square.low, square.high) = (square.low.min(place), square.high.max(place));
        }
    }

    fn squares(&self) -> &[Square] {
        &self.all[..self.count]
    }

    /// The nearest ones who will do, with so many metres more for each as `more` says. Of two who are as near,
    /// the one with the lower number comes first. Nobody is looked at whose team does not come into question.
    fn nearest(
        &self,
        at: Vec3,
        teams: impl Fn(i32) -> bool,
        good: impl Fn(AgentId) -> bool,
        more: impl Fn(AgentId) -> f32,
    ) -> Nearest {
        let squares = self.squares().iter().enumerate().filter(|(_, square)| teams(square.team));
        let mut order: Vec<(f32, usize)> = squares
            .map(|(n, square)| {
                let low = Vec2::from(square.at.map(|v| v as f32 * WIDE));
                let inside = at.xy().clamp(low, low + WIDE);
                (inside.distance_squared(at.xy()), n)
            })
            .collect();
        // Mostly a few squares are enough, so that not all of them have to be put in order.
        let near = order.len().min(NEAR);
        if near < order.len() {
            order.select_nth_unstable_by(near, |a, b| a.0.total_cmp(&b.0));
        }
        let (first, others) = order.split_at_mut(near);
        first.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let mut out = Nearest::default();
        let mut others = Some(others);
        let others = std::iter::from_fn(|| {
            let others = others.take()?;
            others.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            Some(&*others)
        });
        for &(least, n) in first.iter().chain(others.flatten()) {
            if least.sqrt() > out.last() {
                break;
            }
            for &(id, place) in &self.all[n].people {
                let far = place.distance(at);
                let sum = far + more(id);
                if out.takes(sum, id) && good(id) {
                    out.put(Near { sum, far, id });
                }
            }
        }
        out
    }

    /// Whether anybody of these teams who is alarmed and no farther away than this will do.
    fn has_alarmed(
        &self,
        at: Vec3,
        far: f32,
        teams: &[i32],
        good: impl Fn(AgentId) -> bool,
    ) -> bool {
        let [low, high] = [-far, far].map(|by| ((at.xy() + by) / WIDE).floor().as_ivec2());
        let squares = (low.x..=high.x).flat_map(|x| (low.y..=high.y).map(move |y| [x, y]));
        let known = squares.flat_map(|at| teams.iter().map(move |team| (at, *team)));
        let squares = known.filter_map(|key| Some(&self.all[*self.known.get(&key)?]));
        let mut people = squares.filter(|square| square.is_alarmed).flat_map(|own| &own.people);
        people.any(|(id, place)| place.distance(at) <= far && good(*id))
    }

    /// The teams that have somebody.
    fn teams(&self) -> Vec<i32> {
        let mut teams: Vec<i32> = self.squares().iter().map(|square| square.team).collect();
        teams.sort_unstable();
        teams.dedup();
        teams
    }
}

/// Where somebody looks for an enemy: in these squares, with how far away they are, the nearest one first.
struct Looks {
    id: AgentId,
    eyes: Eyes,
    order: Vec<(f32, usize)>,
}

/// What somebody has found who looks for an enemy. If there was no time for all of them, it is at how many he has looked.
enum Looked {
    Enemy,
    Nobody,
    SoFar(usize),
}

/// Somebody with how far he is along a way, and his place.
type Along = (f32, AgentId, Vec3);

fn before(a: &Along, b: &Along) -> std::cmp::Ordering {
    a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))
}

/// A division that charges. So many of it go side by side, and so many metres are between two of them.
struct Charge {
    all: Vec<Along>,
    middle: Vec3,
    /// The way to the enemy.
    ahead: Vec3,
    row: usize,
    apart: f32,
}

/// How these go if they charge, so that a division comes side by side. Those who are nearest to the enemy are the first row, and
/// nobody crosses the way of another one. They are in the order of their numbers, and there are so many people.
fn lanes(of: &[AgentId], charges: &[Charge], people: usize) -> Vec<Option<Lane>> {
    let mut asked = vec![false; people];
    of.iter().for_each(|id| asked[*id] = true);
    let lanes = each_hard(charges, |Charge { all, middle, ahead, row, apart }| {
        let right = Vec3::new(ahead.y, -ahead.x, 0.0);
        let mut out = vec![];
        for row in all.chunks(*row).filter(|row| row.iter().any(|(_, id, _)| asked[*id])) {
            let mut row: Vec<Along> =
                row.iter().map(|(_, id, at)| (right.dot(*at), *id, *at)).collect();
            row.sort_unstable_by(before);
            let half = (row.len() - 1) as f32 / 2.0;
            let of_row = row.iter().enumerate().filter(|(_, (_, id, _))| asked[*id]);
            out.extend(of_row.map(|(n, (_, id, at))| {
                let beside = right * (n as f32 - half) * *apart;
                let along = ahead.dot(*at - *middle) + SPREADS;
                (*id, Lane { beside, next: (*middle + beside + *ahead * along).with_z(at.z) })
            }));
        }
        out
    });
    let mut out = vec![None; of.len()];
    for (id, lane) in lanes.into_iter().flatten() {
        let Ok(asked) = of.binary_search(&id) else { continue };
        out[asked] = Some(lane);
    }
    out
}

/// The yaw of a direction along the ground: 0 is Y, and more is to the left.
fn yaw_to(way: Vec3) -> f32 {
    (-way.x).atan2(way.y)
}

/// Metres from a point of his way at which somebody goes on to the next one.
const CLOSE: f32 = 0.8;
const CLOSE_RIDING: f32 = 3.0;

/// Metres that somebody is higher in the saddle, by the movements of the original.
const SADDLE: f32 = 0.77;

/// Metres at which a rider who shoots goes around his enemy.
const CIRCLES: f32 = 25.0;

/// Metres from the middle of somebody to his hand.
const ARM: f32 = 0.6;
/// Metres from a place from which on somebody sets off to it, and at which he stops on his way.
const THERE: [f32; 2] = [0.45, 0.3];
/// Nobody strikes or parries on foot if the other one is farther away than so many metres: the longest weapon has ten.
const TOO_FAR: f32 = 12.0;

impl Mission {
    /// A number from 0 to 1 that only depends on the mission, on whom it is for, and on how many he has had. So
    /// it plays no part who thinks first.
    pub(crate) fn draw(&mut self, id: AgentId) -> f32 {
        let mut chance = self.chance(id);
        let drawn = chance.draw();
        self.keep_chance(id, chance);
        drawn
    }

    /// The numbers that somebody gets next, for a rule that looks at the mission while it draws them. They count once
    /// they are kept.
    pub(crate) fn chance(&self, id: AgentId) -> Chance {
        Chance { seed: self.seed ^ ((id as u64) << 32), drawn: self.agents.thoughts[id].drawn }
    }

    pub(crate) fn keep_chance(&mut self, id: AgentId, chance: Chance) {
        self.agents.thoughts[id].drawn = chance.drawn;
    }

    /// Whether what somebody does is thought out here.
    fn thinks(&self, id: AgentId) -> bool {
        self.agents.there[id]
            && self.agents.is_alive(id)
            && self.agents.kinds[id] == Kind::Human
            && !self.agents.minds[id].steered
    }

    /// What a step has to know about somebody at its beginning.
    fn glance(&self, id: AgentId) -> Glance {
        let (agents, now) = (&self.agents, self.time);
        let (mind, thought) = (&agents.minds[id], &agents.thoughts[id]);
        let is_alive = agents.there[id] && agents.is_alive(id);
        let is_human = agents.kinds[id] == Kind::Human;
        let thinks = is_alive && is_human && !mind.steered;
        let charges = self.orders(id).is_some_and(|orders| orders.movement == mordr::CHARGE);
        let looks = !mind.alarmed && (thought.looks_at <= now || thought.looked.is_some());
        let floats = agents.bodies[id].lifts.is_some();
        let floats = floats || agents.controls[id].jumps || agents.controls[id].kicks;
        Glance {
            at: agents.at(id),
            team: agents.sides[id].team,
            target: mind.behavior_target.map(|target| target as u32),
            charges: (thinks && charges).then(|| self.division(id)).flatten(),
            is_alive,
            has_lived_on: agents.is_alive(id),
            is_human,
            is_alarmed: mind.alarmed,
            rides: agents.riding[id].horse.is_some(),
            thinks,
            looks: thinks && looks,
            decides: thinks && (thought.thinks_at <= now || mind.rethinks),
            goes: thinks && thought.moves_at <= now,
            acts: mind.acts.is_some(),
            is_led: mind.acts.is_some() || agents.there[id] && !thinks && (is_human || floats),
        }
    }

    /// Lets these look around whom nothing has alarmed so far. An enemy whom somebody sees alarms him, and so does a friend
    /// nearby who is alarmed already. Nobody gets calm again. The answer is who has been alarmed now.
    fn look_around(
        &mut self,
        quiet: &[AgentId],
        field: &Field,
        ground: &dyn Ground,
    ) -> Vec<AgentId> {
        let teams = field.teams();
        let any = self.has_relations();
        // For each team, its friends, and the squares with its enemies.
        let mut known: BTreeMap<i32, (Vec<i32>, Vec<usize>)> = BTreeMap::new();
        for id in quiet {
            let own = self.agents.sides[*id].team;
            known.entry(own).or_insert_with(|| {
                let is = |other: i32| self.relation_of_teams(own, other);
                let friends = teams.iter().copied().filter(|other| any || is(*other) > 0);
                let squares = field.squares().iter().enumerate();
                let enemies = squares.filter(|(_, square)| any || is(square.team) < 0);
                (friends.collect(), enemies.map(|(n, _)| n).collect())
            });
        }
        let hears = |id: AgentId| {
            let (friends, _) = &known[&self.agents.sides[id].team];
            let is_alarmed = |other: AgentId| {
                other != id && self.agents.minds[other].alarmed && self.relation(id, other) > 0
            };
            field.has_alarmed(self.agents.at(id), HEARS, friends, is_alarmed)
        };
        let now = self.time;
        let is_due = |own: &Self, id: AgentId| own.agents.thoughts[id].looks_at <= now;
        let heard = each(quiet, |id| is_due(self, *id) && hears(*id));
        let of = |which: bool| {
            let all = quiet.iter().zip(&heard).filter(move |(_, heard)| **heard == which);
            all.map(|(id, _)| *id).collect::<Vec<AgentId>>()
        };
        let (mut alarmed, others) = (of(true), of(false));
        // Only looking for enemies takes long. Whoever does not get done goes on in the next step.
        let is_there =
            |id: &AgentId| self.agents.kinds[*id] == Kind::Human && self.agents.is_alive(*id);
        let is_usual = self.agents.iter().filter(is_there).nth(USUAL).is_none();
        let squares = |id: AgentId| &known[&self.agents.sides[id].team].1[..];
        let mut seen = vec![];
        if is_usual {
            seen = self.who_sees(&others, field, squares, ground);
        }
        let mut left = self.thinking.looks;
        let mut heads = vec![None; self.agents.len()];
        let first = others.partition_point(|id| *id < self.looks_next);
        for &id in others[first..].iter().chain(&others[..first]) {
            let before = self.agents.thoughts[id].looked.unwrap_or(0);
            let looked = match left {
                _ if is_usual => {
                    self.looks_next = id + 1;
                    let sees = seen.binary_search(&id).is_ok();
                    if sees { Looked::Enemy } else { Looked::Nobody }
                }
                0 => Looked::SoFar(before),
                _ => {
                    self.looks_next = id + 1;
                    let (_, enemies) = &known[&self.agents.sides[id].team];
                    self.look_for(id, before, (field, enemies), ground, &mut left, &mut heads)
                }
            };
            if matches!(looked, Looked::Enemy) {
                alarmed.push(id);
                continue;
            }
            self.agents.thoughts[id].looked = match looked {
                Looked::SoFar(so_far) => Some(so_far),
                _ => None,
            };
            if is_due(self, id) {
                let [least, varies, slow, ease] = LOOKS;
                let level = self.agents.minds[id].level.max(0) as f32;
                let ease = ease * self.ease.clamp(0, 2) as f32;
                let wait = least + varies * self.draw(id) + slow / (level + 10.0) + ease;
                self.agents.thoughts[id].looks_at = now + f64::from(wait);
            }
        }
        for id in &alarmed {
            let mind = &mut self.agents.minds[*id];
            (mind.alarmed, mind.rethinks) = (true, true);
        }
        alarmed
    }

    /// Where somebody looks for an enemy in these squares, the nearest ones first. Nothing if all of them are too far away.
    fn looks_to(&self, id: AgentId, field: &Field, squares: &[usize]) -> Option<Looks> {
        let at = self.agents.at(id);
        let away = |n: usize| {
            let Square { low, high, .. } = field.all[n];
            (at.clamp(low, high).distance(at), n)
        };
        let mut order: Vec<(f32, usize)> =
            squares.iter().map(|n| away(*n)).filter(|(away, _)| *away <= SEES).collect();
        // Where his head is takes long to find out.
        let eyes = (!order.is_empty()).then(|| self.eyes(id))?;
        order.retain(|(_, n)| {
            let Square { low, high, .. } = field.all[*n];
            let radius = low.distance(high) / 2.0 + REACHES;
            eyes.may_face((low + high) / 2.0 + Vec3::Z * MIDDLE, radius)
        });
        order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        Some(Looks { id, eyes, order })
    }

    /// The enemies there whom he may see if nothing is between them.
    fn may_see<'a>(&'a self, looks: &'a Looks, field: &'a Field) -> impl Iterator<Item = AgentId> {
        let Looks { id, ref eyes, ref order } = *looks;
        let at = self.agents.at(id);
        let people = order.iter().flat_map(|(_, n)| &field.all[*n].people);
        let may_see = move |(other, place): &&(AgentId, Vec3)| {
            *other != id
                && self.relation(id, *other) < 0
                && place.distance(at) <= SEES
                && eyes.may_face(*place + Vec3::Z * MIDDLE, REACHES)
        };
        people.filter(may_see).map(|(other, _)| *other)
    }

    /// Those of them who see an enemy. All look at the same time: each of them first at the nearest one, and then at more and
    /// more of the others.
    fn who_sees<'a>(
        &self,
        who: &[AgentId],
        field: &Field,
        squares: impl Fn(AgentId) -> &'a [usize] + Sync,
        ground: &dyn Ground,
    ) -> Vec<AgentId> {
        let looks = each_hard(who, |id| self.looks_to(*id, field, squares(*id)));
        let mut looks: Vec<Looks> = looks.into_iter().flatten().collect();
        let mut heads = vec![None; self.agents.len()];
        let mut seen = vec![];
        let (mut looked, mut count) = (0, 1);
        while !looks.is_empty() {
            let some = each_hard(&looks, |own| {
                self.may_see(own, field).skip(looked).take(count).collect::<Vec<_>>()
            });
            let mut new: Vec<AgentId> =
                some.iter().flatten().copied().filter(|other| heads[*other].is_none()).collect();
            new.sort_unstable();
            new.dedup();
            for (other, head) in new.iter().zip(each_hard(&new, |other| self.head(*other))) {
                heads[*other] = Some(head);
            }
            let both: Vec<(&Looks, &Vec<AgentId>)> = looks.iter().zip(&some).collect();
            let lines = each_hard(&both, |(own, some)| {
                let heads = some.iter().filter_map(|other| heads[*other]);
                let faced = heads.filter(|head| own.eyes.face(*head));
                faced.map(|head| [own.eyes.at, head]).collect::<Vec<_>>()
            });
            let touches = ground.touch_all(&lines.concat());
            let mut touches = touches.iter();
            let sees: Vec<bool> = (lines.iter())
                .map(|own| touches.by_ref().take(own.len()).filter(|touch| touch.is_none()).count())
                .map(|free| free > 0)
                .collect();
            seen.extend(looks.iter().zip(&sees).filter(|(_, sees)| **sees).map(|(own, _)| own.id));
            // Whoever has looked at all of them sees nobody.
            let mut goes_on =
                sees.into_iter().zip(&some).map(|(sees, some)| !sees && some.len() == count);
            looks.retain(|_| goes_on.next() == Some(true));
            (looked, count) = (looked + count, (count * 8).min(MOST_AT_ONCE));
        }
        seen.sort_unstable();
        seen
    }

    /// Looks for an enemy in these squares, the nearest ones first. `before` says at how many of them he has looked already,
    /// and `left` at how many heads anybody may still look in this step.
    fn look_for(
        &self,
        id: AgentId,
        before: usize,
        (field, squares): (&Field, &[usize]),
        ground: &dyn Ground,
        left: &mut usize,
        heads: &mut [Option<Vec3>],
    ) -> Looked {
        *left = left.saturating_sub(squares.len() / SQUARES);
        let Some(looks) = self.looks_to(id, field, squares) else { return Looked::Nobody };
        let eyes = &looks.eyes;
        let mut people = self.may_see(&looks, field).skip(before).peekable();
        // Mostly the first one is there to be seen. Otherwise all cores look at more and more of them.
        let (mut looked, mut count) = (before, 1);
        while people.peek().is_some() {
            let some: Vec<AgentId> = people.by_ref().take(count.min(*left)).collect();
            if some.is_empty() {
                return Looked::SoFar(looked);
            }
            (looked, *left) = (looked + some.len(), *left - some.len());
            count = (count * 8).min(MOST_AT_ONCE);
            let new: Vec<AgentId> =
                some.iter().copied().filter(|other| heads[*other].is_none()).collect();
            for (other, head) in new.iter().zip(each(&new, |other| self.head(*other))) {
                heads[*other] = Some(head);
            }
            let heads = some.iter().filter_map(|other| heads[*other]);
            let lines: Vec<[Vec3; 2]> =
                heads.filter(|head| eyes.face(*head)).map(|head| [eyes.at, head]).collect();
            if ground.touch_all(&lines).iter().any(Option::is_none) {
                return Looked::Enemy;
            }
        }
        Looked::Nobody
    }

    /// The bone of the head of somebody, if his body is known.
    fn skull(&self, id: AgentId) -> Option<Affine3A> {
        let rules = self.rules.clone();
        let figure = rules.figure.as_ref()?;
        self.bones(figure, id).get(figure.head?).copied()
    }

    /// Where the eyes of somebody are if his body is not known.
    fn usual_eyes(&self, id: AgentId) -> Vec3 {
        let saddle = if self.agents.riding[id].horse.is_some() { SADDLE } else { 0.0 };
        let high = self.thinking.eyes * self.agents.bodies[id].scale + saddle;
        self.agents.at(id) + Vec3::Z * high
    }

    fn eyes(&self, id: AgentId) -> Eyes {
        // In the bone, Y points to the top of the head, and Z ahead.
        let part = |bone: &Affine3A, axis: Vec3| bone.transform_vector3(axis).normalize_or_zero();
        if let Some(bone) = self.skull(id) {
            let at = Vec3::from(bone.translation) + part(&bone, Vec3::Y) * ABOVE;
            return Eyes { at, ahead: part(&bone, Vec3::Z) };
        }
        let look = self.agents.bodies[id].look;
        let ahead = Quat::from_rotation_z(look.x) * Quat::from_rotation_x(look.y) * Vec3::Y;
        Eyes { at: self.usual_eyes(id), ahead }
    }

    /// What others see of somebody if they see him.
    fn head(&self, id: AgentId) -> Vec3 {
        let skull = self.skull(id).map(|bone| Vec3::from(bone.translation) + Vec3::Z * ABOVE);
        skull.unwrap_or_else(|| self.usual_eyes(id))
    }

    /// Decides for everybody what he does in this step.
    pub(crate) fn think(&mut self, ground: &dyn Ground) -> Plans {
        let now = self.time;
        // One glance at everybody is enough to know who has anything to think about now.
        let mut glances = std::mem::take(&mut self.lists.glances);
        let numbers = &self.lists.numbers;
        if glances.len() != numbers.len() {
            glances.resize(numbers.len(), Glance::default());
        }
        let some = numbers.par_chunks(SOME).zip(glances.par_chunks_mut(SOME)).map(|(ids, all)| {
            let mut lists = [const { vec![] }; 7];
            for (&id, own) in ids.iter().zip(all) {
                *own = self.glance(id);
                let thinks = [own.thinks, own.looks, own.decides, own.goes];
                let [thinks, looks, decides, goes] = thinks;
                let is = [own.is_alive, thinks, looks, decides, goes, own.acts, own.is_led];
                lists.iter_mut().zip(is).filter(|(_, is)| *is).for_each(|(all, _)| all.push(id));
            }
            lists
        });
        let some: Vec<[Vec<AgentId>; 7]> = some.collect();
        let of = |which: usize| some.iter().flat_map(|lists| &lists[which]).copied().collect();
        let [alive, all, quiet, due, moves, acts, others]: [Vec<AgentId>; 7] =
            std::array::from_fn(of);
        self.lists.alive = alive;
        if !due.is_empty() || !quiet.is_empty() {
            self.ask_rows();
        }
        let mut field = std::mem::take(&mut self.lists.field);
        let people = glances.iter().enumerate().filter(|(_, own)| own.is_alive && own.is_human);
        let people = people.map(|(id, own)| (id, own.team, own.at, own.is_alarmed));
        let (mut divisions, mut alarmed) = (vec![], vec![]);
        if quiet.is_empty() {
            let in_order = || divisions = self.in_order(&due, &glances);
            rayon::join(|| field.fill(people), in_order);
        } else {
            field.fill(people);
            alarmed = self.look_around(&quiet, &field, ground);
        }
        // Whoever has just been alarmed makes up his mind at once, and whoever has made it up sets off.
        let due = with(due, &alarmed, |_| true);
        if divisions.is_empty() {
            divisions = self.in_order(&due, &glances);
        }
        let lanes = lanes(&due, &divisions, self.agents.len());
        self.decide_all(&glances, &due, lanes, &field);
        for &id in &due {
            glances[id].target = self.agents.minds[id].behavior_target.map(|target| target as u32);
        }
        self.lists.field = field;
        let moves = with(moves, &due, |id| self.agents.thoughts[id].moves_at <= now);
        self.go_on(&moves, &glances);
        let mut plans = self.look_and_strike(&all, &glances);
        self.lists.glances = glances;
        self.act_as_told(&acts);
        if !others.is_empty() {
            plans.change(&others, self.plans_of(&others));
        }
        plans
    }

    /// Lets these decide what they do at all. Whom somebody goes for depends on how many go for him already, so they do it one
    /// after the other; but all of them have thought about it before, as if nobody else did.
    fn decide_all(
        &mut self,
        glances: &[Glance],
        due: &[AgentId],
        lanes: Vec<Option<Lane>>,
        field: &Field,
    ) {
        if due.is_empty() {
            return;
        }
        let places = self.places(due);
        let target = |mission: &Self, id: AgentId| mission.agents.minds[id].behavior_target;
        let mut taken = std::mem::take(&mut self.lists.taken);
        taken.clear();
        taken.resize(self.agents.len(), 0);
        for target in glances.iter().filter(|own| own.thinks).filter_map(|own| own.target) {
            taken[target as usize] += 1;
        }
        // No fewer go for anybody than without all those who decide now.
        let mut least = taken.clone();
        due.iter().filter_map(|id| target(self, *id)).for_each(|other| least[other] -= 1);
        let shares = self.thinking.shares;
        let about: Vec<_> = due.iter().zip(&places).collect();
        let thought = each_hard(&about, |&(&id, place)| {
            let nearest = self.enemies_of(id, field, &least);
            let own = target(self, id);
            let others = |other: AgentId| taken[other] - u32::from(own == Some(other));
            let usual = nearest.best(|other| others(other) as f32 * shares).flatten();
            (nearest, self.decides(id, usual, *place))
        });
        // Each one counts those who have decided before him.
        let mut decided = Vec::with_capacity(due.len());
        for ((&id, place), (nearest, mut decision)) in about.into_iter().zip(thought) {
            if let Some(before) = target(self, id) {
                taken[before] -= 1;
            }
            let usual = nearest
                .best(|other| taken[other] as f32 * shares)
                .unwrap_or_else(|| self.enemies_of(id, field, &taken).first());
            if usual != decision.usual {
                decision = self.decides(id, usual, *place);
            }
            if let Some(after) = decision.target {
                taken[after] += 1;
            }
            decided.push((id, decision));
        }
        let about: Vec<_> = decided.iter().zip(&lanes).collect();
        let ways = each_hard(&about, |((id, own), lane)| self.way_of(*id, own, **lane));
        for (((id, decision), lane), way) in decided.into_iter().zip(lanes).zip(ways) {
            self.decide(id, decision, lane, way);
        }
        self.lists.taken = taken;
    }

    /// The enemies who are nearest to somebody, with more metres for each who goes for one of them.
    fn enemies_of(&self, id: AgentId, field: &Field, taken: &[u32]) -> Nearest {
        // Single people may be enemies whatever their teams are.
        let own_team = self.agents.sides[id].team;
        let teams = |team: i32| self.has_relations() || self.relation_of_teams(own_team, team) < 0;
        let is_enemy = |other: AgentId| other != id && self.relation(id, other) < 0;
        let crowded = |other: AgentId| taken[other] as f32 * self.thinking.shares;
        field.nearest(self.agents.at(id), teams, is_enemy, crowded)
    }

    /// Lets those take their next steps whose time has come.
    fn go_on(&mut self, due: &[AgentId], glances: &[Glance]) {
        let now = self.time;
        if due.is_empty() {
            return;
        }
        let moves = each(due, |id| self.move_on(*id, glances));
        for (&id, Moved { control, passed, beyond }) in due.iter().zip(moves) {
            let agents = &mut self.agents;
            agents.controls[id] = control;
            let left = agents.ways[id].len() - passed;
            agents.ways[id].truncate(left);
            let thought = &mut agents.thoughts[id];
            (thought.moves_at, thought.beyond) = (now + f64::from(self.thinking.moves), beyond);
        }
    }

    /// Lets everybody look at whom he goes for, and use his hands. Few of them do anything else than before.
    /// The answer is what they have planned with that.
    fn look_and_strike(&mut self, all: &[AgentId], glances: &[Glance]) -> Plans {
        let some = all.par_chunks(SOME).map(|some| {
            let shoots: Vec<bool> = some.iter().map(|id| self.can_shoot(*id)).collect();
            let looks = self.look_at_targets(some, &shoots, glances);
            let (mut uses, mut plans) = (vec![], vec![]);
            for (&id, shoots) in some.iter().zip(shoots) {
                let hands = self.use_hands(id, shoots, glances);
                let mut control = self.agents.controls[id];
                if let Some(hands) = &hands {
                    (control.attack, control.parry) = (hands.attack, hands.parry);
                }
                plans.push((id, self.plan(id, &control)));
                uses.extend(hands.map(|hands| (id, hands)));
            }
            plans.retain(|(_, plan)| plan.contains(&true));
            (looks, uses, plans)
        });
        let mut all = Plans::default();
        for (looks, uses, plans) in some.collect::<Vec<_>>() {
            plans.into_iter().for_each(|(id, plan)| all.add(id, plan));
            for (id, look) in looks {
                self.agents.controls[id].look = look;
            }
            for (id, Hands { attack, parry, thought, takes, asks, .. }) in uses {
                let control = &mut self.agents.controls[id];
                (control.attack, control.parry) = (attack, parry);
                self.agents.thoughts[id] = thought;
                if takes {
                    self.agents.told[id].strike = None;
                }
                for (rule, values) in asks {
                    self.asks.ask(rule, || values);
                }
            }
        }
        all
    }

    /// Whoever got something to do with his hands from a script does that.
    fn act_as_told(&mut self, who: &[AgentId]) {
        let now = self.time;
        for &id in who {
            let Some(act) = self.agents.minds[id].acts else { continue };
            let doing = &self.agents.doing[id];
            let is_ready = doing.channels[1].progress >= 1.0;
            let mut goes_on = self.agents.there[id] && self.agents.is_alive(id);
            let (attack, parry) = match act {
                Act::Parry { way, until } => {
                    goes_on &= now < until;
                    (None, goes_on.then_some(way))
                }
                Act::Strike { way, holds, until } => match doing.attack {
                    Attack::Readying => {
                        // Once he lets go, it is on its way.
                        goes_on &= holds || !is_ready;
                        (goes_on.then_some(way), None)
                    }
                    _ => {
                        goes_on &= now < until;
                        (goes_on.then_some(way), None)
                    }
                },
            };
            let control = &mut self.agents.controls[id];
            (control.attack, control.parry) = (attack, parry);
            if !goes_on {
                self.agents.minds[id].acts = None;
            }
        }
    }

    /// Those who fight against somebody, the nearest one first. Scripts know up to 16 of them, and which ones
    /// is found out anew every two seconds.
    pub fn enemies_near(&mut self, id: AgentId) -> &[AgentId] {
        const KNOWN: usize = 16;
        const ANEW: f64 = 2.0;
        let known = self.agents.enemies.entry(id).or_insert((f64::NEG_INFINITY, vec![]));
        if self.time - known.0 >= ANEW {
            let at = self.agents.at(id);
            let fights = |other: &AgentId| {
                self.agents.kinds[*other] == Kind::Human
                    && self.agents.is_alive(*other)
                    && self.relation(id, *other) < 0
            };
            let enemies = self.agents.iter().filter(fights);
            let far = |other: AgentId| self.agents.at(other).distance_squared(at);
            let mut enemies: Vec<_> = enemies.map(|other| (far(other), other)).collect();
            enemies.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            enemies.truncate(KNOWN);
            let enemies = enemies.into_iter().map(|(_, other)| other).collect();
            self.agents.enemies.insert(id, (self.time, enemies));
        }
        &self.agents.enemies[&id].1
    }

    fn orders(&self, id: AgentId) -> Option<&Orders> {
        let side = &self.agents.sides[id];
        let team = self.team(side.team.into())?;
        team.divisions.get(usize::try_from(side.division).ok()?)
    }

    /// Where these stand if their divisions hold a place or follow their leaders. They are in the order of their numbers.
    fn places(&self, of: &[AgentId]) -> Vec<Option<Frame>> {
        let holds = |orders: &Orders| [mordr::HOLD, mordr::FOLLOW].contains(&orders.movement);
        let mut out = vec![None; of.len()];
        if !self.teams.iter().flat_map(|team| &team.divisions).any(holds) {
            return out;
        }
        let mut counts = [[0usize; DIVISIONS]; TEAMS];
        let all = among(self.agents.len(), |id| self.thinks(id));
        let divisions = each(&all, |id| self.division(*id));
        for (team, division) in divisions.iter().flatten() {
            counts[*team][*division] += 1;
        }
        let mut ranks = [[0usize; DIVISIONS]; TEAMS];
        for (id, own) in all.iter().zip(divisions) {
            let Some((team, division)) = own else { continue };
            let orders = &self.teams[team].divisions[division];
            let leader = self.teams[team].leader.filter(|own| own != id);
            let from = match orders.movement {
                mordr::HOLD => orders.at,
                mordr::FOLLOW => leader.map(|own| self.agents.frame(own)),
                _ => None,
            };
            let Some(from) = from else { continue };
            let rank = ranks[team][division];
            ranks[team][division] += 1;
            let Ok(asked) = of.binary_search(id) else { continue };
            let count = counts[team][division];
            let (row, apart) = self.rows(team as i32, division as i32, orders, count);
            let (column, back) = (rank % row, rank / row);
            // Whoever follows stands behind his leader.
            let behind = back as f32 + if orders.movement == mordr::FOLLOW { 2.0 } else { 0.0 };
            let offset = Vec3::new(column as f32 - (row - 1) as f32 / 2.0, -behind, 0.0) * apart;
            out[asked] = Some(Frame { at: from.at + from.axes * offset, ..from });
        }
        out
    }

    /// The team of somebody and his division in it, if there are orders for it.
    fn division(&self, id: AgentId) -> Option<(usize, usize)> {
        let side = &self.agents.sides[id];
        let (team, division) =
            (usize::try_from(side.team).ok()?, usize::try_from(side.division).ok()?);
        (team < TEAMS && division < DIVISIONS).then_some((team, division))
    }

    /// How many of a division stand side by side, and how many metres from one to the next.
    fn rows(&self, team: i32, division: i32, orders: &Orders, count: usize) -> (usize, f32) {
        let place = usize::try_from(team).ok().zip(usize::try_from(division).ok());
        let told = place.and_then(|(team, division)| *self.asks.rows.get(team)?.get(division)?);
        told.unwrap_or_else(|| self.usual_rows(orders, count))
    }

    fn usual_rows(&self, orders: &Orders, count: usize) -> (usize, f32) {
        let row = match usize::try_from(orders.rows) {
            Ok(rows @ 1..) => count.div_ceil(rows).max(1),
            _ => self.thinking.row.max(1),
        };
        (row, self.thinking.apart * (1.0 + 0.25 * orders.apart.clamp(-2, 20) as f32))
    }

    /// Asks how the divisions stand whose people think now.
    fn ask_rows(&mut self) {
        if !self.asks.has(Rule::Rows) {
            return;
        }
        let mut counts: BTreeMap<(i32, i32), usize> = BTreeMap::new();
        for id in (0..self.agents.len()).filter(|id| self.thinks(*id)) {
            let side = &self.agents.sides[id];
            *counts.entry((side.team, side.division)).or_default() += 1;
        }
        for ((team, division), count) in counts {
            let place = usize::try_from(team).ok().zip(usize::try_from(division).ok());
            let orders = place.and_then(|(team, n)| self.teams.get(team)?.divisions.get(n));
            let Some((row, apart)) = orders.map(|orders| self.usual_rows(orders, count)) else {
                continue;
            };
            let about = [f64::from(team), f64::from(division), count as f64];
            let values = || about.into_iter().chain([row as f64, apart.into()]).collect();
            self.asks.ask(Rule::Rows, values);
        }
    }

    /// The divisions that charge, if anybody decides now: everybody of them in the order of how near he is to the enemy.
    fn in_order(&self, due: &[AgentId], glances: &[Glance]) -> Vec<Charge> {
        if due.is_empty() {
            return vec![];
        }
        let mut divisions = [const { [const { vec![] }; DIVISIONS] }; TEAMS];
        let mut sums = [(Vec3::ZERO, 0.0f32); TEAMS];
        let people = glances.iter().enumerate().filter(|(_, own)| own.is_alive && own.is_human);
        for (id, own) in people {
            if let Some(sum) = usize::try_from(own.team).ok().and_then(|team| sums.get_mut(team)) {
                *sum = (sum.0 + own.at, sum.1 + 1.0);
            }
            if let Some((team, division)) = own.charges {
                divisions[team][division].push((0.0, id, own.at));
            }
        }
        let all = divisions.into_iter().enumerate().flat_map(|(team, divisions)| {
            let all = divisions.into_iter().enumerate().filter(|(_, all)| !all.is_empty());
            all.map(move |(division, all)| (team, division, all))
        });
        let charges = each_hard(&all.collect::<Vec<_>>(), |(team, division, all)| {
            let own = &self.teams[*team];
            let enemies = own.relations.iter().zip(&sums).filter(|(relation, _)| **relation < 0);
            let (sum, count) =
                enemies.fold((Vec3::ZERO, 0.0), |sum, (_, own)| (sum.0 + own.0, sum.1 + own.1));
            if count == 0.0 {
                return None;
            }
            let middle = all.iter().map(|(.., at)| *at).sum::<Vec3>() / all.len() as f32;
            let orders = &own.divisions[*division];
            let (row, apart) = self.rows(*team as i32, *division as i32, orders, all.len());
            let ahead = (sum / count - middle).with_z(0.0).normalize_or(Vec3::Y);
            let mut all: Vec<_> =
                all.iter().map(|(_, id, at)| ((-ahead).dot(*at), *id, *at)).collect();
            all.par_sort_unstable_by(before);
            Some(Charge { all, middle, ahead, row, apart })
        });
        charges.into_iter().flatten().collect()
    }

    /// Where somebody goes: to a place, or to whom he goes for.
    pub fn goal(&self, id: AgentId) -> Option<Frame> {
        let target = self.agents.minds[id].move_target.filter(|other| self.agents.there[*other]);
        target.map(|other| self.agents.frame(other)).or(self.agents.thoughts[id].place)
    }

    /// The place of somebody in his division, if it holds one or follows its leader.
    pub fn place_in_division(&self, id: AgentId) -> Option<Frame> {
        self.places(&[id])[0]
    }

    /// Metres between two who stand side by side in a division.
    pub fn gap(&self, team: i64, division: i64) -> f32 {
        let is_in = |id: &AgentId| {
            let side = &self.agents.sides[*id];
            (i64::from(side.team), i64::from(side.division)) == (team, division) && self.thinks(*id)
        };
        let count = self.agents.iter().filter(is_in).count();
        let orders =
            self.team(team).and_then(|own| own.divisions.get(usize::try_from(division).ok()?));
        orders.map_or(0.0, |orders| self.rows(team as i32, division as i32, orders, count).1)
    }

    /// Whether somebody gets on or off a horse as he was told: `rordr_` in `header_mission_templates.py`. The second answer is
    /// the horse that he goes to for that.
    fn rides_as_told(&self, id: AgentId) -> (bool, Option<AgentId>) {
        const MOUNT: i32 = 1;
        const DISMOUNT: i32 = 2;
        let riding = self.agents.riding[id].horse.is_some();
        match self.orders(id).map_or(0, |orders| orders.riding) {
            MOUNT if !riding => {
                let near = |far: f32| self.horse_near(id, far);
                (near(GETS_ON[1]).is_some(), near(self.thinking.mounts))
            }
            DISMOUNT => (riding, None),
            _ => (false, None),
        }
    }

    /// Where somebody stands who gets on a horse: at the side of it that is nearer to him, as close as he gets to it. He looks
    /// at it.
    fn beside_horse(&self, at: Vec3, horse: AgentId) -> Frame {
        let own = self.agents.frame(horse);
        let side = own.axes.x_axis * own.axes.x_axis.dot(at - own.at).signum();
        let far = walking::WIDE[0] + horses::THICK[1];
        Frame::upright(own.at + side * far, yaw_to(-side))
    }

    /// Whether he stops his horse to get off it.
    fn stops_to_get_off(&self, id: AgentId) -> bool {
        self.agents.riding[id].horse.is_some()
            && self.orders(id).is_some_and(|orders| orders.riding == 2)
    }

    /// What somebody does at all, and whom he goes for, of whom `usual` is the nearest enemy.
    fn decides(&self, id: AgentId, usual: Option<AgentId>, place: Option<Frame>) -> Decision {
        let at = self.agents.at(id);
        let mut chance = self.chance(id);
        // Not everybody thinks in the same step.
        let wait = self.thinking.thinks * (0.75 + 0.5 * chance.draw());
        let mind = &self.agents.minds[id];
        let movement = self.orders(id).map_or(mordr::CHARGE, |orders| orders.movement);
        let asks = self.asks.has(Rule::Target);
        let told = self.agents.told[id].target.filter(|_| asks);
        let enemy = told.map_or(usual, |told| told.filter(|other| self.agents.is_alive(*other)));
        let enemy = enemy.filter(|_| self.agents.extras(id).is_none_or(|own| own.fights));
        let far = enemy.map_or(f32::MAX, |enemy| self.agents.at(enemy).distance(at));
        // Whoever is not alarmed does not care about enemies or orders.
        let is_alarmed = mind.alarmed;
        let enemy = enemy.filter(|_| is_alarmed);
        let near = enemy.filter(|_| far <= self.thinking.guards);
        let riding = self.agents.riding[id].horse.is_some();
        let (mounts, horse) = if is_alarmed { self.rides_as_told(id) } else { (false, None) };
        let fights = match (self.would_shoot(id, far), riding) {
            (true, false) => behavior::RANGED,
            (true, true) => behavior::RANGED_HORSEBACK,
            (false, true) => behavior::CHARGE_HORSEBACK,
            (false, false) => behavior::MELEE,
        };
        let charges = movement == mordr::CHARGE || mind.always_attacks;
        let (behavior, target, place) = if mind.flees || movement == mordr::RETREAT {
            let away = enemy.map_or(Vec3::NEG_Y, |enemy| at - self.agents.at(enemy));
            let away = away.with_z(0.0).normalize_or(Vec3::Y) * 100.0;
            let to = mind.flees_to.unwrap_or(at + away);
            (behavior::GO_TO_POS, None, Some(Frame::upright(to, yaw_to(to - at))))
        } else if let Some(to) = mind.goes {
            match near.filter(|_| mind.fights) {
                Some(enemy) => (fights, Some(enemy), None),
                None => (behavior::GO_TO_POS, None, Some(to)),
            }
        } else if !is_alarmed {
            (behavior::IDLE, None, None)
        } else if let Some(enemy) = if charges { enemy } else { near } {
            (fights, Some(enemy), None)
        } else if place.is_some() {
            (behavior::GO_TO_POS, None, place)
        } else if charges {
            (behavior::NO_ENEMIES, None, None)
        } else {
            (behavior::HOLD, None, None)
        };
        // He gets his horse first.
        let (behavior, target, place) = match horse.filter(|_| !mind.flees) {
            Some(horse) => (behavior::GO_TO_POS, None, Some(self.beside_horse(at, horse))),
            None => (behavior, target, place),
        };
        // A script may say what he does for a while.
        let own = self.agents.extras(id).and_then(|own| own.behaves);
        let kept =
            own.filter(|(_, until)| self.time < *until && !(mind.rethinks && until.is_infinite()));
        let is_free = own.is_some() && kept.is_none();
        let (behavior, target, place) = match kept.map(|(behavior, _)| behavior) {
            None => (behavior, target, place),
            Some(own @ (behavior::HOLD | behavior::NO_ENEMIES)) => (own, None, None),
            Some(own @ behavior::GO_TO_POS) => (own, None, mind.goes.or(place)),
            Some(own) => (own, enemy, None),
        };
        let weapon = self.chooses_weapon(id, Need::of(behavior), target, far, &mut chance);
        // Horses are too fast for places a few metres ahead.
        let keeps_row = target.is_some() && !riding && far > self.thinking.breaks;
        let goal = target.map(|other| self.agents.at(other)).or(place.map(|place| place.at));
        Decision {
            usual,
            behavior,
            target,
            place,
            goal,
            keeps_row,
            wait,
            chance,
            mounts,
            is_free,
            weapon,
        }
    }

    /// Lets somebody do what he has decided, and go this way, which he has found out for the weapon that he holds.
    fn decide(&mut self, id: AgentId, own: Decision, lane: Option<Lane>, way: Vec<Vec3>) {
        self.asks.ask(Rule::Target, || vec![id as f64, rules::number(own.usual)]);
        let flees = self.agents.minds[id].flees;
        self.asks.ask(Rule::Flee, || vec![id as f64, u8::from(flees).into()]);
        if own.mounts {
            self.agents.controls[id].carries = Some(Carry::Mount);
        }
        if own.is_free {
            self.agents.extras_mut(id).behaves = None;
        }
        let takes = own.weapon.as_ref().and_then(|weapon| weapon.takes);
        if takes.is_some() {
            self.wield(id, takes);
        }
        self.agents.ways[id] = if takes.is_some() { self.way_of(id, &own, lane) } else { way };
        let mind = &mut self.agents.minds[id];
        (mind.behavior, mind.rethinks) = (own.behavior, false);
        (mind.behavior_target, mind.move_target) = (own.target, own.target);
        let thought = &mut self.agents.thoughts[id];
        if thought.place != own.place || own.target.is_some() {
            thought.moves_at = self.time;
        }
        thought.drawn = own.chance.drawn;
        (thought.thinks_at, thought.place) = (self.time + f64::from(own.wait), own.place);
        if let Some(Chosen { need, told, wait, .. }) = own.weapon {
            (thought.need, thought.told, thought.chooses_at) = (need, told, self.time + wait);
        }
    }

    /// The points of the way of somebody to where he heads, the next one last.
    fn way_of(&self, id: AgentId, own: &Decision, lane: Option<Lane>) -> Vec<Vec3> {
        let at = self.agents.at(id);
        let mut way = own.goal.map_or(vec![], |goal| self.paths.way(at, goal));
        let lane = lane.filter(|_| own.keeps_row && !self.can_shoot(id));
        if let Some(Lane { beside, next }) = lane {
            way.iter_mut().for_each(|point| *point = self.paths.beside(*point, beside));
            if way.is_empty() && self.paths.way(at, next).is_empty() {
                way.push(next);
            }
        }
        way.reverse();
        way
    }

    /// The places of the best weapon of somebody for an enemy before him, and of one that shoots and has something to
    /// shoot.
    fn weapons(&self, id: AgentId) -> [Option<usize>; 2] {
        let kinds = &self.rules.items;
        let items = &self.agents.gear[id].items[..WEAPON_SLOTS];
        let kind = |place: usize| items[place].and_then(|item| item.of(kinds));
        let has = |what: ItemType| {
            let good = |n: usize| kind(n).is_some_and(|kind| kind.what == what);
            (0..items.len()).any(|n| good(n) && items[n].is_some_and(|item| item.ammo > 0))
        };
        let shoots = |place: &usize| match kind(*place).map(|kind| kind.what) {
            Some(ItemType::Bow) => has(ItemType::Arrows),
            Some(ItemType::Crossbow) => has(ItemType::Bolts),
            Some(ItemType::Pistol | ItemType::Musket) => has(ItemType::Bullets),
            Some(ItemType::Thrown) => items[*place].is_some_and(|item| item.ammo > 0),
            _ => false,
        };
        let points = |place: usize| {
            let kind = kind(place)?;
            use ItemType::{OneHanded, Polearm, TwoHanded};
            let near = matches!(kind.what, OneHanded | TwoHanded | Polearm);
            near.then(|| kind.swing.points.max(kind.thrust.points))
        };
        let best = (0..items.len()).filter_map(|place| Some((points(place)?, place)));
        // Of two as good, the one that he carries in front.
        let best = best.max_by_key(|(points, place)| (*points, WEAPON_SLOTS - place));
        [best.map(|(_, place)| place), (0..items.len()).find(shoots)]
    }

    /// Whether somebody fights an enemy so far away by shooting: if he can, as long as the other one is not close. Orders
    /// may forbid either.
    fn would_shoot(&self, id: AgentId, far: f32) -> bool {
        let [near, shoots] = self.weapons(id);
        // `wordr_` in `header_mission_templates.py`.
        let wants = match self.orders(id).map_or(0, |orders| orders.weapons) {
            2 => false,
            3 => true,
            _ => far > self.thinking.close,
        };
        shoots.is_some() && (wants || near.is_none())
    }

    /// Which weapon is right for what somebody does now, when that has changed, when he has got another order about his weapons,
    /// and now and then while he goes for somebody. Nobody puts his weapon away by himself.
    fn chooses_weapon(
        &self,
        id: AgentId,
        need: Need,
        target: Option<AgentId>,
        far: f32,
        chance: &mut Chance,
    ) -> Option<Chosen> {
        let thought = &self.agents.thoughts[id];
        let again = target.is_some() && self.time >= thought.chooses_at;
        let told = self.orders(id).map_or(0, |orders| orders.weapons);
        if !again && thought.need == need && thought.told == told {
            return None;
        }
        if self.agents.extras(id).is_some_and(|own| !own.switches) {
            return None;
        }
        // He finishes what he does, but stops drawing his bow if somebody is right before him.
        match self.agents.doing[id].attack {
            Attack::None => (),
            Attack::Readying | Attack::Reloading if far <= self.thinking.close => (),
            _ => return None,
        }
        let [near, shoots] = self.weapons(id);
        let wanted = match (told, need) {
            (2, _) | (0 | 1, Need::Near) => near.or(shoots),
            _ => shoots.or(near),
        };
        let held = self.agents.gear[id].held[0].map(usize::from);
        let takes = wanted.filter(|wanted| held != Some(*wanted));
        let wait = CHOOSES[0] + CHOOSES[1] * f64::from(chance.draw());
        Some(Chosen { takes, need, told, wait })
    }

    /// Metres from the middle of somebody to the end of his weapon, when he holds it out.
    fn reach(&self, id: AgentId) -> f32 {
        let kind = self.held(id).and_then(|item| item.of(&self.rules.items));
        ARM + kind.map_or(0.1, |kind| kind.length.clamp(0, 1000) as f32 / 100.0)
    }

    /// What somebody does next on his way. He does not wait for those before him, but makes his way past them.
    fn move_on(&self, id: AgentId, glances: &[Glance]) -> Moved {
        let Glance { at, target, rides, .. } = glances[id];
        let target =
            target.map(|target| target as usize).filter(|other| glances[*other].has_lived_on);
        let close = if rides { CLOSE_RIDING } else { CLOSE };
        let way = &self.agents.ways[id];
        let passed = way.iter().rev().take_while(|next| next.xy().distance(at.xy()) < close);
        let passed = passed.count();
        let next = way[..way.len() - passed].last().copied();
        let (control, beyond) = (self.agents.controls[id], self.agents.thoughts[id].beyond);
        let moved = Moved { control, passed, beyond };
        if rides {
            return self.ride_on(id, next, target, moved);
        }
        let (go, yaw) = if let Some(next) = next {
            (self.steps_to(id, next - at), Some(yaw_to(next - at)))
        } else if let Some(other) = target {
            let far = glances[other].at.distance(at);
            let reach = self.reach(id);
            let ahead = match () {
                () if self.can_shoot(id) => f32::from(u8::from(far > self.thinking.shoots)),
                () if far > reach * 0.85 => 1.0,
                // Too close for what he holds.
                () if far < reach * 0.4 => -1.0,
                () => 0.0,
            };
            (self.steps_to(id, (glances[other].at - at) * ahead), None)
        } else if let Some(place) = self.agents.thoughts[id].place {
            let way = (place.at - at).with_z(0.0);
            let far = way.length();
            let goes = control.go != Vec2::ZERO;
            match far > THERE[usize::from(goes)] {
                true => (self.steps_to(id, way), Some(yaw_to(way))),
                false => (Vec2::ZERO, Some(place.yaw())),
            }
        } else {
            (Vec2::ZERO, None)
        };
        // He loads his weapon where he is, if he cannot do that on his way.
        let held = target.and(self.held(id)).filter(|item| item.is_empty);
        let kind = held.and_then(|item| item.of(&self.rules.items));
        let loads =
            kind.is_some_and(|kind| self.loads_standing(kind)) && self.ammo_for(id).is_some();
        let go = if loads { Vec2::ZERO } else { go };
        let look = yaw.map_or(control.look, |yaw| Vec2::new(yaw, 0.0));
        Moved { control: Control { go, look, ..control }, ..moved }
    }

    /// The keys that somebody presses to get that way, whichever way his body points. He goes in one of eight directions.
    fn steps_to(&self, id: AgentId, way: Vec3) -> Vec2 {
        /// The part of the way to one side from which on he presses a key, and from which on he keeps it.
        const PRESSES: [f32; 2] = [0.45, 0.35];
        let own =
            Vec2::from_angle(-self.agents.bodies[id].yaw).rotate(way.xy().normalize_or_zero());
        let before = self.agents.controls[id].go;
        let key = |part: f32, before: f32| {
            let least = PRESSES[usize::from(before * part > 0.0)];
            if part.abs() > least { part.signum() } else { 0.0 }
        };
        Vec2::new(key(own.x, before.x), key(own.y, before.y))
    }

    /// A rider charges past his enemy, turns, and comes again. Whoever shoots keeps his distance and goes around.
    fn ride_on(
        &self,
        id: AgentId,
        next: Option<Vec3>,
        target: Option<AgentId>,
        mut moved: Moved,
    ) -> Moved {
        let at = self.agents.at(id);
        let target = target.filter(|other| self.agents.is_alive(*other));
        let goal = match (next, target, self.agents.thoughts[id].place) {
            (Some(next), ..) => Some(next),
            (_, Some(other), _) => {
                let theirs = self.agents.at(other);
                if self.can_shoot(id) {
                    let off = (at - theirs).with_z(0.0);
                    let around = Vec3::new(-off.y, off.x, 0.0).normalize_or(Vec3::X) * 15.0;
                    let far = off.normalize_or(Vec3::Y) * CIRCLES;
                    Some(theirs + far + around)
                } else {
                    let side = self.lance_side(id).unwrap_or((self.reach(id) * 0.6).min(1.2));
                    let (goal, beyond) = ride::past(at, theirs, moved.beyond, side);
                    moved.beyond = beyond;
                    Some(goal)
                }
            }
            (_, None, Some(place)) => Some(place.at).filter(|place| flat(*place, at) > 2.0),
            _ => None,
        };
        let goal = goal.filter(|_| !self.stops_to_get_off(id));
        moved.control.go = if goal.is_some() { Vec2::Y } else { Vec2::ZERO };
        if let Some(goal) = goal {
            moved.control.heading = Some(yaw_to(goal - at));
        }
        moved
    }

    /// Where those of these look who go for somebody else, if they do not look there already.
    fn look_at_targets(
        &self,
        some: &[AgentId],
        shoots: &[bool],
        glances: &[Glance],
    ) -> Vec<(AgentId, Vec2)> {
        let look = |(id, shoots): (&AgentId, &bool)| {
            Some((*id, self.look_at_target(*id, *shoots, glances)?))
        };
        let mut looks: Vec<(AgentId, Look)> = some.iter().zip(shoots).filter_map(look).collect();
        let mut aims: Vec<&mut Look> =
            looks.iter_mut().map(|(_, look)| look).filter(|look| look.aims.is_some()).collect();
        aims.chunks_mut(LANES).for_each(|some| self.aim(some));
        let looks = looks.iter().map(|(id, look)| (*id, Vec2::new(yaw_to(look.way), look.up)));
        looks.filter(|(id, look)| self.agents.controls[*id].look != *look).collect()
    }

    /// Where somebody looks who goes for somebody else, before he aims.
    fn look_at_target(&self, id: AgentId, shoots: bool, glances: &[Glance]) -> Option<Look> {
        let Glance { at, target, rides, .. } = glances[id];
        let other =
            target.map(|other| other as usize).filter(|other| glances[*other].has_lived_on)?;
        // On his way around something he looks where he goes.
        if !self.agents.ways[id].is_empty() {
            return None;
        }
        let theirs = &glances[other];
        let way = theirs.at - at;
        // Whoever sits on a horse looks down on those who stand, and they up to him.
        let high = |rides: bool| f32::from(u8::from(rides)) * SADDLE;
        let higher = way.z + high(theirs.rides) - high(rides);
        let up = higher.atan2(way.xy().length().max(0.5));
        let aims = shoots && self.agents.extras(id).is_none_or(|own| own.aims);
        let aims = aims.then(|| Aims {
            at,
            from: self.eyes_of(id),
            speed: self.shot_speed(id),
            target: theirs.at,
            moves: self.over_ground(other),
        });
        Some(Look { way, up, aims })
    }

    /// Lets up to [`LANES`] people aim at the chests of those for whom they go, and at where these will be by then.
    fn aim(&self, some: &mut [&mut Look]) {
        const CHEST: f32 = 1.2;
        let mut goes_on = [true; LANES];
        for _ in 0..2 {
            let shots = std::array::from_fn(|n| {
                let look = some.get(n).filter(|_| goes_on[n])?;
                let aims = look.aims?;
                let to = aims.at + look.way + Vec3::Z * CHEST;
                Some([aims.speed, flat(aims.from, to), to.z - aims.from.z])
            });
            let angles = self.shooting.aims(&shots);
            for ((look, angle), goes_on) in some.iter_mut().zip(angles).zip(&mut goes_on) {
                let Some(((up, time), aims)) = angle.zip(look.aims) else {
                    *goes_on = false;
                    continue;
                };
                (look.up, look.way) = (up, aims.target + aims.moves * time - aims.at);
            }
        }
    }

    /// From which side he strikes who has no reason for another one.
    fn usual_way(&self, id: AgentId, other: AgentId, chance: &mut Chance) -> Option<Way> {
        if self.can_shoot(id) {
            return Some(Way::Thrust);
        }
        let ways = self.ways(id);
        if self.agents.riding[id].horse.is_some() {
            // To the side where his enemy will be.
            let side = if self.aside(id, other) > 0.0 { Way::Left } else { Way::Right };
            if ways.contains(&side) {
                return Some(side);
            }
        }
        ways.get((chance.draw() * ways.len() as f32) as usize).copied()
    }

    /// Begins a strike, and chooses for how long he holds it.
    fn begin_strike(&self, hands: &mut Hands, way: Option<Way>) {
        hands.attack = way;
        hands.thought.holds = self.thinking.holds * hands.chance.draw();
        hands.thought.ready_since = None;
    }

    /// Strikes as somebody else has said, and asks him again. `begins` is whether he would begin now by himself.
    fn strike_as_told(&self, id: AgentId, other: AgentId, begins: bool, hands: &mut Hands) {
        if hands.attack.is_some() {
            return;
        }
        let told = self.agents.told[id].strike;
        hands.takes = told.is_some();
        if let Some(way) = told.flatten() {
            return self.begin_strike(hands, Some(way));
        }
        let usual = if begins { self.usual_way(id, other, &mut hands.chance) } else { None };
        hands.asks.push((Rule::Strike, vec![id as f64, other as f64, rules::way(usual)]));
    }

    /// What somebody does with his hands now: he strikes, parries, or neither. Nothing if it is all as before.
    fn use_hands(&self, id: AgentId, shoots: bool, glances: &[Glance]) -> Option<Hands> {
        let control = &self.agents.controls[id];
        let Glance { at, target, rides, .. } = glances[id];
        let target =
            target.map(|other| other as usize).filter(|other| glances[*other].has_lived_on);
        let far = target.map_or(0.0, |other| glances[other].at.distance(at));
        // Nothing comes of it as long as the other one is farther away than any weapon reaches.
        let rests =
            || self.agents.doing[id].attack == Attack::None && !self.agents.thoughts[id].strikes;
        let is_calm = (control.attack, control.parry) == (None, None);
        if far > TOO_FAR && is_calm && !rides && !shoots && rests() && !self.asks.has(Rule::Strike)
        {
            return None;
        }
        let mut hands = Hands {
            attack: control.attack,
            parry: control.parry,
            thought: self.agents.thoughts[id],
            chance: self.chance(id),
            takes: false,
            asks: vec![],
        };
        match target {
            Some(other) => self.strike_or_parry(id, other, shoots, &mut hands),
            None => (hands.attack, hands.parry) = (None, None),
        }
        hands.thought.drawn = hands.chance.drawn;
        let is_new = (hands.attack, hands.parry) != (control.attack, control.parry)
            || hands.takes
            || !hands.asks.is_empty()
            || hands.thought != self.agents.thoughts[id];
        is_new.then_some(hands)
    }

    fn strike_or_parry(&self, id: AgentId, other: AgentId, shoots: bool, hands: &mut Hands) {
        let now = self.time;
        let (at, theirs) = (self.agents.at(id), self.agents.at(other));
        let far = at.distance(theirs);
        // How far he has to turn to look at the other one.
        let off = || yaw_to(theirs - at) - self.agents.frame(id).yaw();
        let doing = &self.agents.doing[other];
        let comes = matches!(doing.attack, Attack::Readying | Attack::Releasing);
        let strike = doing.strikes.map(|(way, _)| way).filter(|_| comes);
        let begun = doing.begun;
        // The one who plays has no target that could be known.
        let at_me = || self.agents.minds[other].behavior_target == Some(id) || !self.thinks(other);
        let rides = self.agents.riding[id].horse.is_some();
        // Only riders care about how fast both come together.
        let toward = (theirs - at).normalize_or_zero();
        let meets = || self.over_ground(id) - self.over_ground(other);
        let closing = if rides { meets().dot(toward).max(0.0) } else { 0.0 };
        if let Some(way) = strike.filter(|_| !shoots && far < self.reach(other) + 0.5 && at_me()) {
            if hands.thought.seen != Some((other, begun)) {
                // Nobody tries it with a weapon that is not made for that.
                let weapon = self.held(id).filter(|_| self.shield(id).is_none());
                let weapon = weapon.and_then(|own| own.of(&self.rules.items));
                let can = !weapon.is_some_and(|kind| kind.has(itp::NO_PARRY));
                let usual = (hands.chance.draw() < self.thinking.parries && can).then_some(way);
                let asks = self.asks.has(Rule::Parry);
                if asks {
                    let about = [id as f64, other as f64, way as u8 as f64, rules::way(usual)];
                    hands.asks.push((Rule::Parry, about.into()));
                }
                hands.thought.seen = Some((other, begun));
                // Whoever else decides that says so before the next step.
                hands.thought.parries = usual.filter(|_| !asks);
            }
            if let Some(parries) = hands.thought.parries {
                (hands.attack, hands.parry) = (None, Some(parries));
                return;
            }
        }
        hands.parry = None;
        // The lance does it by itself as long as he gallops.
        if self.is_couching(id) {
            hands.attack = None;
            return;
        }
        let doing = &self.agents.doing[id];
        let kind = self.held(id).and_then(|item| item.of(&self.rules.items));
        let ready = kind.filter(|_| shoots).map_or(1.0, |kind| self.shoots_from(kind.what));
        let (attack, is_ready) = (doing.attack, doing.channels[1].progress >= ready);
        // A strike is where it hits after about a third of a second.
        let reach = self.reach(id);
        let comes_near = far < (closing * 0.33 + reach * 0.5).max(reach);
        match attack {
            Attack::Readying => {
                let thought = &mut hands.thought;
                thought.strikes = true;
                let since = is_ready.then(|| *thought.ready_since.get_or_insert(now));
                // Whoever rides waits until it will hit.
                let aims = match rides {
                    true => shoots || comes_near,
                    false => !shoots || off().cos() > 0.98,
                };
                if aims && since.is_some_and(|since| now - since >= f64::from(thought.holds)) {
                    hands.attack = None;
                }
            }
            Attack::None => {
                if std::mem::take(&mut hands.thought.strikes) {
                    let rest = self.thinking.rests * hands.chance.draw();
                    hands.thought.strikes_at = now + f64::from(rest);
                }
                let reach = if shoots { self.thinking.shoots } else { reach };
                let comes = if rides && !shoots { closing * 0.8 } else { 0.0 };
                // From a horse he strikes to both sides, and begins before he is there.
                let begins = now >= hands.thought.strikes_at
                    && far <= reach * 1.1 + comes
                    && off().cos() > if rides { -0.3 } else { 0.85 };
                if self.asks.has(Rule::Strike) {
                    self.strike_as_told(id, other, begins, hands);
                } else if !begins {
                    hands.attack = None;
                } else if hands.attack.is_none() {
                    let way = self.usual_way(id, other, &mut hands.chance);
                    self.begin_strike(hands, way);
                }
            }
            _ => {
                hands.thought.strikes = true;
                hands.attack = None;
            }
        }
    }

    /// Takes away whoever flees and has got to the edge of the scene.
    pub(crate) fn let_go(&mut self) {
        let [low, high] = self.bounds;
        if low.cmpge(high).any() {
            return;
        }
        let gets_away = |mission: &Self, id: AgentId| {
            let at = mission.agents.at(id).xy();
            let out = at.cmplt(low + 1.0).any() || at.cmpgt(high - 1.0).any();
            out && mission.thinks(id) && mission.agents.minds[id].flees
        };
        for id in among(self.agents.len(), |id| gets_away(self, id)) {
            if gets_away(self, id) {
                self.agents.lives[id].status = Status::Routed;
                self.note(id, Handled::Routed);
                self.agents.there[id] = false;
                // His horse goes with him, and its rider with a horse.
                let riding = self.agents.riding[id];
                for other in [riding.horse, riding.rider].into_iter().flatten() {
                    if std::mem::replace(&mut self.agents.there[other], false) {
                        self.agents.lives[other].status = Status::Routed;
                        self.note(other, Handled::Routed);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hundred people of each of two teams, here and there on 120 metres of ground.
    fn field() -> Field {
        let place = |n: usize| {
            let [x, y] = [n * 37 % 121, n * 71 % 119].map(|v| v as f32 * 1.01);
            Vec3::new(x - 60.0, y - 60.0, 0.0)
        };
        let mut field = Field::default();
        // What was there before is forgotten.
        field.fill((0..50).map(|n| (n, 1, Vec3::ZERO, true)));
        field.fill((0..200).map(|n| (n, (n % 2) as i32, place(n), false)));
        field
    }

    #[test]
    fn the_nearest_enemy_is_the_same_one_if_it_is_found_out_later_how_many_go_for_each() {
        let field = field();
        let at = Vec3::new(3.0, 4.0, 0.0);
        let find =
            |more: &dyn Fn(AgentId) -> f32| field.nearest(at, |team| team == 1, |_| true, more);
        let nobody = find(&|_| 0.0);
        let nearest = nobody.first().unwrap();
        // All who are close have somebody who goes for them already.
        for crowd in [0, 1, 2, 7, 14] {
            let near: Vec<AgentId> =
                nobody.0.iter().flatten().take(crowd).map(|own| own.id).collect();
            let more = |other: AgentId| if near.contains(&other) { 50.0 } else { 0.0 };
            assert_eq!(nobody.best(more), Some(find(&more).first()), "{crowd}");
            assert_eq!(nobody.best(more) == Some(Some(nearest)), crowd == 0);
        }
        // With as many as that it has to be looked for again.
        assert_eq!(nobody.best(|_| 50.0), None);
        // Nobody is there of a team that has nobody.
        assert_eq!(
            field.nearest(at, |team| team == 2, |_| true, |_| 0.0).best(|_| 9.0),
            Some(None)
        );
    }
}
