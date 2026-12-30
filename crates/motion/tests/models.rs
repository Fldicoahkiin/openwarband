//! The same with other skeletons, whose files say nothing about feet and speeds.

mod support;

use glam::Vec3;
use openwarband_motion::{Figure, Graph, Movement, Person, STEP, Told, World};
use std::{fmt::Write, sync::Arc};

/// How big somebody is compared with a man, whichever way he is long: a plane is hardly high.
fn size(figure: &Figure) -> f32 {
    let bones = || figure.stands.iter().map(|bone| bone.at);
    let wide = bones().fold(Vec3::MIN, Vec3::max) - bones().fold(Vec3::MAX, Vec3::min);
    wide.max_element().max(figure.height) / 1.8
}

/// How far bones leave their course in a step of a movement by itself, on average, at most around a
/// moment.
fn own(figure: &Figure, movement: &Movement, moment: f32, watched: &[usize]) -> f32 {
    let (mut local, mut world) = (vec![], vec![]);
    let places = |step: i32| -> Vec<Vec3> {
        let time = (moment + step as f32 * STEP).max(0.0);
        movement.sample(figure, time, &mut local);
        figure.solve(movement.way(figure, time), &local, &mut world);
        watched.iter().map(|bone| world[*bone].at).collect()
    };
    let all: Vec<Vec<Vec3>> = (-3..=3).map(places).collect();
    all.windows(3).map(|w| off([&w[0], &w[1], &w[2]])).fold(0.0, f32::max)
}

/// How far places are from where they would be at the speed that they had, on average.
fn off(three: [&[Vec3]; 3]) -> f32 {
    let bone = |n: usize| (three[0][n] - three[1][n] * 2.0 + three[2][n]).length();
    (0..three[0].len()).map(bone).sum::<f32>() / three[0].len() as f32
}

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
#[ignore = "needs OPENWARBAND_MODELS"]
fn other_skeletons_change_movements_without_a_jump() {
    let (mut tried, mut wrong) = (0, vec![]);
    for path in support::models() {
        let figure = Arc::new(Figure::open(&path).unwrap());
        if figure.movements.is_empty() {
            continue;
        }
        tried += 1;
        let name = path.file_name().unwrap().display();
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
        let size = size(&figure);
        let (mut plays, mut change, mut slip) = (0, (0.0f32, 0.0f32, String::new()), 0.0f32);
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
                            // Whatever is quick at this moment by itself is so in this step as well.
                            let time = before as f32 * STEP;
                            let own = own(&figure, first, time, &watched)
                                .max(own(&figure, second, 0.0, &watched));
                            let more = (off([&last[0], &last[1], &now]) - own) / size;
                            if more > change.0 {
                                let label = format!("{} > {} at {moment}", first.name, second.name);
                                change = (more, own / size, label);
                            }
                        }
                        for (leg, stood) in stood.iter_mut().enumerate() {
                            let ball = person.bones()[figure.legs[leg].ball].at;
                            let stands = person.standing(leg).map(|_| ball);
                            if let (Some(a), Some(b)) = (*stood, stands) {
                                slip = slip.max((a - b).truncate().length() / size);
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
            "   {plays} plays: in the step of the change, joints leave their course by {:.2} cm more than the {:.2} cm of the movements ({}), standing feet slide {:.2} mm, as if 1.8 m long",
            change.0 * 100.0,
            change.1 * 100.0,
            change.2,
            slip * 1e3
        );
        if change.0 >= 0.02 || slip >= 0.005 {
            wrong.push(format!("{name}: a change jumps, or feet slide"));
        }
        // Thrown about, every one of them comes to rest on the ground.
        let text = "return { start = \"s\", states = { s = { play = \"".to_owned()
            + &figure.movements[0].name
            + "\" }, thrown = { bones = \"physics\", keeps_speed = true } },
            go = { { from = \"any\", to = \"thrown\", on = \"struck\" } } }";
        let thrown = Arc::new(Graph::read(&text, "thrown.lua", &figure).unwrap());
        let mut lowest = (0.0f32, String::new());
        for turn in 0..60 {
            let mut world = World::new();
            world.add_solid(&ground()).unwrap();
            let id =
                world.add(Person::new(figure.clone(), thrown.clone(), Vec3::ZERO, turn as f32));
            (0..10).for_each(|_| world.step());
            let told = Told { dx: 0.3, dy: 1.0, push: 6.0, height: 1.0, ..Told::default() };
            world.person_mut(id).unwrap().send("struck", told);
            (0..300).for_each(|_| world.step());
            let person = world.person(id).unwrap();
            assert!(person.bones().iter().all(|bone| bone.is_finite()));
            for (part, at) in world.parts(id) {
                let low = part.ends.map(|end| at.point(end).z).into_iter().fold(f32::MAX, f32::min);
                let low = (low - part.radius) / size;
                if low < lowest.0 {
                    lowest = (low, format!("{} after throw {turn}", figure.bones[part.bone].name));
                }
            }
        }
        println!("   thrown: {:.2} cm deep in the ground at most, {}", -lowest.0 * 100.0, lowest.1);
        if lowest.0 < -0.02 {
            wrong.push(format!("{name}: {} is {:.3} m deep", lowest.1, -lowest.0));
        }
    }
    assert!(tried > 0, "no model there has a movement");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
