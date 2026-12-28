//! A figure of sticks, for tests that need no files.
#![allow(dead_code, reason = "each test uses some of it")]

use glam::{Quat, Vec3};
use std::sync::Arc;
use wse3_model::{Clip, Curve, CurveShape, Model, Node, Track, Transform, Turn, Vector};
use wse3_motion::{Figure, abouts};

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
/// draws one shin and the other thigh in to nothing.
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
    let clips = [clips, vec![clip("melt", 1.0, melt)]].concat();
    let model = Model { nodes: nodes.into(), clips, ..Model::default() };
    let about = r#"{"animations": [
        {"extras": {"loops": true, "feet": {"right": [[0, 2]], "left": [[0, 2]]}}},
        {"extras": {"loops": true, "feet": {"right": [[0, 1]], "left": [[0, 1]]}}},
        {"extras": {"loops": true, "feet": {"right": [[0, 0.55]], "left": [[0.5, 1], [0, 0.05]]}}},
        {"extras": {"loops": false, "at": [0.2, 0.3]}},
        {"extras": {"loops": false}},
        {"extras": {"loops": false, "feet": {"right": [[0, 1]], "left": [[0, 1]]}}}
    ]}"#;
    Arc::new(Figure::new(model, abouts(about.as_bytes())).unwrap())
}
