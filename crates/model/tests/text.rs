//! BVH, SMD and OBJ. Other programs write the files, or work out what is in them.

mod support;

use glam::{Affine3A, Quat, Vec3};
use openwarband_model::{
    AlphaMode, Assume, Finish, Folder, LossKind, Model, Readers, Room, Source, Space,
};
use std::{fs, path::Path};
use support::{Scratch, difference, folder, gltf::posed, open, reference, rows, run};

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
#[ignore = "needs OPENWARBAND_BVH and Python with numpy"]
fn joints_of_a_recorded_motion_are_where_the_file_puts_them() {
    for path in support::files(&folder("OPENWARBAND_BVH"), &["bvh"]) {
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
                there.as_chunks::<12>().0.iter().map(|m| space.affine(matrix(m))).collect();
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

fn matrix(rows: &[f32; 12]) -> Affine3A {
    let at = |row: usize, column: usize| rows[row * 4 + column];
    let column = |n: usize| Vec3::new(at(0, n), at(1, n), at(2, n));
    Affine3A::from_cols(column(0).into(), column(1).into(), column(2).into(), column(3).into())
}

/// A Python script writes the same figure as SMD and as BVH. Nobody tells the readers the unit.
#[test]
#[ignore = "needs OPENWARBAND_MODELS and Python with numpy"]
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
        let rest = openwarband_model::Rig::new(&smd).solve(&smd.rest());
        let mut worst = [0.0f32; 4];
        for frame in 0..FRAMES {
            let time = frame as f32 / 30.0;
            let there = posed(&glb, Some(0), time);
            let mut pose = smd.rest();
            clip.apply(&smd, time, &mut pose);
            let here = openwarband_model::Rig::new(&smd).solve(&pose);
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

/// trimesh writes a model as OBJ, and tobj reads it as well.
#[test]
#[ignore = "needs OPENWARBAND_MODELS and Python with trimesh"]
fn a_thing_is_the_same_as_glb_and_obj() {
    for name in ["steampunk_camera.glb", "car.glb", "PrimaryIonDrive.glb"] {
        let scratch = Scratch::new("thing");
        let path = support::model(name);
        run("obj.py", &[path.to_str().unwrap(), scratch.text()]);
        let glb = open(&path);
        let file = scratch.0.join("model.obj");
        let obj = open(&file);
        let sorted = |mut rows: Vec<[f32; 8]>| {
            rows.sort_by(|a, b| a[0].total_cmp(&b[0]));
            rows
        };
        let all = |model: &Model| {
            let solved = posed(model, None, 0.0);
            sorted(
                (0..model.placements.len())
                    .flat_map(|n| support::vertices(model, n, &solved))
                    .collect(),
            )
        };
        let ours = all(&obj);
        let options =
            tobj::LoadOptions { triangulate: true, single_index: true, ..Default::default() };
        let (meshes, materials) = tobj::load_obj(&file, &options).unwrap();
        let theirs = sorted(
            meshes
                .iter()
                .flat_map(|model| {
                    let mesh = &model.mesh;
                    (0..mesh.positions.len() / 3).map(|v| {
                        let [x, y, z] = [0, 1, 2].map(|n| mesh.positions[v * 3 + n]);
                        let [i, j, k] = [0, 1, 2].map(|n| mesh.normals[v * 3 + n]);
                        // Some have no length, and Y is up.
                        let n = Vec3::new(i, j, k).normalize_or(Vec3::Y);
                        let uv = mesh.texcoords.get(v * 2..v * 2 + 2).unwrap_or(&[0.0, 0.0]);
                        [-x, z, y, -n.x, n.z, n.y, uv[0], 1.0 - uv[1]]
                    })
                })
                .collect(),
        );
        let triangles = |model: &Model| -> usize {
            model.placements.iter().map(|p| model.meshes[p.mesh].indices.len() / 3).sum()
        };
        // trimesh works out other normals.
        let plain = |rows: &[[f32; 8]]| -> Vec<[f32; 8]> {
            rows.iter().map(|r| [r[0], r[1], r[2], 0.0, 0.0, 0.0, r[6], r[7]]).collect()
        };
        let apart = [
            support::missing(&ours, &theirs),
            support::missing(&theirs, &ours),
            support::missing(&plain(&ours), &plain(&all(&glb))),
        ];
        println!(
            "{name}: {} triangles, {} vertices, {} materials and {} images; {apart:?} vertices differ",
            triangles(&obj),
            ours.len(),
            obj.materials.len(),
            obj.images.len()
        );
        obj.losses.iter().for_each(|loss| println!("    {loss}"));
        assert_eq!(triangles(&obj), triangles(&glb));
        assert_eq!(triangles(&obj), meshes.iter().map(|m| m.mesh.indices.len() / 3).sum::<usize>());
        assert_eq!(obj.materials.len(), materials.unwrap().len());
        for image in &obj.images {
            image
                .decode(false, &Room::default())
                .unwrap_or_else(|error| panic!("{}: {error}", image.name));
        }
        assert!(apart.iter().all(|apart| *apart * 500 < ours.len()));
    }
}

#[test]
fn materials_of_an_obj_file_come_from_the_files_beside_it() {
    struct Beside;
    impl openwarband_model::Files for Beside {
        fn read(&self, path: &str, _: u64) -> std::io::Result<Vec<u8>> {
            match path {
                "a.mtl" => Ok(b"newmtl image\nKd 0.8 0.8 0.8\nmap_Kd a.png\n\
                    newmtl red\nKd 1 0 0\nnewmtl half\nKd 1 1 1\nd 0.5\n"
                    .to_vec()),
                "a.png" => Ok(b"an image".to_vec()),
                _ => Err(std::io::ErrorKind::NotFound.into()),
            }
        }
    }
    let file = "mtllib a.mtl b.mtl b.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\n\
        usemtl image\nf 1 2 3\nusemtl red\nf 1 2 3\nusemtl half\nf 1 2 3\n";
    let source = Source::new("a.obj", file.as_bytes(), &Beside);
    let model = Readers::default().read(&source).unwrap();
    let material = |name: &str| model.materials.iter().find(|m| m.name == name).unwrap();
    let (image, red, half) = (material("image"), material("red"), material("half"));
    // A texture takes the place of the colour.
    assert_eq!([image.color.to_array(), red.color.to_array()], [[1.0; 4], [1.0, 0.0, 0.0, 1.0]]);
    assert!(image.texture.is_some() && red.texture.is_none() && model.images.len() == 1);
    assert_eq!((half.alpha, half.color.w), (AlphaMode::Blend, 0.5));
    let missing: Vec<_> = model.losses.iter().filter(|l| l.kind == LossKind::Missing).collect();
    assert_eq!(missing.len(), 1);
    assert_eq!(
        (missing[0].what.as_str(), missing[0].count),
        ("the materials `b.mtl` (entity not found)", 1)
    );
}

#[test]
fn roughness_and_metal_of_an_obj_file_become_one_image() {
    /// Four points across, or two, with their greys.
    fn grey(points: &[u8]) -> Vec<u8> {
        let image = image::GrayImage::from_raw(points.len() as u32, 1, points.to_vec()).unwrap();
        let mut out = std::io::Cursor::new(vec![]);
        image.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }
    struct Beside;
    impl openwarband_model::Files for Beside {
        fn read(&self, path: &str, _: u64) -> std::io::Result<Vec<u8>> {
            match path {
                "a.mtl" => Ok(b"newmtl both\nPr 0.3\nmap_Pr r.png\nmap_Pm m.png\n\
                    newmtl rough\nPm 0.25\nmap_Pr r.png\n"
                    .to_vec()),
                "r.png" => Ok(grey(&[10, 20, 30, 40])),
                "m.png" => Ok(grey(&[200, 100])),
                _ => Err(std::io::ErrorKind::NotFound.into()),
            }
        }
    }
    let file = "mtllib a.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\n\
        usemtl both\nf 1 2 3\nusemtl rough\nf 1 2 3\n";
    let source = Source::new("a.obj", file.as_bytes(), &Beside);
    let model = Readers::default().read(&source).unwrap();
    let look = |name: &str| {
        let material = model.materials.iter().find(|m| m.name == name).unwrap();
        let Finish::Metal { metallic, roughness, texture: Some(texture), .. } = material.finish
        else {
            panic!("{material:?}");
        };
        let image = &model.images[model.textures[texture.texture].image];
        let pixels = image.decode(false, &Room::default()).unwrap();
        assert_eq!(pixels.size, [4, 1]);
        let greens_and_blues: Vec<[u8; 2]> =
            pixels.levels[0].as_chunks::<4>().0.iter().map(|p| [p[1], p[2]]).collect();
        ([metallic, roughness], greens_and_blues)
    };
    // An image takes the place of its number.
    assert_eq!(look("both"), ([1.0, 1.0], vec![[10, 200], [20, 200], [30, 100], [40, 100]]));
    assert_eq!(look("rough"), ([0.25, 1.0], vec![[10, 255], [20, 255], [30, 255], [40, 255]]));
}
