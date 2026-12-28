//! The same with other skeletons, whose files say nothing about feet and speeds.

use glam::Vec3;
use std::{fmt::Write, path::PathBuf, sync::Arc};
use wse3_model::Readers;
use wse3_motion::{Figure, Graph, Person, STEP, Told, World};

/// Every movement as a state, and an event that leads there.
fn graph(figure: &Figure) -> Arc<Graph> {
    let (mut states, mut rules) = (String::new(), String::new());
    for (n, movement) in figure.movements.iter().enumerate() {
        writeln!(states, "s{n} = {{ play = \"{}\" }},", movement.name).unwrap();
        writeln!(rules, "{{ from = \"any\", to = \"s{n}\", on = \"s{n}\" }},").unwrap();
    }
    let text = format!("return {{ start = \"s0\", states = {{ {states} }}, go = {{ {rules} }} }}");
    Arc::new(Graph::read(&text, "every.lua", figure).unwrap_or_else(|p| panic!("{}", p[0])))
}

fn ground() -> Vec<Vec3> {
    let c = |x: f32, y: f32| Vec3::new(x, y, 0.0) * 500.0;
    vec![c(-1.0, -1.0), c(1.0, -1.0), c(1.0, 1.0), c(-1.0, -1.0), c(1.0, 1.0), c(-1.0, 1.0)]
}

#[test]
#[ignore = "needs WSE3_MODELS"]
fn other_skeletons_change_movements_without_a_jump() {
    let folder =
        PathBuf::from(std::env::var_os("WSE3_MODELS").expect("WSE3_MODELS names no folder"));
    for name in ["Soldier.glb", "Xbot.glb", "Michelle.glb", "RobotExpressive.glb", "mixamo.fbx"] {
        let figure = Arc::new(Figure::open(&folder.join(name)).unwrap());
        let legs: Vec<&str> = figure.legs.iter().map(|leg| &*figure.bones[leg.ball].name).collect();
        let walks: Vec<String> = figure
            .movements
            .iter()
            .filter(|m| m.speed > 0.2)
            .map(|m| format!("{} {:.2} m/s", m.name, m.speed))
            .collect();
        println!(
            "{name}: {:.2} m high, {} bones, {} movements, feet {legs:?}, hips {}, {} solid parts, {}",
            figure.height,
            figure.bones.len(),
            figure.movements.len(),
            figure.bones[figure.hips].name,
            figure.physique().parts.len(),
            walks.join(", "),
        );
        let graph = graph(&figure);
        let watched: Vec<usize> = figure.physique().parts.iter().map(|part| part.bone).collect();
        let (mut plays, mut change, mut slip) = (0, (0.0f32, String::new()), 0.0f32);
        for (a, first) in figure.movements.iter().enumerate() {
            for (b, second) in figure.movements.iter().enumerate() {
                for moment in [0.2, 0.55, 0.9] {
                    let mut world = World::new();
                    world.add_solid(&ground()).unwrap();
                    let id = world.add(Person::new(figure.clone(), graph.clone(), Vec3::ZERO, 0.0));
                    world.person_mut(id).unwrap().send(&format!("s{a}"), Told::default());
                    let before = ((0.6 + first.length.min(3.0) * moment) / STEP) as usize;
                    let mut last: Vec<Vec<Vec3>> = vec![];
                    let mut stood: Vec<Option<Vec3>> = vec![None; figure.legs.len()];
                    for step in 0..before + 60 {
                        if step == before {
                            world.person_mut(id).unwrap().send(&format!("s{b}"), Told::default());
                        }
                        world.step();
                        let person = world.person(id).unwrap();
                        let now: Vec<Vec3> =
                            watched.iter().map(|b| person.bones()[*b].at).collect();
                        assert!(now.iter().all(|p| p.is_finite()));
                        if step == before {
                            let off = |n: usize| (now[n] - last[1][n] * 2.0 + last[0][n]).length();
                            let mean = (0..now.len()).map(off).sum::<f32>() / now.len() as f32;
                            if mean / figure.height * 1.8 > change.0 {
                                let label = format!("{} > {} at {moment}", first.name, second.name);
                                change = (mean / figure.height * 1.8, label);
                            }
                        }
                        for (leg, stood) in stood.iter_mut().enumerate() {
                            let ball = person.bones()[figure.legs[leg].ball].at;
                            let stands = person.standing(leg).map(|_| ball);
                            if let (Some(a), Some(b)) = (*stood, stands) {
                                slip = slip.max(Vec3::new(a.x - b.x, a.y - b.y, 0.0).length());
                            }
                            *stood = stands;
                        }
                        last.push(now);
                        if last.len() > 2 {
                            last.remove(0);
                        }
                    }
                    plays += 1;
                }
            }
        }
        println!(
            "   {plays} plays: joints beside their course in the step of the change {:.2} cm at most ({}), standing feet slide {:.2} mm",
            change.0 * 100.0,
            change.1,
            slip * 1e3
        );
        assert!(change.0 < 0.02 && slip < 0.005);
        // Thrown about, every one of them comes to rest on the ground.
        let text = "return { start = \"s\", states = { s = { play = \"".to_owned()
            + &figure.movements[0].name
            + "\" }, thrown = { bones = \"physics\", keeps_speed = true } },
            go = { { from = \"any\", to = \"thrown\", on = \"struck\" } } }";
        let thrown = Arc::new(Graph::read(&text, "thrown.lua", &figure).unwrap());
        for turn in 0..12 {
            let mut world = World::new();
            world.add_solid(&ground()).unwrap();
            let id =
                world.add(Person::new(figure.clone(), thrown.clone(), Vec3::ZERO, turn as f32));
            (0..10).for_each(|_| world.step());
            let told = Told { x: 0.3, y: 1.0, push: 6.0, height: 1.0, blow: None };
            world.person_mut(id).unwrap().send("struck", told);
            (0..300).for_each(|_| world.step());
            let person = world.person(id).unwrap();
            assert!(person.bones().iter().all(|bone| bone.is_finite()));
            for (part, at) in world.parts(id) {
                let low = part.ends.map(|end| at.point(end).z).into_iter().fold(f32::MAX, f32::min);
                assert!(
                    low - part.radius > -0.02,
                    "{name}: {} at {:.3}",
                    figure.bones[part.bone].name,
                    low - part.radius
                );
            }
        }
    }
}

#[test]
#[ignore = "needs WSE3_MODELS"]
fn a_file_with_only_movements_moves_nothing_it_does_not_know() {
    let folder =
        PathBuf::from(std::env::var_os("WSE3_MODELS").expect("WSE3_MODELS names no folder"));
    let model = Readers::default().open(folder.join("mixamo.fbx")).unwrap();
    let count = model.clips.len();
    let figure = Figure::new(model, vec![]).unwrap();
    assert_eq!(figure.movements.len(), count);
}
