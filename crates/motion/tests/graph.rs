//! Graphs that are written by hand, with all the mistakes that this brings.

mod support;

use glam::Vec3;
use std::{sync::Arc, time::Instant};
use support::sticks;
use wse3_motion::{Figure, Graph, Person, Told, World, abouts};

const GOOD: &str = r#"return {
	takes = {
		speed = { from = 0, to = 3, start = 0 },
		fear = { from = 0, to = 1 },
	},
	start = "stand",
	states = {
		stand = { play = { by = "fear", { 0, "stand" }, { 1, "cower" } } },
		walk = { play = "walk", in_step = true },
		wave = { play = "wave", layer = "upper", at = "file", next_from = 0.4 },
		fall = { play = "fall", feet = "free" },
	},
	go = {
		{ from = "stand", to = "walk", when = "speed > 0.2" },
		{ from = "walk", to = "stand", when = "speed < 0.1" },
		{ from = { "stand", "walk" }, to = "wave", on = "attack", keep = 0.25 },
		{ from = "any", to = "fall", on = "struck", when = "push > 5", over = 0.06 },
	},
	layers = { upper = { from = "spine", share = { ["arm.L"] = 0.5 }, over = 0.12 } },
}
"#;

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
    // What is changed, and what the message has to say.
    let mistakes = [
        (
            "play = \"walk\"",
            "play = \"wlak\"",
            "test.lua:9: the model has no movement `wlak`\n    Did you mean `walk`?",
        ),
        (
            "in_step",
            "instep",
            "test.lua:9: the state `walk` has no `instep`\n    Did you mean `in_step`?",
        ),
        (
            "speed > 0.2",
            "sped > 0.2",
            "test.lua:14: nothing is called `sped`\n    Did you mean `speed`?",
        ),
        ("speed < 0.1", "speed <", "test.lua:15: a condition breaks off"),
        ("speed < 0.1", "((((speed < 0.1", "test.lua:15: a bracket is never closed"),
        (
            "to = \"wave\"",
            "to = \"wav\"",
            "test.lua:16: there is no state `wav`\n    Did you mean `wave`?",
        ),
        (
            "layer = \"upper\"",
            "layer = \"uper\"",
            "test.lua:10: `layers` has no `uper`\n    Did you mean `upper`?",
        ),
        (
            "from = \"spine\"",
            "from = \"spin\"",
            "test.lua:19: the model has no bone `spin`\n    Did you mean `spine`?",
        ),
        (
            "by = \"fear\"",
            "by = \"feer\"",
            "test.lua:8: `takes` has no `feer`\n    Did you mean `fear`?",
        ),
        (
            "{ 1, \"cower\" }",
            "{ -1, \"cower\" }",
            "test.lua:8: the points of `play` are out of order",
        ),
        ("start = \"stand\"", "start = \"wave\"", "`start` is a state of a layer"),
        ("start = \"stand\"", "begin = \"stand\"", "test.lua:6: a graph has no `begin`"),
        (
            "next_from = 0.4",
            "next_from = \"0.4\"",
            "test.lua:10: `next_from` is the text \"0.4\", not a number",
        ),
        ("keep = 0.25", "keep = -1", "test.lua:16: `keep` is -1"),
        ("feet = \"free\"", "feet = free", "test.lua:11: expected a value, found `free`"),
        (
            "push > 5",
            "speed > 5 and push",
            "test.lua:17: `and` between something that is not true or false",
        ),
        (
            ", on = \"struck\", when = \"push > 5\"",
            ", when = \"push > 5\"",
            "test.lua:17: `push` belongs to an event",
        ),
        (
            ", on = \"struck\", when = \"push > 5\"",
            "",
            "test.lua:17: a rule that never waits for anything",
        ),
        ("start = 0 },", "start = 9 },", "test.lua:3: `speed` goes from 0 to 3 and starts at 9"),
        ("\tlayers = {", "\tlayers = { {", ""),
    ];
    for (from, to, wanted) in mistakes {
        assert!(GOOD.contains(from), "{from}");
        let said = problems(&GOOD.replacen(from, to, 1), &figure);
        assert!(said.iter().any(|said| said.contains(wanted)), "{to}: {said:#?}");
    }
}

#[test]
fn several_mistakes_are_told_at_once_but_not_all_of_a_thousand() {
    let figure = sticks();
    let two = GOOD.replace("sped", "").replace("\"walk\", in_step", "\"wak\", in_step");
    let two = two.replace("speed < 0.1", "sped < 0.1");
    assert_eq!(problems(&two, &figure).len(), 2);
    let rules = "{ from = \"nowhere\", to = \"nothing\", on = \"x\" },".repeat(1500);
    let start = Instant::now();
    assert_eq!(
        problems(&GOOD.replace("\tgo = {", &format!("\tgo = {{ {rules}")), &figure).len(),
        20
    );
    assert!(start.elapsed().as_secs() < 2);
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
        (0..100).for_each(|_| world.person_mut(id).unwrap().send("again", Told::default()));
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
                let told = Told { x: 1.0, push: 9.0, ..Told::default() };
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
