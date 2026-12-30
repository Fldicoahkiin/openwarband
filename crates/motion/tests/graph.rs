//! Graphs that are written by hand, with all the mistakes that this brings.

mod support;

use glam::Vec3;
use openwarband_motion::{Figure, Graph, Person, Told, World, abouts};
use std::{sync::Arc, time::Instant};
use support::{GOOD, MISTAKES, sticks};

fn problems(text: &str, figure: &Figure) -> Vec<String> {
    match Graph::read(text, "test.lua", figure) {
        Ok(_) => vec![],
        Err(problems) => problems.iter().map(|problem| problem.to_string()).collect(),
    }
}

#[test]
fn a_good_graph_has_no_problems() {
    assert_eq!(problems(GOOD, &sticks()), Vec::<String>::new());
}

#[test]
fn every_mistake_names_its_line_and_what_to_do() {
    let figure = sticks();
    for &(from, to, wanted) in MISTAKES {
        assert!(GOOD.contains(from), "{from}");
        let said = problems(&GOOD.replacen(from, to, 1), &figure);
        assert!(said.iter().any(|said| said.contains(wanted)), "{to}: {said:#?}");
    }
}

#[test]
fn several_mistakes_are_told_at_once() {
    let figure = sticks();
    let two = GOOD.replace("sped", "").replace("\"walk\", in_step", "\"wak\", in_step");
    let two = two.replace("speed < 0.1", "sped < 0.1");
    assert_eq!(problems(&two, &figure).len(), 2);
}

#[test]
fn states_that_lead_to_each_other_in_a_circle_take_a_step_each() {
    let figure = sticks();
    let circle = r#"return {
	start = "a",
	states = { a = { play = "stand" }, b = { play = "cower" }, c = { play = "walk" } },
	go = {
		{ from = "a", to = "b", when = "time >= 0" },
		{ from = "b", to = "c", when = "time >= 0" },
		{ from = "c", to = "a", when = "time >= 0" },
		{ from = "any", to = "a", on = "again", keep = 10 },
	},
}"#;
    let graph = Arc::new(Graph::read(circle, "circle.lua", &figure).unwrap());
    let mut world = World::new();
    let id = world.add(Person::new(figure, graph, Vec3::ZERO, 0.0));
    let mut seen = vec![];
    for _ in 0..600 {
        (0..100).for_each(|_| _ = world.person_mut(id).unwrap().send("again", Told::default()));
        world.step();
        let person = world.person(id).unwrap();
        seen.push(person.state().to_owned());
        assert!(person.bones().iter().all(|bone| bone.is_finite()));
    }
    assert!(seen.contains(&"a".to_owned()) && seen.contains(&"b".to_owned()));
}

#[test]
fn a_layer_has_a_share_for_every_bone() {
    let figure = sticks();
    // How far the arm turns 0.3 s after the command, when the layer is fully there.
    let turned = |share: &str| {
        let text = GOOD.replace("[\"arm.L\"] = 0.5", share);
        let graph = Arc::new(Graph::read(&text, "test.lua", &figure).unwrap());
        let mut world = World::new();
        let id = world.add(Person::new(figure.clone(), graph, Vec3::ZERO, 0.0));
        world.person_mut(id).unwrap().send("attack", Told::default());
        (0..18).for_each(|_| world.step());
        let bones = world.person(id).unwrap().bones();
        let [arm, spine] = ["arm.R", "spine"].map(|name| bones[figure.bone(name).unwrap()].turn);
        spine.angle_between(arm)
    };
    let whole = turned("[\"arm.R\"] = 1");
    assert!((whole - 2.5).abs() < 0.1, "{whole}");
    for share in [0.0, 0.25, 0.5, 0.75] {
        let part = turned(&format!("[\"arm.R\"] = {share}"));
        assert!((part - whole * share).abs() < 0.02, "{share}: {part} of {whole}");
    }
}

#[test]
fn a_command_that_comes_too_early_is_kept_for_a_while() {
    let figure = sticks();
    let graph = Arc::new(Graph::read(GOOD, "test.lua", &figure).unwrap());
    // The state lets go after 0.4 s, and the rule keeps the command for 0.25 s.
    for (again, waits) in [(0.1, false), (0.2, true), (0.38, true)] {
        let mut world = World::new();
        let id = world.add(Person::new(figure.clone(), graph.clone(), Vec3::ZERO, 0.0));
        let mut begun = 0;
        world.person_mut(id).unwrap().send("attack", Told::default());
        for step in 0..60 {
            let person = world.person_mut(id).unwrap();
            if step == (again * 60.0) as usize {
                assert!(!person.can("attack"));
                person.send("attack", Told::default());
            }
            world.step();
            let person = world.person(id).unwrap();
            begun += usize::from(person.state() == "wave" && person.time() < 0.02);
        }
        assert_eq!(begun, 1 + usize::from(waits), "again at {again}");
    }
}

#[test]
fn a_state_a_time_and_what_may_follow_can_be_asked() {
    let figure = sticks();
    let graph = Arc::new(Graph::read(GOOD, "test.lua", &figure).unwrap());
    let mut world = World::new();
    let id = world.add(Person::new(figure, graph, Vec3::ZERO, 0.0));
    let person = world.person_mut(id).unwrap();
    assert!(person.can("attack") && !person.can("dance"));
    assert!(person.set("speed", 1.4) && !person.set("sped", 1.4));
    person.send("attack", Told::default());
    (0..12).for_each(|_| world.step());
    let person = world.person(id).unwrap();
    assert_eq!((person.state(), person.base_state()), ("wave", "walk"));
    assert!((person.time() - 0.2).abs() < 1e-3 && !person.can("attack"));
    assert!(person.blow().is_some());
}

#[test]
fn random_damage_gives_a_graph_or_problems() {
    let figure = sticks();
    let signs: Vec<char> = "{}[]()=,;\"'<>+-*/ \n0.9e_ax".chars().collect();
    let mut random = 7u64;
    let mut next = |most: usize| {
        random =
            random.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (random >> 33) as usize % most
    };
    let start = Instant::now();
    let mut read = 0;
    for _ in 0..20_000 {
        let mut text: Vec<char> = GOOD.chars().collect();
        for _ in 0..=next(3) {
            let at = next(text.len());
            match next(4) {
                0 => _ = text.remove(at),
                1 => text.insert(at, signs[next(signs.len())]),
                2 => text[at] = signs[next(signs.len())],
                _ => {
                    // A part of the text somewhere else.
                    let part: Vec<char> = text[at..(at + next(30)).min(text.len())].to_vec();
                    let to = next(text.len());
                    text.splice(to..to, part);
                }
            }
        }
        let text: String = text.into_iter().collect();
        let Ok(graph) = Graph::read(&text, "test.lua", &figure) else { continue };
        read += 1;
        if read % 40 == 0 {
            let mut world = World::new();
            let id = world.add(Person::new(figure.clone(), Arc::new(graph), Vec3::ZERO, 0.0));
            for event in ["attack", "struck", "attack"] {
                let told = Told { dx: 1.0, push: 9.0, ..Told::default() };
                world.person_mut(id).unwrap().send(event, told);
                world.person_mut(id).unwrap().set("speed", 2.0);
                (0..20).for_each(|_| world.step());
            }
            assert!(
                world.person(id).unwrap().bones().iter().all(|bone| bone.is_finite()),
                "{text}"
            );
        }
    }
    println!(
        "{read} of 20,000 damaged graphs can still be read, {:.1} s",
        start.elapsed().as_secs_f32()
    );
}

#[test]
fn nonsense_about_movements_is_left_out() {
    let nonsense = r#"{"animations": [
        {"extras": {"loops": 3, "feet": {"right": [[2, 1], ["a"], [0, 1e99]], "left": 5}, "speed": "fast", "at": [[1], 4]}},
        {"extras": [1, 2]}, {}, {"extras": null}
    ]}"#;
    let read = abouts(nonsense.as_bytes());
    assert_eq!((read.len(), read[0].loops, read[0].speed), (4, None, None));
    for bytes in [
        &b"glTF\x02\0\0\0\xff\xff\xff\xff\xff\xff\xff\xffJSON{}"[..],
        b"glTF",
        b"{",
        b"",
        b"Kaydara",
    ] {
        assert!(abouts(bytes).is_empty());
    }
}

#[test]
fn a_walk_on_the_spot_goes_as_fast_as_the_file_says_or_as_its_feet_do() {
    let speed = |root: f32, extras: &str| support::walks(root, extras).movements[0].speed;
    const FEET: &str = r#""feet": {"right": [[0, 0.6]], "left": [[0, 0.1], [0.5, 1]]}"#;
    let by_feet = speed(0.0, "{}");
    assert!((by_feet - 1.07).abs() < 0.05, "{by_feet}");
    assert_eq!(speed(0.0, &format!("{{{FEET}}}")), by_feet);
    for extras in [r#"{"speed": 1.4}"#.to_owned(), format!(r#"{{"speed": 1.4, {FEET}}}"#)] {
        assert!((speed(0.0, &extras) - 1.4).abs() < 1e-4, "{extras}");
    }
    assert_eq!(speed(0.0, r#"{"speed": 0}"#), 0.0);
    // Where the root goes, that counts.
    assert!((speed(2.0, r#"{"speed": 1.4}"#) - 2.0).abs() < 1e-4);
}

#[test]
fn a_walk_goes_against_the_way_of_its_feet_whatever_else_the_file_says() {
    let whole = |extras: &str| support::walks(0.0, extras).movements[0].whole.at;
    let ahead = whole(r#"{"speed": 1.4}"#);
    assert!((ahead - glam::Vec3::Y * 1.4).length() < 0.01, "{ahead}");
    assert_eq!(whole(r#"{"speed": 1.4, "toward": 1.57}"#), ahead);
}
