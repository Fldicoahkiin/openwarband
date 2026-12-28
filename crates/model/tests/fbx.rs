//! FBX files against a reader written in Python from descriptions of the format, and against the
//! same model in another format.

mod support;

use support::{difference, files, folder, gltf::posed, open, reference, rows};
use wse3_model::{Model, Rig};

/// Position, normal and texture coordinates of each vertex.
fn vertices(model: &Model, placement: usize, solved: &wse3_model::Solved) -> Vec<[f32; 8]> {
    let mesh = &model.meshes[model.placements[placement].mesh];
    let out = model.deform(placement, solved);
    (0..mesh.positions.len())
        .map(|v| {
            let ([x, y, z], [i, j, k]) = (out.positions[v].to_array(), out.normals[v].to_array());
            let [s, t] = out.uvs[0][v];
            [x, y, z, i, j, k, s, t]
        })
        .collect()
}

/// How many rows of a list are not in the other, which is sorted by its first number.
fn missing(rows: &[[f32; 8]], sorted: &[[f32; 8]]) -> usize {
    let near = |a: &[f32; 8], b: &[f32; 8]| {
        a.iter()
            .zip(b)
            .zip([1e-5, 1e-5, 1e-5, 2e-3, 2e-3, 2e-3, 1e-5, 1e-5])
            .all(|((a, b), by)| (a - b).abs() < by)
    };
    rows.iter()
        .filter(|row| {
            let from = sorted.partition_point(|other| other[0] < row[0] - 1e-5);
            !sorted[from..]
                .iter()
                .take_while(|other| other[0] < row[0] + 1e-5)
                .any(|o| near(row, o))
        })
        .count()
}

#[test]
#[ignore = "needs WSE3_MODELS and Python with numpy"]
fn nodes_and_vertices_are_where_the_file_puts_them() {
    let files = files(&folder("WSE3_MODELS"), &["fbx"]);
    assert!(!files.is_empty());
    for path in files {
        let model = open(&path);
        let name = path.file_name().unwrap().to_string_lossy();
        let answer = reference("fbx.py", &[path.to_str().unwrap()]);
        let names: Vec<&str> =
            answer.json["names"].as_array().unwrap().iter().map(|n| n.as_str().unwrap()).collect();
        // The order in the file is not that of the scene.
        let order: Vec<usize> = names
            .iter()
            .map(|name| model.node(name).unwrap_or_else(|| panic!("no node `{name}`")))
            .collect();
        assert_eq!(model.nodes.len(), names.len());
        for (clip, other) in model.clips.iter().zip(answer.json["clips"].as_array().unwrap()) {
            assert_eq!(clip.name, other[0].as_str().unwrap());
            let there = [1, 2].map(|n| other[n].as_f64().unwrap() as f32);
            assert_eq!([clip.start, clip.end], there);
        }
        let mut worst = 0.0f32;
        let poses = answer.json["poses"].as_array().unwrap();
        for pose in poses {
            let clip = model.clips.iter().position(|c| c.name == pose["clip"].as_str().unwrap());
            let solved = posed(&model, Some(clip.unwrap()), pose["time"].as_f64().unwrap() as f32);
            let ours: Vec<_> = order.iter().map(|n| solved.nodes[*n]).collect();
            worst = worst.max(difference(&rows(&ours), answer.numbers(&pose["nodes"])));
        }
        println!("{name}: {} nodes, {} poses, error {worst:.1e}", names.len(), poses.len());
        for loss in model.losses.iter() {
            println!("    {loss}");
        }
        assert!(worst < 2e-5);

        let last = model.clips.len() - 1;
        let pose = &poses[last * 5 + 1];
        let solved = posed(&model, Some(last), pose["time"].as_f64().unwrap() as f32);
        for mesh in answer.json["meshes"].as_array().unwrap() {
            let label = mesh[0].as_str().unwrap();
            let placement = model
                .placements
                .iter()
                .position(|p| {
                    model.meshes[p.mesh].name == label || model.nodes[p.node.unwrap()].name == label
                })
                .unwrap_or_else(|| panic!("no mesh `{label}`"));
            let ours = &model.meshes[model.placements[placement].mesh];
            assert_eq!(ours.indices.len() as u64 / 3, mesh[1].as_u64().unwrap(), "{label}");
            let sort = |mut rows: Vec<[f32; 8]>| {
                rows.sort_by(|a, b| a[0].total_cmp(&b[0]));
                rows
            };
            let ours = sort(vertices(&model, placement, &solved));
            let (theirs, _) = answer.numbers(&mesh[2]).as_chunks::<8>();
            let theirs = sort(theirs.to_vec());
            let apart = [missing(&ours, &theirs), missing(&theirs, &ours)];
            println!(
                "    {label}: {} vertices of {}, {apart:?} not in the other",
                ours.len(),
                theirs.len()
            );
            assert!(apart[0] + apart[1] < ours.len() / 500, "{label}");
        }
    }
}

#[test]
#[ignore = "needs WSE3_MODELS and Python"]
fn a_file_with_only_a_motion_moves_the_model_it_was_made_for() {
    let path = folder("WSE3_MODELS").join("mixamo.fbx");
    let model = open(&path);
    let file = std::env::temp_dir().join(format!("wse3-motion-{}.fbx", std::process::id()));
    support::run("fbx_motion.py", &[path.to_str().unwrap(), file.to_str().unwrap()]);
    let motion = open(&file);
    println!("{} of {} bytes", file.metadata().unwrap().len(), path.metadata().unwrap().len());
    std::fs::remove_file(&file).unwrap();
    assert!(motion.meshes.is_empty() && motion.materials.is_empty() && motion.nodes.len() == 65);

    let last = motion.clips.len() - 1;
    let (clip, binding) = motion.clips[last].bind(&motion, &model);
    assert!(binding.losses.is_empty());
    let mut with_own = model.rest();
    let mut with_other = model.rest();
    for part in [0.0, 0.3, 0.61, 1.0] {
        let time = clip.end * part;
        model.clips[last].apply(&model, time, &mut with_own);
        clip.apply(&model, time, &mut with_other);
        assert_eq!(with_own, with_other);
    }
}

/// mmd-anim writes a PMX model with its motion as FBX. IK is off, so that the motion is the same.
#[test]
#[ignore = "needs WSE3_MMD"]
fn an_mmd_model_is_the_same_as_fbx() {
    use mmd_anim::format::{
        build_mmd_registered_pair_clip, fbx, import_pmx_runtime, import_vmd_motion, parse_pmx_model,
    };
    use wse3_model::{NoFiles, Readers, Source};
    let mmd = folder("WSE3_MMD");
    let path = files(&mmd, &["pmx"])
        .into_iter()
        .find(|p| p.parent().unwrap().join("Textures").is_dir())
        .unwrap();
    let pmx = std::fs::read(&path).unwrap();
    let motion = files(&mmd, &["vmd"])
        .into_iter()
        .find(|p| p.metadata().unwrap().len() < 1_000_000)
        .unwrap();
    let vmd = support::without_ik(&std::fs::read(motion).unwrap());
    let theirs = import_pmx_runtime(&pmx).unwrap();
    let clip = build_mmd_registered_pair_clip(
        &theirs.model,
        &import_vmd_motion(&vmd).unwrap(),
        &theirs.bone_name_to_index,
        &theirs.morph_name_to_index,
        &theirs.ik_solver_bone_name_to_index,
        theirs.model.ik_count(),
    )
    .unwrap();
    let options = fbx::FbxExportOptions::default();
    let parsed = parse_pmx_model(&pmx).unwrap();
    let bytes = fbx::export_pmx_fbx_binary_with_runtime_bake(
        &parsed,
        theirs.model.into(),
        &clip,
        90,
        &options,
    )
    .unwrap();

    let readers = Readers::default();
    let as_fbx = readers.read(&Source::new("model.fbx", &bytes, &NoFiles)).unwrap();
    let as_pmx = open(&path);
    let motion = readers.read(&Source::new("motion.vmd", &vmd, &NoFiles)).unwrap();
    let (clip, _) = motion.clips[0].bind(&motion, &as_pmx);
    // It adds a node for the model, turns names into Latin letters, and writes MMD's units as if
    // they were centimetres.
    assert_eq!(as_fbx.nodes.len(), as_pmx.nodes.len() + 1);
    let names = fbx::build_bone_name_map(&parsed.skeleton.bones, options.bone_name_policy);
    let same: Vec<usize> = names.iter().map(|name| as_fbx.node(&name.fbx_name).unwrap()).collect();
    let scale = 0.01 / 0.08;
    let mut worst = [0.0f32; 2];
    for frame in [0.0f32, 13.0, 47.0, 90.0] {
        let time = frame / 30.0;
        let mut pose = as_pmx.rest();
        clip.apply(&as_pmx, time, &mut pose);
        let ours = Rig::new(&as_pmx).solve(&pose);
        let theirs = posed(&as_fbx, Some(0), time);
        for (n, bone) in ours.nodes.iter().enumerate() {
            let apart = bone.translation * scale - theirs.nodes[same[n]].translation;
            worst[0] = worst[0].max(apart.length());
        }
        let (ours, theirs) = (as_pmx.deform(0, &ours), as_fbx.deform(0, &theirs));
        // The other program joins no vertices, and this one joins those that are the same.
        let corners = |model: &Model, points: &[glam::Vec3]| -> Vec<glam::Vec3> {
            model.meshes[0].indices.iter().map(|i| points[*i as usize]).collect()
        };
        let (ours, theirs) =
            (corners(&as_pmx, &ours.positions), corners(&as_fbx, &theirs.positions));
        assert_eq!(ours.len(), theirs.len());
        // Triangles start at another corner, so compare their middles.
        for (a, b) in ours.chunks_exact(3).zip(theirs.chunks_exact(3)) {
            let middle = |t: &[glam::Vec3]| (t[0] + t[1] + t[2]) / 3.0;
            worst[1] = worst[1].max((middle(a) * scale - middle(b)).length());
        }
    }
    println!(
        "{} bones, {} triangles, {} morphs, error {:.1e} and {:.1e} m",
        as_pmx.nodes.len(),
        as_pmx.meshes[0].indices.len() / 3,
        as_fbx.morphs.len(),
        worst[0] / scale,
        worst[1] / scale,
    );
    assert!(worst[0] < 2e-5 && worst[1] < 2e-5);
    assert_eq!(as_fbx.materials.len(), as_pmx.materials.len());
    for (ours, theirs) in as_pmx.meshes[0].surfaces.iter().zip(&as_fbx.meshes[0].surfaces) {
        assert_eq!((ours.count, ours.material), (theirs.count, theirs.material));
    }
}

/// A chain of three nodes that use what the format has for turning and scaling: orders of axes,
/// rotations before and after, pivots, and children that do not take over the scale.
fn chain() -> String {
    let node = |id: usize, extra: &str| {
        format!(
            r#"Model: {id}, "Model::n{id}", "Null" {{
            Properties70: {{
                P: "RotationActive", "bool", "", "",1
                P: "Lcl Translation", "Lcl Translation", "", "A",{id},20,-3
                P: "Lcl Rotation", "Lcl Rotation", "", "A",10,-25,{id}
                {extra}
            }}
        }}
        "#
        )
    };
    let order = r#"P: "RotationOrder", "enum", "", "",4
        P: "PreRotation", "Vector3D", "Vector", "",15,30,-45
        P: "PostRotation", "Vector3D", "Vector", "",-5,12,60"#;
    let pivot = r#"P: "RotationPivot", "Vector3D", "Vector", "",3,-7,11
        P: "RotationOffset", "Vector3D", "Vector", "",1,2,3
        P: "Lcl Scaling", "Lcl Scaling", "", "A",2,2,2"#;
    let alone = r#"P: "InheritType", "enum", "", "",2
        P: "ScalingPivot", "Vector3D", "Vector", "",0,5,0"#;
    let mut objects = [node(1, order), node(2, pivot), node(3, alone)].concat();
    let mut links = String::from("C: \"OO\",1,0\nC: \"OO\",2,1\nC: \"OO\",3,2\n");
    objects += r#"AnimationStack: 50, "AnimStack::turn", "" {
            Properties70: { P: "LocalStop", "KTime", "Time", "",92372316000 }
        }
        AnimationLayer: 51, "AnimLayer::base", "" { }
        "#;
    links += "C: \"OO\",51,50\n";
    // Slopes after a key and before the next one. The text form has the bits of these numbers.
    let [out, into] = [12.5f32, -4.25].map(|slope| slope.to_bits() as i32);
    for id in 1..=3 {
        for (kind, name) in [(0, "Lcl Translation"), (1, "Lcl Rotation")] {
            let value = 100 + id * 10 + kind;
            objects += &format!("AnimationCurveNode: {value}, \"AnimCurveNode::v\", \"\" {{ }}\n");
            links += &format!("C: \"OO\",{value},51\nC: \"OP\",{value},{id}, \"{name}\"\n");
            for (axis, letter) in ["X", "Y", "Z"].iter().enumerate() {
                let curve = value * 10 + axis;
                let (from, to) = (axis * 9 + id, 40 * id as i32 - 30 * axis as i32);
                objects += &format!(
                    r#"AnimationCurve: {curve}, "AnimCurve::", "" {{
                    Default: 0
                    KeyVer: 4008
                    KeyTime: *3 {{ a: 0,46186158000,92372316000 }}
                    KeyValueFloat: *3 {{ a: {from},{to},-{from} }}
                    KeyAttrFlags: *1 {{ a: 1032 }}
                    KeyAttrDataFloat: *4 {{ a: {out},{into},0,0 }}
                    KeyAttrRefCount: *1 {{ a: 3 }}
                }}
                "#
                );
                links += &format!("C: \"OP\",{curve},{value}, \"d|{letter}\"\n");
            }
        }
    }
    format!(
        r#"; FBX 7.4.0 project file
FBXHeaderExtension:  {{
    FBXVersion: 7400
}}
GlobalSettings:  {{
    Properties70:  {{
        P: "UpAxis", "int", "Integer", "",2
        P: "UpAxisSign", "int", "Integer", "",1
        P: "FrontAxis", "int", "Integer", "",1
        P: "FrontAxisSign", "int", "Integer", "",-1
        P: "CoordAxis", "int", "Integer", "",0
        P: "CoordAxisSign", "int", "Integer", "",1
        P: "UnitScaleFactor", "double", "Number", "",2.54
    }}
}}
Objects:  {{
{objects}
}}
Connections:  {{
{links}
}}
"#
    )
}

/// ufbx can work out a scene at a time by itself. The reader takes the curves instead.
#[test]
fn turning_and_scaling_come_out_as_ufbx_has_them() {
    use wse3_model::{NoFiles, Readers, Source, Space};
    let file = chain();
    let model =
        Readers::default().read(&Source::new("chain.fbx", file.as_bytes(), &NoFiles)).unwrap();
    let scene = ufbx::load_memory(file.as_bytes(), ufbx::LoadOpts::default()).unwrap();
    // The file's Z is up, its -Y ahead, and its unit an inch.
    let space = Space::new((0, -1.0), (1, -1.0), (2, 1.0), 0.0254).unwrap();
    assert!(
        model.clips[0]
            .tracks
            .iter()
            .any(|track| { matches!(track.rotation, Some(wse3_model::Turn::Angles(_))) })
    );
    for part in 0..=8 {
        // Times at which sampled motions have a key: between them they go in straight lines.
        let time = part as f32 * 0.25;
        let solved = posed(&model, Some(0), time);
        let there = ufbx::evaluate_scene(
            &scene,
            &scene.anim_stacks[0].anim,
            time.into(),
            Default::default(),
        )
        .unwrap();
        for name in ["n1", "n2", "n3"] {
            let m = &there.nodes.iter().find(|n| &*n.element.name == name).unwrap().node_to_world;
            let columns = [
                m.m00, m.m10, m.m20, m.m01, m.m11, m.m21, m.m02, m.m12, m.m22, m.m03, m.m13, m.m23,
            ];
            let theirs = space.affine(glam::Affine3A::from_cols_array(&columns.map(|v| v as f32)));
            let n = model.nodes.iter().position(|n| n.name == name).unwrap();
            // Scale that children do not take over is in a node below.
            let helper = model.nodes.iter().position(|h| h.name == format!("{name} (helper)"));
            let ours = solved.nodes[helper.unwrap_or(n)];
            assert!(ours.abs_diff_eq(theirs, 2e-5), "{name} at {time}: {ours} and {theirs}");
        }
    }
    println!("{:?}", model.nodes.iter().map(|n| &n.name).collect::<Vec<_>>());
    for loss in model.losses.iter() {
        println!("{loss}");
    }
}
