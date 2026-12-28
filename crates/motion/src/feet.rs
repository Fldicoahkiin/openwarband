//! Feet that keep their place on the ground.
//!
//! A movement says when each foot stands. While it does, the ball of the foot stays where it came
//! down, and the leg and the hips give way. When the movement wants a foot somewhere else, for
//! example because another movement has begun, the foot is lifted and set down there, one at a time.

use crate::{
    Figure, Rigid,
    figure::Leg,
    footing::{Footing, smooth},
    leftover::{Fade, PLACE},
    movement::{Curve, PIECES},
    rigid::wrap,
};
use glam::{Quat, Vec2, Vec3, Vec3Swizzles};

/// What people stand on.
pub trait Ground {
    /// The highest surface below a place. It may lie up to `above` metres over it, and `below` under.
    fn under(&self, at: Vec3, above: f32, below: f32) -> Option<Floor>;

    /// What someone meets who goes straight ahead for up to `far` metres.
    fn ahead(&self, trunk: Trunk, way: Vec3, far: f32) -> Option<Obstacle>;
}

/// The part of an upright figure that does not fit through things: a capsule, whose line goes from
/// one place up to another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trunk {
    pub low: Vec3,
    pub high: Vec3,
    pub radius: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Obstacle {
    /// Metres on the way that are free.
    pub far: f32,
    /// Away from the surface.
    pub normal: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Floor {
    pub height: f32,
    pub normal: Vec3,
}

/// Level ground at Z = 0.
pub struct Level;

impl Ground for Level {
    fn under(&self, at: Vec3, above: f32, below: f32) -> Option<Floor> {
        (-above..=below).contains(&at.z).then_some(Floor { height: 0.0, normal: Vec3::Z })
    }

    fn ahead(&self, _: Trunk, _: Vec3, _: f32) -> Option<Obstacle> {
        None
    }
}

/// Metres by which a standing foot may be off its place in the movement before it is set down anew.
const OFF: f32 = 0.06;
/// The same for its direction, in radians.
const ASKEW: f32 = 0.5;
/// How far up and down a foot looks for the ground, as shares of the height of the figure.
const LOOK_UP: f32 = 0.35;
const LOOK_DOWN: f32 = 0.45;
/// The longest that a leg gets, and the shortest while its foot is in the air, as shares of its bones.
const STRAIGHT: f32 = 0.998;
const NEAR: f32 = 0.33;
/// The share of its length over which a leg in the air becomes straight.
const SOFT: f32 = 0.04;

/// A leg shorter than this share of the height is none.
const STUMP: f32 = 0.01;

/// How far the hips are lowered for a foot to reach the ground, as a share of the height.
const LOWER: f32 = 0.12;
/// Metres a second from which on they are not lowered at all, and how quickly they come up again.
const HURRIED: f32 = 2.0;
const RISES: f32 = 12.0;
/// On slopes they stay low from one step to the next. From which slope on that is so, in metres for each
/// metre, and how many seconds before a leg gets too short they begin to go down.
const RISES_ON_SLOPES: f32 = 3.0;
const STEEPLY: f32 = 0.2;
const GOES: f32 = 0.4;
const SOON: f32 = 0.2;

/// Metres, for a figure of 1.8 m, by which ground may be uneven and still be a plane, and what a sole
/// keeps away from an edge.
const EVEN: f32 = 0.012;
const SPARE: f32 = 0.01;
const ROOM: f32 = 0.045;
/// Metres for each metre that ground may rise below a sole that lies on it.
const STEEP: f32 = 1.2;
/// How much higher than at rest the ball of a foot may be that stands, as a share of the height.
const PRESSED: f32 = 0.012;
/// How many times 2.5 cm to each side a foot looks for better ground.
const ASIDE: i32 = 7;
/// How far above an edge a foot passes, and how much higher it is lifted at most.
const CLEAR: f32 = 0.02;
const HIGHEST: f32 = 0.35;
/// How far a heel is up at most when a foot goes down a stair, in radians, and from which share of the
/// step on.
const TIPTOE: f32 = 0.45;
const TIPTOE_FROM: f32 = 0.3;
/// Seconds that a foot takes to get to a place that turns up when it is about to come down.
const LATE: f32 = 0.06;

/// What the movement says about one leg at this moment.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Wish {
    pub down: bool,
    /// Seconds until the foot is lifted, or until it comes down.
    pub next: f32,
    /// Where the ball of the foot will come down, seen from where the figure then is.
    pub landing: Option<Vec3>,
    /// How it gets there from now on.
    pub goes: Curve,
}

/// Everything the feet have to know in one step.
pub(crate) struct Walk<'a> {
    pub figure: &'a Figure,
    pub ground: &'a dyn Ground,
    /// The ground around the root.
    pub footing: Footing,
    pub root: Rigid,
    /// How the root moves, in metres a second.
    pub speed: Vec3,
    /// For each leg, the ball and the turn of the foot where the movement alone would have them,
    /// seen from the root.
    pub goals: &'a [Rigid],
    /// The same one step ago, if another movement has begun since.
    pub cut: Option<&'a [Rigid]>,
    pub wishes: &'a [Wish],
    pub step: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mode {
    /// Follows the movement.
    #[default]
    Free,
    Down,
    /// Lifted by the movement.
    Swing,
    /// Lifted to be set down where the movement has it.
    Step,
}

/// A number on its way to another one, with a speed that has no jumps.
#[derive(Clone, Copy, Debug, Default)]
struct Reach {
    at: f32,
    speed: f32,
    push: f32,
}

impl Reach {
    fn still(at: f32) -> Self {
        Self { at, speed: 0.0, push: 0.0 }
    }

    /// The same, for a goal that may change at the last moment. What is farther away than `near` still
    /// takes a few steps.
    fn go_on(&mut self, goal: f32, left: f32, step: f32, near: f32) {
        let late = (goal - self.at).abs() > near;
        self.go(goal, if late { left.max(LATE) } else { left }, step);
    }

    /// Curve on for one step towards a goal that it reaches after `left` seconds, and stops there.
    fn go(&mut self, goal: f32, left: f32, step: f32) {
        if left <= step * 1.01 {
            *self = Self::still(goal);
            return;
        }
        // The curve of fifth degree with this start and this end.
        let (t, d) = (left, goal - self.at);
        let (v, a) = (self.speed * t, self.push * t * t);
        let c3 = 10.0 * d - 6.0 * v - 1.5 * a;
        let c4 = -15.0 * d + 8.0 * v + 1.5 * a;
        let c5 = 6.0 * d - 3.0 * v - 0.5 * a;
        let s = step / t;
        *self = Self {
            at: self.at + v * s + 0.5 * a * s * s + ((c5 * s + c4) * s + c3) * s * s * s,
            speed: (v + a * s + ((5.0 * c5 * s + 4.0 * c4) * s + 3.0 * c3) * s * s) / t,
            push: (a + ((20.0 * c5 * s + 12.0 * c4) * s + 6.0 * c3) * s) / (t * t),
        };
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Foot {
    mode: Mode,
    /// Where the ball of the foot is, and how fast it goes.
    ball: Vec3,
    speed: Vec3,
    /// What is left of the way to where the movement has the foot: over the ground, and upwards.
    off: Fade,
    up: Fade,
    /// The direction that a standing foot keeps, and what is left of one after it is lifted.
    heading: f32,
    askew: Fade,
    /// The height of the ground for this foot, and metres a second at which that changes.
    base: f32,
    based: f32,
    /// Where it was lifted, and how it goes on from there.
    from: Vec3,
    goes: Curve,
    /// How the ground leans, along X and Y, and how far the foot is set down beside the place of the
    /// movement.
    leans: [Reach; 2],
    leans_by: f32,
    beside: [Reach; 2],
    /// How far the heel is up for a stair that leads down, in radians.
    tiptoe: Reach,
    /// Seconds since it came down.
    stands_for: f32,
    /// Where it comes down, how high the ground is there, and what is left of the way that it was on
    /// before.
    aim: Option<Aim>,
    ends: f32,
    turns_off: Fade,
    /// How far beside it stands.
    kept: Vec2,
    /// For a step: its length and height, and how much of it has passed.
    over: f32,
    high: f32,
    since: f32,
    /// Where the movement had it in the step before: over the ground, and above it.
    goal: Vec3,
    /// How much of its length the leg needs to reach the foot, one step ago and two steps ago, with the
    /// hips as low as they may be.
    strain: [f32; 2],
    /// How far the hips would have to come down for it at the moment, and in a moment.
    short: f32,
    shorter: f32,
    /// The side of the leg that the knee is on.
    side: Vec3,
    /// How far below the hip the ankle has to be, once it has been in the air.
    below: Option<f32>,
}

/// Ground for a foot to come down on.
#[derive(Clone, Copy, Debug)]
struct Aim {
    /// Where the movement has the ball come down, and where the foot then points.
    end: Vec2,
    heading: f32,
    /// How far beside that the ball is set down.
    beside: Vec2,
    /// The height below the ball, and which way the ground faces.
    height: f32,
    normal: Vec3,
    /// How much higher than on level ground the foot is lifted on the way there.
    lift: Curve,
}

/// At how many places a foot looks at the ground on its way.
const LOOKS: usize = 48;

impl Foot {
    /// Which way the sole faces, seen from below.
    fn tilt(&self) -> Vec3 {
        let [x, y] = self.leans.map(|lean| lean.at);
        Vec3::new(x, y, (1.0 - x * x - y * y).max(0.1).sqrt()).normalize()
    }

    /// The height of the ground after a share of its step, with what is lifted for edges.
    fn path(&self, share: f32) -> f32 {
        self.straight(self.goes.at(share)) + self.lifted(share)
    }

    /// The height between where it was lifted and where it comes down.
    fn straight(&self, place: f32) -> f32 {
        self.from.z + (self.ends - self.from.z) * place
    }

    fn lifted(&self, share: f32) -> f32 {
        self.aim.map_or(0.0, |aim| aim.lift.at(share))
    }

    fn beside(&self) -> Vec2 {
        Vec2::from(self.beside.map(|way| way.at))
    }
}

/// Feet of one person.
#[derive(Clone, Debug, Default)]
pub(crate) struct Feet {
    feet: Vec<Foot>,
    /// How far the hips are lowered so that both feet reach the ground, and how fast that changes.
    drop: f32,
    dropping: f32,
}

/// Seconds in which a foot goes some metres without being thrown.
fn enough(far: f32) -> f32 {
    (far * PLACE / 70.0).sqrt()
}

fn flat(v: Vec3) -> Vec3 {
    Vec3::new(v.x, v.y, 0.0)
}

impl Feet {
    /// Lets go of the ground, for a body that has left it.
    pub fn release(&mut self) {
        self.feet.clear();
        (self.drop, self.dropping) = (0.0, 0.0);
    }

    pub fn is_free(&self) -> bool {
        self.feet.is_empty()
    }

    /// Whether a leg stands, and where the ball of its foot is.
    pub fn standing(&self, leg: usize) -> Option<Vec3> {
        self.feet.get(leg).filter(|foot| foot.mode == Mode::Down).map(|foot| foot.ball)
    }

    /// The height between the grounds of the feet.
    pub fn height(&self) -> Option<f32> {
        let sum: f32 = self.feet.iter().map(|foot| foot.base).sum();
        (!self.feet.is_empty()).then(|| sum / self.feet.len() as f32)
    }

    /// Takes hold of the ground with the feet where they are. `balls` are their places in the world.
    pub fn hold(&mut self, walk: &Walk, balls: &[Vec3], speeds: &[Vec3]) {
        (self.drop, self.dropping) = (0.0, 0.0);
        self.feet = (0..walk.figure.legs.len())
            .map(|leg| {
                let base = look(walk, balls[leg].xy()).unwrap_or(walk.root.at.z);
                Foot {
                    mode: Mode::Free,
                    ball: balls[leg],
                    speed: speeds[leg],
                    base,
                    ..Foot::default()
                }
            })
            .collect();
    }

    /// Decides for every foot where it is at the end of this step.
    pub fn plan(&mut self, walk: &Walk) {
        let step = walk.step;
        for leg in 0..self.feet.len() {
            // Over the ground in the world, and upwards from the ground of the foot.
            let place = |goal: &Rigid| {
                let at = walk.root.point(goal.at);
                Vec3::new(at.x, at.y, goal.at.z)
            };
            let goal = place(&walk.goals[leg]);
            let foot = &self.feet[leg];
            let fresh = foot.mode == Mode::Free;
            // Some movements lift a foot a little before they say so.
            let most = walk.figure.soles()[leg].high + PRESSED * walk.figure.height;
            let was = match walk.cut {
                Some(cut) => place(&cut[leg]) - walk.speed * step,
                None if fresh => goal - walk.speed * step,
                None => foot.goal,
            };
            let moves = (goal - was) / step;
            let turned = heading(walk.root.turn * walk.goals[leg].turn, walk.figure, leg);
            let wish = walk.wishes[leg];
            let wants = self.wants(leg, walk, goal, turned);
            let here = if fresh { self.aim(leg, walk, foot.ball.xy(), turned, 0.0) } else { None };
            let foot = &mut self.feet[leg];
            // How far the foot is from where the movement has it, and how fast that changes.
            let off = foot.ball - Vec3::Z * (foot.base + foot.leans_by) - was;
            let ease = foot.speed - Vec3::Z * foot.based - moves;
            // The movement lifts a foot by itself that has not come down yet from a step.
            let early = foot.mode == Mode::Step && !wish.down;
            let held = foot.mode == Mode::Down && foot.goal.z > most && (wants || !wish.down);
            if walk.cut.is_some() || fresh || early || held {
                // Upwards, a new movement is joined whatever the foot does.
                let over = enough(off.z.abs()).max(0.15);
                foot.up = Fade::new(Vec3::Z * off.z, Vec3::Z * ease.z, over);
            }
            let lift = match foot.mode {
                Mode::Down if wants => {
                    let far = flat(goal + walk.speed * 0.2 - was - off).length();
                    let high = (0.025 + 0.12 * far).min(0.10) * walk.figure.height / 1.8;
                    Some((Mode::Step, (0.16 + 0.25 * far).min(0.36), high))
                }
                Mode::Down if !wish.down => Some((Mode::Swing, wish.next.clamp(0.08, 1.0), 0.0)),
                Mode::Free
                    if wish.down
                        && off.z < 0.02
                        && ease.length() < 0.3
                        && here.is_some_and(|here| here.is_even(walk.figure)) =>
                {
                    foot.mode = Mode::Down;
                    foot.heading = turned;
                    None
                }
                Mode::Swing | Mode::Step | Mode::Free if walk.cut.is_some() || fresh || early => {
                    let far = flat(off).length();
                    Some(if wish.down {
                        (Mode::Step, (0.16 + 0.25 * far).min(0.6), (0.10 * far).min(0.08))
                    } else {
                        (Mode::Swing, wish.next.clamp(0.10, 0.6).max(enough(far)), 0.0)
                    })
                }
                _ => None,
            };
            if let Some((mode, over, high)) = lift {
                (foot.mode, foot.over, foot.high, foot.since) = (mode, over, high, 0.0);
                foot.off = Fade::new(flat(off), flat(ease), over);
                foot.beside = Default::default();
                foot.kept = Vec2::ZERO;
                foot.aim = None;
                (foot.from, foot.ends) = (foot.ball.xy().extend(foot.base), foot.base);
                foot.turns_off = Fade::new(Vec3::ZERO, Vec3::Z * foot.based, over.min(0.12));
            }
            let foot = &mut self.feet[leg];
            let left = (foot.over - foot.since - step).max(0.0);
            let end = match (foot.mode, wish.landing) {
                (Mode::Swing, Some(ball)) => walk.root.point(ball) + walk.speed * wish.next,
                _ => goal + moves * left,
            };
            if lift.is_some() {
                let goes = if foot.mode == Mode::Swing { wish.goes } else { Curve::even() };
                foot.goes = goes.beside(goal, end, foot.off);
            }
            let aim = match self.feet[leg].mode {
                Mode::Down => None,
                _ => self.aim(leg, walk, end.xy(), turned, step),
            };
            let foot = &mut self.feet[leg];
            let before = foot.ball;
            if foot.mode != Mode::Down {
                foot.since += step;
                foot.off.pass(step);
                let lands = if foot.mode == Mode::Step {
                    foot.since >= foot.over - step * 0.5
                } else {
                    wish.down && (foot.off.value().length() < 0.02 || foot.since >= foot.over)
                };
                let left = (foot.over - foot.since).max(0.0);
                let near = 0.003 * walk.figure.height;
                // Where there is no ground, the foot goes on as if the slope did.
                let end = end.xy() - walk.root.at.xy();
                let slope = walk.footing.slope;
                let (height, normal, beside) = match aim {
                    Some(aim) => (aim.height, aim.normal, aim.beside),
                    None => (walk.footing.height + slope.dot(end), Vec3::Z, Vec2::ZERO),
                };
                let share = |since: f32| since / foot.over.max(1e-3);
                let [then, now] = [share(foot.since - step), share(foot.since)];
                let was = [foot.path(then), foot.path(now)];
                if foot.ends != height || foot.aim.zip(aim).is_none_or(|(a, b)| a.end != b.end) {
                    // Another way goes on from the one before.
                    (foot.aim, foot.ends) = (aim, height);
                    let is = [foot.path(then), foot.path(now)];
                    let off = foot.turns_off.value() + Vec3::Z * (was[0] - is[0]);
                    let ease = (was[1] - was[0]) - (is[1] - is[0]);
                    let ease = foot.turns_off.speed() + Vec3::Z * (ease / step);
                    foot.turns_off = Fade::new(off, ease, left.clamp(0.05, 0.12));
                }
                foot.turns_off.pass(step);
                let down = foot.from.z - height;
                let steps = aim.is_some_and(|aim| aim.lift != Curve::ZERO);
                if steps && down > 0.0 && now > TIPTOE_FROM {
                    let most = TIPTOE * (down / (0.083 * walk.figure.height)).min(1.0);
                    foot.tiptoe.go(most, (0.8 - now).max(0.1) * foot.over, step);
                }
                let base = foot.straight(foot.goes.at(now)) + foot.turns_off.value().z;
                foot.based = (base - foot.base) / step;
                foot.base = base;
                for (reach, goal) in foot.leans.iter_mut().zip([normal.x, normal.y]) {
                    reach.go_on(goal, left, step, 0.02);
                }
                for (reach, goal) in foot.beside.iter_mut().zip([beside.x, beside.y]) {
                    reach.go_on(goal, left, step, near);
                }
                foot.askew.pass(step);
                let at = goal + foot.off.value() + foot.beside().extend(0.0);
                foot.ball = Vec3::new(at.x, at.y, foot.ball.z);
                // Only a foot that reaches the ground can stand on it.
                let lands = lands
                    && aim.is_some()
                    && foot.short < 0.005 * walk.figure.height
                    && (foot.base - height).abs() <= near
                    && foot.lifted(now).abs() <= near
                    && foot.beside().distance(beside) <= near;
                if lands {
                    // From here on it stays, at the height that the ground really has there.
                    foot.mode = Mode::Down;
                    foot.heading = wrap(turned + foot.askew.value().x);
                    foot.kept = foot.beside();
                    foot.aim = None;
                    (foot.base, foot.based) = (height, 0.0);
                    foot.stands_for = 0.0;
                }
            }
            if foot.mode == Mode::Down && foot.tiptoe.at != 0.0 {
                foot.stands_for += step;
                foot.tiptoe.go(0.0, 0.15 - foot.stands_for, step);
            }
            foot.up.pass(step);
            let share = (foot.since / foot.over.max(1e-3)).clamp(0.0, 1.0);
            let lifted = foot.mode == Mode::Step || foot.mode == Mode::Swing;
            let rise = if lifted {
                foot.high * 16.0 * (share * (1.0 - share)).powi(2) + foot.lifted(share)
            } else {
                0.0
            };
            // A sole that leans has the ball farther above the ground right below it.
            foot.leans_by = walk.figure.soles()[leg].high * (1.0 / foot.tilt().z - 1.0);
            let above = if foot.mode == Mode::Down { goal.z.min(most) } else { goal.z };
            foot.ball.z = foot.base + above + foot.up.value().z + rise + foot.leans_by;
            foot.speed = (foot.ball - before) / step;
            foot.goal = goal;
        }
    }

    /// Finds the ground for a foot that comes down at a place, or close by if there is an edge.
    fn aim(&self, leg: usize, walk: &Walk, end: Vec2, heading: f32, step: f32) -> Option<Aim> {
        let foot = &self.feet[leg];
        let size = walk.figure.height / 1.8;
        let last = foot.aim.filter(|_| step > 0.0);
        if let Some(last) = last {
            let far = last.end.distance(end) > 0.01 * size;
            if !far && wrap(last.heading - heading).abs() < 0.1 {
                return Some(last);
            }
        }
        let left = (foot.over - foot.since).max(0.0);
        let own = under(walk, leg, end, heading);
        let mut best = own.as_ref().map(|(own, _)| (own.cost, Vec2::ZERO, own.height, own.normal));
        if best.is_none_or(|(cost, ..)| cost > 0.0) {
            let slope = own.map_or(walk.footing.slope, |(_, slope)| slope);
            let way = slope.normalize_or(Vec2::new(-heading.sin(), heading.cos()));
            for n in (-ASIDE..=ASIDE).filter(|n| *n != 0) {
                let beside = way * (n as f32 * 0.025 * size);
                let Some((other, _)) = under(walk, leg, end + beside, heading) else { continue };
                // Shortly before it comes down, it does not go over to another step.
                let change = last.map_or(0.0, |last| (last.height - other.height).abs());
                let cost = other.cost + beside.length() + change * 0.05 / left.max(0.02);
                if best.is_none_or(|(least, ..)| cost < least) {
                    best = Some((cost, beside, other.height, other.normal));
                }
            }
        }
        let (_, beside, height, normal) = best?;
        let mut aim = Aim { end, heading, beside, height, normal, lift: Curve::ZERO };
        if step > 0.0 {
            aim.lift = self.lift(leg, walk, &aim);
        }
        Some(aim)
    }

    /// The way of a foot over what is between it and where it comes down: like a string that is drawn
    /// tight over all edges.
    fn lift(&self, leg: usize, walk: &Walk, aim: &Aim) -> Curve {
        let foot = &self.feet[leg];
        let size = walk.figure.height / 1.8;
        let from = foot.from.xy();
        let way = aim.end + aim.beside - from;
        let on = |share: f32| look(walk, from + way * share);
        let straight = |place: f32| foot.from.z + (aim.height - foot.from.z) * place;
        let even =
            |place: f32| on(place).is_some_and(|h| (h - straight(place)).abs() < EVEN * size);
        let mut lift = Curve::ZERO;
        // Not at places that lie as far apart as stairs do.
        if way.length() < 0.03 * size || [0.13, 0.31, 0.46, 0.64, 0.83].into_iter().all(even) {
            return lift;
        }
        // The sole as it lies along the way, and how much it rises with the ground.
        let sole = walk.figure.soles()[leg];
        let ahead = Vec2::new(-aim.heading.sin(), aim.heading.cos()).dot(way.normalize());
        let (one, other) = (sole.front * ahead, -sole.back * ahead);
        let more = (1.0 - ahead * ahead).max(0.0).sqrt() * sole.side + SPARE * size;
        let long = way.length();
        let (back, front) = ((one.min(other) - more) / long, (one.max(other) + more) / long);
        let rises = |normal: Vec3| -normal.xy().dot(way) / normal.z;
        let (first, last) = (rises(foot.tilt()), rises(aim.normal));
        // The ground along the way.
        let apart = (0.04 * size / long).max((1.0 + front - back) / LOOKS as f32);
        let looks = 0..=((1.0 + front - back) / apart) as usize;
        let looks = looks.map(|n| back + n as f32 * apart);
        let along: Vec<(f32, f32)> = looks.filter_map(|at| Some((at, on(at)?))).collect();
        let place = |share: f32| foot.goes.at(share);
        let down = foot.from.z > aim.height + 0.15 * size;
        // Where it is after each piece of the time, and how high it has to be there.
        let mut line = [(0.0, foot.from.z); PIECES + 1];
        for (n, point) in line.iter_mut().enumerate().skip(1) {
            let piece = 1.0 / PIECES as f32;
            let share = n as f32 * piece;
            let own = place(share);
            let rise = first + (last - first) * own;
            let (from, to) =
                (place(share - 0.5 * piece) + back, place(share + 0.5 * piece) + front);
            let below = along.iter().filter(|(at, _)| (from..=to).contains(at));
            // The heel may be up.
            let high = if down && ahead > 0.0 {
                0.8 * TIPTOE * smooth((share - TIPTOE_FROM) / 0.4) * long * ahead
            } else {
                0.0
            };
            let below =
                below.map(|(at, height)| height - rise * (at - own) - high * (own - at).max(0.0));
            let clear = CLEAR * size * 4.0 * share * (1.0 - share);
            *point = (own, below.fold(straight(own), f32::max) + clear);
        }
        line[PIECES] = (1.0, aim.height);
        for n in 1..PIECES {
            let (place, own) = line[n];
            let over = |a: &(f32, f32), b: &(f32, f32)| {
                let share = (place - a.0) / (b.0 - a.0).max(1e-6);
                a.1 + (b.1 - a.1) * share.clamp(0.0, 1.0)
            };
            let between =
                line[..n].iter().flat_map(|a| line[n + 1..].iter().map(move |b| over(a, b)));
            lift.0[n] = (between.fold(own, f32::max) - straight(place)).clamp(0.0, HIGHEST * size);
        }
        // Down to the ground in more than one step.
        lift.0[PIECES - 1] = lift.0[PIECES - 1].min(0.3 * lift.0[PIECES - 2]);
        lift
    }

    /// Whether a standing foot has to be set down somewhere else.
    fn wants(&self, leg: usize, walk: &Walk, goal: Vec3, turned: f32) -> bool {
        let foot = &self.feet[leg];
        if foot.mode != Mode::Down {
            return false;
        }
        let wish = walk.wishes[leg];
        // A foot that is lifted soon anyway can wait.
        let soon = wish.next < 0.2;
        let off = flat(goal + foot.kept.extend(0.0) - foot.ball).length();
        let askew = wrap(turned - foot.heading).abs();
        let scale = walk.figure.height / 1.8;
        let far = off > OFF * scale || askew > ASKEW;
        let others = self.feet.iter().enumerate().filter(|(n, _)| *n != leg);
        let (mut firm, mut soon_firm) = (true, true);
        for (n, other) in others {
            let goal = walk.root.point(walk.goals[n].at) + other.kept.extend(0.0);
            let away = flat(goal - other.ball).length();
            // Of two feet that are off, the one that is farther off goes first.
            firm &= other.mode == Mode::Down && (away <= off || away <= OFF * scale);
            soon_firm &= other.mode == Mode::Down || other.over - other.since < LATE;
        }
        // The leg that stays behind on a slope lets go before it pulls the hips down.
        let speed = walk.speed.length();
        let climbs = walk.footing.slope.length() > STEEPLY && speed > GOES * scale;
        let stays = climbs && (soon_firm || speed > HURRIED * scale) && foot.shorter > 0.0;
        // A leg that will not reach any more has to let go in time.
        let tight = foot.strain[0] + (foot.strain[0] - foot.strain[1]).max(0.0) * 2.0 > 1.0;
        far && !soon && firm || tight || stays
    }

    /// Bends the legs so that the feet are where [`Self::plan`] has put them. `world` are the bones as
    /// the movement leaves them.
    pub fn bend(&mut self, walk: &Walk, local: &mut [Rigid], world: &mut Vec<Rigid>) {
        let figure = walk.figure;
        let mut wanted = Vec::with_capacity(self.feet.len());
        // How far the hips have to come down for the feet that stand, and should for the others.
        let (mut needed, mut better) = (0.0f32, 0.0f32);
        // On a slope the hips are lowered in time for the leg that stays behind.
        let slope = walk.footing.slope;
        let steep = smooth(slope.length() / STEEPLY);
        let climbs = walk.speed + Vec3::Z * slope.dot(walk.speed.xy());
        // Someone who goes fast lifts his foot instead of going down with the hips.
        let slow = (1.0 - walk.speed.length() / HURRIED).max(0.0);
        let lower = LOWER * figure.height * slow.max(0.6 * steep);
        for (n, (foot, leg)) in self.feet.iter_mut().zip(&figure.legs).enumerate() {
            let turn = world[leg.foot].turn;
            let shown = heading(turn, figure, n);
            let fix = match foot.mode {
                Mode::Down => {
                    let fix = wrap(foot.heading - shown);
                    foot.askew = Fade::new(Vec3::X * fix, Vec3::ZERO, 0.2);
                    fix
                }
                _ => foot.askew.value().x,
            };
            let tilt = foot.tilt();
            let upright = tilt.z > 0.999_999;
            let tilt =
                if upright { Quat::IDENTITY } else { Quat::from_rotation_arc(Vec3::Z, tilt) };
            let tilt = tilt * Quat::from_rotation_z(fix);
            let mut turn = (tilt * turn).normalize();
            let ball = world[leg.foot].turn.conjugate() * (world[leg.ball].at - world[leg.foot].at);
            let mut ankle = foot.ball - turn * ball;
            let hip = world[leg.thigh].at;
            let long = length(world, leg) * STRAIGHT;
            if long < STUMP * figure.height {
                // A leg that a movement draws in to nothing reaches for no place.
                (foot.short, foot.strain) = (0.0, [0.0; 2]);
                wanted.push(None);
                continue;
            }
            if foot.mode == Mode::Down && steep > 0.0 {
                let own = ankle - foot.ball;
                let high = |later: f32| {
                    let hip = hip + climbs * later - foot.ball;
                    let ankle = heel(own, hip - Vec3::Z * self.drop, long) * own;
                    let across = (ankle - hip).xy().length_squared();
                    hip.z - ankle.z - (long * long - across).max(0.0).sqrt()
                };
                let most = 0.5 * LOWER * figure.height;
                better = better.max(steep * high(walk.wishes[n].next.min(SOON)).clamp(0.0, most));
                foot.shorter = high(3.0 * walk.step) - self.drop;
            }
            // Down a stair, the ball of the foot comes first.
            let facing = shown + fix;
            let aside = Vec3::new(facing.cos(), facing.sin(), 0.0);
            let mut raise = Quat::from_axis_angle(aside, -foot.tiptoe.at);
            if foot.mode == Mode::Down {
                // A heel comes up before the leg gets too short.
                let own = raise * (ankle - foot.ball);
                raise = heel(own, hip - Vec3::Z * self.drop - foot.ball, long) * raise;
            }
            if raise.w < 1.0 - 1e-6 {
                ankle = foot.ball + raise * (ankle - foot.ball);
                turn = (raise * turn).normalize();
                // The toes stay as they are.
                if figure.bones[leg.ball].parent == Some(leg.foot) {
                    let toes = tilt * world[leg.ball].turn;
                    local[leg.ball].turn = (turn.conjugate() * toes).normalize();
                }
            }
            let across = (ankle - hip).xy().length_squared();
            let reach = (long * long - across).max(0.0).sqrt();
            let high = (hip.z - ankle.z - reach).max(0.0);
            foot.short = high - self.drop;
            if foot.mode == Mode::Down {
                needed = needed.max(high.min(LOWER * figure.height));
            } else {
                // They begin to go down before the foot does.
                let share = (foot.since / foot.over.max(1e-3)).clamp(0.0, 1.0);
                let share = ((share - 0.4) / 0.6).max(0.0);
                better = better.max(high.min(lower) * share * share * (3.0 - 2.0 * share));
                // A foot that passes under the hip keeps some distance from it, down to the ground. One
                // that is closer, or above the hip, gets there without haste.
                let low = hip.z - self.drop;
                let below = ((NEAR * long).powi(2) - across).max(0.0).sqrt();
                let was = foot.below.map_or(low - ankle.z, |below| below + long * walk.step);
                let below = was.min(below);
                foot.below = Some(below);
                let least = foot.base + figure.stands[leg.foot].at.z;
                ankle.z = ankle.z.min((low - below).max(least));
            }
            // With the hips as low as they go for this.
            let low = (hip.z - ankle.z - lower).max(0.0);
            foot.strain = [(across + low * low).sqrt() / long, foot.strain[0]];
            wanted.push(Some((ankle, turn)));
        }
        // Down with the feet, and up again without haste.
        let goal = needed.max(better);
        let haste =
            if goal < self.drop { RISES + (RISES_ON_SLOPES - RISES) * steep } else { RISES };
        let pull = haste * haste * (goal - self.drop) - 2.0 * haste * self.dropping;
        let free = self.drop + (self.dropping + pull * walk.step) * walk.step;
        let drop = free.min(LOWER * figure.height).max(needed);
        self.dropping = (drop - self.drop) / walk.step;
        self.drop = drop;
        if self.drop > 1e-5 {
            let above = figure.bones[figure.hips].parent.map_or(walk.root, |parent| world[parent]);
            local[figure.hips].at -= above.turn.conjugate() * (Vec3::Z * self.drop);
            figure.solve(walk.root, local, world);
        }
        for (leg, wanted) in wanted.into_iter().enumerate() {
            let Some((ankle, turn)) = wanted else { continue };
            bend(figure, leg, ankle, turn, &mut self.feet[leg], local, world);
        }
        if !self.feet.is_empty() {
            figure.solve(walk.root, local, world);
        }
    }
}

/// The turn about the ball of a foot, no more than a foot can take, that brings its ankle within reach
/// of the hip. Both are seen from the ball.
fn heel(ankle: Vec3, hip: Vec3, long: f32) -> Quat {
    const MOST: f32 = 0.9;
    let (a, b) = (ankle.length(), hip.length());
    if a < 1e-3 || b < 1e-3 {
        return Quat::IDENTITY;
    }
    let now = ankle.angle_between(hip);
    let enough = ((a * a + b * b - long * long) / (2.0 * a * b)).clamp(-1.0, 1.0).acos();
    match ankle.cross(hip).try_normalize() {
        Some(axis) if now > enough => Quat::from_axis_angle(axis, (now - enough).min(MOST)),
        _ => Quat::IDENTITY,
    }
}

/// How high the ground is at a place, which may be a step or a few away from the root.
fn look(walk: &Walk, at: Vec2) -> Option<f32> {
    let off = at - walk.root.at.xy();
    let height = walk.figure.height;
    // The ground farther away may have begun to rise.
    let more = 0.5 * off.length();
    let from = at.extend(walk.footing.height + walk.footing.slope.dot(off));
    let floor = walk.ground.under(from, height * LOOK_UP + more, height * LOOK_DOWN + more);
    floor.map(|floor| floor.height)
}

impl Aim {
    /// Whether a foot may just as well stand here as anywhere near.
    fn is_even(&self, figure: &Figure) -> bool {
        self.beside.length() < 0.005 * figure.height && self.normal.z > 0.999
    }
}

/// What a sole finds at a place.
struct Under {
    height: f32,
    normal: Vec3,
    /// What is wrong with it, in metres that a foot would rather be set down beside it.
    cost: f32,
}

/// Lays a sole on the ground at a place.
fn under(walk: &Walk, leg: usize, ball: Vec2, heading: f32) -> Option<(Under, Vec2)> {
    let size = walk.figure.height / 1.8;
    let sole = walk.figure.soles()[leg];
    let ahead = Vec2::new(-heading.sin(), heading.cos());
    let aside = Vec2::new(ahead.y, -ahead.x);
    let more = SPARE * size;
    // Along the sole and across it, and what is lost if there is nothing below that part of it. A heel
    // may stand over an edge, and rather that than the ball.
    let (back, front, side) = (-sole.back - more, sole.front + more, sole.side + more);
    let parts = [
        (0.0, 0.0, 0.1),
        (0.0, -side, 0.05),
        (0.0, side, 0.05),
        (-0.5 * sole.back, 0.0, 0.08),
        (back, -side, 0.01),
        (back, side, 0.01),
        (front, -side, 0.02),
        (front, side, 0.02),
    ];
    let found = parts.map(|(along, across, _)| {
        let off = ahead * along + aside * across;
        (off, look(walk, ball + off))
    });
    let there = || found.iter().filter_map(|(off, height)| height.map(|height| (*off, height)));
    let below = found[0].1?;
    // The plane that fits best.
    let count = there().count();
    let middle = there().fold(Vec3::ZERO, |sum, (off, height)| sum + off.extend(height - below))
        / count as f32;
    let (mut xx, mut xy, mut yy, mut rise) = (1e-6, 0.0, 1e-6, Vec2::ZERO);
    for (off, height) in there() {
        let (off, height) = (off - middle.xy(), height - below - middle.z);
        xx += off.x * off.x;
        xy += off.x * off.y;
        yy += off.y * off.y;
        rise += off * height;
    }
    let slope =
        Vec2::new(yy * rise.x - xy * rise.y, xx * rise.y - xy * rise.x) / (xx * yy - xy * xy);
    let on = |off: Vec2| below + middle.z + slope.dot(off - middle.xy());
    let uneven = there().map(|(off, height)| (height - on(off)).abs()).fold(0.0, f32::max);
    let flat = count == parts.len() && uneven < EVEN * size && slope.length() < STEEP;
    // It has to be able to come and go, so there is some room to the next stair.
    let mut cost = 0.0;
    let level = if flat { slope.dot(ahead) } else { 0.0 };
    for end in [-sole.back - ROOM * size, sole.front + ROOM * size] {
        let height = look(walk, ball + ahead * end).unwrap_or(f32::MIN);
        cost += (height - below - level * end - 2.0 * EVEN * size).max(0.0);
    }
    if flat {
        let normal = Vec3::new(-slope.x, -slope.y, 1.0).normalize();
        return Some((Under { height: on(Vec2::ZERO), normal, cost }, Vec2::ZERO));
    }
    // An edge. The foot stands level, on the ground below its ball.
    cost += 0.02 * size;
    for ((_, height), (.., loss)) in found.iter().zip(parts) {
        let height = height.unwrap_or(f32::MIN);
        cost += 2.0 * (height - below - EVEN * size).max(0.0);
        cost += if height < below - 0.02 * size { loss * size } else { 0.0 };
    }
    Some((Under { height: below, normal: Vec3::Z, cost }, slope))
}

/// Where a foot points, from its ankle to its ball.
fn heading(turn: Quat, figure: &Figure, leg: usize) -> f32 {
    let ahead = turn * figure.ahead[leg][0];
    if ahead.xy().length_squared() < 0.04 { 0.0 } else { (-ahead.x).atan2(ahead.y) }
}

fn length(world: &[Rigid], leg: &Leg) -> f32 {
    let (hip, knee, ankle) = (world[leg.thigh].at, world[leg.shin].at, world[leg.foot].at);
    hip.distance(knee) + knee.distance(ankle)
}

/// Turns the thigh and the shin so that the ankle is at a place, with the knee where it was as far as
/// possible. The foot gets the given turn. The knee goes over to another side of the leg without haste,
/// because the side of a leg that is nearly straight says little, and a leg in the air becomes straight
/// slowly, because the knee would jump there.
fn bend(
    figure: &Figure,
    leg: usize,
    ankle: Vec3,
    turn: Quat,
    foot: &mut Foot,
    local: &mut [Rigid],
    world: &mut [Rigid],
) {
    let of = &figure.legs[leg];
    let (hip, knee, was) = (world[of.thigh].at, world[of.shin].at, world[of.foot].at);
    let (a, b) = (hip.distance(knee), knee.distance(was));
    let way = ankle - hip;
    // Between folded and straight. Where one bone is hardly there, there is nothing between them, and
    // the leg stays as the movement has it.
    let (folded, long) = ((a - b).abs() * 1.01 + 1e-4, (a + b) * 0.9995);
    if !(folded < long && way.is_finite()) {
        return;
    }
    let soft = if foot.mode == Mode::Down { 0.0 } else { long * SOFT };
    let far = match way.length() - (long - soft) {
        over if soft > 0.0 && over > 0.0 => long - soft * (-over / soft).exp(),
        over => over + long - soft,
    };
    let far = far.clamp(folded, long);
    let (Some(old), Some(new)) = ((was - hip).try_normalize(), way.try_normalize()) else { return };
    let swing = Quat::from_rotation_arc(old, new);
    // The side the knee is on. A straight leg has none, so a little of where knees point is added.
    let side = knee - hip + world[of.thigh].turn * figure.ahead[leg][1] * (0.05 * a);
    let side = swing * (side - old * side.dot(old));
    let across = |v: Vec3| (v - new * v.dot(new)).try_normalize();
    let wanted = across(side).unwrap_or(new.any_orthonormal_vector());
    let side = match across(foot.side) {
        Some(kept) => {
            let off = new.dot(kept.cross(wanted)).atan2(kept.dot(wanted));
            Quat::from_axis_angle(new, (off * 0.35).clamp(-0.12, 0.12)) * kept
        }
        None => wanted,
    };
    foot.side = side;
    let along = ((a * a + far * far - b * b) / (2.0 * far)).clamp(-a, a);
    let bent = hip + new * along + side * (a * a - along * along).max(0.0).sqrt();
    let end = hip + new * far;
    let onto = |from: Vec3, to: Vec3| {
        Quat::from_rotation_arc(from.normalize_or(new), to.normalize_or(new))
    };
    let thigh = onto(swing * (knee - hip), bent - hip) * swing;
    let shin = onto(thigh * (was - knee), end - bent) * thigh;
    let (thigh, shin) = (thigh * world[of.thigh].turn, shin * world[of.shin].turn);
    for &bone in &figure.chains[leg] {
        let above = figure.bones[bone].parent.map_or(Rigid::IDENTITY, |above| world[above]);
        let wanted = match bone {
            _ if bone == of.thigh => Some(thigh),
            _ if bone == of.shin => Some(shin),
            _ if bone == of.foot => Some(turn),
            _ => None,
        };
        if let Some(wanted) = wanted {
            local[bone].turn = (above.turn.conjugate() * wanted).normalize();
        }
        world[bone] = above * local[bone];
    }
}
