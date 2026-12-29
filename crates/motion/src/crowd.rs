//! People who make room for each other.

use crate::{Person, PersonId, STEP, Target, TargetId, Whom, World};
use glam::{Vec2, Vec3, Vec3Swizzles};
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

/// How wide the trunk of somebody is, as a share of the height: half of what others keep clear of.
pub(crate) const TRUNK: f32 = 0.17;
/// Metres per second and second at which people slow down before others, and at which they turn aside.
const SLOWS: f32 = 3.0;
const TURNS_ASIDE: f32 = 20.0;
/// How many times a second those who stand in each other come apart by what they are too close, and
/// how many metres a second they go for that at most.
const PARTS: f32 = 5.0;
const MOST_PART: f32 = 1.5;
/// How many directions to each side of his own somebody looks into, and the radians between them.
const LOOKS: i32 = 7;
const BESIDE: f32 = 0.2;
/// For how many seconds a way should be free, and for how many it has to be for him to turn aside.
const FREE: f32 = 1.2;
const WORTH: f32 = 0.3;
/// How much a direction counts for being on the side that he has chosen before.
const STAYS: f32 = 0.1;
/// Metres a second from which on somebody goes somewhere, and tries to get around what is in the way.
const GOES: f32 = 0.3;
/// Metres a second above which a target has not gone somewhere, but has been put there.
const PUT: f32 = 15.0;

/// Somebody who has to be kept clear of.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Stander {
    pub whom: Whom,
    pub at: Vec3,
    pub radius: f32,
    height: f32,
    speed: Vec3,
}

/// Where everybody stands who is not loose, at the start of a step. All go by that, and so it plays no
/// part who is the first one to go on.
#[derive(Debug, Default)]
pub(crate) struct Crowd {
    /// From left to right.
    all: Vec<Stander>,
    widest: f32,
    /// Nanoseconds for which people have looked for room, if that is to be known.
    took: Option<AtomicU64>,
}

/// How somebody has got out of the way so far.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Yielding {
    /// The speed that he goes with, as long as it is not his own.
    speed: Option<Vec2>,
    /// The side on which he goes around somebody: -1 is the right one.
    side: f32,
}

impl Target {
    /// How fast it goes, if it was somewhere else a step ago.
    pub(crate) fn speed(&self, was: Vec3) -> Vec3 {
        let speed = (self.at - was) / STEP;
        if speed.length() <= PUT { speed } else { Vec3::ZERO }
    }
}

impl World {
    pub(crate) fn crowd(&self) -> Crowd {
        let people = self.people.iter().filter(|(_, one)| !one.person.loose);
        let people = people.map(|(id, one)| one.person.stander(*id));
        let targets = self.targets.iter().map(|(id, mark)| Stander {
            whom: Whom::Target(*id),
            at: mark.target.at,
            radius: mark.target.radius,
            height: mark.target.height,
            speed: mark.target.speed(mark.was),
        });
        let mut all: Vec<Stander> =
            people.chain(targets).filter(|one| one.at.is_finite() && one.radius >= 0.0).collect();
        all.sort_by(|a, b| a.at.x.total_cmp(&b.at.x).then(a.whom.cmp(&b.whom)));
        let widest = all.iter().map(|one| one.radius).fold(0.0, f32::max);
        Crowd { all, widest, took: self.watched.then(AtomicU64::default) }
    }
}

impl Person {
    pub(crate) fn stander(&self, id: PersonId) -> Stander {
        let height = self.figure.height;
        let speed = (self.before[0].root.at - self.before[1].root.at) / STEP;
        Stander {
            whom: Whom::Person(id),
            at: self.root.at,
            radius: height * TRUNK,
            height,
            speed: if self.is_held() { Vec3::ZERO } else { speed },
        }
    }
}

impl Crowd {
    pub fn took(&self) -> Duration {
        Duration::from_nanos(self.took.as_ref().map_or(0, |took| took.load(Ordering::Relaxed)))
    }

    /// Everybody whose trunk is less than so far away from that of somebody else, but for himself.
    fn near(&self, own: &Stander, far: f32) -> Vec<&Stander> {
        let reach = own.radius + far;
        let first = self.all.partition_point(|one| one.at.x < own.at.x - reach - self.widest);
        let others = self.all[first..].iter();
        others
            .take_while(|one| one.at.x <= own.at.x + reach + self.widest)
            .filter(|one| {
                one.whom != own.whom
                    && one.at.xy().distance(own.at.xy()) < reach + one.radius
                    && one.at.z < own.at.z + own.height
                    && own.at.z < one.at.z + one.height
            })
            .collect()
    }

    /// The speed with which somebody runs into nobody. He slows down before others, goes around them if
    /// he is on his way, and comes apart from those whom he stands in. Of two people each one does half
    /// of it, and beside a target he does all.
    pub fn make_room(&self, own: &Stander, speed: Vec3, yielding: &mut Yielding) -> Vec3 {
        let Some(took) = &self.took else { return self.room(own, speed, yielding) };
        let start = Instant::now();
        let speed = self.room(own, speed, yielding);
        took.fetch_add(start.elapsed().as_nanos() as u64, Ordering::Relaxed);
        speed
    }

    fn room(&self, own: &Stander, speed: Vec3, yielding: &mut Yielding) -> Vec3 {
        let wanted = speed.xy();
        let fast = wanted.length();
        let mut near = self.near(own, (fast * fast / (2.0 * SLOWS)).max(fast * FREE) + 0.1);
        // What cannot give way has the last word.
        near.sort_by_key(|one| matches!(one.whom, Whom::Target(_)));
        let goes = if near.is_empty() {
            wanted
        } else {
            let mut speed = own.around(&near, wanted, yielding);
            // One may push him into the next, so it is gone through several times.
            for _ in 0..3 {
                for other in &near {
                    let (way, most) = own.most(other);
                    speed += way * (most - speed.dot(way)).min(0.0);
                }
            }
            speed
        };
        let was = yielding.speed.unwrap_or(wanted);
        let now = was + (goes - was).clamp_length_max(TURNS_ASIDE * STEP);
        yielding.speed = (now.distance(wanted) > 1e-4).then_some(now);
        if yielding.speed.is_none() { speed } else { now.extend(speed.z) }
    }
}

impl Stander {
    /// The speed in the direction closest to his own in which nobody is in the way for a while.
    fn around(&self, near: &[&Self], wanted: Vec2, yielding: &mut Yielding) -> Vec2 {
        let fast = wanted.length();
        if fast < GOES {
            yielding.side = 0.0;
            return wanted;
        }
        let free = |speed: Vec2| {
            let meets = near.iter().map(|other| self.meets(other, speed));
            meets.fold(FREE, f32::min)
        };
        let mut best = (free(wanted) / FREE, wanted, 0.0);
        for n in 1..=LOOKS {
            for side in [-1.0, 1.0] {
                let angle = side * n as f32 * BESIDE;
                let speed = Vec2::from_angle(angle).rotate(wanted);
                let free = free(speed);
                let stays = if side == yielding.side { STAYS } else { 0.0 };
                let counts = free / FREE * (angle * 0.5).cos() + stays;
                if free > WORTH && counts > best.0 + 1e-3 {
                    best = (counts, speed, side);
                }
            }
        }
        yielding.side = best.2;
        best.1
    }

    /// Seconds until he touches somebody else, at this speed.
    fn meets(&self, other: &Self, speed: Vec2) -> f32 {
        let (apart, speed) = (other.at.xy() - self.at.xy(), speed - other.speed.xy());
        let touch = self.radius + other.radius;
        let (toward, fast) = (apart.dot(speed), speed.length_squared());
        if toward <= 0.0 || fast < 1e-6 {
            return f32::MAX;
        }
        let deep = toward * toward - fast * (apart.length_squared() - touch * touch);
        if deep <= 0.0 { f32::MAX } else { ((toward - deep.sqrt()) / fast).max(0.0) }
    }

    /// The direction to somebody else, and how fast he may go there at most.
    fn most(&self, other: &Self) -> (Vec2, f32) {
        let apart = other.at.xy() - self.at.xy();
        // Two who stand in the same place go apart along X.
        let aside = if self.whom < other.whom { Vec2::X } else { Vec2::NEG_X };
        let way = apart.try_normalize().unwrap_or(aside);
        let left = apart.length() - self.radius - other.radius;
        let both = matches!(other.whom, Whom::Person(_));
        let theirs = other.speed.xy().dot(way);
        if left > 0.0 {
            // Whoever comes towards him slows down as well.
            let share = if both && theirs < -GOES { 0.5 } else { 1.0 };
            return (way, theirs.max(0.0) + (2.0 * SLOWS * left).sqrt() * share);
        }
        let parts = (-left * PARTS).min(MOST_PART);
        if both { (way, -parts * 0.5) } else { (way, theirs.min(0.0) - parts) }
    }
}

/// A target, and where it was a step ago.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Mark {
    pub target: Target,
    pub was: Vec3,
}

pub(crate) type Marks = std::collections::BTreeMap<TargetId, Mark>;
