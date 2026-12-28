//! BVH and SMD. Other programs write the files, or work out what is in them.

mod support;

use glam::{Affine3A, Quat, Vec3};
use std::{fs, path::Path};
use support::{Scratch, difference, folder, gltf::posed, open, reference, rows, run};
use wse3_model::{Assume, Folder, Model, Readers, Source, Space};

/// Reads a file whose unit is known.
fn open_with(path: &Path, assume: Assume) -> Model {
    let bytes = fs::read(path).unwrap();
    let files = Folder(path.parent().unwrap().to_owned());
    let name = path.file_name().unwrap().to_string_lossy();
    let mut source = Source::new(&name, &bytes, &files);
    source.assume = assume;
    Readers::default().read(&source).unwrap()
}

#[test]
#[ignore = "needs WSE3_BVH and Python with numpy"]
fn joints_of_a_recorded_motion_are_where_the_file_puts_them() {
    for path in support::files(&folder("WSE3_BVH"), &["bvh"]) {
        let unit = 0.01;
        let model = open_with(&path, Assume { unit: Some(unit), ..Assume::default() });
        let answer = reference("bvh.py", &[path.to_str().unwrap()]);
        let names: Vec<&str> = model.nodes.iter().map(|node| node.name.as_str()).collect();
        assert_eq!(answer.json["names"], serde_json::json!(names));
        let space = Space::GLTF.with_scale(unit);
        let mut worst = 0.0f32;
        for (frame, there) in answer.all().chunks_exact(names.len() * 12).enumerate() {
            let time = frame as f32 * answer.json["step"].as_f64().unwrap() as f32;
            let solved = posed(&model, Some(0), time);
            let theirs: Vec<Affine3A> =
                there.chunks_exact(12).map(|m| space.affine(matrix(m))).collect();
            worst = worst.max(difference(&rows(&solved.nodes), &rows(&theirs)));
        }
        println!(
            "{}: {} joints, {} frames, error {worst:.1e}",
            path.file_name().unwrap().to_string_lossy(),
            names.len(),
            answer.json["frames"]
        );
        assert!(worst < 2e-5);
    }
}

fn matrix(rows: &[f32]) -> Affine3A {
    let at = |row: usize, column: usize| rows[row * 4 + column];
    let column = |n: usize| Vec3::new(at(0, n), at(1, n), at(2, n));
    Affine3A::from_cols(column(0).into(), column(1).into(), column(2).into(), column(3).into())
}

/// A Python script writes the same figure as SMD and as BVH. Nobody tells the readers the unit.
#[test]
#[ignore = "needs WSE3_MODELS and Python with numpy"]
fn a_figure_is_the_same_as_glb_smd_and_bvh() {
    const FRAMES: usize = 20;
    for name in ["CesiumMan.glb", "Soldier.glb", "Michelle.glb"] {
        let scratch = Scratch::new("figure");
        let path = support::model(name);
        run("convert.py", &[path.to_str().unwrap(), scratch.text(), &FRAMES.to_string()]);
        let glb = open(&path);
        let smd = open(&scratch.0.join("model.smd"));
        let motion = open(&scratch.0.join("motion.smd"));
        let bvh = open(&scratch.0.join("motion.bvh"));
        let (clip, binding) = motion.clips[0].bind(&motion, &smd);
        assert!(binding.losses.is_empty());
        assert_eq!((clip.tracks.len(), clip.end), (smd.nodes.len(), (FRAMES - 1) as f32 / 30.0));

        let joints: Vec<[usize; 3]> = smd
            .nodes
            .iter()
            .enumerate()
            .map(|(n, node)| [glb.node(&node.name).unwrap(), n, bvh.node(&node.name).unwrap()])
            .collect();
        let rest = wse3_model::Rig::new(&smd).solve(&smd.rest());
        let mut worst = [0.0f32; 4];
        for frame in 0..FRAMES {
            let time = frame as f32 / 30.0;
            let there = posed(&glb, Some(0), time);
            let mut pose = smd.rest();
            clip.apply(&smd, time, &mut pose);
            let here = wse3_model::Rig::new(&smd).solve(&pose);
            let too = posed(&bvh, Some(0), time);
            let turn = |m: &Affine3A| -> Quat { m.to_scale_rotation_translation().1 };
            for [a, b, c] in &joints {
                let place = there.nodes[*a].translation;
                worst[0] = worst[0].max(place.distance(here.nodes[*b].translation));
                worst[1] = worst[1].max(place.distance(too.nodes[*c].translation));
                // Joints of BVH are not turned at rest.
                let after_rest = turn(&too.nodes[*c]) * turn(&rest.nodes[*b]);
                worst[2] = worst[2].max(turn(&here.nodes[*b]).angle_between(after_rest));
            }
            let corners = |model: &Model, solved| -> Vec<f32> {
                (0..model.placements.len())
                    .flat_map(|n| {
                        let shown = model.deform(n, solved);
                        let mesh = &model.meshes[model.placements[n].mesh];
                        let of = |i: &u32| {
                            let i = *i as usize;
                            let [u, v] = mesh.uvs.first().map_or([0.0; 2], |uvs| uvs[i]);
                            let (p, n) = (shown.positions[i], shown.normals[i] * 1e-2);
                            [p.x, p.y, p.z, n.x, n.y, n.z, u * 1e-2, v * 1e-2]
                        };
                        mesh.indices.iter().flat_map(of).collect::<Vec<_>>()
                    })
                    .collect()
            };
            worst[3] = worst[3].max(difference(&corners(&glb, &there), &corners(&smd, &here)));
        }
        println!(
            "{name}: {} joints, {} triangles; places {:.1e} m as SMD and {:.1e} m as BVH, turns {:.1e}, corners {:.1e}",
            joints.len(),
            smd.meshes[0].indices.len() / 3,
            worst[0],
            worst[1],
            worst[2],
            worst[3],
        );
        for model in [&smd, &motion, &bvh] {
            model.losses.iter().for_each(|loss| println!("    {loss}"));
        }
        assert!(worst[0] < 2e-5 && worst[1] < 2e-5 && worst[2] < 2e-3 && worst[3] < 2e-5);
    }
}
