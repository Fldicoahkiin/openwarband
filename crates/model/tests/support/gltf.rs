//! Compares a GLB file with `tests/reference/gltf.py`.

use super::{difference, open, reference, rows};
use openwarband_model::{Model, Rig, Solved};
use std::path::Path;

pub fn posed(model: &Model, clip: Option<usize>, time: f32) -> Solved {
    let mut pose = model.rest();
    if let Some(clip) = clip {
        model.clips[clip].apply(model, time, &mut pose);
    }
    Rig::new(model).solve(&pose)
}

/// Size of the largest number, to judge differences by. Some files count in centimetres and
/// scale the result.
fn largest(numbers: &[f32]) -> f32 {
    numbers.iter().fold(1.0, |m, n| m.max(n.abs()))
}

/// `unpacked` holds what other decoders made of the compressed parts. Returns how many meshes were
/// compared, and how many there are.
pub fn compare(path: &Path, unpacked: Option<&Path>) -> [usize; 2] {
    let model = open(path);
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    let mut arguments = vec![path.to_str().unwrap()];
    arguments.extend(unpacked.map(|path| path.to_str().unwrap()));
    let answer = reference("gltf.py", &arguments);
    let mut worst = [0.0f32; 3];
    let mut compared = 0;
    for pose in answer.json["poses"].as_array().unwrap() {
        let clip = pose["clip"].as_u64().map(|clip| clip as usize);
        let solved = posed(&model, clip, pose["time"].as_f64().unwrap() as f32);
        let expected = answer.numbers(&pose["nodes"]);
        let error = difference(&rows(&solved.nodes), expected) / largest(expected);
        worst[0] = worst[0].max(error);
    }
    let first = &answer.json["poses"].as_array().unwrap()[1];
    let clip = first["clip"].as_u64().map(|clip| clip as usize);
    let solved = posed(&model, clip, first["time"].as_f64().unwrap() as f32);
    let placements = answer.json["placements"].as_array().unwrap();
    assert_eq!(placements.len(), model.placements.len(), "{name}");
    for (n, expected) in placements.iter().enumerate() {
        if expected.is_null() {
            continue;
        }
        compared += 1;
        let mesh = &model.meshes[model.placements[n].mesh];
        let vertices = model.deform(n, &solved);
        let corners = |values: &[glam::Vec3]| -> Vec<f32> {
            mesh.indices.iter().flat_map(|i| values[*i as usize].to_array()).collect()
        };
        let points = answer.numbers(&expected[0]);
        let error = difference(&corners(&vertices.positions), points) / largest(points);
        worst[1] = worst[1].max(error);
        // Triangles without an area have no normal, and tiny ones lose theirs to rounding.
        let normals = corners(&vertices.normals);
        let dot = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f32>();
        let wrong = normals
            .as_chunks::<3>()
            .0
            .iter()
            .zip(answer.numbers(&expected[1]).as_chunks::<3>().0)
            .filter(|(a, b)| dot(*b, *b) > 0.5 && dot(*a, *b) < 0.9999)
            .count();
        worst[2] = worst[2].max(wrong as f32 / (normals.len() / 3) as f32);
    }
    println!(
        "{name}: {} nodes, {} poses, error {:.1e}; {compared} of {} meshes, error {:.1e}, other normals {:.3}%",
        model.nodes.len(),
        answer.json["poses"].as_array().unwrap().len(),
        worst[0],
        placements.len(),
        worst[1],
        worst[2] * 100.0,
    );
    assert!(worst[0] < 2e-5 && worst[1] < 2e-5 && worst[2] < 1e-3, "{name}: {worst:?}");
    [compared, placements.len()]
}
