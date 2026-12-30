//! GLB files against a reader written in Python from the specification.

mod support;

use glam::Vec4;
use support::{files, folder, gltf::compare, model, open};

#[test]
#[ignore = "needs OPENWARBAND_MODELS and Python with numpy"]
fn nodes_and_vertices_are_where_the_specification_puts_them() {
    let files = files(&folder("OPENWARBAND_MODELS"), &["glb"]);
    assert!(!files.is_empty());
    for path in files {
        compare(&path, None);
    }
}

/// Tangents that other programs have written into files, next to ours for the same corners. Unity wrote the
/// first with MikkTSpace. Maya wrote the second in a way of its own, and half of it is mirrored.
#[test]
#[ignore = "needs OPENWARBAND_MODELS"]
fn tangents_are_those_that_other_programs_write() {
    for (name, least) in [("alien.glb", 0.999), ("octopus_customRig.glb", 0.95)] {
        let (mut all, mut near, mut same_hand) = (0, 0, 0);
        for mesh in &open(&model(name)).meshes {
            let mut ours = mesh.clone();
            ours.tangents.clear();
            ours.make_tangents(0, u64::MAX);
            for (a, b) in mesh.indices.iter().zip(&ours.indices) {
                let theirs = Vec4::from(mesh.tangents[*a as usize]);
                let ours = Vec4::from(ours.tangents[*b as usize]);
                let along = theirs.truncate().normalize_or_zero().dot(ours.truncate());
                all += 1;
                near += usize::from(along > 0.99);
                same_hand += usize::from(theirs.w == ours.w);
            }
        }
        let share = |count: usize| count as f32 / all as f32;
        println!("{name}: {all} corners, {} near, {} same hand", share(near), share(same_hand));
        assert!(share(near) > least && same_hand == all, "{name}");
    }
}
