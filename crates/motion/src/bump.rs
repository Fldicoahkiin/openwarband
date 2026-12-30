//! Loose bodies that hit people who stand, and those who stand in their way.
//!
//! Whoever is not loose goes as his movements say, whatever flies into him. For the bodies around him, he
//! is something solid that moves so. What he does about it is up to his graph, which is told how hard he
//! has been hit.

use crate::{
    Cause, Part, Person, PersonId, Rigid, STEP, TargetId, Told, Whom, World,
    crowd::Mark,
    person::GRAVITY,
    physique::{MASS, Physique},
    world::{Body, GROUPS, MOST_SPIN, Someone, from, groups, place, pose, to},
};
use glam::{Quat, Vec3, Vec3Swizzles};
use rapier3d::prelude as r;
use std::collections::{BTreeMap, BTreeSet};

/// The event that somebody is told who is hit by a body.
pub const BUMPED: &str = "bumped";

/// A loose body has flown into something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bump {
    pub who: PersonId,
    /// Whom he hits. Nobody if it is something solid.
    pub whom: Option<Whom>,
    pub at: Vec3,
    /// Which way he flew, and how many metres a second he came towards what he hits.
    pub way: Vec3,
    pub speed: f32,
    /// As many metres as somebody flies who is thrown as fast as the other one is by this.
    pub push: f32,
    /// The bone with which he hits first, and the one of the other person that is there.
    pub with: usize,
    pub bone: Option<usize>,
    /// Which way something solid faces there.
    pub normal: Option<Vec3>,
    /// What has thrown him.
    pub cause: Cause,
}

/// Metres a second from which on a body hits somebody. A slower one only touches him.
const HITS: f32 = 1.0;
/// The same for something solid: that is a fall from half a metre.
const HITS_SOLID: f32 = 3.0;
/// Seconds after which a body that has touched nothing solid hits it anew, and the cosine of the angle
/// between two surfaces from which on they are two.
const AWAY: f32 = 0.2;
const OTHER: f32 = 0.7;
/// Bumps that wait for somebody to ask for them.
pub(crate) const MOST_BUMPS: usize = 10_000;
/// Metres that somebody is pushed at most by a body that knocks over nobody.
const LIGHT: f32 = 0.3;
/// Metres a second below which a body does not fly or slide any more, and people walk over it.
const LIES: f32 = 0.8;
/// How far away a body is still told about somebody, in seconds of its way and in metres.
const AHEAD: f32 = 0.05;
const AROUND: f32 = 0.1;
/// Metres for those who go while he comes.
const SPARE: f32 = 0.5;
/// Steps for which it goes on to hit him before he feels it.
const FELT: u8 = 4;
/// Metres between two who no longer stand in each other.
const APART: f32 = 0.02;
/// The share of the whole weight from which on a part of somebody is in the way.
const BULKY: f32 = 0.02;
/// Metres from the middle of a figure of 1.8 m at which its weight is, for how it turns.
const SPREAD: f32 = 0.45;

/// How a body and somebody who stands have to do with each other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Meets {
    /// They were in each other from the start. They pass through each other until they are apart.
    Inside,
    /// The body stops at him, and hits him if it is fast enough.
    Outside,
    /// It hits him: first with an arm perhaps, and then with all of its weight.
    Hitting(Blow),
    /// It has hit him.
    Hit,
}

/// What somebody gets from a body that flies into him. He is told once, after some steps.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Blow {
    steps: u8,
    /// Which way the body flew at first, how fast it came, and which bones met.
    way: Vec3,
    speed: f32,
    bones: [Option<usize>; 2],
    /// How fast it makes him in all.
    gets: Vec3,
    /// The hardest of it, and where that was.
    hardest: f32,
    at: Vec3,
}

impl Blow {
    fn told(&self, feet: f32, cause: Cause) -> Told {
        let along = self.gets.xy().try_normalize().or(self.way.xy().try_normalize());
        let along = along.unwrap_or_default();
        let height = self.at.z - feet;
        Told { dx: along.x, dy: along.y, push: self.push(), height, cause, ..Told::default() }
    }

    fn bump(&self, who: PersonId, whom: Whom, cause: Cause) -> Bump {
        Bump {
            who,
            whom: Some(whom),
            at: self.at,
            way: self.way,
            speed: self.speed,
            push: self.push(),
            with: self.bones[0].unwrap_or(0),
            bone: self.bones[1],
            normal: None,
            cause,
        }
    }

    /// As far as somebody flies who is thrown so fast.
    fn push(&self) -> f32 {
        self.gets.length_squared() / GRAVITY
    }
}

/// Somebody who stands, for the bodies around him.
pub(crate) struct Post {
    body: r::RigidBodyHandle,
    shapes: Vec<r::ColliderHandle>,
}

pub(crate) type Posts = BTreeMap<Whom, Post>;

/// Which bodies and who else touch each other in this step. Everybody has a number.
pub(crate) type Touching = BTreeSet<(u128, u128)>;

/// A capsule somewhere: its ends, its radius, and the bone that it is around.
#[derive(Clone, Copy)]
struct Capsule {
    ends: [Vec3; 2],
    radius: f32,
    bone: Option<usize>,
}

/// Somebody whose body is on its way, and how far around its middle others may have to do with it.
struct Flies {
    id: PersonId,
    middle: Vec3,
    far: f32,
}

/// Somebody who stands, in this step.
struct Stands {
    whom: Whom,
    /// Where his middle is, how fast he goes, and how far away the farthest of him is.
    middle: Vec3,
    speed: Vec3,
    reach: f32,
    capsules: Vec<Capsule>,
    /// Kilograms. A target weighs as much as a person of its height.
    weighs: f32,
    size: f32,
}

pub(crate) fn number(whom: Whom) -> u128 {
    match whom {
        Whom::Person(PersonId(id)) => id.into(),
        Whom::Target(id) => id.0.into(),
    }
}

impl Capsule {
    fn of(part: &Part, at: Rigid) -> Self {
        Self {
            ends: part.ends.map(|end| at.point(end)),
            radius: part.radius,
            bone: Some(part.bone),
        }
    }

    /// The places of the lines in two capsules that are the nearest to each other.
    fn nearest(&self, other: &Self) -> [Vec3; 2] {
        let ([a, b], [c, d]) = (self.ends, other.ends);
        let (one, two, between) = (b - a, d - c, a - c);
        let (e, f) = (one.length_squared(), two.length_squared());
        let (across, on_one, on_two) = (one.dot(two), one.dot(between), two.dot(between));
        let share = |top: f32, bottom: f32| {
            if bottom > 1e-10 { (top / bottom).clamp(0.0, 1.0) } else { 0.0 }
        };
        let s = share(across * on_two - on_one * f, e * f - across * across);
        let t = share(across * s + on_two, f);
        let s = share(across * t - on_one, e);
        [a + one * s, c + two * t]
    }
}

impl Stands {
    fn person(id: PersonId, person: &Person) -> Self {
        let physique = person.figure.physique();
        let whole: f32 = physique.parts.iter().map(|part| part.mass).sum();
        let places: Vec<Rigid> = physique.places(person.bones()).collect();
        let bulky = |part: &Part| !part.sticks_out && part.mass >= whole * BULKY;
        let parts = physique.parts.iter().zip(&places).filter(|(part, _)| bulky(part));
        let capsules: Vec<Capsule> = parts.map(|(part, at)| Capsule::of(part, *at)).collect();
        let was = physique.places(&person.before[1].world).next();
        let middle = places[0].at;
        let speed = was.filter(|_| !person.is_held()).map_or(Vec3::ZERO, |was| middle - was.at);
        Self {
            whom: Whom::Person(id),
            middle,
            speed: speed / STEP,
            reach: reach(middle, &capsules),
            capsules,
            weighs: whole,
            size: person.figure.height / 1.8,
        }
    }

    fn target(id: TargetId, mark: &Mark) -> Self {
        let (capsule, at) = mark.target.capsule();
        let ends = [capsule.segment.a, capsule.segment.b].map(|end| at.point(from(end)));
        let capsules = vec![Capsule { ends, radius: capsule.radius, bone: None }];
        Self {
            whom: Whom::Target(id),
            middle: at.at,
            speed: mark.target.speed(mark.was),
            reach: reach(at.at, &capsules),
            capsules,
            weighs: MASS * (mark.target.height / 1.8).powi(3),
            size: mark.target.height / 1.8,
        }
    }
}

fn reach(middle: Vec3, capsules: &[Capsule]) -> f32 {
    let far = |capsule: &Capsule| {
        capsule.ends[0].distance(middle).max(capsule.ends[1].distance(middle)) + capsule.radius
    };
    capsules.iter().map(far).fold(0.0, f32::max)
}

impl World {
    /// Lets bodies that fly hit whoever stands, and puts everybody who is near one in its way. Gives who
    /// touches whom in this step.
    pub(crate) fn meet(&mut self, people: &mut BTreeMap<PersonId, Someone>) -> Touching {
        let (mut touching, mut near) = (Touching::new(), BTreeSet::new());
        let knocks = self.crowding.knocks;
        let flying: Vec<Flies> =
            people.iter().filter_map(|(id, one)| self.flies(*id, one)).collect();
        let standing = self.standing(people, &flying);
        for Flies { id, .. } in flying {
            let someone = people.get_mut(&id).expect("he has just been there");
            let physique = someone.person.figure.physique();
            let body = someone.body.as_mut().expect("he flies");
            let size = someone.person.figure.height / 1.8;
            let known = std::mem::take(&mut body.meets);
            let capsules = self.capsules(body, physique);
            let mut told = vec![];
            let (middle, mut own_speed, mass) = self.whole(body);
            let own_reach = reach(middle, &capsules);
            for stands in &standing {
                let speed = own_speed - stands.speed;
                let far = speed.length() * AHEAD + AROUND;
                if middle.distance(stands.middle) > own_reach + stands.reach + far {
                    continue;
                }
                let around = |capsule: &&Capsule| {
                    let middle = (capsule.ends[0] + capsule.ends[1]) * 0.5;
                    let long = capsule.ends[0].distance(middle) + capsule.radius;
                    middle.distance(stands.middle) < long + stands.reach + far
                };
                let close = capsules.iter().filter(around);
                let pairs = close.flat_map(|a| stands.capsules.iter().map(move |b| (a, b)));
                let nearest = pairs.map(|(a, b)| {
                    let [on_a, on_b] = a.nearest(b);
                    (on_a.distance(on_b) - a.radius - b.radius, on_a, on_b, [a, b])
                });
                let nearest = nearest.min_by(|a, b| a.0.total_cmp(&b.0));
                let Some((left, one, two, [own, theirs])) = nearest else { continue };
                let way = (two - one).normalize_or(speed.normalize_or(Vec3::Y));
                let into = speed.dot(way);
                let hits = left <= into * STEP;
                let meets = match known.get(&stands.whom).copied() {
                    None if left < 0.0 => Meets::Inside,
                    Some(Meets::Inside) if left < APART => Meets::Inside,
                    Some(Meets::Hitting(blow)) if blow.steps == FELT => {
                        told.push((stands.whom, blow));
                        Meets::Hit
                    }
                    Some(Meets::Hitting(blow)) => {
                        Meets::Hitting(Blow { steps: blow.steps + 1, ..blow })
                    }
                    Some(Meets::Hit) => Meets::Hit,
                    _ if hits && into >= HITS => {
                        let (way, bones) = (own_speed.normalize_or(way), [own.bone, theirs.bone]);
                        Meets::Hitting(Blow { way, speed: into, bones, ..Blow::default() })
                    }
                    _ => Meets::Outside,
                };
                let meets = body.meets.entry(stands.whom).or_insert(meets);
                if *meets == Meets::Inside {
                    continue;
                }
                if left > far && !matches!(meets, Meets::Hitting(_)) {
                    continue;
                }
                // A target stops it. Whoever is no obstacle is flown through.
                let stops = knocks || matches!(stands.whom, Whom::Target(_));
                if stops {
                    near.insert(stands.whom);
                }
                // The body does not stop at him until he knows that he is hit.
                let Meets::Hitting(blow) = meets else {
                    if stops {
                        touching.insert((id.0.into(), number(stands.whom)));
                    }
                    continue;
                };
                if !hits {
                    continue;
                }
                let at = one + way * own.radius;
                let light = |mass: f32, middle: Vec3, size: f32| {
                    let off = (at - middle).cross(way).length() / (SPREAD * size);
                    mass / (1.0 + off * off)
                };
                let own = light(mass, middle, size);
                let theirs = light(stands.weighs, stands.middle, stands.size);
                let hard = into * own * theirs / (own + theirs);
                blow.gets += way * (hard / stands.weighs);
                if hard > blow.hardest {
                    (blow.hardest, blow.at) = (hard, at);
                }
                // Two people go on together, as far as each one is hit in the middle. A target stands.
                let gives = matches!(stands.whom, Whom::Person(_));
                let hard = if gives { hard } else { into * own };
                if stops {
                    self.recoil(body, middle, at, way * -hard / mass, size);
                }
                own_speed = self.whole(body).1;
            }
            // Whoever flies away again at once has hit him all the same.
            told.extend(known.iter().filter_map(|(whom, meets)| match meets {
                Meets::Hitting(blow) if !body.meets.contains_key(whom) => Some((*whom, *blow)),
                _ => None,
            }));
            let cause = someone.person.cause;
            for (whom, mut blow) in told {
                if !knocks && matches!(whom, Whom::Person(_)) {
                    let most = (LIGHT * GRAVITY).sqrt();
                    blow.gets = blow.gets.clamp_length_max(most);
                }
                self.bumps.push(blow.bump(id, whom, cause));
                let Whom::Person(other) = whom else { continue };
                if let Some(other) = people.get_mut(&other).filter(|other| !other.person.loose) {
                    let feet = other.person.root.at.z;
                    other.person.send(BUMPED, blow.told(feet, cause));
                }
            }
        }
        self.put_up(&standing, &near);
        touching
    }

    /// Who has flown into what since the last call. In one flight, everybody is told once whom somebody
    /// hits.
    pub fn take_bumps(&mut self) -> Vec<Bump> {
        std::mem::take(&mut self.bumps)
    }

    /// Looks whether a body has hit something solid in this step.
    pub(crate) fn land(&mut self, id: PersonId, someone: &mut Someone) {
        let moves = |body: &&mut Body| body.goes() && !body.sleeps;
        let Some(body) = someone.body.as_mut().filter(moves) else { return };
        let parts = &someone.person.figure.physique().parts;
        let mut hardest: Option<(f32, usize, Vec3, Vec3, Vec3)> = None;
        for (part, handle) in parts.iter().zip(&body.parts).filter(|(part, _)| !part.sticks_out) {
            for own in self.physics.bodies[*handle].colliders() {
                for pair in self.physics.narrow_phase.contact_pairs_with(*own) {
                    let first = pair.collider1 == *own;
                    let other = if first { pair.collider2 } else { pair.collider1 };
                    let solid = self.physics.colliders[other].parent().is_none();
                    let touches =
                        |m: &&r::ContactManifold| m.contacts().iter().any(|c| c.dist < 0.01);
                    for manifold in pair.manifolds().iter().filter(|_| solid).filter(touches) {
                        let normal = from(manifold.data.normal) * if first { -1.0 } else { 1.0 };
                        // It is slowed down a little before it touches.
                        let into = |speed: &Vec3| -speed.dot(normal);
                        let fast = |a: Vec3, b: Vec3| if into(&b) > into(&a) { b } else { a };
                        let speed = body.speeds.into_iter().reduce(fast).unwrap_or_default();
                        let into = into(&speed);
                        if hardest.is_none_or(|(most, ..)| into > most) {
                            let at = place(&self.physics.bodies[*handle]);
                            let ends = part.ends.map(|end| at.point(end) - normal * part.radius);
                            let low = ends[0].dot(normal) < ends[1].dot(normal);
                            let at = ends[usize::from(!low)];
                            hardest = Some((into, part.bone, normal, at, speed));
                        }
                    }
                }
            }
        }
        let Some((into, with, normal, at, speed)) = hardest else {
            body.away += STEP;
            return;
        };
        let known = body.away < AWAY && body.surface.is_some_and(|last| last.dot(normal) > OTHER);
        body.away = 0.0;
        if known || into < HITS_SOLID {
            return;
        }
        body.surface = Some(normal);
        self.bumps.push(Bump {
            who: id,
            whom: None,
            at,
            way: speed.normalize_or(-normal),
            speed: into,
            push: 0.0,
            with,
            bone: None,
            normal: Some(normal),
            cause: someone.person.cause,
        });
    }

    /// Everybody who stands near somebody who flies.
    fn standing(&self, people: &BTreeMap<PersonId, Someone>, flying: &[Flies]) -> Vec<Stands> {
        let near = |middle: Vec3, reach: f32| {
            flying.iter().any(|flies| flies.middle.distance(middle) < flies.far + reach)
        };
        let person = |(id, one): (&PersonId, &Someone)| {
            let figure = &one.person.figure;
            let hips = one.person.bones()[figure.hips].at;
            (!one.person.loose && near(hips, figure.height))
                .then(|| Stands::person(*id, &one.person))
        };
        let target = |(id, mark): (&TargetId, &Mark)| {
            let reach = mark.target.height + mark.target.radius;
            near(mark.target.at, reach).then(|| Stands::target(*id, mark))
        };
        if flying.is_empty() {
            return vec![];
        }
        people.iter().filter_map(person).chain(self.targets.iter().filter_map(target)).collect()
    }

    /// Where the body of somebody is, if it is on its way.
    fn flies(&self, id: PersonId, someone: &Someone) -> Option<Flies> {
        let body = someone.body.as_ref().filter(|body| body.goes())?;
        let (middle, speed, _) = self.whole(body);
        if speed.length() <= LIES {
            return None;
        }
        let reach = reach(middle, &self.capsules(body, someone.person.figure.physique()));
        Some(Flies { id, middle, far: reach + speed.length() * AHEAD + AROUND + SPARE })
    }

    /// Where the parts of a body are, without what he holds.
    fn capsules(&self, body: &Body, physique: &Physique) -> Vec<Capsule> {
        let parts = physique.parts.iter().zip(&body.parts).filter(|(part, _)| !part.sticks_out);
        parts.map(|(part, at)| Capsule::of(part, place(&self.physics.bodies[*at]))).collect()
    }

    /// The middle of a body, its speed, and its weight.
    pub(crate) fn whole(&self, body: &Body) -> (Vec3, Vec3, f32) {
        let (mut middle, mut speed, mut mass) = (Vec3::ZERO, Vec3::ZERO, 0.0);
        for part in &body.parts {
            let part = &self.physics.bodies[*part];
            middle += from(part.center_of_mass()) * part.mass();
            speed += from(part.linvel()) * part.mass();
            mass += part.mass();
        }
        (middle / mass, speed / mass, mass)
    }

    /// Changes the speed of a body that has hit something at a place, and how it spins.
    fn recoil(&mut self, body: &Body, middle: Vec3, at: Vec3, change: Vec3, size: f32) {
        let spin = (at - middle).cross(change) / (SPREAD * size).powi(2);
        let spin = spin.clamp_length_max(MOST_SPIN);
        for part in &body.parts {
            let part = &mut self.physics.bodies[*part];
            let away = from(part.center_of_mass()) - middle;
            part.set_linvel(to(from(part.linvel()) + change + spin.cross(away)), true);
            part.set_angvel(to(from(part.angvel()) + spin), true);
        }
    }

    /// Puts those who are near bodies in their way, and takes the others out of it.
    fn put_up(&mut self, standing: &[Stands], near: &BTreeSet<Whom>) {
        let gone: Vec<Whom> =
            self.posts.keys().filter(|whom| !near.contains(whom)).copied().collect();
        for whom in gone {
            if let Some(post) = self.posts.remove(&whom) {
                self.physics.remove_body_with_colliders(post.body, true);
            }
        }
        for stands in standing.iter().filter(|stands| near.contains(&stands.whom)) {
            // He gets to where he is in the course of the step.
            let start = pose(Rigid::new(Quat::IDENTITY, stands.middle - stands.speed * STEP));
            let post = self.posts.entry(stands.whom).or_insert_with(|| {
                let body = r::RigidBodyBuilder::kinematic_velocity_based().pose(start);
                let body = body.user_data(number(stands.whom));
                Post { body: self.physics.bodies.insert(body), shapes: vec![] }
            });
            let body = &mut self.physics.bodies[post.body];
            body.set_position(start, true);
            body.set_linvel(to(stands.speed), true);
            let shape = |capsule: &Capsule| {
                let [a, b] = capsule.ends.map(|end| to(end - stands.middle));
                r::SharedShape::capsule(a, b, capsule.radius)
            };
            if post.shapes.len() == stands.capsules.len() {
                for (handle, capsule) in post.shapes.iter().zip(&stands.capsules) {
                    self.physics.colliders[*handle].set_shape(shape(capsule));
                }
                continue;
            }
            for capsule in &stands.capsules {
                let collider = r::ColliderBuilder::new(shape(capsule))
                    .friction(0.8)
                    .collision_groups(groups(GROUPS))
                    .active_hooks(r::ActiveHooks::FILTER_CONTACT_PAIRS);
                let bodies = &mut self.physics.bodies;
                let colliders = &mut self.physics.colliders;
                post.shapes.push(colliders.insert_with_parent(collider, post.body, bodies));
            }
        }
    }
}
