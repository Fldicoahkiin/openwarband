//! People who make room for each other, and bodies that fly into those who stand.

mod support;

use glam::Vec3;
use openwarband_motion::{
    Cause, Figure, Graph, PARAMETERS, Person, PersonId, STEP, Target, Told, Whom, World,
};
use std::{f32::consts::PI, sync::Arc};
use support::{MAN_MOVES, man};

/// How wide apart two of them are who touch each other.
const TOUCH: f32 = 0.61;

struct Game {
    world: World,
    figure: Arc<Figure>,
    graph: Arc<Graph>,
}

impl Game {
    /// People who go around each other, and bodies that knock over whoever stands in their way.
    fn careful() -> Self {
        let mut game = Self::new();
        for (name, value) in [("around", 1.0), ("knocks", 1.0), ("width", 0.34), ("press", 5.0)] {
            assert!(game.world.set_parameter(&format!("crowd.{name}"), value));
        }
        game
    }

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
    let mut game = Game::careful();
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
    let mut game = Game::careful();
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
    let mut game = Game::careful();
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
    let mut game = Game::careful();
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
    let mut game = Game::careful();
    let one = game.add(0.0, 0.0, 0.0, 1.4);
    game.add(30.0, 0.0, 0.0, 0.0);
    let mut alone = Game::careful();
    let other = alone.add(0.0, 0.0, 0.0, 1.4);
    for _ in 0..200 {
        game.world.step();
        alone.world.step();
        assert_eq!(game.at(one), alone.at(other));
    }
}

#[test]
fn a_body_that_flies_knocks_somebody_over_and_is_slowed_down() {
    let mut game = Game::careful();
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
    let mut game = Game::careful();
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
    let mut game = Game::careful();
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
    let mut game = Game::careful();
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
fn whoever_is_thrown_out_of_a_crowd_that_stands_in_him_gets_away() {
    let mut game = Game::careful();
    game.world.add_target(Target { at: Vec3::Y * 0.2, radius: 0.35, height: 1.8 });
    let flies = game.add(0.0, 0.0, 0.0, 0.0);
    game.world.step();
    game.throw(flies, 0.0, 1.0, 6.0);
    (0..240).for_each(|_| game.world.step());
    assert!(game.at(flies).y > 4.5, "{}", game.at(flies));
}

#[test]
fn people_walk_over_somebody_who_lies_there() {
    let mut game = Game::careful();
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
    let mut game = Game::careful();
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
fn whoever_is_thrown_into_a_crowd_is_told_with_what_has_thrown_him() {
    let mut game = Game::careful();
    let hero = game.world.add_target(Target { at: Vec3::Y * -3.0, radius: 0.35, height: 1.8 });
    let one = game.add(0.0, 0.0, 0.0, 0.0);
    let two = game.add(0.0, 1.5, PI, 0.0);
    let three = game.add(0.3, 3.2, PI, 0.0);
    (0..10).for_each(|_| game.world.step());
    let by = Some(Whom::Target(hero));
    let cause = Cause { by, ..Cause::default() };
    // One blow goes through two of them, and the first one flies into the second one.
    let told = Told { dy: 1.0, push: 7.0, height: 1.0, blow: Some(41), cause, ..Told::default() };
    assert!(game.world.person_mut(one).unwrap().send("struck", told));
    assert!(game.world.person_mut(two).unwrap().send("struck", Told { push: 0.5, ..told }));
    let mut bumps = vec![];
    let mut states = vec![];
    for _ in 0..200 {
        game.world.step();
        bumps.extend(game.world.take_bumps());
        let state = game.state(two).to_owned();
        if states.last() != Some(&state) {
            states.push(state);
        }
    }
    // He takes a step for the blow, and is thrown by the one who flies into him.
    assert_eq!(states[..2], ["stagger", "thrown"], "{states:?}");
    let into = |who, whom| {
        let mut all = bumps.iter().filter(|b| b.who == who && b.whom == Some(Whom::Person(whom)));
        let first = *all.next().unwrap_or_else(|| panic!("{who:?} into {whom:?}: {bumps:#?}"));
        assert!(all.next().is_none(), "told twice");
        first
    };
    let first = into(one, two);
    assert!(first.speed > 5.0 && first.push > 0.8 && first.way.y > 0.8, "{first:?}");
    assert!(first.at.distance(Vec3::new(0.0, 1.4, 1.0)) < 0.7 && first.bone.is_some(), "{first:?}");
    // It is still the hero's, whoever is knocked over by whom.
    let last = into(two, three);
    let cause = Cause { blow: Some(41), by };
    assert_eq!((first.cause, last.cause), (cause, cause));
}

#[test]
fn walls_and_the_ground_are_told_once_each_with_the_way_they_face() {
    let mut game = Game::careful();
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
        let mut game = Game::careful();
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
fn whoever_walks_goes_straight_on_and_squeezes_past_others() {
    let mut game = Game::new();
    let walks = game.add(0.05, -3.0, 0.0, 1.4);
    let stands = game.add(0.0, 0.0, 0.0, 0.0);
    let (mut aside, mut past) = (0.0f32, None);
    for step in 0..720 {
        game.world.step();
        aside = aside.max(game.at(walks).x.abs());
        if past.is_none() && game.at(walks).y > 1.0 {
            past = Some(step as f32 * STEP);
        }
    }
    println!(
        "he is past after {past:?} s, {aside:.2} m aside; the other one is at {}",
        game.at(stands)
    );
    // Alone he needs 2.9 s for these four metres.
    assert!((3.0..8.0).contains(&past.expect("he does not get past")));
    assert!(aside < 0.6 && game.at(stands).length() < 1.0);
}

#[test]
fn a_crowd_presses_close_to_one_place_but_nobody_is_where_another_one_is() {
    let mut game = Game::new();
    let all: Vec<PersonId> = (0..15)
        .map(|n| {
            let angle = n as f32 * 2.4;
            game.add(5.0 * angle.sin(), -5.0 * angle.cos(), angle, 2.0)
        })
        .collect();
    for _ in 0..480 {
        for id in &all {
            let way = -game.at(*id);
            let person = game.world.person_mut(*id).unwrap();
            person.facing = Some((-way.x).atan2(way.y));
            person.set("speed", if way.length() > 1.5 { 2.0 } else { 0.0 });
        }
        game.world.step();
    }
    let far: Vec<f32> = all.iter().map(|id| game.at(*id).length()).collect();
    let farthest = far.iter().copied().fold(0.0, f32::max);
    println!("the last one is {farthest:.2} m away, and two are {:.2} m apart", game.nearest(&all));
    assert!(farthest < 2.4, "{far:?}");
    assert!((0.6..0.9).contains(&game.nearest(&all)), "{}", game.nearest(&all));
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
fn parameters_have_limits_and_are_on_the_pages() {
    let mut world = World::new();
    let pages =
        [include_str!("../../../docs/motion.md"), include_str!("../../../docs/zh-CN/motion.md")];
    for parameter in &PARAMETERS {
        let name = parameter.name;
        assert_eq!(world.parameter(name), Some(parameter.start), "{name}");
        assert!(world.set_parameter(name, 1e9) && world.parameter(name) == Some(parameter.to));
        assert!(
            !world.set_parameter(name, f32::NAN) && world.parameter(name) == Some(parameter.to)
        );
        assert!(world.set_parameter(name, parameter.start));
        let start = match (parameter.switch, parameter.start > 0.5) {
            (true, on) => ["off", "on"][usize::from(on)].to_owned(),
            (false, _) => parameter.start.to_string(),
        };
        let row = format!("| `{name}` | {start} |");
        assert!(pages[0].contains(&row), "docs/motion.md has no line that begins with {row}");
        let row = row.replace("| off |", "| 关 |").replace("| on |", "| 开 |");
        assert!(pages[1].contains(&row), "docs/zh-CN/motion.md has no line with {row}");
    }
    assert!(!world.set_parameter("crowd.arround", 1.0) && world.parameter("crowd").is_none());
}
