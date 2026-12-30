//! Small movements on top of what somebody does, and layers that stop or stay.

mod support;

use glam::{Quat, Vec3};
use openwarband_motion::{Figure, Graph, Person, PersonId, STEP, Target, Told, World};
use std::sync::Arc;
use support::{MAN_MOVES, man};

const LIGHT: &str = "{ from = \"any\", add = \"jolt\", on = \"light\" },";
const JOLT: &str =
    "adds = { jolt = { bend = { chest = 0.10, head = 0.25 }, over = 0.4, most = 0.5 } },";

/// The movements of the man of blocks without the additions that he has himself.
fn plain() -> String {
    let (before, rest) = MAN_MOVES.split_once("\tadds = {\n").unwrap();
    let (_, after) = rest.split_once("\n\t},\n").unwrap();
    let after = after.lines().filter(|line| !line.contains("add = ")).collect::<Vec<_>>();
    format!("{before}{}\n", after.join("\n"))
}

/// The man of blocks with additions, and with rules before all others.
fn game(adds: &str, rules: &str) -> Game {
    let (figure, _) = man();
    let text = plain().replacen("\tstart =", &format!("\t{adds}\n\tstart ="), 1).replacen(
        "\tgo = {",
        &format!("\tgo = {{ {rules}"),
        1,
    );
    let graph = Graph::read(&text, "man.lua", &figure).unwrap_or_else(|p| panic!("{}", p[0]));
    let mut world = ground();
    let id = world.add(Person::new(figure.clone(), Arc::new(graph), Vec3::ZERO, 0.0));
    Game { world, figure, id }
}

fn ground() -> World {
    let mut world = World::new();
    let c = |x: f32, y: f32| Vec3::new(x, y, 0.0) * 50.0;
    let ground =
        [c(-1.0, -1.0), c(1.0, -1.0), c(1.0, 1.0), c(-1.0, -1.0), c(1.0, 1.0), c(-1.0, 1.0)];
    world.add_solid(&ground).unwrap();
    world
}

struct Game {
    world: World,
    figure: Arc<Figure>,
    id: PersonId,
}

impl Game {
    fn man(&mut self) -> &mut Person {
        self.world.person_mut(self.id).unwrap()
    }

    fn turn(&mut self, bone: &str) -> Quat {
        let bone = self.figure.bone(bone).unwrap();
        self.man().bones()[bone].turn
    }

    fn at(&mut self, bone: &str) -> Vec3 {
        let bone = self.figure.bone(bone).unwrap();
        self.man().bones()[bone].at
    }

    fn step(&mut self, count: usize) {
        (0..count).for_each(|_| self.world.step());
    }
}

fn blow(dx: f32, dy: f32, push: f32) -> Told {
    Told { dx, dy, push, height: 1.2, ..Told::default() }
}

/// How far the head is bent in each step beside somebody to whom nothing happens, after these blows.
fn bent(blows: &[(usize, Told)], steps: usize) -> Vec<f32> {
    let (mut one, mut other) = (game(JOLT, LIGHT), game(JOLT, LIGHT));
    one.step(30);
    other.step(30);
    let head = |step: usize| {
        for (_, told) in blows.iter().filter(|(at, _)| *at == step) {
            one.man().send("light", *told);
        }
        one.step(1);
        other.step(1);
        one.turn("head").angle_between(other.turn("head"))
    };
    (0..steps).map(head).collect()
}

#[test]
fn a_jolt_goes_the_way_of_the_blow_and_changes_nothing_else() {
    let (mut one, mut other) = (game(JOLT, LIGHT), game(JOLT, LIGHT));
    for game in [&mut one, &mut other] {
        game.man().set("speed", 1.4);
        game.step(60);
        game.man().send("attack", Told::default());
        game.step(10);
    }
    one.man().send("light", blow(1.0, 0.0, 1.0));
    let mut most = 0.0f32;
    for step in 0..60 {
        one.step(1);
        other.step(1);
        let off = one.at("head") - other.at("head");
        if step == 8 {
            assert!(off.x > 0.02 && off.y.abs() < off.x * 0.3, "{off}");
        }
        most = most.max(off.length());
        assert_eq!(one.man().state(), other.man().state());
        assert_eq!(one.man().root, other.man().root);
        for bone in ["pelvis", "foot.L", "foot.R", "shin.L"] {
            assert_eq!(one.at(bone), other.at(bone), "{bone}");
        }
        // After 0.4 s there is nothing left of it, to the last bit.
        if step as f32 * STEP > 0.4 {
            assert_eq!(one.at("head"), other.at("head"));
        }
    }
    assert!((0.02..0.15).contains(&most), "{most} m");
}

#[test]
fn the_head_bends_as_far_as_the_graph_says() {
    let one = bent(&[(0, blow(0.0, 1.0, 0.5))], 40);
    let most = one.iter().copied().fold(0.0, f32::max);
    // Half a metre, for the chest and for the head that hangs on it.
    let wanted = 0.5 * (0.10 + 0.25);
    assert!((most / wanted - 1.0).abs() < 0.1, "{most} instead of {wanted}");
    assert!(one[0] > 0.02 && one[39] < 1e-3, "{one:?}");
}

#[test]
fn several_add_up_but_not_beyond_the_most() {
    let one = |count: usize, push: f32| {
        let blows: Vec<_> = (0..count).map(|n| (n, blow(0.0, 1.0, push))).collect();
        bent(&blows, 40).into_iter().fold(0.0, f32::max)
    };
    let (once, twice, often) = (one(1, 0.2), one(2, 0.2), one(12, 0.59));
    assert!(twice > once * 1.7, "{once} and {twice}");
    // Two bones, each up to 0.5 radians.
    assert!((0.7..1.001).contains(&often), "{often}");
}

#[test]
fn one_blow_jolts_and_leads_to_another_state_and_all_that_only_add_apply() {
    let adds = "adds = { jolt = { bend = { chest = 0.10, head = 0.25 } }, nod = { bend = { head = 0.3 } } },";
    let both = "{ from = \"any\", add = \"jolt\", on = \"struck\" }, { from = \"any\", add = \"nod\", on = \"struck\" },";
    let far = |rules: &str| {
        let mut game = game(adds, rules);
        game.step(30);
        let start = game.turn("head");
        game.man().send("struck", blow(0.0, 1.0, 0.8));
        game.step(6);
        assert_eq!(game.man().state(), "stagger");
        game.turn("head").angle_between(start)
    };
    let never = "{ from = \"any\", add = \"jolt\", on = \"never\" }, { from = \"any\", add = \"nod\", on = \"never\" },";
    let jolt = both.replacen("add = \"nod\", on = \"struck\"", "add = \"nod\", on = \"never\"", 1);
    let (none, one, two) = (far(never), far(&jolt), far(both));
    assert!(one > none + 0.1 && two > one + 0.1, "{none}, {one}, {two}");
    // The same rule may do both, and a heavy blow still throws him.
    let mut game = game(JOLT, "{ from = \"any\", add = \"jolt\", on = \"struck\" },");
    game.step(30);
    game.man().send("struck", blow(0.0, 1.0, 8.0));
    game.step(2);
    assert_eq!(game.man().state(), "thrown");
}

#[test]
fn a_rule_may_change_the_state_and_add_something() {
    let rule = |add: &str| {
        let rules = format!(
            "{{ from = \"stand\", to = \"walk\", {add} on = \"startle\" }}, \
             {{ from = \"any\", add = \"jolt\", on = \"never\" }},"
        );
        let mut game = game(JOLT, &rules);
        game.step(30);
        game.man().send("startle", Told::default());
        game.step(1);
        assert_eq!(game.man().state(), "walk");
        game.step(5);
        game.turn("head")
    };
    let apart = rule("add = \"jolt\",").angle_between(rule(""));
    assert!(apart > 0.05, "{apart}");
}

#[test]
fn breath_goes_on_all_the_time_and_follows_a_value() {
    // The man of blocks has no breath. He nods as he does while he walks.
    let adds = "adds = { breath = { play = \"walk\", bones = \"spine1\", share = { by = \"tired\", { 0, 0 }, { 1, 1 } } } },";
    let text = plain().replacen("\ttakes = {", "\ttakes = { tired = { from = 0, to = 1 },", 1);
    let (figure, _) = man();
    let text = text.replacen("\tstart =", &format!("\t{adds}\n\tstart ="), 1);
    let graph = Arc::new(Graph::read(&text, "man.lua", &figure).unwrap());
    let sway = |tired: f32| {
        let mut world = ground();
        let id = world.add(Person::new(figure.clone(), graph.clone(), Vec3::ZERO, 0.0));
        let hand = figure.bone("hand.L").unwrap();
        world.person_mut(id).unwrap().set("tired", tired);
        let mut places = vec![];
        for _ in 0..240 {
            world.step();
            places.push(world.person(id).unwrap().bones()[hand].at);
        }
        // From step to step it goes evenly.
        let jerk = |w: &[Vec3]| (w[0] - w[1] * 2.0 + w[2]).length();
        assert!(places.windows(3).skip(1).map(jerk).fold(0.0, f32::max) < 0.02);
        let middle = places.iter().sum::<Vec3>() / 240.0;
        places.iter().map(|at| at.distance(middle)).fold(0.0, f32::max)
    };
    let (none, half, whole) = (sway(0.0), sway(0.5), sway(1.0));
    assert!(half > none + 0.02 && whole > half * 1.4, "{none}, {half}, {whole}");
}

#[test]
fn a_movement_that_is_added_comes_and_goes_without_a_jump() {
    let adds =
        "adds = { shot = { play = \"strike\", bones = \"spine1\", over = 0.3, share = 0.5 } },";
    let mut game = game(adds, "{ from = \"any\", add = \"shot\", on = \"shoots\" },");
    game.step(30);
    let start = game.at("hand.R");
    let mut places = vec![start, start];
    for step in 0..60 {
        if step % 7 == 0 && step < 30 {
            game.man().send("shoots", Told::default());
        }
        game.step(1);
        places.push(game.at("hand.R"));
    }
    let far = places.iter().map(|at| at.distance(start)).fold(0.0, f32::max);
    let jerk = places.windows(3).map(|w| (w[0] - w[1] * 2.0 + w[2]).length()).fold(0.0, f32::max);
    assert!(far > 0.05 && jerk < 0.06, "{far} m, {jerk} m from step to step");
    assert!(places[61].distance(start) < 0.02, "{}", places[61].distance(start));
}

#[test]
fn a_condition_adds_something_once_when_it_comes_to_hold() {
    let mut game = game(JOLT, "{ from = \"stand\", add = \"jolt\", when = \"time > 0.5\" },");
    let start = {
        game.step(25);
        game.turn("head")
    };
    let turns: Vec<f32> = (0..90)
        .map(|_| {
            game.step(1);
            game.turn("head").angle_between(start)
        })
        .collect();
    assert!(turns.iter().copied().fold(0.0, f32::max) > 0.2);
    assert!(turns[60..].iter().all(|turn| *turn < 0.05), "it goes on: {:?}", &turns[60..]);
}

/// The state after a stagger in the middle of a strike, and whether the strike still hits somebody.
fn staggered(rule: &str) -> (String, bool) {
    let mut game = game("", rule);
    game.world.add_target(Target { at: Vec3::Y * 1.2, radius: 0.35, height: 1.8 });
    game.man().set("speed", 0.5);
    game.step(30);
    game.world.take_hits();
    game.man().send("attack", Told::default());
    game.step(6);
    assert_eq!(game.man().state(), "strike");
    game.man().send("push", blow(0.0, 0.1, 0.1));
    game.step(1);
    let state = game.man().state().to_owned();
    game.step(50);
    (state, !game.world.take_hits().is_empty())
}

#[test]
fn a_push_stops_the_arms_unless_the_rule_lets_them_go_on() {
    let rule = "{ from = { \"walk\", \"stand\" }, to = \"stagger\", on = \"push\" },";
    assert_eq!(staggered(rule), ("stagger".into(), false));
    let any = "{ from = \"any\", to = \"stagger\", on = \"push\" },";
    assert_eq!(staggered(any), ("stagger".into(), false));
    let stays = any.replace("on = \"push\"", "on = \"push\", layers = \"stay\"");
    assert_eq!(staggered(&stays), ("strike".into(), true));
}
