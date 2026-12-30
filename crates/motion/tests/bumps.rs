//! Bodies that fly into those who stand, and into walls.

mod support;

use glam::Vec3;
use openwarband_motion::{Cause, Figure, Graph, Person, PersonId, Target, Told, Whom, World};
use std::{f32::consts::PI, sync::Arc};
use support::man;

struct Game {
    world: World,
    figure: Arc<Figure>,
    graph: Arc<Graph>,
}

impl Game {
    fn new() -> Self {
        let (figure, graph) = man();
        let mut world = World::new();
        let c = |x: f32, y: f32| Vec3::new(x, y, 0.0) * 50.0;
        let ground =
            [c(-1.0, -1.0), c(1.0, -1.0), c(1.0, 1.0), c(-1.0, -1.0), c(1.0, 1.0), c(-1.0, 1.0)];
        world.add_solid(&ground).unwrap();
        Self { world, figure, graph }
    }

    fn add(&mut self, x: f32, y: f32, yaw: f32, speed: f32) -> PersonId {
        let at = Vec3::new(x, y, 0.0);
        let id = self.world.add(Person::new(self.figure.clone(), self.graph.clone(), at, yaw));
        self.world.person_mut(id).unwrap().set("speed", speed);
        id
    }

    fn at(&self, id: PersonId) -> Vec3 {
        self.world.person(id).unwrap().root.at
    }

    fn state(&self, id: PersonId) -> &str {
        self.world.person(id).unwrap().state()
    }

    fn throw(&mut self, id: PersonId, dx: f32, dy: f32, push: f32) {
        let told = Told { dx, dy, push, height: 1.0, ..Told::default() };
        self.world.person_mut(id).unwrap().send("struck", told);
    }
}

#[test]
fn a_body_stops_at_a_target() {
    let mut game = Game::new();
    game.world.add_target(Target { at: Vec3::Y * 1.5, radius: 0.35, height: 1.8 });
    let flies = game.add(0.0, 0.0, 0.0, 0.0);
    (0..10).for_each(|_| game.world.step());
    game.throw(flies, 0.0, 1.0, 6.0);
    let mut nearest = f32::MAX;
    for _ in 0..240 {
        game.world.step();
        let hips = game.world.person(flies).unwrap().bones()[game.figure.hips].at;
        nearest = nearest.min(hips.distance(Vec3::new(0.0, 1.5, hips.z.clamp(0.35, 1.45))));
    }
    assert!(nearest > 0.35 && game.at(flies).y < 2.6, "{nearest} m, {}", game.at(flies));
}

#[test]
fn whoever_is_thrown_out_of_a_target_that_stands_in_him_gets_away() {
    let mut game = Game::new();
    game.world.add_target(Target { at: Vec3::Y * 0.2, radius: 0.35, height: 1.8 });
    let flies = game.add(0.0, 0.0, 0.0, 0.0);
    game.world.step();
    game.throw(flies, 0.0, 1.0, 6.0);
    (0..240).for_each(|_| game.world.step());
    assert!(game.at(flies).y > 4.5, "{}", game.at(flies));
}

#[test]
fn people_walk_over_somebody_who_lies_there() {
    let mut game = Game::new();
    let lies = game.add(0.0, 0.0, 0.0, 0.0);
    game.world.person_mut(lies).unwrap().alive = false;
    game.throw(lies, 0.0, 1.0, 6.0);
    (0..240).for_each(|_| game.world.step());
    let before = game.at(lies);
    let walks = game.add(before.x, before.y - 2.0, 0.0, 1.4);
    (0..200).for_each(|_| game.world.step());
    assert!(game.at(walks).y > before.y + 1.5, "{}", game.at(walks));
    assert!(game.at(lies).distance(before) < 0.02, "{}", game.at(lies).distance(before));
}

/// Where every bone of forty people is who are thrown to one place.
fn heap(threads: usize) -> Vec<Vec3> {
    let mut game = Game::new();
    game.world.use_threads(threads);
    let all: Vec<PersonId> = (0..40)
        .map(|n| game.add((n % 8) as f32 * 0.8, (n / 8) as f32 * 0.9, n as f32, 0.0))
        .collect();
    game.world.step();
    for (n, id) in all.iter().enumerate() {
        let way = Vec3::new(2.8, 1.8, 0.0) - game.at(*id);
        game.throw(*id, way.x, way.y + 0.1, 5.5 + (n % 4) as f32);
    }
    (0..150).for_each(|_| game.world.step());
    let bones = all.iter().flat_map(|id| game.world.person(*id).unwrap().bones());
    bones.map(|bone| bone.at).collect()
}

#[test]
fn the_number_of_threads_changes_not_one_bit() {
    let one = heap(1);
    assert!(one.iter().all(|at| at.is_finite() && at.z > -0.05));
    assert_eq!(one, heap(4));
}

#[test]
fn walls_and_the_ground_are_told_once_each_with_the_way_they_face() {
    let mut game = Game::new();
    let c = |x: f32, z: f32| Vec3::new(x * 10.0, 3.0, z * 10.0);
    let wall = [c(-1.0, 0.0), c(1.0, 0.0), c(1.0, 1.0), c(-1.0, 0.0), c(1.0, 1.0), c(-1.0, 1.0)];
    game.world.add_solid(&wall).unwrap();
    let one = game.add(0.0, 0.0, 0.0, 0.0);
    (0..10).for_each(|_| game.world.step());
    game.throw(one, 0.0, 1.0, 12.0);
    (0..200).for_each(|_| game.world.step());
    let bumps = game.world.take_bumps();
    assert!(bumps.iter().all(|bump| bump.whom.is_none() && bump.speed >= 3.0), "{bumps:#?}");
    let facing = |x: f32, y: f32, z: f32| {
        let normal = Vec3::new(x, y, z);
        bumps.iter().filter(|b| b.normal.unwrap().dot(normal) > 0.99).collect::<Vec<_>>()
    };
    let (walls, floors) = (facing(0.0, -1.0, 0.0), facing(0.0, 0.0, 1.0));
    assert_eq!((walls.len(), bumps.len()), (1, 1 + floors.len()), "{bumps:#?}");
    assert!((walls[0].at.y - 3.0).abs() < 0.1 && walls[0].speed > 7.0, "{:?}", walls[0]);
    // He bounces off the ground once at most.
    assert!((1..=2).contains(&floors.len()) && floors[0].at.z.abs() < 0.1, "{bumps:#?}");
}

#[test]
fn a_fall_from_a_height_is_told_and_a_stumble_is_not() {
    let fall = |height: f32| {
        let mut game = Game::new();
        let c = |x: f32, y: f32| Vec3::new(x, y * 2.0 - 1.9, height);
        let roof = [c(-1., -1.), c(1., -1.), c(1., 1.), c(-1., -1.), c(1., 1.), c(-1., 1.)];
        game.world.add_solid(&roof).unwrap();
        let at = Vec3::new(0.0, -0.4, height);
        let one = game.world.add(Person::new(game.figure.clone(), game.graph.clone(), at, 0.0));
        (0..10).for_each(|_| game.world.step());
        game.throw(one, 0.0, 1.0, 5.2);
        (0..240).for_each(|_| game.world.step());
        let bumps = game.world.take_bumps();
        bumps.iter().filter(|b| b.at.z < 0.1).map(|b| b.speed).fold(0.0, f32::max)
    };
    let (low, high) = (fall(0.0), fall(8.0));
    println!("{low:.1} m/s on level ground, {high:.1} m/s from 8 m");
    assert!((10.0..15.0).contains(&high) && low < 6.0);
}

#[test]
fn a_body_flies_through_people_who_are_only_told_a_light_push() {
    let mut game = Game::new();
    let flies = game.add(0.0, 0.0, 0.0, 0.0);
    let stands = game.add(0.0, 1.5, PI, 0.0);
    let mut alone = Game::new();
    let other = alone.add(0.0, 0.0, 0.0, 0.0);
    for game in [&mut game, &mut alone] {
        (0..10).for_each(|_| game.world.step());
        game.throw(PersonId(2), 0.0, 1.0, 6.0);
        (0..200).for_each(|_| game.world.step());
    }
    assert_eq!((flies, other), (PersonId(2), PersonId(2)));
    // Not a bit of his way is another one.
    assert_eq!(game.at(flies), alone.at(other));
    assert_ne!(game.state(stands), "thrown");
    let bumps = game.world.take_bumps();
    let hit = bumps.iter().find(|bump| bump.whom == Some(Whom::Person(stands))).unwrap();
    assert!(hit.push > 0.0 && hit.push < 0.31, "{hit:?}");
}

#[test]
fn whoever_is_flown_into_is_told_with_what_has_thrown_the_other_one() {
    let mut game = Game::new();
    let hero = game.world.add_target(Target { at: Vec3::Y * -3.0, radius: 0.35, height: 1.8 });
    let one = game.add(0.0, 0.0, 0.0, 0.0);
    let two = game.add(0.0, 1.5, PI, 0.0);
    (0..10).for_each(|_| game.world.step());
    let cause = Cause { blow: Some(41), by: Some(Whom::Target(hero)) };
    let told = Told { dy: 1.0, push: 7.0, height: 1.0, blow: Some(41), cause, ..Told::default() };
    assert!(game.world.person_mut(one).unwrap().send("struck", told));
    (0..200).for_each(|_| game.world.step());
    let bumps = game.world.take_bumps();
    let into = |bump: &&openwarband_motion::Bump| bump.whom == Some(Whom::Person(two));
    let [first] = bumps.iter().filter(into).collect::<Vec<_>>()[..] else { panic!("{bumps:#?}") };
    assert!(first.who == one && first.speed > 5.0 && first.way.y > 0.8, "{first:?}");
    assert!(first.at.distance(Vec3::new(0.0, 1.4, 1.0)) < 0.7 && first.bone.is_some(), "{first:?}");
    assert_eq!(first.cause, cause);
}
