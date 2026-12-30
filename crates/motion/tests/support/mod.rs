//! Figures for tests: one of sticks that is made here, and the man of blocks of the examples.
#![allow(dead_code, reason = "each test uses some of it")]

use glam::{Quat, Vec3};
use openwarband_model::{Clip, Curve, CurveShape, Model, Node, Track, Transform, Turn, Vector};
use openwarband_motion::{Figure, Graph, PARAMETERS, World, abouts};
use openwarband_table::{By, Parameters};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

pub const MAN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/figure/man.glb");
pub const MAN_MOVES: &str = include_str!("../../../../examples/figure/man.lua");

/// The models in the folder that `OPENWARBAND_MODELS` names. Whatever else lies there is left alone.
pub fn models() -> Vec<PathBuf> {
    let folder =
        std::env::var_os("OPENWARBAND_MODELS").expect("OPENWARBAND_MODELS names no folder");
    let files = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
    let is_model = |path: &PathBuf| {
        let kind = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        ["glb", "gltf", "fbx"].contains(&&*kind)
    };
    let mut files: Vec<PathBuf> = files.filter(is_model).collect();
    files.sort();
    files
}

/// The man of blocks, and how he moves.
pub fn man() -> (Arc<Figure>, Arc<Graph>) {
    let figure = Arc::new(Figure::open(Path::new(MAN)).unwrap());
    let graph = man_moves(&figure);
    (figure, graph)
}

pub fn man_moves(figure: &Figure) -> Arc<Graph> {
    Arc::new(Graph::read(MAN_MOVES, "man.lua", figure).unwrap_or_else(|p| panic!("{}", p[0])))
}

const BONES: [(&str, &str, [f32; 3]); 15] = [
    ("root", "", [0.0, 0.0, 0.0]),
    ("hips", "root", [0.0, 0.0, 0.95]),
    ("spine", "hips", [0.0, 0.0, 0.2]),
    ("head", "spine", [0.0, 0.0, 0.45]),
    ("arm.R", "spine", [0.2, 0.0, 0.3]),
    ("arm.L", "spine", [-0.2, 0.0, 0.3]),
    // Hardly longer than thick.
    ("hand.R", "arm.R", [0.048, 0.0, 0.0]),
    ("thigh.R", "hips", [0.1, 0.0, 0.0]),
    ("shin.R", "thigh.R", [0.0, 0.02, -0.45]),
    ("foot.R", "shin.R", [0.0, -0.02, -0.42]),
    ("toe.R", "foot.R", [0.0, 0.13, -0.05]),
    ("thigh.L", "hips", [-0.1, 0.0, 0.0]),
    ("shin.L", "thigh.L", [0.0, 0.02, -0.45]),
    ("foot.L", "shin.L", [0.0, -0.02, -0.42]),
    ("toe.L", "foot.L", [0.0, 0.13, -0.05]),
];

/// `stand` and `cower` go on for ever, `walk` goes ahead at 1.4 m/s, and `wave` and `fall` end. `melt`
/// draws one shin and the other thigh in to nothing. `lunge` goes 2 m ahead and nearly back again,
/// and `blink` goes on for ever, but is over in less than a step.
pub fn sticks() -> Arc<Figure> {
    let node = |name: &str| BONES.iter().position(|bone| bone.0 == name).unwrap();
    let nodes = BONES.map(|(name, parent, at)| Node {
        name: name.into(),
        parent: (!parent.is_empty()).then(|| node(parent)),
        rest: Transform { translation: at.into(), ..Transform::IDENTITY },
        ..Node::default()
    });
    let curve = |times: Vec<f32>, values: Vec<Quat>| {
        Some(Turn::Whole(Curve { times, values, shape: CurveShape::Linear }))
    };
    let turn = |bone: &str, angles: [f32; 3], length: f32| Track {
        node: node(bone),
        rotation: curve(
            vec![0.0, length * 0.5, length],
            angles.map(Quat::from_rotation_x).to_vec(),
        ),
        ..Track::default()
    };
    let shift = |bone: &str, to: Vec3, length: f32| Track {
        node: node(bone),
        translation: Some(Vector::Whole(Curve {
            times: vec![0.0, length],
            values: vec![Vec3::from(BONES[node(bone)].2), to],
            shape: CurveShape::Linear,
        })),
        ..Track::default()
    };
    let clip = |name: &str, end: f32, tracks: Vec<Track>| Clip {
        name: name.into(),
        end,
        tracks,
        ..Clip::default()
    };
    let clips = vec![
        clip("stand", 2.0, vec![turn("spine", [0.0, 0.05, 0.0], 2.0)]),
        clip("cower", 1.0, vec![turn("spine", [-0.8, -0.9, -0.8], 1.0)]),
        clip(
            "walk",
            1.0,
            vec![
                shift("root", Vec3::Y * 1.4, 1.0),
                turn("thigh.R", [0.4, -0.4, 0.4], 1.0),
                turn("thigh.L", [-0.4, 0.4, -0.4], 1.0),
            ],
        ),
        clip("wave", 0.6, vec![turn("arm.R", [0.0, 2.5, 0.0], 0.6)]),
        clip("fall", 0.8, vec![turn("hips", [0.0, 0.8, 1.5], 0.8)]),
    ];
    let melt = vec![shift("foot.R", Vec3::NEG_Z * 0.001, 1.0), shift("shin.L", Vec3::ZERO, 1.0)];
    let lunge = Track {
        node: node("root"),
        translation: Some(Vector::Whole(Curve {
            times: vec![0.0, 0.5, 1.0],
            values: [0.0, 2.0, 0.06].map(|y| Vec3::Y * y).to_vec(),
            shape: CurveShape::Linear,
        })),
        ..Track::default()
    };
    let clips = [clips, vec![clip("melt", 1.0, melt), clip("lunge", 1.0, vec![lunge])]].concat();
    let clips = [clips, vec![clip("blink", 0.011, vec![])]].concat();
    let model = Model { nodes: nodes.into(), clips, ..Model::default() };
    let about = r#"{"animations": [
        {"extras": {"loops": true, "feet": {"right": [[0, 2]], "left": [[0, 2]]}}},
        {"extras": {"loops": true, "feet": {"right": [[0, 1]], "left": [[0, 1]]}}},
        {"extras": {"loops": true, "feet": {"right": [[0, 0.55]], "left": [[0.5, 1], [0, 0.05]]}}},
        {"extras": {"loops": false, "at": [0.2, 0.3]}},
        {"extras": {"loops": false}},
        {"extras": {"loops": false, "feet": {"right": [[0, 1]], "left": [[0, 1]]}}},
        {"extras": {"loops": false}},
        {"extras": {"loops": true, "feet": {"right": [[0, 1]], "left": [[0, 1]]}}}
    ]}"#;
    Arc::new(Figure::new(model, abouts(about.as_bytes())).unwrap())
}

/// The same figure with one walk, that goes so many metres ahead with its root in a second. Its feet pass
/// over the ground at 1.07 m/s. `extras` is what the file says about it.
pub fn walks(root: f32, extras: &str) -> Arc<Figure> {
    let node = |name: &str| BONES.iter().position(|bone| bone.0 == name).unwrap();
    let nodes = BONES.map(|(name, parent, at)| Node {
        name: name.into(),
        parent: (!parent.is_empty()).then(|| node(parent)),
        rest: Transform { translation: at.into(), ..Transform::IDENTITY },
        ..Node::default()
    });
    let turn = |bone: &str, late: f32, angle: fn(f32) -> f32| {
        let times: Vec<f32> = (0..=20).map(|n| n as f32 / 20.0).collect();
        let values = times.iter().map(|t| Quat::from_rotation_x(angle((t + late).fract())));
        let values = values.collect();
        let curve = Curve { times, values, shape: CurveShape::Linear };
        Track { node: node(bone), rotation: Some(Turn::Whole(curve)), ..Track::default() }
    };
    // It stands for six tenths of the round, and comes back with a bent knee.
    let thigh = |t: f32| if t < 0.6 { 0.35 - 0.7 * t / 0.6 } else { 1.75 * (t - 0.6) - 0.35 };
    let shin = |t: f32| if t < 0.6 { 0.0 } else { -4.0 * (t - 0.6).min(1.0 - t) };
    let way = Track {
        node: node("root"),
        translation: Some(Vector::Whole(Curve {
            times: vec![0.0, 1.0],
            values: vec![Vec3::ZERO, Vec3::Y * root],
            shape: CurveShape::Linear,
        })),
        ..Track::default()
    };
    let legs = [("thigh.R", 0.0, thigh as fn(f32) -> f32), ("thigh.L", 0.5, thigh)];
    let shins = [("shin.R", 0.0, shin as fn(f32) -> f32), ("shin.L", 0.5, shin)];
    let turns = legs.into_iter().chain(shins).map(|(bone, late, angle)| turn(bone, late, angle));
    let tracks = std::iter::once(way).chain(turns).collect();
    let clip = Clip { name: "walk".into(), end: 1.0, tracks, ..Clip::default() };
    let model = Model { nodes: nodes.into(), clips: vec![clip], ..Model::default() };
    let about = format!("{{\"animations\": [{{\"extras\": {extras}}}]}}");
    Arc::new(Figure::new(model, abouts(about.as_bytes())).unwrap())
}

/// A graph for the figure of sticks.
pub const GOOD: &str = r#"return {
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

/// What is changed in it, and what the message has to say.
pub const MISTAKES: &[(&str, &str, &str)] = &[
    (
        "at = \"file\"",
        "at = \"file\", with = { \"arm.L\", \"amr.R\" }",
        "the model has no bone `amr.R`\n    Did you mean `arm.R`?",
    ),
    ("at = \"file\"", "with = \"arm.R\"", "`with` does nothing without `at`"),
    (
        "\tgo = {",
        "\tturns = \"fast\", go = {",
        "test.lua:13: `turns` is the text \"fast\", not a number",
    ),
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
    ("{ 1, \"cower\" }", "{ -1, \"cower\" }", "test.lua:8: the points of `play` are out of order"),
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
    (
        "\tgo = {",
        "\tadds = { jolt = { bend = { hed = 0.2 } } },\n\tgo = { { from = \"any\", add = \"jolt\", on = \"x\" },",
        "test.lua:13: the model has no bone `hed`\n    Did you mean `head`?",
    ),
    (
        "\tgo = {",
        "\tadds = { jolt = { bend = { [\"thigh.L\"] = 0.2 } } },\n\tgo = { { from = \"any\", add = \"jolt\", on = \"x\" },",
        "test.lua:13: `thigh.L` cannot be moved by an addition",
    ),
    (
        "\tgo = {",
        "\tadds = { jolt = { over = 0.2 } },\n\tgo = { { from = \"any\", add = \"jolt\", on = \"x\" },",
        "test.lua:13: `jolt` needs either `bend` or `play`",
    ),
    (
        "\tgo = {",
        "\tadds = { jolt = { bend = { head = 0.2 } } },\n\tgo = { { from = \"any\", add = \"jot\", on = \"x\" },",
        "test.lua:14: `adds` has no `jot`\n    Did you mean `jolt`?",
    ),
    (
        "\tgo = {",
        "\tadds = { jolt = { bend = { head = 0.2 } } },\n\tgo = {",
        "test.lua:13: no rule begins `jolt`",
    ),
    (
        "\tgo = {",
        "\tadds = { jolt = { bend = { head = 0.2 } } },\n\tgo = { { from = \"any\", add = \"jolt\", on = \"x\", keep = 1 },",
        "test.lua:14: `keep` does nothing without `to`",
    ),
    (
        "{ from = \"walk\", to = \"stand\",",
        "{ from = \"walk\", to = \"stand\", layers = \"stay\",",
        "test.lua:15: this rule stops no layers",
    ),
    ("over = 0.06 },", "layers = \"go\" },", "test.lua:17: `layers` can only be \"stay\" here"),
    ("start = 0 },", "start = 9 },", "test.lua:3: `speed` goes from 0 to 3 and starts at 9"),
    ("\tlayers = {", "\tlayers = { {", ""),
];

/// Lets people have all of their speed from the first step on, and uphill as well.
pub fn at_once(world: &mut World) {
    let mut parameters = Parameters::of(&PARAMETERS);
    for name in ["walk.first", "walk.climbs"] {
        parameters.set(By::Player, name, 1.0).unwrap();
    }
    world.follow(&parameters);
}
