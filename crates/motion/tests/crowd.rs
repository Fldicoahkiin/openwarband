//! People who make room for each other, and bodies that fly into those who stand.

mod support;

use glam::Vec3;
use std::{f32::consts::PI, sync::Arc};
use support::{MAN_MOVES, man};
use wse3_motion::{Figure, Graph, Person, PersonId, STEP, Target, Told, World};

/// How wide apart two of them are who touch each other.
const TOUCH: f32 = 0.61;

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

    /// The nearest that any two of them are to each other.
    fn nearest(&self, all: &[PersonId]) -> f32 {
        let pairs = all.iter().enumerate().flat_map(|(n, a)| all[..n].iter().map(move |b| (a, b)));
        pairs.map(|(a, b)| self.at(*a).distance(self.at(*b))).fold(f32::MAX, f32::min)
    }

    fn throw(&mut self, id: PersonId, dx: f32, dy: f32, push: f32) {
        let told = Told { dx, dy, push, height: 1.0, ..Told::default() };
        self.world.person_mut(id).unwrap().send("struck", told);
    }
}

#[test]
fn two_who_walk_towards_each_other_pass_by() {
    let mut game = Game::new();
    let one = game.add(0.0, -4.0, 0.0, 1.4);
    let two = game.add(0.0, 4.0, PI, 1.4);
    let mut nearest = f32::MAX;
    for _ in 0..480 {
        game.world.step();
        nearest = nearest.min(game.nearest(&[one, two]));
    }
    let ends = [game.at(one), game.at(two)];
    println!("they pass at {nearest:.2} m, and are at {ends:.2?}");
    assert!(nearest > TOUCH - 0.03, "{nearest}");
    assert!(ends[0].y > 3.0 && ends[1].y < -3.0, "{ends:?}");
}

#[test]
fn somebody_goes_around_one_who_stands_there_and_moves_him_no_more_than_a_little() {
    let mut game = Game::new();
    let walks = game.add(0.0, -3.0, 0.0, 1.4);
    let stands = game.add(0.0, 0.0, 0.0, 0.0);
    let mut nearest = f32::MAX;
    for _ in 0..420 {
        game.world.step();
        nearest = nearest.min(game.nearest(&[walks, stands]));
    }
    assert!(nearest > TOUCH - 0.03, "{nearest}");
    assert!(game.at(walks).y > 2.0, "{}", game.at(walks));
    assert!(game.at(stands).length() < 0.05, "{}", game.at(stands));
}

#[test]
fn nobody_gets_into_a_target_and_whoever_it_goes_into_gives_way() {
    let mut game = Game::new();
    let hero = Target { at: Vec3::ZERO, radius: 0.35, height: 1.8 };
    let hero = game.world.add_target(hero);
    let all: Vec<PersonId> = (0..12)
        .map(|n| {
            let angle = n as f32 * PI / 6.0;
            game.add(4.0 * angle.sin(), -4.0 * angle.cos(), angle, 1.4)
        })
        .collect();
    let mut nearest = [f32::MAX; 2];
    for step in 0..600 {
        let at = if step < 300 { Vec3::ZERO } else { Vec3::X * 0.8 * (step - 300) as f32 * STEP };
        game.world.target_mut(hero).unwrap().at = at;
        for id in &all {
            let way = at - game.at(*id);
            game.world.person_mut(*id).unwrap().facing = Some((-way.x).atan2(way.y));
        }
        game.world.step();
        let far = all.iter().map(|id| game.at(*id).distance(at)).fold(f32::MAX, f32::min);
        let half = usize::from(step >= 300);
        nearest[half] = nearest[half].min(far);
    }
    println!("nearest to it while it stands and while it goes: {nearest:.3?}");
    println!("nearest to each other in the end: {:.3}", game.nearest(&all));
    let touch = 0.306 + 0.35;
    assert!(nearest[0] > touch - 0.03 && nearest[1] > touch - 0.2, "{nearest:?}");
    assert!(game.nearest(&all) > TOUCH - 0.1);
}

#[test]
fn those_who_are_put_into_each_other_come_apart_without_a_jump() {
    let mut game = Game::new();
    let all: Vec<PersonId> = (0..5).map(|_| game.add(1.0, 1.0, 0.0, 0.0)).collect();
    let mut last = all.iter().map(|id| game.at(*id)).collect::<Vec<_>>();
    let mut fastest = 0.0f32;
    for _ in 0..240 {
        game.world.step();
        let now: Vec<Vec3> = all.iter().map(|id| game.at(*id)).collect();
        let far = now.iter().zip(&last).map(|(a, b)| a.distance(*b));
        fastest = fastest.max(far.fold(0.0, f32::max) / STEP);
        last = now;
    }
    assert!(game.nearest(&all) > TOUCH - 0.03, "{}", game.nearest(&all));
    assert!(fastest < 2.5, "{fastest} m/s");
}

#[test]
fn whoever_is_alone_goes_as_before() {
    let mut game = Game::new();
    let one = game.add(0.0, 0.0, 0.0, 1.4);
    game.add(30.0, 0.0, 0.0, 0.0);
    let mut alone = Game::new();
    let other = alone.add(0.0, 0.0, 0.0, 1.4);
    for _ in 0..200 {
        game.world.step();
        alone.world.step();
        assert_eq!(game.at(one), alone.at(other));
    }
}

#[test]
fn a_body_that_flies_knocks_somebody_over_and_is_slowed_down() {
    let mut game = Game::new();
    let flies = game.add(0.0, 0.0, 0.0, 0.0);
    let stands = game.add(0.0, 1.5, PI, 0.0);
    (0..10).for_each(|_| game.world.step());
    game.throw(flies, 0.0, 1.0, 6.0);
    let mut told = None;
    for step in 0..240 {
        game.world.step();
        if told.is_none() && game.state(stands) != "stand" {
            told = Some((step, game.state(stands).to_owned()));
        }
    }
    println!("{told:?}; they end at {} and {}", game.at(flies), game.at(stands));
    let (step, state) = told.expect("he has not noticed anything");
    assert!((5..40).contains(&step), "{step}");
    assert_eq!(state, "thrown");
    // Without anybody there he flies 6 m, and then rolls on.
    assert!(game.at(flies).y < 5.0, "{}", game.at(flies));
    assert!(game.at(stands).y > 2.0, "{}", game.at(stands));
}

#[test]
fn a_light_touch_makes_him_take_a_step() {
    let mut game = Game::new();
    let flies = game.add(0.0, 0.0, 0.0, 0.0);
    let stands = game.add(0.45, 2.0, PI, 0.0);
    (0..10).for_each(|_| game.world.step());
    game.throw(flies, 0.0, 1.0, 5.5);
    let mut states = vec![];
    for _ in 0..200 {
        game.world.step();
        let state = game.state(stands).to_owned();
        if states.last() != Some(&state) {
            states.push(state);
        }
    }
    assert!(states.contains(&"stagger".to_owned()), "{states:?}");
}

#[test]
fn a_graph_that_waits_for_nothing_of_the_kind_leaves_him_standing_like_a_post() {
    let mut game = Game::new();
    let text = MAN_MOVES.replace("on = \"bumped\"", "on = \"nothing\"");
    let graph = Graph::read(&text, "man.lua", &game.figure).unwrap_or_else(|p| panic!("{}", p[0]));
    game.graph = Arc::new(graph);
    let flies = game.add(0.0, 0.0, 0.0, 0.0);
    let stands = game.add(0.0, 1.5, PI, 0.0);
    (0..10).for_each(|_| game.world.step());
    game.throw(flies, 0.0, 1.0, 6.0);
    let mut deepest = 0.0f32;
    for _ in 0..200 {
        game.world.step();
        assert_eq!(game.state(stands), "stand");
        let hips = |id| {
            let person = game.world.person(id).unwrap();
            person.bones()[game.figure.hips].at
        };
        deepest = deepest.max(0.3 - hips(flies).distance(hips(stands)));
    }
    assert!(deepest < 0.12, "the hips of one are {deepest} m in the other");
}

#[test]
fn a_body_stops_at_a_target() {
    let mut game = Game::new();
    game.world.add_target(Target { at: Vec3::Y * 1.5, radius: 0.35, height: 1.8 });
    let flies = game.add(0.0, 0.0, 0.0, 0.0);
    (0..10).for_each(|_| game.world.step());
    game.throw(flies, 0.0, 1.0, 6.0);
    (0..240).for_each(|_| game.world.step());
    let end = game.at(flies);
    assert!(end.y < 1.5, "{end}");
}

#[test]
fn whoever_is_thrown_out_of_a_crowd_that_stands_in_him_gets_away() {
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

/// Where every bone of forty people is who are thrown into each other.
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
