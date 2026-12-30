//! What can be hit: the shapes of bodies and of what they hold, and who touches whom.

use crate::{
    Figure, PersonId, Rigid, STEP, World,
    physique::{longest, points},
    rigid::between,
    world::{Someone, from, pool, pose, to},
};
use glam::{Mat3, Quat, Vec3};
use rapier3d::{
    parry::query::{ShapeCastOptions, cast_shapes, contact},
    prelude as r,
};
use rayon::prelude::*;

/// What is held has a shape of its own if it reaches this far, as a share of the height.
const HELD: f32 = 0.12;
/// Metres that a blow goes from one look to the next, for a figure of 1.8 m, and how often it looks at
/// most in a step.
const APART: f32 = 0.06;
const MOST_LOOKS: usize = 12;
/// Hits that wait for somebody to ask for them.
const MOST_HITS: usize = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TargetId(pub u32);

/// An upright capsule that can be hit, for somebody who is no [`crate::Person`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    /// The lowest point.
    pub at: Vec3,
    pub radius: f32,
    pub height: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Whom {
    Person(PersonId),
    Target(TargetId),
}

/// Somebody hits somebody.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub who: PersonId,
    pub whom: Whom,
    /// Where on the one who is hit, and the bone of his that is there. A shield has a bone of its own.
    pub at: Vec3,
    pub bone: Option<usize>,
    /// Which way what strikes goes there, and how many metres a second.
    pub way: Vec3,
    pub speed: f32,
    /// The bone that strikes.
    pub with: usize,
    /// Which of the graph's states strikes, and the number of the blow, see [`crate::Blow`].
    pub state: usize,
    pub blow: u64,
}

/// Somebody whom a ball touches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    pub whom: Whom,
    pub bone: Option<usize>,
    pub at: Vec3,
    /// How much of its way the ball has gone.
    pub share: f32,
}

/// The shape of a part of the body, or of something that it holds.
pub(crate) struct Skin {
    bone: usize,
    /// Where the shape is, seen from the bone.
    place: Rigid,
    shape: r::SharedShape,
    /// Metres from its middle to the farthest of it.
    reach: f32,
    /// Whether it strikes if the graph does not say what does.
    strikes: bool,
}

impl std::fmt::Debug for Skin {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_struct("Skin").field("bone", &self.bone).field("reach", &self.reach).finish()
    }
}

/// Everything about a figure that can be hit or can hit.
#[derive(Debug)]
pub(crate) struct Skins {
    all: Vec<Skin>,
    /// Metres from the hips to the farthest of it, however the limbs are stretched.
    reach: f32,
}

impl Skins {
    /// Limbs are capsules, and what is held is a box: a shield is flat, and a blade ends where it ends.
    pub fn new(figure: &Figure) -> Self {
        let physique = figure.physique();
        let points = points(figure);
        let is_limb = |bone: usize| {
            let (part, own) = physique.of_bone[bone];
            own && !physique.parts[part].sticks_out
        };
        let held: Vec<bool> = (0..figure.bones.len())
            .map(|bone| {
                let wide = wide(&points[bone]) > HELD * figure.height;
                wide && !is_limb(bone) && !figure.carries[bone]
            })
            .collect();
        let armed = physique.parts.iter().any(|part| part.sticks_out);
        let mut all = vec![];
        for (n, limb) in physique.parts.iter().enumerate().filter(|(_, part)| !part.sticks_out) {
            let own = (0..held.len()).filter(|bone| physique.of_bone[*bone].0 == n && !held[*bone]);
            let inside: Vec<Vec3> = own.flat_map(|bone| points[bone].iter().copied()).collect();
            let (ends, radius) = physique.fit(figure, n, &inside);
            let middle = (ends[0] + ends[1]) * 0.5;
            let ends = ends.map(|end| end - middle);
            // Hands and feet, but no head.
            let last = !physique.parts.iter().any(|p| p.parent == Some(n) && !p.sticks_out);
            all.push(Skin {
                bone: limb.bone,
                place: figure.stands[limb.bone].inverse() * Rigid::new(Quat::IDENTITY, middle),
                shape: r::SharedShape::capsule(to(ends[0]), to(ends[1]), radius),
                reach: ends[0].length() + radius,
                strikes: !armed && last && !figure.is_below(figure.top, limb.bone),
            });
        }
        for bone in (0..held.len()).filter(|bone| held[*bone]) {
            let (place, half) = boxed(&points[bone]);
            all.push(Skin {
                bone,
                place: figure.stands[bone].inverse() * place,
                shape: r::SharedShape::cuboid(half.x, half.y, half.z),
                reach: half.length(),
                strikes: physique.of_bone[bone].1,
            });
        }
        // Metres from the hips along the bones to each of them.
        let mut far = vec![0.0f32; figure.bones.len()];
        for (n, bone) in figure.bones.iter().enumerate().skip(figure.hips + 1) {
            if let Some(above) = bone.parent {
                far[n] = far[above] + figure.stands[n].at.distance(figure.stands[above].at);
            }
        }
        let reach = |skin: &Skin| far[skin.bone] + skin.place.at.length() + skin.reach;
        let reach = all.iter().map(reach).fold(0.0, f32::max);
        Self { all, reach }
    }
}

/// How wide some points are apart along one of the three directions.
fn wide(points: &[Vec3]) -> f32 {
    let low = points.iter().copied().fold(Vec3::MAX, Vec3::min);
    let high = points.iter().copied().fold(Vec3::MIN, Vec3::max);
    if points.is_empty() { 0.0 } else { (high - low).max_element() }
}

/// The box around some points, along the direction in which they reach the farthest.
fn boxed(points: &[Vec3]) -> (Rigid, Vec3) {
    let along = longest(points).unwrap_or(Vec3::Z);
    let flat: Vec<Vec3> = points.iter().map(|p| p.reject_from_normalized(along)).collect();
    let across = longest(&flat).map(|across| across.reject_from_normalized(along));
    let across = across.and_then(Vec3::try_normalize).unwrap_or(along.any_orthonormal_vector());
    let axes = Mat3::from_cols(along, across, along.cross(across));
    let seen = || points.iter().map(|p| axes.transpose() * *p);
    let (low, high) = (seen().fold(Vec3::MAX, Vec3::min), seen().fold(Vec3::MIN, Vec3::max));
    let half = ((high - low) * 0.5).max(Vec3::splat(0.005));
    (Rigid::new(Quat::from_mat3(&axes).normalize(), axes * ((low + high) * 0.5)), half)
}

/// A shape somewhere, for as long as something is looked for.
struct Placed<'a> {
    bone: Option<usize>,
    place: Rigid,
    shape: &'a dyn r::Shape,
    reach: f32,
}

impl Skin {
    fn placed(&self, world: &[Rigid]) -> Placed<'_> {
        Placed {
            bone: Some(self.bone),
            place: world[self.bone] * self.place,
            shape: &*self.shape,
            reach: self.reach,
        }
    }
}

impl Target {
    /// Half its length without the round ends, its radius, and where it is.
    pub(crate) fn capsule(&self) -> (r::Capsule, Rigid) {
        let radius = self.radius.min(self.height * 0.5).max(0.001);
        let half = (self.height * 0.5 - radius).max(0.0);
        let middle = self.at + Vec3::Z * (radius + half);
        (r::Capsule::new_z(half, radius), Rigid::new(Quat::IDENTITY, middle))
    }

    fn reach(&self) -> f32 {
        self.height.max(self.radius)
    }
}

/// How far a place is from a line.
fn beside(place: Vec3, start: Vec3, way: Vec3) -> f32 {
    let share = (place - start).dot(way) / way.length_squared().max(1e-12);
    place.distance(start + way * share.clamp(0.0, 1.0))
}

/// Where a ball that goes along a line first touches a shape, and how much of its way it has gone.
fn ball(start: Vec3, way: Vec3, radius: f32, other: &Placed) -> Option<(f32, Vec3)> {
    let (ball, place) = (r::Ball::new(radius), pose(other.place));
    let touch = |share: f32| {
        let at = pose(Rigid::new(Quat::IDENTITY, start + way * share));
        let near = contact(&at, &ball, &place, other.shape, radius * 0.1 + 0.01).ok()??;
        Some((near.dist, from(near.point2)))
    };
    if let Some((dist, at)) = touch(0.0)
        && dist <= 0.0
    {
        return Some((0.0, at));
    }
    if way.length_squared() < 1e-12 {
        return None;
    }
    let options = ShapeCastOptions { max_time_of_impact: 1.0, ..ShapeCastOptions::default() };
    let at = pose(Rigid::new(Quat::IDENTITY, start));
    let hit = cast_shapes(&at, to(way), &ball, &place, to(Vec3::ZERO), other.shape, options);
    let share = hit.ok()??.time_of_impact;
    Some((share, touch(share).map_or(start + way * share, |(_, at)| at)))
}

/// A target, and where it was a step ago.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Mark {
    pub target: Target,
    pub was: Vec3,
}

pub(crate) type Marks = std::collections::BTreeMap<TargetId, Mark>;

/// Metres a second above which a target has not gone somewhere, but has been put there.
const PUT: f32 = 15.0;

impl Target {
    /// How fast it goes, if it was somewhere else a step ago.
    pub(crate) fn speed(&self, was: Vec3) -> Vec3 {
        let speed = (self.at - was) / STEP;
        if speed.length() <= PUT { speed } else { Vec3::ZERO }
    }
}

impl World {
    pub fn add_target(&mut self, target: Target) -> TargetId {
        let id = TargetId(self.id());
        self.targets.insert(id, Mark { target, was: target.at });
        id
    }

    pub fn target_mut(&mut self, id: TargetId) -> Option<&mut Target> {
        self.targets.get_mut(&id).map(|mark| &mut mark.target)
    }

    pub fn remove_target(&mut self, id: TargetId) -> bool {
        self.targets.remove(&id).is_some()
    }

    /// Who has hit whom since the last call, in the order of the steps and of the people. A blow is told
    /// once for everybody whom it hits.
    pub fn take_hits(&mut self) -> Vec<Hit> {
        std::mem::take(&mut self.hits)
    }

    /// Everybody whom a ball touches on a straight way, the first ones first.
    pub fn touched(&self, start: Vec3, radius: f32, way: Vec3) -> Vec<Touch> {
        let mut out = vec![];
        if !(start.is_finite() && way.is_finite() && radius > 0.0 && radius.is_finite()) {
            return out;
        }
        for (id, person) in self.people() {
            let (world, skins) = (person.bones(), person.figure.skins());
            if beside(world[person.figure.hips].at, start, way) > radius + skins.reach {
                continue;
            }
            let near = skins.all.iter().map(|skin| skin.placed(world)).filter_map(|other| {
                let near = beside(other.place.at, start, way) <= radius + other.reach;
                let (share, at) = near.then(|| ball(start, way, radius, &other))??;
                Some(Touch { whom: Whom::Person(id), bone: other.bone, at, share })
            });
            out.extend(near.min_by(|a, b| a.share.total_cmp(&b.share)));
        }
        for (id, Mark { target, .. }) in &self.targets {
            let (shape, place) = target.capsule();
            let other = Placed { bone: None, place, shape: &shape, reach: target.reach() };
            let touch = ball(start, way, radius, &other);
            let whom = Whom::Target(*id);
            out.extend(touch.map(|(share, at)| Touch { whom, bone: None, at, share }));
        }
        out.sort_by(|a, b| a.share.total_cmp(&b.share));
        out
    }

    /// Looks whom the blows of this step hit.
    pub(crate) fn strike(&mut self) {
        let strikers =
            self.people.iter().filter(|(_, one)| one.goes && one.person.blow().is_some());
        let strikers: Vec<_> = strikers.collect();
        let hits: Vec<Hit> = match self.threads_for(strikers.len()) {
            1 => strikers.iter().flat_map(|(id, one)| self.struck_by(**id, one)).collect(),
            threads => pool(threads).install(|| {
                let each = strikers.par_iter().map(|(id, one)| self.struck_by(**id, one));
                each.collect::<Vec<_>>().concat()
            }),
        };
        for hit in &hits {
            let struck = &mut self.people.get_mut(&hit.who).expect("he has just struck").struck;
            if struck.0 != hit.blow {
                *struck = (hit.blow, vec![]);
            }
            struck.1.push(hit.whom);
        }
        self.hits.extend(hits);
        // Whoever does not ask loses what is old.
        let old = self.hits.len().saturating_sub(MOST_HITS);
        self.hits.drain(..old);
    }

    /// Whom one blow hits in this step.
    fn struck_by(&self, id: PersonId, striker: &Someone) -> Vec<Hit> {
        let mut hits = vec![];
        let person = &striker.person;
        let Some(blow) = person.blow() else { return hits };
        let (figure, skins) = (&person.figure, person.figure.skins());
        let with = &person.graph().states[blow.state].with;
        let own = |skin: &&Skin| match with.is_empty() {
            true => skin.strikes,
            false => with.iter().any(|bone| figure.is_below(skin.bone, *bone)),
        };
        let own: Vec<&Skin> = skins.all.iter().filter(own).collect();
        let [now, before] = [0, 1].map(|n| &person.before[n].world);
        let hips = now[figure.hips].at;
        let mut look = |whom: Whom, middle: Vec3, reach: f32, others: &dyn Fn() -> Vec<First>| {
            let known = striker.struck.0 == blow.number && striker.struck.1.contains(&whom);
            if known || middle.distance(hips) > skins.reach + reach {
                return;
            }
            let first = others().into_iter().min_by(|a, b| a.share.total_cmp(&b.share));
            hits.extend(first.map(|first| Hit {
                who: id,
                whom,
                at: first.at,
                bone: first.bone,
                way: first.speed.try_normalize().unwrap_or(person.root.turn * Vec3::Y),
                speed: first.speed.length(),
                with: first.with,
                state: blow.state,
                blow: blow.number,
            }));
        };
        let sweeps = |others: &[Placed]| -> Vec<First> {
            let size = figure.height / 1.8;
            own.iter().filter_map(|skin| sweep(size, skin, before, now, others)).collect()
        };
        for (other, struck) in self.people.iter().filter(|(other, _)| **other != id) {
            let (world, figure) = (struck.person.bones(), &struck.person.figure);
            let theirs = figure.skins();
            look(Whom::Person(*other), world[figure.hips].at, theirs.reach, &|| {
                let placed: Vec<Placed> =
                    theirs.all.iter().map(|skin| skin.placed(world)).collect();
                sweeps(&placed)
            });
        }
        for (other, Mark { target, .. }) in &self.targets {
            let (shape, place) = target.capsule();
            let reach = target.reach();
            look(Whom::Target(*other), place.at, reach, &|| {
                sweeps(&[Placed { bone: None, place, shape: &shape, reach }])
            });
        }
        hits
    }
}

/// What something touches first.
struct First {
    share: f32,
    at: Vec3,
    bone: Option<usize>,
    speed: Vec3,
    with: usize,
}

/// The first of some shapes that something touches on its way through a step.
fn sweep(
    size: f32,
    skin: &Skin,
    before: &[Rigid],
    now: &[Rigid],
    others: &[Placed],
) -> Option<First> {
    let [a, b] = [before, now].map(|world| world[skin.bone] * skin.place);
    let far = a.at.distance(b.at) + a.turn.angle_between(b.turn).min(1.0) * skin.reach;
    let near = |other: &&Placed| {
        other.place.at.distance((a.at + b.at) * 0.5) <= far + skin.reach + other.reach
    };
    let near: Vec<&Placed> = others.iter().filter(near).collect();
    if near.is_empty() || !far.is_finite() {
        return None;
    }
    let looks = ((far / (APART * size)).ceil() as usize).clamp(1, MOST_LOOKS);
    // Between two looks, it comes this close to whatever it goes through.
    let close = far / looks as f32 * 0.5;
    (1..=looks).find_map(|look| {
        let share = look as f32 / looks as f32;
        let place = Rigid::new(between(a.turn, b.turn, share), a.at.lerp(b.at, share));
        let touches = near.iter().filter_map(|other| {
            let (own, theirs) = (pose(place), pose(other.place));
            let near = contact(&own, &*skin.shape, &theirs, other.shape, close).ok()??;
            (near.dist <= close).then_some((near, other.bone))
        });
        let (near, bone) = touches.min_by(|a, b| a.0.dist.total_cmp(&b.0.dist))?;
        let own = place.inverse().point(from(near.point1));
        let speed = (b.point(own) - a.point(own)) / STEP;
        Some(First { share, at: from(near.point2), bone, speed, with: skin.bone })
    })
}
