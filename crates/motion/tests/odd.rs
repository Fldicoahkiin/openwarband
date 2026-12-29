//! Figures with proportions that nobody has and movements that are damaged. Players make such files.

mod support;

use glam::{Quat, Vec3};
use std::{
    collections::BTreeMap,
    fmt::Write,
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
    sync::Arc,
};
use support::{MAN, man_moves};
use wse3_model::{
    Clip, Curve, CurveShape, Mesh, Model, Node, Placement, Readers, Transform, Turn, Vector,
};
use wse3_motion::{About, Error, Figure, Graph, Person, Rigid, Told, World, abouts};

struct Random(u64);

impl Random {
    fn below(&mut self, most: usize) -> usize {
        self.0 =
            self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % most.max(1)
    }

    fn of<T: Copy>(&mut self, list: &[T]) -> T {
        list[self.below(list.len())]
    }
}

/// How bones get longer and shorter, and with them what hangs on them.
const FACTORS: [f32; 18] = [
    0.0,
    0.0,
    1e-12,
    1e-5,
    0.01,
    0.1,
    0.3,
    0.6,
    1.7,
    3.0,
    8.0,
    60.0,
    1e4,
    1e9,
    -1.0,
    f32::MAX,
    f32::INFINITY,
    f32::NAN,
];

/// Values that a damaged file has in the place of others.
const NUMBERS: [f32; 12] =
    [0.0, 1.0, -1.0, 1e-30, 0.02, 700.0, -5e4, 1e18, 1e38, f32::MAX, f32::NEG_INFINITY, f32::NAN];

fn odd_bones(model: &mut Model, random: &mut Random) {
    for _ in 0..random.below(5) {
        let (node, factor) = (random.below(model.nodes.len()), random.of(&FACTORS));
        let rest = &mut model.nodes[node].rest;
        match random.below(6) {
            0 => rest.scale *= factor,
            1 => rest.scale[random.below(3)] = factor,
            2 => rest.translation[random.below(3)] = factor,
            _ => rest.translation *= factor,
        }
    }
}

fn damage<T: Copy>(curve: &mut Curve<T>, random: &mut Random, value: impl Fn(&mut Random) -> T) {
    let count = curve.values.len();
    match random.below(7) {
        0 => curve.values.iter_mut().for_each(|v| *v = value(random)),
        1 => curve.times.iter_mut().for_each(|t| *t *= 1e-9),
        2 => curve.times.fill(0.3),
        3 => {
            let huge = |random: &mut Random| (0..count).map(|_| value(random)).collect();
            curve.shape = CurveShape::Hermite { arrive: huge(random), leave: huge(random) };
        }
        4 => {
            (curve.times, curve.values, curve.shape) = (vec![], vec![], CurveShape::Linear);
        }
        _ => {
            for _ in 0..3 {
                let at = random.below(count);
                if let Some(old) = curve.values.get_mut(at) {
                    *old = value(random);
                }
            }
        }
    }
}

fn odd_movements(model: &mut Model, about: &mut [About], random: &mut Random) {
    for _ in 0..random.below(6) {
        let clip = random.below(model.clips.len());
        let of = &mut model.clips[clip];
        match random.below(8) {
            0 => of.end = random.of(&NUMBERS),
            1 => of.end = of.start + random.of(&[0.0, 1e-6, 1e-3, 0.011, 40.0, 3599.0]),
            2 => of.start = random.of(&NUMBERS),
            3 => {
                let mut times = || [random.of(&NUMBERS), random.of(&NUMBERS)];
                let feet = [vec![times(), times()], vec![times()]];
                let at = vec![times(), times()];
                about[clip] = About { loops: Some(true), feet: Some(feet), at, ..About::default() };
            }
            _ if of.tracks.is_empty() => {}
            _ => {
                let track = random.below(of.tracks.len());
                let track = &mut of.tracks[track];
                let number = |random: &mut Random| random.of(&NUMBERS);
                let vector = |random: &mut Random| Vec3::from([(); 3].map(|()| number(random)));
                let turn = |random: &mut Random| {
                    Quat::from_xyzw(number(random), number(random), number(random), number(random))
                };
                match random.below(3) {
                    0 => {
                        if let Some(Turn::Whole(curve)) = &mut track.rotation {
                            damage(curve, random, turn);
                        }
                    }
                    1 => {
                        let mut curve = Curve::constant(vector(random));
                        (curve.times, curve.values) = (vec![0.0, 0.5], vec![vector(random); 2]);
                        track.scale = Some(Vector::Whole(curve));
                    }
                    _ => match &mut track.translation {
                        Some(Vector::Whole(curve)) => damage(curve, random, vector),
                        Some(Vector::Axes(axes)) => damage(&mut axes[0], random, number),
                        None => {
                            track.translation = Some(Vector::Whole(Curve::constant(vector(random))))
                        }
                    },
                }
            }
        }
    }
}

/// Four movements, one with only a part of the body, and being thrown.
fn graph(figure: &Figure, random: &mut Random) -> String {
    let mut name = || format!("{:?}", figure.movements[random.below(figure.movements.len())].name);
    let mut text = String::from(
        "return { takes = { speed = { from = 0, to = 7 } }, start = \"a\", states = {\n",
    );
    for state in ["a", "b", "c"] {
        writeln!(text, "{state} = {{ play = {}, feet = \"ground\", push = true }},", name())
            .unwrap();
    }
    let layer = &figure.bones[figure.bones.len() / 2].name;
    write!(
        text,
        "walk = {{ play = {}, in_step = true, feet = \"ground\" }},
        d = {{ play = {}, layer = \"part\", at = \"file\" }},
        thrown = {{ bones = \"physics\", keeps_speed = true, towards = {} }} }},
        go = {{ {{ from = \"any\", to = \"thrown\", on = \"thrown\" }},
            {{ from = \"any\", to = \"a\", on = \"a\" }}, {{ from = \"any\", to = \"b\", on = \"b\" }},
            {{ from = \"any\", to = \"c\", on = \"c\" }}, {{ from = \"any\", to = \"walk\", on = \"walk\" }},
            {{ from = {{ \"a\", \"b\", \"c\", \"walk\" }}, to = \"d\", on = \"d\" }} }},
        layers = {{ part = {{ from = {layer:?} }} }} }}",
        name(), name(), name(),
    )
    .unwrap();
    text
}

/// Lives through everything once. Says what went wrong.
fn live(figure: Arc<Figure>, random: &mut Random) -> Result<(), String> {
    let text = graph(&figure, random);
    let graph = Graph::read(&text, "odd.lua", &figure).map_err(|p| format!("{}\n{text}", p[0]))?;
    let mut world = World::new();
    let c = |x: f32, y: f32| Vec3::new(x, y, 0.0) * 200.0;
    let ground =
        [c(-1.0, -1.0), c(1.0, -1.0), c(1.0, 1.0), c(-1.0, -1.0), c(1.0, 1.0), c(-1.0, 1.0)];
    let wall = ground.map(|p| Vec3::new(p.x, 3.0, p.y));
    world.add_solid(&ground).unwrap();
    world.add_solid(&wall).unwrap();
    let id = world.add(Person::new(figure.clone(), Arc::new(graph), Vec3::ZERO, 0.0));
    for event in ["d", "b", "walk", "thrown", "thrown", "c", "a", "d", "thrown", "walk"] {
        let person = world.person_mut(id).unwrap();
        person.set("speed", random.of(&[0.0, 1.4, 7.0]));
        let push = random.of(&[0.0, 3.0, 10.0, 1e30, f32::NAN]);
        let told = Told { dx: 0.4, dy: 1.0, push, height: 1.2, ..Told::default() };
        person.send(event, told);
        for _ in 0..12 + random.below(20) {
            world.step();
            let person = world.person(id).unwrap();
            let far = |bone: &Rigid| !bone.is_finite() || bone.at.length() > 1e5;
            if let Some(bone) = person.bones().iter().position(far) {
                let (name, at) = (&figure.bones[bone].name, person.bones()[bone].at);
                return Err(format!("`{name}` is at {at} after `{event}`"));
            }
            if !person.root.is_finite() || !world.parts(id).iter().all(|(_, at)| at.is_finite()) {
                return Err(format!("the body is nowhere after `{event}`"));
            }
        }
    }
    Ok(())
}

fn open(path: &Path) -> (Model, Vec<About>) {
    let model = Readers::default().open(path).unwrap();
    let mut about = abouts(&std::fs::read(path).unwrap());
    about.resize(model.clips.len(), About::default());
    (model, about)
}

#[test]
fn legs_that_a_movement_draws_in_and_stumps_have_places() {
    let figure = support::sticks();
    let text = r#"return {
        start = "melt",
        states = { melt = { play = "melt", feet = "ground" }, thrown = { bones = "physics" } },
        go = { { from = "melt", to = "thrown", on = "struck" } },
    }"#;
    let graph = Arc::new(Graph::read(text, "melt.lua", &figure).unwrap());
    let mut world = World::new();
    let ground = [Vec3::new(-20.0, -20.0, 0.0), Vec3::X * 40.0, Vec3::Y * 40.0];
    world.add_solid(&ground).unwrap();
    let id = world.add(Person::new(figure, graph, Vec3::ZERO, 0.0));
    for step in 0..240 {
        if step == 90 {
            let told = Told { dx: 1.0, push: 3.0, ..Told::default() };
            world.person_mut(id).unwrap().send("struck", told);
        }
        world.step();
        let bones = world.person(id).unwrap().bones();
        assert!(bones.iter().all(|bone| bone.is_finite() && bone.at.length() < 10.0), "{step}");
    }
}

/// How far somebody is after a push of 3 m with a movement, and how far he was at most on the way.
fn pushed(movement: &str) -> (f32, f32) {
    let figure = support::sticks();
    let text = r#"return {
        start = "stand",
        states = { stand = { play = "stand" }, struck = { play = "MOVEMENT", push = true } },
        go = { { from = "stand", to = "struck", on = "struck" } },
    }"#;
    let text = text.replace("MOVEMENT", movement);
    let graph = Arc::new(Graph::read(&text, "pushed.lua", &figure).unwrap());
    let mut world = World::new();
    let ground = [Vec3::new(-20.0, -20.0, 0.0), Vec3::X * 60.0, Vec3::Y * 60.0];
    world.add_solid(&ground).unwrap();
    let id = world.add(Person::new(figure, graph, Vec3::ZERO, 0.0));
    world.person_mut(id).unwrap().send("struck", Told { dx: 1.0, push: 3.0, ..Told::default() });
    let far = (0..90).map(|_| {
        world.step();
        world.person(id).unwrap().root.at.length()
    });
    let far: Vec<f32> = far.collect();
    (far[89], far.iter().copied().fold(0.0, f32::max))
}

#[test]
fn a_push_goes_no_farther_with_a_movement_that_comes_back() {
    let (end, most) = pushed("lunge");
    assert!((end - 3.0).abs() < 0.05 && most < 3.1, "{end} m, {most} m at most");
}

#[test]
fn a_push_ends_where_it_says_with_a_movement_that_is_over_at_once() {
    let (end, most) = pushed("blink");
    assert!((end - 3.0).abs() < 0.05 && most < 3.1, "{end} m, {most} m at most");
}

#[test]
fn whoever_is_half_in_the_ground_at_rest_does_not_fall_through_it() {
    // A die turns about its middle, and so that is where its file has it.
    let node = |name: &str, parent, z| Node {
        name: name.into(),
        parent,
        rest: Transform { translation: Vec3::Z * z, ..Transform::IDENTITY },
        ..Node::default()
    };
    let nodes = vec![node("die", None, -0.4), node("top", Some(0), 1.0)];
    let clips = vec![Clip { name: "roll".into(), end: 1.0, ..Clip::default() }];
    let model = Model { nodes, clips, ..Model::default() };
    let figure = Arc::new(Figure::new(model, vec![]).unwrap());
    let text = r#"return {
        start = "roll",
        states = { roll = { play = "roll" }, thrown = { bones = "physics" } },
        go = { { from = "roll", to = "thrown", on = "struck" } },
    }"#;
    let graph = Arc::new(Graph::read(text, "die.lua", &figure).unwrap());
    let mut world = World::new();
    let ground = [Vec3::new(-20.0, -20.0, 0.0), Vec3::X * 60.0, Vec3::Y * 60.0];
    world.add_solid(&ground).unwrap();
    let id = world.add(Person::new(figure, graph, Vec3::ZERO, 0.0));
    world.step();
    world.person_mut(id).unwrap().send("struck", Told { dx: 1.0, push: 2.0, ..Told::default() });
    (0..240).for_each(|_| world.step());
    for (part, at) in world.parts(id) {
        let low = part.ends.map(|end| at.point(end).z - part.radius);
        assert!(low.iter().all(|low| *low > -0.02), "a part is at {low:?}");
    }
}

/// A box around its node, as a mesh.
fn a_box(node: usize, half: Vec3) -> (Mesh, Placement) {
    let corner = |n: usize| {
        let side = |bit: usize| if n & bit == 0 { -1.0 } else { 1.0 };
        (half * Vec3::new(side(1), side(2), side(4))).to_array()
    };
    let mesh = Mesh { positions: (0..8).map(corner).collect(), ..Mesh::default() };
    (mesh, Placement { mesh: node, node: Some(node), skin: None })
}

#[test]
fn a_heavy_part_draws_nothing_that_it_hangs_on_through_the_ground() {
    // A toy, whose model stands on a point.
    let node = |name: &str, parent, z| Node {
        name: name.into(),
        parent,
        rest: Transform { translation: Vec3::Z * z, ..Transform::IDENTITY },
        ..Node::default()
    };
    let nodes = vec![node("point", None, 0.0), node("toy", Some(0), 0.055)];
    let boxes = [a_box(0, Vec3::splat(0.002)), a_box(1, Vec3::new(0.03, 0.12, 0.02))];
    let (meshes, placements) = boxes.into_iter().unzip();
    let clips = vec![Clip { name: "still".into(), end: 1.0, ..Clip::default() }];
    let model = Model { nodes, meshes, placements, clips, ..Model::default() };
    let figure = Arc::new(Figure::new(model, vec![]).unwrap());
    let text = r#"return {
        start = "still",
        states = { still = { play = "still" }, thrown = { bones = "physics" } },
        go = { { from = "still", to = "thrown", on = "struck" } },
    }"#;
    let graph = Arc::new(Graph::read(text, "toy.lua", &figure).unwrap());
    let mut lowest = 0.0f32;
    for turn in 0..60 {
        let mut world = World::new();
        let ground = [Vec3::new(-20.0, -20.0, 0.0), Vec3::X * 60.0, Vec3::Y * 60.0];
        world.add_solid(&ground).unwrap();
        let id = world.add(Person::new(figure.clone(), graph.clone(), Vec3::ZERO, turn as f32));
        let told = Told { dx: 0.3, dy: 1.0, push: 6.0, height: 1.0, ..Told::default() };
        world.person_mut(id).unwrap().send("struck", told);
        (0..240).for_each(|_| world.step());
        for (part, at) in world.parts(id) {
            let low = part.ends.map(|end| at.point(end).z - part.radius);
            lowest = lowest.min(low[0]).min(low[1]);
        }
    }
    assert!(lowest > -0.004, "a part is {lowest} m deep");
}

#[test]
fn odd_men_of_blocks_move_or_are_refused_with_a_reason() {
    odd_figures(&[open(Path::new(MAN))], 800);
}

#[test]
#[ignore = "needs WSE3_MODELS"]
fn odd_figures_of_every_kind_move_or_are_refused_with_a_reason() {
    let folder = std::env::var_os("WSE3_MODELS").expect("WSE3_MODELS names no folder");
    let files = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
    let files: Vec<_> =
        files.map(|path| open(&path)).filter(|(m, _)| !m.clips.is_empty()).collect();
    assert!(!files.is_empty(), "no model there has a movement");
    odd_figures(&files, 5000);
}

/// Makes this many odd figures of the models, and lets each of them live through everything once.
fn odd_figures(files: &[(Model, Vec<About>)], tries: usize) {
    let one = |n: usize| -> Result<Option<String>, String> {
        let random = &mut Random(n as u64 * 0x9E37_79B9 + 1);
        let (mut model, mut about) = files[n % files.len()].clone();
        odd_bones(&mut model, random);
        odd_movements(&mut model, &mut about, random);
        match Figure::new(model, about) {
            Ok(figure) => live(Arc::new(figure), random).map(|()| None),
            Err(Error::Figure(why)) => Ok(Some(why.en)),
            Err(other) => Err(other.to_string()),
        }
    };
    let (mut lived, mut refused, mut wrong) =
        (0, BTreeMap::<String, (usize, String)>::new(), vec![]);
    std::thread::scope(|scope| {
        let one = &one;
        let workers: Vec<_> = (0..4)
            .map(|w| {
                scope.spawn(move || {
                    let mine = (0..tries).filter(move |n| n % 4 == w);
                    mine.map(|n| (n, catch_unwind(AssertUnwindSafe(|| one(n))))).collect::<Vec<_>>()
                })
            })
            .collect();
        for (n, result) in workers.into_iter().flat_map(|worker| worker.join().unwrap()) {
            match result {
                Ok(Ok(None)) => lived += 1,
                Ok(Ok(Some(why))) => {
                    // The same reason with other names and numbers.
                    let kind = why.split('`').step_by(2).collect::<String>();
                    let kind = kind.replace(|c: char| c.is_ascii_digit() || c == '.', "");
                    refused.entry(kind).or_insert((0, why)).0 += 1;
                }
                Ok(Err(what)) => wrong.push(format!("{n}: {what}")),
                Err(_) => wrong.push(format!("{n}: panicked")),
            }
        }
    });
    println!("{lived} of {tries} odd figures moved");
    refused.values().for_each(|(count, why)| println!("  {count} refused: {why}"));
    wrong.iter().take(20).for_each(|what| println!("WRONG {what}"));
    assert!(wrong.is_empty(), "{} went wrong", wrong.len());
    assert!(lived > tries / 3, "most of them are refused");
}

/// Makes what hangs on some bones longer or shorter: how far away it starts, in the pose of the file and
/// in all movements.
fn stretch(model: &mut Model, bones: &[&str], factor: f32) {
    for name in bones {
        let node = model.nodes.iter().position(|node| node.name == *name).unwrap();
        model.nodes[node].rest.translation *= factor;
        for track in model.clips.iter_mut().flat_map(|clip| &mut clip.tracks) {
            if let Some(Vector::Whole(curve)) =
                track.translation.as_mut().filter(|_| track.node == node)
            {
                curve.values.iter_mut().for_each(|v| *v *= factor);
            }
        }
    }
}

/// Moves the hips up or down in all movements.
fn raise(model: &mut Model, bone: &str, by: f32) {
    let node = model.nodes.iter().position(|node| node.name == bone).unwrap();
    let above = std::iter::successors(model.nodes[node].parent, |n| model.nodes[*n].parent);
    let turn = above.fold(Quat::IDENTITY, |turn, n| model.nodes[n].rest.rotation * turn);
    let by = turn.conjugate() * Vec3::Z * by;
    model.nodes[node].rest.translation += by;
    for track in model.clips.iter_mut().flat_map(|clip| &mut clip.tracks) {
        if let Some(Vector::Whole(curve)) =
            track.translation.as_mut().filter(|_| track.node == node)
        {
            curve.values.iter_mut().for_each(|v| *v += by);
        }
    }
}

const ARMS: [&str; 4] = ["forearm.R", "forearm.L", "hand.R", "hand.L"];
const LEGS: [&str; 4] = ["shin.R", "shin.L", "foot.R", "foot.L"];

type Change = fn(&mut Model);

/// Who has lost something, or is built like nobody else.
const BODIES: [(&str, Change); 9] = [
    ("everything", |_| {}),
    ("short forearms", |m| stretch(m, &["hand.R", "hand.L"], 0.1)),
    ("no left hand", |m| stretch(m, &["hand.L"], 0.0)),
    ("no left forearm", |m| stretch(m, &["forearm.L", "hand.L"], 0.0)),
    ("no left shin", |m| stretch(m, &["foot.L", "toe.L"], 0.0)),
    ("no left leg", |m| stretch(m, &["shin.L", "foot.L", "toe.L"], 0.0)),
    ("long arms", |m| stretch(m, &ARMS, 1.8)),
    ("short legs", |m| {
        stretch(m, &LEGS, 0.6);
        raise(m, "pelvis", -0.33);
    }),
    ("long legs", |m| {
        stretch(m, &LEGS, 1.5);
        raise(m, "pelvis", 0.41);
    }),
];

#[test]
fn bodies_that_lack_something_walk_and_fall_like_others() {
    let (whole, about) = open(Path::new(MAN));
    let c = |x: f32, y: f32| Vec3::new(x, y, 0.0) * 50.0;
    let ground =
        [c(-1.0, -1.0), c(1.0, -1.0), c(1.0, 1.0), c(-1.0, -1.0), c(1.0, 1.0), c(-1.0, 1.0)];
    let mut bad = vec![];
    for (name, change) in BODIES {
        let mut model = whole.clone();
        change(&mut model);
        let figure = Arc::new(Figure::new(model, about.clone()).unwrap());
        let graph = man_moves(&figure);
        let mut world = World::new();
        world.add_solid(&ground).unwrap();
        let id = world.add(Person::new(figure.clone(), graph, Vec3::ZERO, 0.0));
        world.person_mut(id).unwrap().set("speed", 1.4);
        (0..60).for_each(|_| world.step());
        let begins = world.person(id).unwrap().root.at.y;
        let (mut low, mut high, mut slip) = (f32::MAX, f32::MIN, 0.0f32);
        let mut stood: Vec<Option<Vec3>> = vec![None; figure.legs.len()];
        for _ in 0..180 {
            world.step();
            let person = world.person(id).unwrap();
            let hips = person.bones()[figure.hips].at.z;
            (low, high) = (low.min(hips), high.max(hips));
            for (leg, stood) in stood.iter_mut().enumerate() {
                let ball = person.bones()[figure.legs[leg].ball].at;
                let stands = person.standing(leg).map(|_| ball);
                if let (Some(a), Some(b)) = (*stood, stands) {
                    slip = slip.max(Vec3::new(a.x - b.x, a.y - b.y, 0.0).length());
                }
                *stood = stands;
            }
        }
        let walked = world.person(id).unwrap().root.at.y - begins;
        let told = Told { dx: 0.5, dy: 1.0, push: 8.0, height: 1.0, ..Told::default() };
        world.person_mut(id).unwrap().set("speed", 0.0);
        world.person_mut(id).unwrap().send("struck", told);
        let (mut apart, mut deep, mut rests, mut steps) = (0.0f32, 0.0f32, 0.0f32, 0);
        while world.person(id).unwrap().state() != "get_up" {
            world.step();
            steps += 1;
            assert!(steps < 600, "{name}: does not get up");
            let parts = world.parts(id);
            for (part, at) in parts.iter().filter(|(part, _)| !part.sticks_out) {
                let ends = part.ends.map(|end| part.radius - at.point(end).z);
                deep = deep.max(ends[0].max(ends[1]));
                if let Some(parent) = part.parent.map(|parent| &parts[parent]) {
                    // The joint, as both of its parts see it.
                    let stands = |bone: usize| figure.stands[bone];
                    let joint = (stands(parent.0.bone).inverse() * stands(part.bone)).at;
                    let above = parent.1 * parent.0.offset;
                    apart = apart.max(above.point(joint).distance(at.point(part.offset.at)));
                }
            }
            rests = steps as f32 / 60.0;
        }
        (0..240).for_each(|_| world.step());
        let state = world.person(id).unwrap().state();
        println!(
            "{name:16} {} legs, {} solid parts; walks {walked:.2} m in 3 s, hips from {low:.2} to {high:.2} m, feet slide {:.2} mm; thrown: joints {:.1} cm apart at most, {:.1} cm deep, up after {rests:.1} s, then `{state}`",
            figure.legs.len(),
            figure.physique().parts.len(),
            slip * 1e3,
            apart * 100.0,
            deep * 100.0
        );
        let walks = (walked - 4.2).abs() < 0.2 && high - low < 0.12 && slip < 0.005;
        if !(walks && deep < 0.02 && rests < 6.0 && state == "stand") {
            bad.push(name);
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}
