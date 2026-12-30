//! Everyone together: people who walk, and bodies that fly, fall and come to rest.

use crate::{
    Floor, Graph, Ground, Obstacle, Person, Rigid, STEP, Trunk,
    bump::{Bump, MOST_BUMPS, Meets, Posts, Touching},
    crowd::Marks,
    parameters::Crowding,
    person::Loosen,
    physique::Physique,
    rigid::{between, spin_of},
    touch::{Hit, Whom},
};
use glam::{Quat, Vec3};
use rapier3d::{
    parry::query::{ShapeCastOptions, cast_shapes},
    prelude as r,
};
use rayon::{ThreadPool, ThreadPoolBuilder, prelude::*};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, OnceLock, PoisonError},
    time::{Duration, Instant},
};

/// Steps of the physics in one of the game: as many as it takes for nothing to go farther than this
/// in one of them, up to a limit. It looks ahead by twice as much.
const FARTHEST: f32 = 0.15;
const MOST_PARTS: usize = 4;
/// How often the forces of each of them are worked out.
const ROUNDS: usize = 6;
/// The same while someone falls faster than this many metres a second, or has just landed so. That
/// squeezes the light parts below the heavy ones.
const RUSH: f32 = 12.0;
const RUSH_FARTHEST: f32 = 0.08;
const RUSH_PARTS: usize = 7;
const RUSH_ROUNDS: usize = 10;
/// Metres that one end of a part swings in a step, from which on it is looked whether it is in something,
/// and how deep it may be then.
const SWINGS: f32 = 0.04;
const DEEP: f32 = 0.01;
/// The share of the weight below which a part of a body does not touch other bodies.
const LIGHT: f32 = 0.04;
/// Threads that are used at most, and from how many people on they are worth it.
const MOST_THREADS: usize = 4;
const WORTH_THREADS: usize = 50;
/// Metres a second below which every part of a body has to be for half a second to fall asleep.
const SLEEPS: f32 = 0.15;
/// Metres and radians a second below which a part hardly moves.
const STILL: f32 = 0.2;
const STILL_TURN: f32 = 1.2;
/// How quickly the muscles of a loose body pull towards a pose, and how quickly they give way, both
/// for one second.
const PULL: f32 = 3.0;
const YIELD: f32 = 8.0;
/// How quickly a joint that has gone too far comes back, for one second, and at most, in radians a
/// second.
const STOPS: f32 = 4.0;
const MOST_STOP: f32 = 6.0;
/// Radians by which it may stay too far.
const SLACK: f32 = 0.05;
/// How quickly a body loses its speed and its spin in the air, for one second, and how much more after
/// it has been on the ground for a second. This grows with the square of the time there, up to a limit
/// that still lets a raised arm fall. After [`SETTLED`] seconds nothing is left but to lie still.
const DRAG: [f32; 2] = [0.05, 0.3];
const GROUND_DRAG: [f32; 2] = [4.0, 6.0];
const MOST_DRAG: f32 = 2.5;
const SETTLED: f32 = 1.4;
const STILL_DRAG: f32 = 20.0;
/// How much stronger that gets for somebody who still slides on, half a second for each.
const MOST_STILL: f32 = 3.0;
/// Metres a second of a fall after which a second on the ground counts twice.
const HARD: f32 = 50.0;
/// How much of its speed a body keeps that is hit again.
const KEEPS: f32 = 0.25;
/// Radians a second that a blow makes a body spin for each metre that it is off its middle, at
/// 1 m/s, and at most.
const SPIN: f32 = 0.9;
pub(crate) const MOST_SPIN: f32 = 7.0;
/// Radians a second at which a weapon that goes through something turns out of it, and the seconds after
/// which that ends, because there is no room for it.
const DRAWS: f32 = 9.0;
/// Metres a second at which it goes the way that the surface faces meanwhile.
const PULLS: f32 = 1.0;
const THREADED: f32 = 1.0;
/// Metres that a weapon counts as deep in something at most.
const GENTLY: f32 = 0.01;
/// Metres and radians a second at which a part of a body goes at most, whatever pushes it.
const FASTEST: f32 = 200.0;
const FASTEST_SPIN: f32 = 60.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PersonId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SolidId(pub u32);

/// A weapon that is drawn out of what it goes through, and touches nothing meanwhile.
struct Caught {
    part: usize,
    now: bool,
    /// How long that has taken, all together.
    seconds: f32,
}

/// Someone whom physics moves.
pub(crate) struct Body {
    pub parts: Vec<r::RigidBodyHandle>,
    /// Bones between two parts keep how they were turned.
    local: Vec<Rigid>,
    group: u32,
    /// Seconds on the ground, or on something else, and the fastest that it fell before.
    touching: f32,
    fell: f32,
    /// Whether it lies still, and physics has nothing to do with it until something touches it.
    pub sleeps: bool,
    /// Weapons that have gone through something since the last blow.
    caught: Vec<Caught>,
    /// Which way the last surface faced that it has hit, and seconds since it has touched one.
    pub surface: Option<Vec3>,
    pub away: f32,
    /// How fast it was in the last steps, the latest one first.
    pub speeds: [Vec3; 3],
    /// Those who stand near it, and those whom it has hit since the last blow.
    pub meets: BTreeMap<Whom, Meets>,
    /// How fast every part goes on when the person is no longer stopped. Empty if it is not.
    held: Vec<[r::Vector; 2]>,
}

impl Body {
    pub fn goes(&self) -> bool {
        self.held.is_empty()
    }

    fn moves(&self) -> bool {
        self.goes() && !self.sleeps
    }
}

pub(crate) struct Someone {
    pub person: Person,
    pub body: Option<Body>,
    /// Whether he has gone on in this step, and has not been stopped.
    pub goes: bool,
    /// The last of his blows that has hit somebody, and whom.
    pub struck: (u64, Vec<Whom>),
}

/// What stands still.
struct Solid {
    shape: r::SharedShape,
    /// The box around it.
    low: Vec3,
    high: Vec3,
    handle: r::ColliderHandle,
}

#[derive(Default)]
struct Solids(BTreeMap<SolidId, Solid>);

impl Ground for Solids {
    fn under(&self, at: Vec3, above: f32, below: f32) -> Option<Floor> {
        let ray = r::Ray::new(to(at + Vec3::Z * above), to(-Vec3::Z));
        let over = |solid: &&Solid| {
            at.x >= solid.low.x
                && at.x <= solid.high.x
                && at.y >= solid.low.y
                && at.y <= solid.high.y
        };
        let hits = self.0.values().filter(over).filter_map(|solid| {
            solid.shape.cast_local_ray_and_get_normal(&ray, above + below, false)
        });
        hits.min_by(|a, b| a.time_of_impact.total_cmp(&b.time_of_impact)).map(|hit| {
            let normal = from(hit.normal);
            // Both sides of a triangle count, and the ground is always seen from above.
            let normal = if normal.z < 0.0 { -normal } else { normal };
            Floor { height: at.z + above - hit.time_of_impact, normal }
        })
    }

    fn ahead(&self, trunk: Trunk, way: Vec3, far: f32) -> Option<Obstacle> {
        let shape = r::Capsule::new(to(trunk.low), to(trunk.high), trunk.radius);
        let options = ShapeCastOptions {
            max_time_of_impact: far,
            // Whoever stands in something may leave it.
            stop_at_penetration: false,
            ..ShapeCastOptions::default()
        };
        let still = (r::Pose::IDENTITY, r::Vector::ZERO);
        let ends = [trunk.low, trunk.high, trunk.low + way * far, trunk.high + way * far];
        let low = ends.into_iter().fold(Vec3::MAX, Vec3::min) - trunk.radius;
        let high = ends.into_iter().fold(Vec3::MIN, Vec3::max) + trunk.radius;
        let near = |solid: &&Solid| solid.low.cmple(high).all() && solid.high.cmpge(low).all();
        let hits = self.0.values().filter(near).filter_map(|solid| {
            let (at, none) = still;
            cast_shapes(&at, to(way), &shape, &at, none, &*solid.shape, options).ok()?
        });
        hits.min_by(|a, b| a.time_of_impact.total_cmp(&b.time_of_impact)).map(|hit| {
            let normal = -from(hit.normal1);
            let normal = if normal.dot(way) > 0.0 { -normal } else { normal };
            Obstacle { far: hit.time_of_impact, normal }
        })
    }
}

impl Solids {
    /// Which way the surface faces that is the first one on a way.
    fn first(&self, from_here: Vec3, way: Vec3) -> Option<Vec3> {
        let ray = r::Ray::new(to(from_here), to(way));
        let hits = self
            .0
            .values()
            .filter_map(|solid| solid.shape.cast_local_ray_and_get_normal(&ray, 1.0, false));
        let hit = hits.min_by(|a, b| a.time_of_impact.total_cmp(&b.time_of_impact))?;
        let normal = from(hit.normal);
        Some(if normal.dot(way) > 0.0 { -normal } else { normal })
    }

    /// How far a part has to move so that nothing is between it and a place that is free.
    fn back(&self, free: Vec3, part: &crate::Part, place: Rigid) -> Vec3 {
        let mut out = Vec3::ZERO;
        for end in part.ends {
            let end = place.point(end);
            let Some(way) = (end - free).try_normalize() else { continue };
            let far = end.distance(free);
            let ray = r::Ray::new(to(free), to(way));
            let hit = |solid: &Solid| {
                solid.shape.cast_local_ray_and_get_normal(&ray, far + part.radius, false)
            };
            let hits = self.0.values().filter_map(hit);
            let first = hits.min_by(|a, b| a.time_of_impact.total_cmp(&b.time_of_impact));
            let Some(hit) = first else { continue };
            let normal = from(hit.normal);
            let normal = if normal.dot(way) > 0.0 { -normal } else { normal };
            // Along the normal, until the ball at this end is on the free side.
            let deep = (free + way * hit.time_of_impact - end).dot(normal) + part.radius;
            let left = normal * deep - out.project_onto_normalized(normal);
            if left.dot(normal) > 0.0 {
                out += left;
            }
        }
        out
    }
}

/// Between the vectors of the engine and those of the physics, which are the same numbers.
pub(crate) fn to(v: Vec3) -> r::Vector {
    r::Vector::from_array(v.to_array())
}

pub(crate) fn from(v: r::Vector) -> Vec3 {
    Vec3::from_array(v.to_array())
}

pub(crate) fn pose(place: Rigid) -> r::Pose {
    r::Pose::from_parts(to(place.at), r::Rotation::from_array(place.turn.to_array()))
}

pub(crate) fn place(body: &r::RigidBody) -> Rigid {
    let turn = Quat::from_array(body.rotation().to_array());
    Rigid::new(turn.normalize(), from(body.translation()))
}

pub struct World {
    pub(crate) people: BTreeMap<PersonId, Someone>,
    pub(crate) targets: Marks,
    pub(crate) hits: Vec<Hit>,
    pub(crate) bumps: Vec<Bump>,
    /// Those who stand in the way of bodies.
    pub(crate) posts: Posts,
    solids: Solids,
    pub(crate) physics: r::PhysicsWorld,
    groups: [u32; GROUPS as usize],
    next: u32,
    pub(crate) crowding: Crowding,
    pub(crate) watched: bool,
    times: Times,
    threads: Option<usize>,
}

/// How long the parts of a step have taken.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Times {
    /// Graphs, movements and feet, and making room.
    pub people: Duration,
    /// Of that, people who go around each other. It is the sum of what all threads have worked for it, and
    /// only known if times are watched.
    pub room: Duration,
    /// Bodies that hit people who stand.
    pub bumps: Duration,
    pub physics: Duration,
    /// Who strikes whom.
    pub hits: Duration,
}

/// Bodies of one person do not touch each other. Everyone who is loose has a group, and those of the
/// same group pass through each other; the least used one is taken.
pub(crate) const GROUPS: u32 = 31;

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
}

impl World {
    pub fn new() -> Self {
        let mut physics = r::PhysicsWorld::new();
        physics.gravity = r::Vector::new(0.0, 0.0, -9.81);
        let settings = &mut physics.integration_parameters;
        settings.num_solver_iterations = ROUNDS;
        // Hard ground, that pushes out at once what has got into it.
        settings.static_contact_softness = r::SpringCoefficients::new(600.0, 5.0);
        settings.normalized_max_corrective_velocity = 20.0;
        Self {
            people: BTreeMap::new(),
            targets: Marks::new(),
            hits: vec![],
            bumps: vec![],
            posts: Posts::new(),
            solids: Solids::default(),
            physics,
            groups: [0; GROUPS as usize],
            next: 0,
            crowding: Crowding::default(),
            watched: false,
            times: Times::default(),
            threads: None,
        }
    }

    pub(crate) fn id(&mut self) -> u32 {
        self.next += 1;
        self.next
    }

    /// Adds something solid that stands still. Three corners make a triangle, and both of its sides
    /// count. Nothing if there is no triangle with an area.
    pub fn add_solid(&mut self, corners: &[Vec3]) -> Option<SolidId> {
        let triangles = corners.as_chunks::<3>().0.iter();
        let real = triangles.filter(|[a, b, c]| (*b - *a).cross(*c - *a).length() > 1e-9);
        let vertices: Vec<r::Vector> = real.flatten().map(|p| to(*p)).collect();
        if vertices.is_empty() || !vertices.iter().all(|v| v.is_finite()) {
            return None;
        }
        let count = vertices.len() as u32 / 3;
        let indices = (0..count).map(|n| [3 * n, 3 * n + 1, 3 * n + 2]).collect();
        // Nothing says which side of a triangle is out, because levels are not made that way.
        let flags = r::TriMeshFlags::MERGE_DUPLICATE_VERTICES;
        let shape = r::SharedShape::trimesh_with_flags(vertices, indices, flags).ok()?;
        let still =
            r::ColliderBuilder::new(shape.clone()).friction(0.8).collision_groups(groups(GROUPS));
        let handle = self.physics.colliders.insert(still);
        let id = SolidId(self.id());
        let bounds = shape.compute_local_aabb();
        let (low, high) = (from(bounds.mins), from(bounds.maxs));
        self.solids.0.insert(id, Solid { shape, low, high, handle });
        Some(id)
    }

    pub fn remove_solid(&mut self, id: SolidId) -> bool {
        let Some(solid) = self.solids.0.remove(&id) else { return false };
        self.physics.remove_collider(solid.handle);
        true
    }

    pub fn add(&mut self, person: Person) -> PersonId {
        let id = PersonId(self.id());
        self.people.insert(id, Someone { person, body: None, goes: false, struck: (0, vec![]) });
        id
    }

    pub fn remove(&mut self, id: PersonId) -> bool {
        let Some(mut someone) = self.people.remove(&id) else { return false };
        self.settle(&mut someone);
        true
    }

    pub fn person(&self, id: PersonId) -> Option<&Person> {
        self.people.get(&id).map(|someone| &someone.person)
    }

    pub fn person_mut(&mut self, id: PersonId) -> Option<&mut Person> {
        self.people.get_mut(&id).map(|someone| &mut someone.person)
    }

    /// Lets everybody who follows a graph follow another version of it, see [`Person::change_graph`].
    pub fn change_graph(&mut self, old: &Arc<Graph>, new: &Arc<Graph>) {
        for someone in self.people.values_mut().filter(|one| one.person.follows(old)) {
            someone.person.change_graph(new.clone());
        }
    }

    /// Everyone, in the order in which they were added.
    pub fn people(&self) -> impl Iterator<Item = (PersonId, &Person)> {
        self.people.iter().map(|(id, someone)| (*id, &someone.person))
    }

    /// The solid parts of someone and where they are.
    pub fn parts(&self, id: PersonId) -> Vec<(crate::Part, Rigid)> {
        let Some(someone) = self.people.get(&id) else { return vec![] };
        let physique = someone.person.figure.physique();
        physique.parts.iter().cloned().zip(physique.places(someone.person.bones())).collect()
    }

    /// The ground below a place.
    pub fn ground(&self, at: Vec3, above: f32, below: f32) -> Option<Floor> {
        self.solids.under(at, above, below)
    }

    /// How many threads a step uses, whatever there is to do. Without that, it takes some more if there are
    /// many people. The result is the same to the last bit.
    pub fn use_threads(&mut self, count: usize) {
        self.threads = Some(count.max(1));
    }

    /// How many threads are worth it for the work of so many people.
    pub(crate) fn threads_for(&self, people: usize) -> usize {
        let more = || if people < WORTH_THREADS { 1 } else { threads_here() };
        self.threads.unwrap_or_else(more)
    }

    /// Whether [`Self::times`] are wanted. To look at the clock takes a little time as well.
    pub fn watch_times(&mut self, watched: bool) {
        self.watched = watched;
    }

    /// How long the parts of the last step have taken.
    pub fn times(&self) -> Times {
        self.times
    }

    /// Goes on by [`STEP`].
    pub fn step(&mut self) {
        let start = Instant::now();
        let crowd = self.crowd();
        let sorted = start.elapsed();
        let mut people = std::mem::take(&mut self.people);
        for someone in people.values_mut() {
            someone.goes = !someone.person.wait();
            self.stop(someone, !someone.goes);
        }
        // Nobody sees what the others do in this step, so they can all go on at the same time.
        let threads = self.threads_for(people.len());
        let going = people.iter_mut().filter(|(_, someone)| someone.goes);
        if threads > 1 {
            let mut going: Vec<_> = going.collect();
            let step = |(id, someone): &mut (&PersonId, &mut Someone)| {
                someone.person.step(**id, &self.solids, &crowd);
            };
            pool(threads).install(|| going.par_iter_mut().for_each(step));
        } else {
            going.for_each(|(id, someone)| someone.person.step(*id, &self.solids, &crowd));
        }
        for (id, someone) in people.iter_mut().filter(|(_, someone)| someone.goes) {
            match someone.person.ask.take() {
                Some(Loosen::Begin { push, height }) => {
                    self.loosen(*id, someone);
                    if let Some(push) = push {
                        self.push(someone, push, height);
                    }
                }
                Some(Loosen::Push { push, height }) => self.push(someone, push, height),
                None => {}
            }
            if !someone.person.loose {
                self.settle(someone);
            }
        }
        self.times =
            Times { people: start.elapsed(), room: sorted + crowd.took(), ..Times::default() };
        if people.values().any(|someone| someone.body.as_ref().is_some_and(Body::goes)) {
            let start = Instant::now();
            let touching = self.meet(&mut people);
            self.times.bumps = start.elapsed();
            self.simulate(&mut people, touching);
            self.times.physics = start.elapsed() - self.times.bumps;
        }
        self.people = people;
        let start = Instant::now();
        self.strike();
        self.times.hits = start.elapsed();
        self.targets.values_mut().for_each(|mark| mark.was = mark.target.at);
    }

    /// Stops the body of someone in the air, or lets it go on as fast as it was.
    fn stop(&mut self, someone: &mut Someone, waits: bool) {
        let Some(body) = &mut someone.body else { return };
        if waits != body.held.is_empty() {
            return;
        }
        let bodies = &mut self.physics.bodies;
        if waits {
            body.held =
                body.parts.iter().map(|p| [bodies[*p].linvel(), bodies[*p].angvel()]).collect();
        }
        for (part, [speed, spin]) in body.parts.iter().zip(&body.held) {
            let part = &mut bodies[*part];
            part.set_enabled(!waits);
            if !waits {
                part.set_linvel(*speed, true);
                part.set_angvel(*spin, true);
            }
        }
        if !waits {
            body.held.clear();
        }
    }

    /// Makes a body of someone, where the bones are and with the speeds they have.
    fn loosen(&mut self, id: PersonId, someone: &mut Someone) {
        self.settle(someone);
        let person = &someone.person;
        let physique = person.figure.physique();
        let shown: Vec<Rigid> = physique.places(&person.before[0].world).collect();
        let mut now = shown.clone();
        let then: Vec<Rigid> = physique.places(&person.before[1].world).collect();
        let state = &person.graph().states[person.base_index()];
        let keeps = state.loose.is_some_and(|loose| loose.keeps_speed);
        let group = (0..GROUPS).min_by_key(|g| self.groups[*g as usize]).unwrap_or(0);
        self.groups[group as usize] += 1;
        // Somebody whose trunk is in the ground that he stands on starts on top of it.
        let feet = person.root.at.z;
        let trunk = &physique.parts[0];
        let deep = trunk.ends.map(|end| {
            let end = now[0].point(end);
            let floor = self.solids.under(end.with_z(feet), 0.1, (feet - end.z).max(0.0));
            floor.map_or(0.0, |floor| floor.height - end.z)
        });
        let deep = deep[0].max(deep[1]);
        if deep > 0.0 {
            now.iter_mut().for_each(|place| place.at.z += deep + trunk.radius);
        }
        // An arm may be in a wall. It starts on the side of the wall that the hips are on.
        let hips = now[0].at;
        for (part, place) in physique.parts.iter().zip(&mut now).skip(1) {
            if !part.sticks_out {
                place.at += self.solids.back(hips, part, *place);
            }
        }
        let whole: f32 = physique.parts.iter().map(|part| part.mass).sum();
        let mut parts = vec![];
        for (n, part) in physique.parts.iter().enumerate() {
            let body = r::RigidBodyBuilder::dynamic().pose(pose(now[n]));
            let mut body = body.user_data(id.0.into());
            if keeps {
                let spin = spin_of(now[n].turn * then[n].turn.conjugate()) / STEP;
                let speed = (shown[n].at - then[n].at) / STEP;
                let speed = speed.clamp_length_max(FASTEST);
                let spin = spin.clamp_length_max(FASTEST_SPIN);
                body = body.linvel(to(speed)).angvel(to(spin));
            }
            let mut body = body.soft_ccd_prediction(0.3).build();
            body.activation_mut().normalized_linear_threshold = SLEEPS;
            let handle = self.physics.bodies.insert(body);
            let shape = r::ColliderBuilder::capsule_from_endpoints(
                to(part.ends[0]),
                to(part.ends[1]),
                part.radius,
            );
            // Hands, feet and what is held go through other bodies. There would be hundreds of touches
            // where some lie on each other, and nobody misses these.
            let light = part.sticks_out || part.mass < whole * LIGHT || !self.crowding.knocks;
            let own = if light { alone(group) } else { groups(group) };
            let shape = shape.mass(part.mass).friction(0.8).collision_groups(own);
            let shape = if part.sticks_out {
                shape.active_hooks(r::ActiveHooks::MODIFY_SOLVER_CONTACTS)
            } else {
                shape
            };
            self.physics.colliders.insert_with_parent(shape, handle, &mut self.physics.bodies);
            if let Some(parent) = part.parent {
                let joint = person.before[0].world[part.bone].at;
                let tie = r::SphericalJointBuilder::new()
                    .local_anchor1(to(shown[parent].inverse().point(joint)))
                    .local_anchor2(to(part.offset.at))
                    .contacts_enabled(false);
                self.physics.impulse_joints.insert(parts[parent], handle, tie, true);
            }
            parts.push(handle);
        }
        let mut local = vec![];
        person.figure.locals(person.before[0].root, &person.before[0].world, &mut local);
        someone.body = Some(Body {
            parts,
            local,
            group,
            touching: 0.0,
            fell: 0.0,
            sleeps: false,
            surface: None,
            away: 0.0,
            speeds: [Vec3::ZERO; 3],
            caught: vec![],
            meets: BTreeMap::new(),
            held: vec![],
        });
    }

    /// Takes the body of someone away again.
    fn settle(&mut self, someone: &mut Someone) {
        let Some(body) = someone.body.take() else { return };
        self.groups[body.group as usize] -= 1;
        for part in body.parts {
            self.physics.remove_body_with_colliders(part, true);
        }
    }

    /// Gives a body the speed of a blow. It keeps a little of the one it had, and spins if the blow
    /// arrives above or below its middle.
    fn push(&mut self, someone: &mut Someone, push: Vec3, height: f32) {
        let Some(body) = &mut someone.body else { return };
        (body.touching, body.fell) = (0.0, 0.0);
        body.caught.iter_mut().for_each(|caught| caught.seconds = 0.0);
        body.meets.clear();
        body.surface = None;
        let body = &*body;
        let (middle, speed, _) = self.whole(body);
        let bodies = &mut self.physics.bodies;
        let change = push - speed * (1.0 - KEEPS);
        let off = if height > 0.0 { someone.person.root.at.z + height - middle.z } else { 0.0 };
        let spin = (Vec3::Z * off.clamp(-0.6, 0.6)).cross(push) * SPIN;
        let spin = spin.clamp_length_max(MOST_SPIN);
        for part in &body.parts {
            let part = &mut bodies[*part];
            let away = from(part.center_of_mass()) - middle;
            let speed = from(part.linvel()) + change + spin.cross(away);
            part.set_linvel(to(speed), true);
            part.set_angvel(to(from(part.angvel()) + spin), true);
        }
    }

    fn simulate(&mut self, people: &mut BTreeMap<PersonId, Someone>, touching: Touching) {
        let (mut fastest, mut rush) = (0.0f32, false);
        for someone in people.values_mut() {
            let Some(body) = someone.body.as_mut().filter(|body| body.goes()) else { continue };
            body.sleeps = body.parts.iter().all(|part| self.physics.bodies[*part].is_sleeping());
            if body.sleeps {
                continue;
            }
            let [now, before, _] = body.speeds;
            body.speeds = [self.whole(body).1, now, before];
            self.draw_out(body, someone.person.figure.physique());
            let touches = body.parts.iter().any(|part| {
                self.physics.bodies[*part].colliders().iter().any(|collider| {
                    let pairs = &mut self.physics.contact_pairs_with(*collider);
                    pairs.any(|pair| pair.has_any_active_contact())
                })
            });
            let falls = -self.physics.bodies[body.parts[0]].linvel().z;
            body.fell = if touches { body.fell } else { body.fell.max(falls) };
            // A bounce is no new flight. After a hard landing, less is left to go on with.
            let counts = 1.0 + body.fell / HARD;
            body.touching += if touches { STEP * counts } else { -3.0 * STEP };
            body.touching = body.touching.max(0.0);
            rush |= body.fell > RUSH && body.touching < 0.5;
            let share = (body.touching * body.touching).min(MOST_DRAG)
                + STILL_DRAG * ((body.touching - SETTLED) * 2.0).clamp(0.0, MOST_STILL);
            for part in &body.parts {
                let part = &mut self.physics.bodies[*part];
                part.set_linear_damping(DRAG[0] + GROUND_DRAG[0] * share);
                part.set_angular_damping(DRAG[1] + GROUND_DRAG[1] * share);
                if !part.is_sleeping() {
                    fastest = fastest.max(from(part.linvel()).length());
                }
            }
        }
        let (far, most, rounds) = match rush {
            true => (RUSH_FARTHEST, RUSH_PARTS, RUSH_ROUNDS),
            false => (FARTHEST, MOST_PARTS, ROUNDS),
        };
        let count = ((fastest * STEP / far).ceil() as usize).clamp(1, most);
        let settings = &mut self.physics.integration_parameters;
        settings.dt = STEP / count as f32;
        settings.num_solver_iterations = rounds;
        let wanted: Vec<(&Body, &Physique, Vec<Quat>)> = people
            .values()
            .filter_map(|someone| {
                let body = someone.body.as_ref().filter(|body| body.moves())?;
                let mut world = vec![];
                let person = &someone.person;
                person.figure.solve(Rigid::IDENTITY, person.wanted(), &mut world);
                let physique = person.figure.physique();
                let places: Vec<Rigid> = physique.places(&world).collect();
                let turn = |(n, part): (usize, &crate::Part)| match part.parent {
                    Some(parent) => places[parent].turn.conjugate() * places[n].turn,
                    None => Quat::IDENTITY,
                };
                let turns = physique.parts.iter().enumerate().map(turn).collect();
                Some((body, physique, turns))
            })
            .collect();
        let before = people.values().filter_map(|one| one.body.as_ref().filter(|b| b.moves()));
        let before = before.flat_map(|body| &body.parts).copied();
        let before: Vec<Vec3> =
            before.map(|part| from(self.physics.bodies[part].translation())).collect();
        // One body is as much work as a few people who walk.
        let threads = self.threads_for(wanted.len() * 4);
        self.physics.physics_pipeline.set_thread_pool(Some(pool(threads)));
        let hooks = Hooks { touching };
        for _ in 0..count {
            for (body, physique, turns) in &wanted {
                muscles(&mut self.physics.bodies, body, physique, turns, STEP / count as f32);
                for part in &body.parts {
                    slow(&mut self.physics.bodies[*part]);
                }
            }
            self.physics.step_with_events(&hooks, &());
        }
        drop(wanted);
        self.hold_back(people, &before);
        for (id, someone) in people.iter_mut() {
            self.land(*id, someone);
        }
        let old = self.bumps.len().saturating_sub(MOST_BUMPS);
        self.bumps.drain(..old);
        for (id, someone) in people.iter_mut() {
            if !self.read(someone) {
                // The numbers have run over. It goes on at rest, from where it was.
                let person = &mut someone.person;
                person.moved(&person.before[0].world.clone(), true, None);
                self.loosen(*id, someone);
            }
        }
    }

    /// Puts parts of bodies back that have gone through something in this step. That happens to very small
    /// ones that hang on something heavy.
    fn hold_back(&mut self, people: &BTreeMap<PersonId, Someone>, before: &[Vec3]) {
        let mut before = before.iter();
        for someone in people.values() {
            let Some(body) = someone.body.as_ref().filter(|body| body.moves()) else { continue };
            let parts = &someone.person.figure.physique().parts;
            for ((part, handle), start) in parts.iter().zip(&body.parts).zip(&mut before) {
                let now = place(&self.physics.bodies[*handle]);
                let way = now.at - *start;
                if part.sticks_out || way.length_squared() < 1e-12 {
                    continue;
                }
                let through = self.solids.first(*start, way);
                // The physics looks ahead as far as the middle goes. An end that swings into a wall
                // goes farther, and may be in it before it is seen.
                let spin = from(self.physics.bodies[*handle].angvel()).length();
                let swings = spin * part.ends[0].distance(part.ends[1]) * STEP;
                if through.is_none() && swings < SWINGS {
                    continue;
                }
                let back = self.solids.back(*start, part, now);
                if through.is_none() && back.length() < DEEP {
                    continue;
                }
                let normal = through.unwrap_or_else(|| back.normalize_or_zero());
                let part = &mut self.physics.bodies[*handle];
                part.set_translation(to(now.at + back), true);
                let speed = from(part.linvel());
                part.set_linvel(to(speed - normal * speed.dot(normal).min(0.0)), true);
            }
        }
    }

    /// Draws weapons out of walls. Whoever is thrown while his spear is in a wall, or has it caught on
    /// the way, would otherwise hang on it. It turns about the hand until it is on the side of the
    /// hand, and touches nothing on the way.
    fn draw_out(&mut self, body: &mut Body, physique: &Physique) {
        let bodies = &mut self.physics.bodies;
        for (n, part) in physique.parts.iter().enumerate().filter(|(_, part)| part.sticks_out) {
            let Some(parent) = part.parent else { continue };
            let (at, hand) = (place(&bodies[body.parts[n]]), &bodies[body.parts[parent]]);
            let grip = at.point(part.offset.at);
            let holds = place(hand).at;
            let caught = part.ends.iter().find_map(|end| {
                let end = at.point(*end);
                Some((end - grip, self.solids.first(holds, end - holds)?))
            });
            let known = body.caught.iter().position(|caught| caught.part == n);
            let group = match (caught, known) {
                (None, None) => continue,
                (None, Some(known)) if !body.caught[known].now => continue,
                (None, Some(known)) => {
                    body.caught[known].now = false;
                    alone(body.group)
                }
                // There is no room for it. It is pushed out like everything else.
                (Some(_), Some(known)) if body.caught[known].seconds > THREADED => {
                    body.caught[known].now = false;
                    alone(body.group)
                }
                (Some((way, normal)), known) => {
                    let known = known.unwrap_or_else(|| {
                        body.caught.push(Caught { part: n, now: true, seconds: 0.0 });
                        body.caught.len() - 1
                    });
                    body.caught[known].now = true;
                    body.caught[known].seconds += STEP;
                    let axis = way.cross(normal).try_normalize();
                    let across = || way.normalize_or(Vec3::Z).any_orthonormal_vector();
                    let spin = axis.unwrap_or_else(across) * DRAWS;
                    let held = from(hand.velocity_at_point(to(grip)));
                    let weapon = &mut bodies[body.parts[n]];
                    let arm = from(weapon.center_of_mass()) - grip;
                    weapon.set_linvel(to(held + normal * PULLS + spin.cross(arm)), true);
                    weapon.set_angvel(to(spin), true);
                    r::InteractionGroups::none()
                }
            };
            for collider in bodies[body.parts[n]].colliders() {
                self.physics.colliders[*collider].set_collision_groups(group);
            }
        }
    }

    /// Puts the bones of someone where the body is. False if the body is nowhere.
    fn read(&mut self, someone: &mut Someone) -> bool {
        let Some(body) = someone.body.as_mut().filter(|body| body.goes()) else { return true };
        let person = &mut someone.person;
        if body.sleeps && self.physics.bodies[body.parts[0]].is_sleeping() {
            person.sleeps();
            return true;
        }
        let figure = person.figure.clone();
        let physique = figure.physique();
        let bodies = &self.physics.bodies;
        let mut still = true;
        let places: Vec<Rigid> = body.parts.iter().map(|part| place(&bodies[*part])).collect();
        for part in &body.parts {
            let part = &bodies[*part];
            still &=
                from(part.linvel()).length() < STILL && from(part.angvel()).length() < STILL_TURN;
        }
        if !places.iter().all(Rigid::is_finite) {
            return false;
        }
        let hips = physique.of_bone[figure.hips].0;
        let mut world: Vec<Rigid> = Vec::with_capacity(figure.bones.len());
        for (n, bone) in figure.bones.iter().enumerate() {
            let (part, own) = physique.of_bone[n];
            if own {
                world.push(places[part] * physique.parts[part].offset);
                continue;
            }
            if n > figure.hips && !physique.leads(n) {
                // What only hangs on a part goes over into the pose that the body relaxes to.
                let to = person.wanted()[n];
                let from = &mut body.local[n];
                *from = Rigid::new(between(from.turn, to.turn, 0.1), from.at.lerp(to.at, 0.1));
            }
            match bone.parent {
                Some(parent) => world.push(world[parent] * body.local[n]),
                None => world.push(Rigid::standing(places[hips].at, 0.0)),
            }
        }
        let floor = self.solids.under(places[hips].at, 0.1, figure.height * 60.0);
        person.moved(&world, still, floor.map(|floor| floor.height));
        true
    }
}

/// What decides about contacts between two bodies.
struct Hooks {
    touching: Touching,
}

impl r::PhysicsHooks for Hooks {
    /// Bodies stop only at some of those who stand.
    fn filter_contact_pair(&self, context: &r::PairFilterContext) -> Option<r::SolverFlags> {
        let number = |body: Option<r::RigidBodyHandle>| Some(context.bodies.get(body?)?.user_data);
        let (a, b) = (number(context.rigid_body1)?, number(context.rigid_body2)?);
        let touch = self.touching.contains(&(a, b)) || self.touching.contains(&(b, a));
        touch.then_some(r::SolverFlags::COMPUTE_RIGID_IMPULSES)
    }

    /// Pushes a weapon out of what it is in as if it hardly touched it. Nobody holds his spear out of the
    /// wall that he stands at, and pushed out at once it would take him along.
    fn modify_solver_contacts(&self, context: &mut r::ContactModificationContext) {
        if let r::ModifiableContacts::Rigid(contacts) = &mut context.contacts {
            contacts.solver_contacts.iter_mut().for_each(|c| c.dist = c.dist.max(-GENTLY));
        }
    }
}

/// Keeps a part from going faster than anything does.
fn slow(part: &mut r::RigidBody) {
    let (speed, spin) = (from(part.linvel()), from(part.angvel()));
    if !(speed.length() <= FASTEST && spin.length() <= FASTEST_SPIN) {
        let sound =
            |v: Vec3, most: f32| if v.is_finite() { v.clamp_length_max(most) } else { Vec3::ZERO };
        part.set_linvel(to(sound(speed, FASTEST)), false);
        part.set_angvel(to(sound(spin, FASTEST_SPIN)), false);
    }
}

/// Threads that are left for people here. Two are for the game and for the pictures.
fn threads_here() -> usize {
    static HERE: OnceLock<usize> = OnceLock::new();
    let all = || std::thread::available_parallelism().map_or(1, usize::from);
    *HERE.get_or_init(|| all().saturating_sub(2).clamp(1, MOST_THREADS))
}

/// So many threads, which all worlds share.
pub(crate) fn pool(threads: usize) -> Arc<ThreadPool> {
    static POOLS: Mutex<BTreeMap<usize, Arc<ThreadPool>>> = Mutex::new(BTreeMap::new());
    let mut pools = POOLS.lock().unwrap_or_else(PoisonError::into_inner);
    let new = || {
        let threads = ThreadPoolBuilder::new().num_threads(threads);
        let threads = threads.thread_name(|n| format!("physics {n}"));
        Arc::new(threads.build().expect("the system gives no thread"))
    };
    pools.entry(threads).or_insert_with(new).clone()
}

/// The group of somebody's part that touches only what stands still.
fn alone(group: u32) -> r::InteractionGroups {
    let own = r::Group::from_bits_retain(1 << group);
    let still = r::Group::from_bits_retain(1 << GROUPS);
    r::InteractionGroups::new(own, still, r::InteractionTestMode::And)
}

/// The group of the bodies of one person: they touch everything but each other.
pub(crate) fn groups(group: u32) -> r::InteractionGroups {
    let own = r::Group::from_bits_retain(1 << group);
    let others = r::Group::from_bits_retain(if group == GROUPS { u32::MAX } else { !(1 << group) });
    r::InteractionGroups::new(own, others, r::InteractionTestMode::And)
}

/// Pulls every joint a little towards the turn that it should have, slows it down, and brings one that
/// has gone too far back. Both parts turn about the joint, against each other, and nothing is added to
/// the way they go together.
fn muscles(
    bodies: &mut r::RigidBodySet,
    body: &Body,
    physique: &Physique,
    turns: &[Quat],
    seconds: f32,
) {
    let share = 1.0 - (-YIELD * seconds).exp();
    for (n, part) in physique.parts.iter().enumerate() {
        let Some(parent) = part.parent else { continue };
        let (above, below) = (&bodies[body.parts[parent]], &bodies[body.parts[n]]);
        let drawn = |caught: &Caught| caught.part == n && caught.now;
        if below.is_sleeping() || body.caught.iter().any(drawn) {
            continue;
        }
        let (one, two) = (place(above), place(below));
        let apart = one.turn.conjugate() * two.turn;
        let toward = |turn: Quat| spin_of(one.turn * turn * two.turn.conjugate());
        let speeds = [from(below.angvel()), from(above.angvel())];
        let mut turning = speeds[0] - speeds[1];
        let goal = part.joint.allowed(turns[n]).unwrap_or(turns[n]);
        // On the ground they relax.
        let tense = 1.0 - body.touching.min(1.0);
        turning += (toward(goal) * PULL * tense - turning) * share;
        if let Some(back) = part.joint.allowed(apart) {
            let off = toward(back);
            if let Some(way) = off.try_normalize() {
                let wanted = ((off.length() - SLACK) * STOPS * tense).clamp(0.0, MOST_STOP);
                turning += way * (wanted - turning.dot(way)).max(0.0);
            }
        }
        let change = turning - (speeds[0] - speeds[1]);
        let joint = two.point(part.offset.at);
        let arms = [below, above].map(|body| from(body.center_of_mass()) - joint);
        let weight = |body: &r::RigidBody, arm: Vec3| {
            let size = body.mass_properties().local_mprops.principal_inertia();
            (size.x + size.y + size.z) / 3.0 + body.mass() * arm.length_squared()
        };
        let weights = [weight(below, arms[0]), weight(above, arms[1])];
        let masses = [below.mass(), above.mass()];
        let whole = weights[0] + weights[1];
        let turned = [change * (weights[1] / whole), -change * (weights[0] / whole)];
        let moved = [turned[0].cross(arms[0]), turned[1].cross(arms[1])];
        let both = (moved[0] * masses[0] + moved[1] * masses[1]) / (masses[0] + masses[1]);
        for (n, index) in [n, parent].into_iter().enumerate() {
            let part = &mut bodies[body.parts[index]];
            let (speed, spin) = (from(part.linvel()), from(part.angvel()));
            part.set_linvel(to(speed + moved[n] - both), false);
            part.set_angvel(to(spin + turned[n]), false);
        }
    }
}
