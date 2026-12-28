//! Feet that keep their place on the ground.
//!
//! A movement says when each foot stands. While it does, the ball of the foot stays where it came
//! down, and the leg and the hips give way. When the movement wants a foot somewhere else, for
//! example because another movement has begun, the foot is lifted and set down there, one at a time.

use crate::{
    Figure, Rigid,
    figure::Leg,
    leftover::{Fade, PLACE},
    rigid::wrap,
};
use glam::{Quat, Vec3, Vec3Swizzles};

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

/// What the movement says about one leg at this moment.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Wish {
    pub down: bool,
    /// Seconds until the foot is lifted, or until it comes down.
    pub next: f32,
    /// Where the ball of the foot will come down, seen from where the figure then is.
    pub landing: Option<Vec3>,
}

/// Everything the feet have to know in one step.
pub(crate) struct Walk<'a> {
    pub figure: &'a Figure,
    pub ground: &'a dyn Ground,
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

    /// Goes on for one step towards a goal that it reaches after `left` seconds, and stops there.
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
    /// The height of the ground for this foot.
    base: Reach,
    tilt: Vec3,
    /// For a step: its length and height, and how much of it has passed.
    over: f32,
    high: f32,
    since: f32,
    /// Where the movement had it in the step before: over the ground, and above it.
    goal: Vec3,
    /// How much of its length the leg needs to reach the foot, one step ago and two steps ago, with the
    /// hips as low as they may be.
    strain: [f32; 2],
    /// How far the hips would have to come down for it at the moment.
    short: f32,
    /// The side of the leg that the knee is on.
    side: Vec3,
    /// How far below the hip the ankle has to be, once it has been in the air.
    below: Option<f32>,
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

    /// The height at which the root is: between the grounds of the feet.
    pub fn height(&self) -> Option<f32> {
        let sum: f32 = self.feet.iter().map(|foot| foot.base.at).sum();
        (!self.feet.is_empty()).then(|| sum / self.feet.len() as f32)
    }

    /// Takes hold of the ground with the feet where they are. `balls` are their places in the world.
    pub fn hold(&mut self, walk: &Walk, balls: &[Vec3], speeds: &[Vec3]) {
        (self.drop, self.dropping) = (0.0, 0.0);
        self.feet = (0..walk.figure.legs.len())
            .map(|leg| {
                let floor = look(walk, balls[leg]);
                let base = floor.map_or(walk.root.at.z, |floor| floor.height);
                Foot {
                    mode: Mode::Free,
                    ball: balls[leg],
                    speed: speeds[leg],
                    base: Reach::still(base),
                    tilt: floor.map_or(Vec3::Z, |floor| floor.normal),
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
            let was = match walk.cut {
                Some(cut) => place(&cut[leg]) - walk.speed * step,
                None if fresh => goal - walk.speed * step,
                None => foot.goal,
            };
            let moves = (goal - was) / step;
            let turned = heading(walk.root.turn * walk.goals[leg].turn, walk.figure, leg);
            let wish = walk.wishes[leg];
            let wants = self.wants(leg, walk, goal, turned);
            let foot = &mut self.feet[leg];
            // How far the foot is from where the movement has it, and how fast that changes.
            let off = foot.ball - Vec3::Z * foot.base.at - was;
            let ease = foot.speed - moves;
            if walk.cut.is_some() || fresh {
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
                Mode::Free if wish.down && off.z < 0.02 && ease.length() < 0.3 => {
                    foot.mode = Mode::Down;
                    foot.heading = turned;
                    None
                }
                Mode::Swing | Mode::Step | Mode::Free if walk.cut.is_some() || fresh => {
                    let far = flat(off).length();
                    Some(if wish.down {
                        (Mode::Step, (0.16 + 0.25 * far).min(0.6), (0.10 * far).min(0.08))
                    } else {
                        (Mode::Swing, wish.next.clamp(0.10, 0.6).max(enough(far)), 0.0)
                    })
                }
                Mode::Step if !wish.down => {
                    // The movement lifts it by itself, before it has come down.
                    foot.mode = Mode::Swing;
                    None
                }
                _ => None,
            };
            if let Some((mode, over, high)) = lift {
                (foot.mode, foot.over, foot.high, foot.since) = (mode, over, high, 0.0);
                foot.off = Fade::new(flat(off), flat(ease), over);
            }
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
                // Only a foot that reaches the ground can stand on it.
                let lands = lands && foot.short < 0.005 * walk.figure.height;
                let left = (foot.over - foot.since).max(0.0);
                let end = match (foot.mode, wish.landing) {
                    (Mode::Swing, Some(ball)) => walk.root.point(ball) + walk.speed * wish.next,
                    _ => goal + walk.speed * left,
                };
                let at = goal + foot.off.value();
                let floor = look(walk, Vec3::new(end.x, end.y, walk.root.at.z));
                foot.base.go(floor.map_or(walk.root.at.z, |f| f.height), left, step);
                let normal = floor.map_or(Vec3::Z, |f| f.normal);
                foot.tilt = foot.tilt.lerp(normal, (step * 12.0).min(1.0)).normalize_or(Vec3::Z);
                foot.askew.pass(step);
                foot.ball = Vec3::new(at.x, at.y, foot.ball.z);
                if lands {
                    // From here on it stays, at the height that the ground really has there.
                    foot.mode = Mode::Down;
                    foot.heading = wrap(turned + foot.askew.value().x);
                    if let Some(floor) = look(walk, Vec3::new(at.x, at.y, walk.root.at.z)) {
                        foot.base = Reach::still(floor.height);
                    }
                }
            }
            foot.up.pass(step);
            let share = (foot.since / foot.over.max(1e-3)).clamp(0.0, 1.0);
            let lifted = foot.mode == Mode::Step || foot.mode == Mode::Swing;
            let rise =
                if lifted { foot.high * 16.0 * (share * (1.0 - share)).powi(2) } else { 0.0 };
            foot.ball.z = foot.base.at + goal.z + foot.up.value().z + rise;
            foot.speed = (foot.ball - before) / step;
            foot.goal = goal;
        }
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
        let off = flat(goal - foot.ball).length();
        let askew = wrap(turned - foot.heading).abs();
        let scale = walk.figure.height / 1.8;
        let far = off > OFF * scale || askew > ASKEW;
        let others = self.feet.iter().enumerate().filter(|(n, _)| *n != leg);
        let mut firm = true;
        for (n, other) in others {
            let away = flat(walk.root.point(walk.goals[n].at) - other.ball).length();
            // Of two feet that are off, the one that is farther off goes first.
            firm &= other.mode == Mode::Down && (away <= off || away <= OFF * scale);
        }
        // A leg that will not reach any more has to let go in time.
        let tight = foot.strain[0] + (foot.strain[0] - foot.strain[1]).max(0.0) * 2.0 > 1.0;
        far && !soon && firm || tight
    }

    /// Bends the legs so that the feet are where [`Self::plan`] has put them. `world` are the bones as
    /// the movement leaves them.
    pub fn bend(&mut self, walk: &Walk, local: &mut [Rigid], world: &mut Vec<Rigid>) {
        let figure = walk.figure;
        let mut wanted = Vec::with_capacity(self.feet.len());
        // How far the hips have to come down for the feet that stand, and should for the others.
        let (mut needed, mut better) = (0.0f32, 0.0f32);
        // Someone who goes fast lifts his foot instead of going down with the hips.
        let slow = (1.0 - walk.speed.length() / HURRIED).max(0.0);
        let lower = LOWER * figure.height * slow;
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
            let upright = foot.tilt.z.clamp(-1.0, 1.0) > 0.9999;
            let tilt =
                if upright { Quat::IDENTITY } else { Quat::from_rotation_arc(Vec3::Z, foot.tilt) };
            let mut turn = (tilt * Quat::from_rotation_z(fix) * turn).normalize();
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
            if foot.mode == Mode::Down {
                // A heel comes up before the leg gets too short.
                let raise = heel(ankle - foot.ball, hip - Vec3::Z * self.drop - foot.ball, long);
                ankle = foot.ball + raise * (ankle - foot.ball);
                turn = (raise * turn).normalize();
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
                let least = foot.base.at + figure.stands[leg.foot].at.z;
                ankle.z = ankle.z.min((low - below).max(least));
            }
            // With the hips as low as they go for this.
            let low = (hip.z - ankle.z - lower).max(0.0);
            foot.strain = [(across + low * low).sqrt() / long, foot.strain[0]];
            wanted.push(Some((ankle, turn)));
        }
        // Down with the feet, and up again without haste.
        let pull = RISES * RISES * (needed.max(better) - self.drop) - 2.0 * RISES * self.dropping;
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

fn look(walk: &Walk, at: Vec3) -> Option<Floor> {
    let height = walk.figure.height;
    walk.ground.under(at, height * LOOK_UP, height * LOOK_DOWN)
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
