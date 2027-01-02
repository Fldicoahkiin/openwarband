//! What people do by themselves: whom they go for, where they stand, when they strike and parry.
//!
//! As in the original, everybody has clocks for what he does at all, for where he goes, and for his hands.
//! What he does at all is one of the `aisb_` in `header_mission_templates.py`. How long the clocks take, and by
//! which rules he strikes and parries, is not known. All of that is a parameter.

use crate::{
    Act, AgentId, Attack, Carry, Frame, Ground, Handled, ItemType, Kind, Mission, Orders, Rule,
    Status, TEAMS, WEAPON_SLOTS, Way, itp, ride, rules,
    shoot::flat,
    step::{Squares, each},
};
use glam::{Affine3A, Quat, Vec2, Vec3, Vec3Swizzles};
use openwarband_table::{Origin, Parameter, Parameters, say};
use std::collections::{BTreeMap, HashMap};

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

pub static THINKING: [Parameter; 16] = [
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
    Parameter::number("ai.room", 0.85, [0.0, 100.0], Origin::Unknown, || {
        say!(
            "Metres within which somebody of his own who stands right in front of him makes him wait.",
            "自己人站在正前方多少米以内时，他停在后面等。"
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
    pub room: f32,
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
            room: number("ai.room"),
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
struct Field {
    squares: Vec<Square>,
    /// Which one it is, by its place and its team.
    known: HashMap<([i32; 2], i32), usize>,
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
/// So many squares of the ground count as much as one head for those who look around.
const SQUARES: usize = 64;

/// Seconds after which he chooses his weapon again while he goes for somebody, and how many more at most by chance.
const CHOOSES: [f64; 2] = [10.0, 20.0];

impl Field {
    /// The last value of each one says whether he is alarmed.
    fn new(people: impl Iterator<Item = (AgentId, i32, Vec3, bool)>) -> Self {
        let mut known: HashMap<([i32; 2], i32), usize> = HashMap::new();
        let mut squares: Vec<Square> = vec![];
        for (id, team, place, is_alarmed) in people {
            let at = [place.x, place.y].map(|v| (v / WIDE).floor() as i32);
            let square = *known.entry((at, team)).or_insert_with(|| {
                let (people, low, high) = (vec![], place, place);
                squares.push(Square { at, team, people, low, high, is_alarmed: false });
                squares.len() - 1
            });
            let square = &mut squares[square];
            square.people.push((id, place));
            square.is_alarmed |= is_alarmed;
            (square.low, square.high) = (square.low.min(place), square.high.max(place));
        }
        Self { squares, known }
    }

    /// The nearest one who will do, with so many metres more for each as `more` says. Of two who are as near,
    /// the one with the lower number. Nobody is looked at whose team does not come into question.
    fn nearest(
        &self,
        at: Vec3,
        teams: impl Fn(i32) -> bool,
        good: impl Fn(AgentId) -> bool,
        more: impl Fn(AgentId) -> f32,
    ) -> Option<AgentId> {
        let squares = self.squares.iter().enumerate().filter(|(_, square)| teams(square.team));
        let mut order: Vec<(f32, usize)> = squares
            .map(|(n, square)| {
                let low = Vec2::from(square.at.map(|v| v as f32 * WIDE));
                let inside = at.xy().clamp(low, low + WIDE);
                (inside.distance_squared(at.xy()), n)
            })
            .collect();
        order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let mut best: Option<(f32, AgentId)> = None;
        for (least, n) in order {
            if best.is_some_and(|(far, _)| least.sqrt() > far) {
                break;
            }
            for &(id, place) in &self.squares[n].people {
                let far = place.distance(at) + more(id);
                if best.is_none_or(|own| (far, id) < own) && good(id) {
                    best = Some((far, id));
                }
            }
        }
        best.map(|(_, id)| id)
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
        let squares = known.filter_map(|key| Some(&self.squares[*self.known.get(&key)?]));
        let mut people = squares.filter(|square| square.is_alarmed).flat_map(|own| &own.people);
        people.any(|(id, place)| place.distance(at) <= far && good(*id))
    }

    /// The teams that have somebody.
    fn teams(&self) -> Vec<i32> {
        let mut teams: Vec<i32> = self.squares.iter().map(|square| square.team).collect();
        teams.sort_unstable();
        teams.dedup();
        teams
    }
}

/// What somebody has found who looks for an enemy. If there was no time for all of them, it is at how many he has looked.
enum Looked {
    Enemy,
    Nobody,
    SoFar(usize),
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

    /// Everybody who lives, by where he is.
    fn field(&self) -> Field {
        let agents = &self.agents;
        let people =
            agents.iter().filter(|id| agents.is_alive(*id) && agents.kinds[*id] == Kind::Human);
        let known = |id: AgentId| {
            (id, agents.sides[id].team, agents.frame(id).at, agents.minds[id].alarmed)
        };
        Field::new(people.map(known))
    }

    /// Lets these look around whom nothing has alarmed so far. An enemy whom somebody sees alarms him, and so does a friend
    /// nearby who is alarmed already. Then he makes up his mind at once. Nobody gets calm again.
    fn look_around(&mut self, quiet: &[AgentId], field: &Field, ground: &dyn Ground) {
        let teams = field.teams();
        let any = self.has_relations();
        // For each team, its friends, and the squares with its enemies.
        let mut known: BTreeMap<i32, (Vec<i32>, Vec<usize>)> = BTreeMap::new();
        for id in quiet {
            let own = self.agents.sides[*id].team;
            known.entry(own).or_insert_with(|| {
                let is = |other: i32| self.relation_of_teams(own, other);
                let friends = teams.iter().copied().filter(|other| any || is(*other) > 0);
                let squares = field.squares.iter().enumerate();
                let enemies = squares.filter(|(_, square)| any || is(square.team) < 0);
                (friends.collect(), enemies.map(|(n, _)| n).collect())
            });
        }
        let hears = |id: AgentId| {
            let (friends, _) = &known[&self.agents.sides[id].team];
            let is_alarmed = |other: AgentId| {
                other != id && self.agents.minds[other].alarmed && self.relation(id, other) > 0
            };
            field.has_alarmed(self.agents.frame(id).at, HEARS, friends, is_alarmed)
        };
        let now = self.time;
        let is_due = |own: &Self, id: AgentId| own.agents.thoughts[id].looks_at <= now;
        let (mut alarmed, others): (Vec<AgentId>, Vec<AgentId>) =
            quiet.iter().copied().partition(|id| is_due(self, *id) && hears(*id));
        // Only looking for enemies takes long. Whoever does not get done goes on in the next step.
        let is_there =
            |id: &AgentId| self.agents.kinds[*id] == Kind::Human && self.agents.is_alive(*id);
        let is_usual = self.agents.iter().filter(is_there).nth(USUAL).is_none();
        let mut left = if is_usual { usize::MAX } else { self.thinking.looks };
        let mut heads = vec![None; self.agents.len()];
        let first = others.partition_point(|id| *id < self.looks_next);
        for &id in others[first..].iter().chain(&others[..first]) {
            let before = self.agents.thoughts[id].looked.unwrap_or(0);
            let looked = match left {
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
        for id in alarmed {
            let mind = &mut self.agents.minds[id];
            (mind.alarmed, mind.rethinks) = (true, true);
        }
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
        let at = self.agents.frame(id).at;
        *left = left.saturating_sub(squares.len() / SQUARES);
        let away = |n: usize| {
            let Square { low, high, .. } = field.squares[n];
            (at.clamp(low, high).distance(at), n)
        };
        let mut order: Vec<(f32, usize)> =
            squares.iter().map(|n| away(*n)).filter(|(away, _)| *away <= SEES).collect();
        // Where his head is takes long to find out.
        if order.is_empty() {
            return Looked::Nobody;
        }
        let eyes = self.eyes(id);
        order.retain(|(_, n)| {
            let Square { low, high, .. } = field.squares[*n];
            let radius = low.distance(high) / 2.0 + REACHES;
            eyes.may_face((low + high) / 2.0 + Vec3::Z * MIDDLE, radius)
        });
        order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let people = order.iter().flat_map(|(_, n)| &field.squares[*n].people);
        let may_see = |(other, place): &&(AgentId, Vec3)| {
            *other != id
                && self.relation(id, *other) < 0
                && place.distance(at) <= SEES
                && eyes.may_face(*place + Vec3::Z * MIDDLE, REACHES)
        };
        let mut people = people.filter(may_see).map(|(other, _)| *other).skip(before).peekable();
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
        self.agents.frame(id).at + Vec3::Z * high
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
    pub(crate) fn think(&mut self, ground: &dyn Ground) {
        let now = self.time;
        let all: Vec<AgentId> = (0..self.agents.len()).filter(|id| self.thinks(*id)).collect();
        let is_quiet = |id: &AgentId| {
            let thought = &self.agents.thoughts[*id];
            !self.agents.minds[*id].alarmed && (thought.looks_at <= now || thought.looked.is_some())
        };
        let quiet: Vec<AgentId> = all.iter().copied().filter(is_quiet).collect();
        let field = (!quiet.is_empty()).then(|| self.field());
        if let Some(field) = &field {
            self.look_around(&quiet, field, ground);
        }
        let due = |id: &AgentId| {
            self.agents.thoughts[*id].thinks_at <= now || self.agents.minds[*id].rethinks
        };
        let due: Vec<AgentId> = all.iter().copied().filter(due).collect();
        if !due.is_empty() {
            let field = field.unwrap_or_else(|| self.field());
            self.ask_rows();
            let (places, lanes) = (self.places(), self.lanes());
            // How many go for whom.
            let mut taken = vec![0u32; self.agents.len()];
            let targets = |mission: &Self, id: AgentId| mission.agents.minds[id].behavior_target;
            for target in all.iter().filter_map(|id| targets(self, *id)) {
                taken.get_mut(target).into_iter().for_each(|n| *n += 1);
            }
            for id in due {
                let before = targets(self, id);
                before.and_then(|target| taken.get_mut(target)).into_iter().for_each(|n| *n -= 1);
                self.decide(id, &field, &taken, places.get(&id).copied(), lanes[id]);
                let after = targets(self, id);
                after.and_then(|target| taken.get_mut(target)).into_iter().for_each(|n| *n += 1);
            }
        }
        let own = all.iter().map(|id| (*id, self.agents.frame(*id).at));
        let squares = Squares::new(own, self.thinking.room.max(1.0) * 2.0);
        for &id in &all {
            if self.agents.thoughts[id].moves_at <= now {
                self.agents.thoughts[id].moves_at = now + f64::from(self.thinking.moves);
                self.move_on(id);
                self.queue(id, &squares);
            }
        }
        let looks = each(&all, |id| self.look_at_target(*id));
        for (id, look) in all.into_iter().zip(looks) {
            let control = &mut self.agents.controls[id];
            control.look = look.unwrap_or(control.look);
            self.use_hands(id);
        }
        self.act_as_told();
    }

    /// Whoever got something to do with his hands from a script does that.
    fn act_as_told(&mut self) {
        let now = self.time;
        for id in 0..self.agents.len() {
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
            let at = self.agents.frame(id).at;
            let fights = |other: &AgentId| {
                self.agents.kinds[*other] == Kind::Human
                    && self.agents.is_alive(*other)
                    && self.relation(id, *other) < 0
            };
            let enemies = self.agents.iter().filter(fights);
            let far = |other: AgentId| self.agents.frame(other).at.distance_squared(at);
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

    /// Where everybody stands whose division holds a place or follows its leader.
    fn places(&self) -> HashMap<AgentId, Frame> {
        let mut counts: HashMap<(i32, i32), usize> = HashMap::new();
        for id in (0..self.agents.len()).filter(|id| self.thinks(*id)) {
            let side = &self.agents.sides[id];
            *counts.entry((side.team, side.division)).or_default() += 1;
        }
        let mut ranks: HashMap<(i32, i32), usize> = HashMap::new();
        let mut out = HashMap::new();
        for id in (0..self.agents.len()).filter(|id| self.thinks(*id)) {
            let Some(orders) = self.orders(id) else { continue };
            let side = &self.agents.sides[id];
            let leader = self.team(side.team.into()).and_then(|team| team.leader);
            let follows = orders.movement == mordr::FOLLOW;
            let from = match orders.movement {
                mordr::HOLD => orders.at,
                mordr::FOLLOW => leader.filter(|own| *own != id).map(|own| self.agents.frame(own)),
                _ => None,
            };
            let Some(from) = from else { continue };
            let rank = ranks.entry((side.team, side.division)).or_default();
            let count = counts.get(&(side.team, side.division)).copied().unwrap_or(1);
            let (row, apart) = self.rows(side.team, side.division, orders, count);
            let (column, back) = (*rank % row, *rank / row);
            *rank += 1;
            // Whoever follows stands behind his leader.
            let behind = back as f32 + if follows { 2.0 } else { 0.0 };
            let offset = Vec3::new(column as f32 - (row - 1) as f32 / 2.0, -behind, 0.0) * apart;
            out.insert(id, Frame { at: from.at + from.axes * offset, ..from });
        }
        out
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

    /// How everybody goes who charges, so that a division comes side by side. Those who are nearest to the enemy are the first row, and nobody crosses the way of another one.
    fn lanes(&self) -> Vec<Option<Lane>> {
        let mut divisions: BTreeMap<(i32, i32), Vec<AgentId>> = BTreeMap::new();
        let mut sums = [(Vec3::ZERO, 0.0f32); TEAMS];
        for id in self.agents.iter().filter(|id| self.agents.is_alive(*id)) {
            if self.agents.kinds[id] != Kind::Human {
                continue;
            }
            let side = &self.agents.sides[id];
            if let Some(sum) = usize::try_from(side.team).ok().and_then(|team| sums.get_mut(team)) {
                *sum = (sum.0 + self.agents.frame(id).at, sum.1 + 1.0);
            }
            let charges = self.orders(id).is_some_and(|orders| orders.movement == mordr::CHARGE);
            if charges && self.thinks(id) {
                divisions.entry((side.team, side.division)).or_default().push(id);
            }
        }
        let mut out = vec![None; self.agents.len()];
        for ((team, division), all) in divisions {
            let Some(own) = usize::try_from(team).ok().and_then(|team| self.teams.get(team)) else {
                continue;
            };
            let enemies = own.relations.iter().zip(&sums).filter(|(relation, _)| **relation < 0);
            let (sum, count) =
                enemies.fold((Vec3::ZERO, 0.0), |sum, (_, own)| (sum.0 + own.0, sum.1 + own.1));
            let Some(orders) = all.first().and_then(|id| self.orders(*id)) else { continue };
            if count == 0.0 {
                continue;
            }
            let at = |id: &AgentId| self.agents.frame(*id).at;
            let middle = all.iter().map(at).sum::<Vec3>() / all.len() as f32;
            let ahead = (sum / count - middle).with_z(0.0).normalize_or(Vec3::Y);
            let right = Vec3::new(ahead.y, -ahead.x, 0.0);
            let (row, apart) = self.rows(team, division, orders, all.len());
            // Everybody with how far he is along a way.
            let mut all: Vec<(f32, AgentId)> =
                all.iter().map(|id| ((-ahead).dot(at(id)), *id)).collect();
            let sort = |all: &mut [(f32, AgentId)]| {
                all.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            };
            sort(&mut all);
            for row in all.chunks_mut(row) {
                row.iter_mut().for_each(|(along, id)| *along = right.dot(at(id)));
                sort(row);
                let half = (row.len() - 1) as f32 / 2.0;
                for (n, (_, id)) in row.iter().enumerate() {
                    let beside = right * (n as f32 - half) * apart;
                    let along = ahead.dot(at(id) - middle) + SPREADS;
                    let next = (middle + beside + ahead * along).with_z(at(id).z);
                    out[*id] = Some(Lane { beside, next });
                }
            }
        }
        out
    }

    /// Where somebody goes: to a place, or to whom he goes for.
    pub fn goal(&self, id: AgentId) -> Option<Frame> {
        let target = self.agents.minds[id].move_target.filter(|other| self.agents.there[*other]);
        target.map(|other| self.agents.frame(other)).or(self.agents.thoughts[id].place)
    }

    /// The place of somebody in his division, if it holds one or follows its leader.
    pub fn place_in_division(&self, id: AgentId) -> Option<Frame> {
        self.places().get(&id).copied()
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

    /// Gets on or off a horse as he was told: `rordr_` in `header_mission_templates.py`. The answer is the horse
    /// that he goes to for that.
    fn ride_as_told(&mut self, id: AgentId) -> Option<AgentId> {
        const MOUNT: i32 = 1;
        const DISMOUNT: i32 = 2;
        let riding = self.agents.riding[id].horse.is_some();
        match self.orders(id).map_or(0, |orders| orders.riding) {
            MOUNT if !riding => {
                if self.horse_near(id, self.walking.uses).is_some() {
                    self.agents.controls[id].carries = Some(Carry::Mount);
                }
                self.horse_near(id, self.thinking.mounts)
            }
            DISMOUNT if riding => {
                self.agents.controls[id].carries = Some(Carry::Mount);
                None
            }
            _ => None,
        }
    }

    /// Whether he stops his horse to get off it.
    fn stops_to_get_off(&self, id: AgentId) -> bool {
        self.agents.riding[id].horse.is_some()
            && self.orders(id).is_some_and(|orders| orders.riding == 2)
    }

    /// What he does at all, and whom he goes for. `taken` says how many others go for whom.
    fn decide(
        &mut self,
        id: AgentId,
        field: &Field,
        taken: &[u32],
        place: Option<Frame>,
        lane: Option<Lane>,
    ) {
        let at = self.agents.frame(id).at;
        // Not everybody thinks in the same step.
        let wait = self.thinking.thinks * (0.75 + 0.5 * self.draw(id));
        let mind = self.agents.minds[id];
        let movement = self.orders(id).map_or(mordr::CHARGE, |orders| orders.movement);
        let is_enemy = |other: AgentId| other != id && self.relation(id, other) < 0;
        let crowded = |other: AgentId| taken[other] as f32 * self.thinking.shares;
        // Single people may be enemies whatever their teams are.
        let own_team = self.agents.sides[id].team;
        let teams = |team: i32| self.has_relations() || self.relation_of_teams(own_team, team) < 0;
        let usual = field.nearest(at, teams, is_enemy, crowded);
        let asks = self.asks.ask(Rule::Target, || vec![id as f64, rules::number(usual)]);
        let told = self.agents.told[id].target.filter(|_| asks);
        let enemy = told.map_or(usual, |told| told.filter(|other| self.agents.is_alive(*other)));
        self.asks.ask(Rule::Flee, || vec![id as f64, u8::from(mind.flees).into()]);
        let enemy = enemy.filter(|_| self.agents.extras(id).is_none_or(|own| own.fights));
        let far = enemy.map_or(f32::MAX, |enemy| self.agents.frame(enemy).at.distance(at));
        // Whoever is not alarmed does not care about enemies or orders.
        let is_alarmed = self.agents.minds[id].alarmed;
        let enemy = enemy.filter(|_| is_alarmed);
        let near = enemy.filter(|_| far <= self.thinking.guards);
        let riding = self.agents.riding[id].horse.is_some();
        let horse = if is_alarmed { self.ride_as_told(id) } else { None };
        let fights = match (self.would_shoot(id, far), riding) {
            (true, false) => behavior::RANGED,
            (true, true) => behavior::RANGED_HORSEBACK,
            (false, true) => behavior::CHARGE_HORSEBACK,
            (false, false) => behavior::MELEE,
        };
        let charges = movement == mordr::CHARGE || mind.always_attacks;
        let (behavior, target, place) = if mind.flees || movement == mordr::RETREAT {
            let away = enemy.map_or(Vec3::NEG_Y, |enemy| at - self.agents.frame(enemy).at);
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
            Some(horse) => (behavior::GO_TO_POS, None, Some(self.agents.frame(horse))),
            None => (behavior, target, place),
        };
        // A script may say what he does for a while.
        let own = self.agents.extras(id).and_then(|own| own.behaves);
        let kept =
            own.filter(|(_, until)| self.time < *until && !(mind.rethinks && until.is_infinite()));
        if own.is_some() && kept.is_none() {
            self.agents.extras_mut(id).behaves = None;
        }
        let (behavior, target, place) = match kept.map(|(behavior, _)| behavior) {
            None => (behavior, target, place),
            Some(own @ (behavior::HOLD | behavior::NO_ENEMIES)) => (own, None, None),
            Some(own @ behavior::GO_TO_POS) => (own, None, mind.goes.or(place)),
            Some(own) => (own, enemy, None),
        };
        self.choose_weapon(id, Need::of(behavior), target, far);
        let mind = &mut self.agents.minds[id];
        (mind.behavior, mind.rethinks) = (behavior, false);
        (mind.behavior_target, mind.move_target) = (target, target);
        let thought = &mut self.agents.thoughts[id];
        if thought.place != place || target.is_some() {
            thought.moves_at = self.time;
        }
        (thought.thinks_at, thought.place) = (self.time + f64::from(wait), place);
        // Horses are too fast for places a few metres ahead.
        let keeps_row =
            target.is_some() && !riding && far > self.thinking.breaks && !self.can_shoot(id);
        let lane = lane.filter(|_| keeps_row);
        let goal = target.map(|other| self.agents.frame(other).at).or(place.map(|place| place.at));
        let mut way = goal.map_or(vec![], |goal| self.paths.way(at, goal));
        if let Some(Lane { beside, next }) = lane {
            way.iter_mut().for_each(|point| *point = self.paths.beside(*point, beside));
            if way.is_empty() && self.paths.way(at, next).is_empty() {
                way.push(next);
            }
        }
        self.agents.ways[id] = way.into_iter().rev().collect();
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

    /// Takes the weapon that is right for what somebody does now, when that has changed, when he has got another order
    /// about his weapons, and now and then while he goes for somebody. Nobody puts his weapon away by himself.
    fn choose_weapon(&mut self, id: AgentId, need: Need, target: Option<AgentId>, far: f32) {
        let thought = &self.agents.thoughts[id];
        let again = target.is_some() && self.time >= thought.chooses_at;
        let weapons = self.orders(id).map_or(0, |orders| orders.weapons);
        if !again && thought.need == need && thought.told == weapons {
            return;
        }
        if self.agents.extras(id).is_some_and(|own| !own.switches) {
            return;
        }
        // He finishes what he does, but stops drawing his bow if somebody is right before him.
        match self.agents.doing[id].attack {
            Attack::None => (),
            Attack::Readying | Attack::Reloading if far <= self.thinking.close => (),
            _ => return,
        }
        let [near, shoots] = self.weapons(id);
        let wanted = match (weapons, need) {
            (2, _) | (0 | 1, Need::Near) => near.or(shoots),
            _ => shoots.or(near),
        };
        let held = self.agents.gear[id].held[0].map(usize::from);
        if let Some(wanted) = wanted.filter(|wanted| held != Some(*wanted)) {
            self.wield(id, Some(wanted));
        }
        let wait = CHOOSES[0] + CHOOSES[1] * f64::from(self.draw(id));
        let thought = &mut self.agents.thoughts[id];
        (thought.need, thought.told, thought.chooses_at) = (need, weapons, self.time + wait);
    }

    /// Metres from the middle of somebody to the end of his weapon, when he holds it out.
    fn reach(&self, id: AgentId) -> f32 {
        let kind = self.held(id).and_then(|item| item.of(&self.rules.items));
        ARM + kind.map_or(0.1, |kind| kind.length.clamp(0, 1000) as f32 / 100.0)
    }

    fn move_on(&mut self, id: AgentId) {
        let at = self.agents.frame(id).at;
        let target = self.agents.minds[id].behavior_target;
        let rides = self.agents.riding[id].horse.is_some();
        let close = if rides { CLOSE_RIDING } else { CLOSE };
        while self.agents.ways[id].last().is_some_and(|next| next.xy().distance(at.xy()) < close) {
            self.agents.ways[id].pop();
        }
        if rides {
            return self.ride_on(id, target);
        }
        let next = self.agents.ways[id].last().copied();
        let (go, yaw) = if let Some(next) = next {
            (Vec2::Y, Some(yaw_to(next - at)))
        } else if let Some(other) = target.filter(|other| self.agents.is_alive(*other)) {
            let far = self.agents.frame(other).at.distance(at);
            let reach = self.reach(id);
            let ahead = match () {
                () if self.can_shoot(id) => f32::from(u8::from(far > self.thinking.shoots)),
                () if far > reach * 0.85 => 1.0,
                // Too close for what he holds.
                () if far < reach * 0.4 => -1.0,
                () => 0.0,
            };
            (Vec2::Y * ahead, None)
        } else if let Some(place) = self.agents.thoughts[id].place {
            let way = (place.at - at).with_z(0.0);
            let far = way.length();
            match far > 0.5 {
                true => (Vec2::Y * (far / 2.0).min(1.0), Some(yaw_to(way))),
                false => (Vec2::ZERO, Some(place.yaw())),
            }
        } else {
            (Vec2::ZERO, None)
        };
        let control = &mut self.agents.controls[id];
        control.go = go;
        if let Some(yaw) = yaw {
            control.look = Vec2::new(yaw, 0.0);
        }
    }

    /// Whoever has somebody of his own right in front of him waits behind him. Nobody goes around: that is how
    /// people crowd in the original, see `docs/measurements.md`.
    fn queue(&mut self, id: AgentId, squares: &Squares) {
        if self.agents.controls[id].go.y <= 0.5 {
            return;
        }
        let (own, room) = (self.agents.frame(id), self.thinking.room);
        let ahead = Vec2::from_angle(self.agents.controls[id].look.x).rotate(Vec2::Y);
        let blocks = |other: AgentId| {
            let off = (self.agents.frame(other).at - own.at).xy();
            let far = off.dot(ahead);
            // Those who run on are out of his way soon.
            let stands = self.agents.bodies[other].speed.length() < 1.0;
            far > 0.0 && stands && off.length() < room && off.perp_dot(ahead).abs() < room * 0.6
        };
        let mut near = squares.near(own.at).filter(|other| *other != id);
        if near.any(|other| self.relation(id, other) > 0 && blocks(other)) {
            self.agents.controls[id].go = Vec2::ZERO;
        }
    }

    /// A rider charges past his enemy, turns, and comes again. Whoever shoots keeps his distance and goes around.
    fn ride_on(&mut self, id: AgentId, target: Option<AgentId>) {
        let at = self.agents.frame(id).at;
        let next = self.agents.ways[id].last().copied();
        let target = target.filter(|other| self.agents.is_alive(*other));
        let goal = match (next, target, self.agents.thoughts[id].place) {
            (Some(next), ..) => Some(next),
            (_, Some(other), _) => {
                let theirs = self.agents.frame(other).at;
                if self.can_shoot(id) {
                    let off = (at - theirs).with_z(0.0);
                    let around = Vec3::new(-off.y, off.x, 0.0).normalize_or(Vec3::X) * 15.0;
                    let far = off.normalize_or(Vec3::Y) * CIRCLES;
                    Some(theirs + far + around)
                } else {
                    let before = self.agents.thoughts[id].beyond;
                    let side = self.lance_side(id).unwrap_or((self.reach(id) * 0.6).min(1.2));
                    let (goal, beyond) = ride::past(at, theirs, before, side);
                    self.agents.thoughts[id].beyond = beyond;
                    Some(goal)
                }
            }
            (_, None, Some(place)) => Some(place.at).filter(|place| flat(*place, at) > 2.0),
            _ => None,
        };
        let goal = goal.filter(|_| !self.stops_to_get_off(id));
        let control = &mut self.agents.controls[id];
        control.go = if goal.is_some() { Vec2::Y } else { Vec2::ZERO };
        if let Some(goal) = goal {
            control.heading = Some(yaw_to(goal - at));
        }
    }

    /// Where somebody looks who goes for somebody else.
    fn look_at_target(&self, id: AgentId) -> Option<Vec2> {
        let target = self.agents.minds[id].behavior_target;
        let other = target.filter(|other| self.agents.is_alive(*other))?;
        // On his way around something he looks where he goes.
        if !self.agents.ways[id].is_empty() {
            return None;
        }
        let mut way = self.agents.frame(other).at - self.agents.frame(id).at;
        // Whoever sits on a horse looks down on those who stand, and they up to him.
        let high =
            |id: AgentId| f32::from(u8::from(self.agents.riding[id].horse.is_some())) * SADDLE;
        let higher = way.z + high(other) - high(id);
        let mut up = higher.atan2(way.xy().length().max(0.5));
        let aims = self.agents.extras(id).is_none_or(|own| own.aims);
        if self.can_shoot(id) && aims {
            // At the chest, and at where it will be by then.
            const CHEST: f32 = 1.2;
            let moves = self.over_ground(other);
            let from = self.muzzle(id);
            for _ in 0..2 {
                let to = self.agents.frame(id).at + way + Vec3::Z * CHEST;
                let Some((angle, time)) = self.aims(id, flat(from, to), to.z - from.z) else {
                    break;
                };
                up = angle;
                way = self.agents.frame(other).at + moves * time - self.agents.frame(id).at;
            }
        }
        Some(Vec2::new(yaw_to(way), up))
    }

    /// From which side he strikes who has no reason for another one.
    fn usual_way(&mut self, id: AgentId, other: AgentId) -> Option<Way> {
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
        ways.get((self.draw(id) * ways.len() as f32) as usize).copied()
    }

    fn begin_strike(&mut self, id: AgentId, way: Option<Way>) {
        let holds = self.thinking.holds * self.draw(id);
        self.agents.controls[id].attack = way;
        let thought = &mut self.agents.thoughts[id];
        (thought.holds, thought.ready_since) = (holds, None);
    }

    /// Strikes as somebody else has said, and asks him again. `begins` is whether he would begin now by himself.
    fn strike_as_told(&mut self, id: AgentId, other: AgentId, begins: bool) {
        if self.agents.controls[id].attack.is_some() {
            return;
        }
        if let Some(way) = self.agents.told[id].strike.take().flatten() {
            return self.begin_strike(id, Some(way));
        }
        let usual = if begins { self.usual_way(id, other) } else { None };
        let values = || vec![id as f64, other as f64, rules::way(usual)];
        self.asks.ask(Rule::Strike, values);
    }

    /// Strikes, parries, or neither.
    fn use_hands(&mut self, id: AgentId) {
        let now = self.time;
        let target = self.agents.minds[id].behavior_target;
        let Some(other) = target.filter(|other| self.agents.is_alive(*other)) else {
            let control = &mut self.agents.controls[id];
            (control.attack, control.parry) = (None, None);
            return;
        };
        let (own, theirs) = (self.agents.frame(id), self.agents.frame(other));
        let far = own.at.distance(theirs.at);
        let doing = &self.agents.doing[other];
        let comes = matches!(doing.attack, Attack::Readying | Attack::Releasing);
        let strike = doing.strikes.map(|(way, _)| way).filter(|_| comes);
        let begun = doing.begun;
        // The one who plays has no target that could be known.
        let at_me = self.agents.minds[other].behavior_target == Some(id) || !self.thinks(other);
        let shoots = self.can_shoot(id);
        let rides = self.agents.riding[id].horse.is_some();
        let toward = (theirs.at - own.at).normalize_or_zero();
        let closing = (self.over_ground(id) - self.over_ground(other)).dot(toward).max(0.0);
        if let Some(way) = strike.filter(|_| !shoots && at_me && far < self.reach(other) + 0.5) {
            if self.agents.thoughts[id].seen != Some((other, begun)) {
                // Nobody tries it with a weapon that is not made for that.
                let weapon = self.held(id).filter(|_| self.shield(id).is_none());
                let weapon = weapon.and_then(|own| own.of(&self.rules.items));
                let can = !weapon.is_some_and(|kind| kind.has(itp::NO_PARRY));
                let usual = (self.draw(id) < self.thinking.parries && can).then_some(way);
                let values = || vec![id as f64, other as f64, way as u8 as f64, rules::way(usual)];
                let asks = self.asks.ask(Rule::Parry, values);
                let thought = &mut self.agents.thoughts[id];
                thought.seen = Some((other, begun));
                // Whoever else decides that says so before the next step.
                thought.parries = usual.filter(|_| !asks);
            }
            if let Some(parries) = self.agents.thoughts[id].parries {
                let control = &mut self.agents.controls[id];
                (control.attack, control.parry) = (None, Some(parries));
                return;
            }
        }
        self.agents.controls[id].parry = None;
        // The lance does it by itself as long as he gallops.
        if self.is_couching(id) {
            self.agents.controls[id].attack = None;
            return;
        }
        let doing = &self.agents.doing[id];
        let (attack, is_ready) = (doing.attack, doing.channels[1].progress >= 1.0);
        // A strike is where it hits after about a third of a second.
        let reach = self.reach(id);
        let comes_near = far < (closing * 0.33 + reach * 0.5).max(reach);
        let thought = &mut self.agents.thoughts[id];
        match attack {
            Attack::Readying => {
                thought.strikes = true;
                let since = is_ready.then(|| *thought.ready_since.get_or_insert(now));
                let aims = !shoots || (yaw_to(theirs.at - own.at) - own.yaw()).cos() > 0.98;
                // Whoever rides waits until it will hit.
                let aims = if rides { shoots || comes_near } else { aims };
                if aims && since.is_some_and(|since| now - since >= f64::from(thought.holds)) {
                    self.agents.controls[id].attack = None;
                }
            }
            Attack::None => {
                if std::mem::take(&mut thought.strikes) {
                    let rest = self.thinking.rests * self.draw(id);
                    self.agents.thoughts[id].strikes_at = now + f64::from(rest);
                }
                let off = yaw_to(theirs.at - own.at) - own.yaw();
                // From a horse he strikes to both sides, and begins before he is there.
                let faces = off.cos() > if rides { -0.3 } else { 0.85 };
                let ready = now >= self.agents.thoughts[id].strikes_at && faces;
                let reach = if shoots { self.thinking.shoots } else { self.reach(id) };
                let comes = if rides && !shoots { closing * 0.8 } else { 0.0 };
                let begins = ready && far <= reach * 1.1 + comes;
                if self.asks.has(Rule::Strike) {
                    self.strike_as_told(id, other, begins);
                } else if !begins {
                    self.agents.controls[id].attack = None;
                } else if self.agents.controls[id].attack.is_none() {
                    let way = self.usual_way(id, other);
                    self.begin_strike(id, way);
                }
            }
            _ => {
                thought.strikes = true;
                self.agents.controls[id].attack = None;
            }
        }
    }

    /// Takes away whoever flees and has got to the edge of the scene.
    pub(crate) fn let_go(&mut self) {
        let [low, high] = self.bounds;
        if low.cmpge(high).any() {
            return;
        }
        for id in 0..self.agents.len() {
            let at = self.agents.frame(id).at.xy();
            let out = at.cmplt(low + 1.0).any() || at.cmpgt(high - 1.0).any();
            if out && self.thinks(id) && self.agents.minds[id].flees {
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
