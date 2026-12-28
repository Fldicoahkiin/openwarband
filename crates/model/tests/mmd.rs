//! PMX and VMD files against mmd-anim, another implementation, and IK chains against numbers that
//! were measured in MikuMikuDance itself.

mod support;

use glam::{Affine3A, Quat, Vec3};
use mmd_anim::{
    format::{
        build_mmd_registered_pair_clip, import_pmx_runtime, import_vmd_motion, parse_pmx_model,
        parse_vmd_animation, pmx::PmxParsedModel, sample_vmd_camera_frames,
    },
    runtime::RuntimeInstance,
};
use std::{path::PathBuf, sync::Arc};
use support::{difference, files, folder, open};
use wse3_model::{
    BodyMode, BodyShape, Constraint, Finish, Ik, IkLink, ImageData, JointKind, Model, MorphEffect,
    Node, Ramp, Readers, Rig, Solved, Source, Space, SphereMode, Transform,
};

const SPACE: Space = Space::MMD;

/// Models with their textures beside them.
fn models() -> Vec<PathBuf> {
    let mut models = files(&folder("WSE3_MMD"), &["pmx"]);
    models.retain(|path| {
        let beside = path.parent().unwrap();
        ["tex", "Textures"].iter().any(|name| beside.join(name).is_dir())
    });
    assert!(!models.is_empty());
    models
}

fn name(path: &std::path::Path) -> String {
    path.file_stem().unwrap().to_string_lossy().into_owned()
}

/// From the engine back to the numbers of the file.
fn back(v: Vec3) -> [f32; 3] {
    SPACE.inverse().point(v).into()
}

#[track_caller]
fn close(a: impl AsRef<[f32]>, b: impl AsRef<[f32]>, limit: f32) {
    let error = difference(a.as_ref(), b.as_ref());
    assert!(
        error <= limit,
        "{error} apart: {:.9?}",
        a.as_ref().iter().zip(b.as_ref()).take(4).collect::<Vec<_>>()
    );
}

#[test]
#[ignore = "needs WSE3_MMD"]
fn models_hold_what_another_reader_finds() {
    for path in models() {
        let expected = parse_pmx_model(&std::fs::read(&path).unwrap()).unwrap();
        let model = open(&path);
        compare_models(&model, &expected);
        let found = model.images.iter().filter(|i| matches!(i.data, ImageData::Encoded(_))).count();
        println!(
            "{}: {} vertices, {} bones, {} morphs, {} bodies, {} joints, {found} of {} images",
            name(&path),
            model.meshes[0].positions.len(),
            model.nodes.len(),
            model.morphs.len(),
            model.bodies.len(),
            model.joints.len(),
            model.images.len(),
        );
        for loss in model.losses.iter() {
            println!("    {loss}");
        }
    }
}

fn compare_models(model: &Model, expected: &PmxParsedModel) {
    let mesh = &model.meshes[0];
    let geometry = &expected.geometry;
    let inverse = SPACE.inverse();
    let flat = |values: &[[f32; 3]], turn: &dyn Fn(Vec3) -> Vec3| -> Vec<f32> {
        values.iter().flat_map(|v| turn(Vec3::from(*v)).to_array()).collect()
    };
    close(flat(&mesh.positions, &|v| inverse.point(v)), &geometry.positions, 2e-5);
    close(flat(&mesh.normals, &|v| inverse.direction(v)), &geometry.normals, 0.0);
    close(mesh.uvs[0].as_flattened(), &geometry.uvs, 0.0);
    close(&mesh.outline, &geometry.edge_scale, 0.0);
    // Mirrored axes turn the triangles round.
    let indices: Vec<u32> = mesh.indices.chunks_exact(3).flat_map(|t| [t[0], t[2], t[1]]).collect();
    assert_eq!(indices, geometry.indices);
    for vertex in 0..mesh.positions.len() {
        let slots = vertex * 4..vertex * 4 + 4;
        let total: f32 = geometry.skin_weights[slots.clone()].iter().sum();
        for (joint, weight) in mesh.influences.of(vertex) {
            let there: f32 = slots
                .clone()
                .filter(|n| geometry.skin_indices[*n] == u32::from(joint))
                .map(|n| geometry.skin_weights[n])
                .sum();
            assert!((weight - there / total).abs() < 1e-5, "vertex {vertex}: {weight}, {there}");
        }
    }
    for (n, sphere) in mesh.spheres.iter().enumerate() {
        let at = sphere.vertex as usize * 3;
        assert_eq!(geometry.sdef.enabled[sphere.vertex as usize], 1.0, "sphere {n}");
        close(back(sphere.center), &geometry.sdef.c[at..at + 3], 2e-5);
        close(back(sphere.ends[0]), &geometry.sdef.r0[at..at + 3], 2e-5);
        close(back(sphere.ends[1]), &geometry.sdef.r1[at..at + 3], 2e-5);
    }
    let count = |flags: &[f32]| flags.iter().filter(|flag| **flag > 0.5).count();
    assert_eq!(mesh.spheres.len(), count(&geometry.sdef.enabled));
    assert_eq!(mesh.dual.len(), count(&geometry.qdef.enabled));
    for (extra, other) in mesh.extras.iter().zip(&geometry.additional_uvs) {
        close(extra.as_flattened(), other, 0.0);
    }

    assert_eq!(model.materials.len(), expected.materials.len());
    let path = |texture: usize| model.images[model.textures[texture].image].name.clone();
    // The file has sRGB values.
    let encode =
        |c: f32| if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    for ((material, surface), other) in
        model.materials.iter().zip(&mesh.surfaces).zip(&expected.materials)
    {
        let toon = material.toon.as_ref().unwrap();
        assert_eq!(material.name, other.name);
        assert_eq!(surface.count as i32, other.face_count * 3);
        assert_eq!(material.texture.map_or(String::new(), |t| path(t.texture)), other.texture_path);
        if let Some(sphere) = toon.sphere {
            let mode = match sphere.mode {
                SphereMode::Multiply => "multiply",
                SphereMode::Add => "add",
                SphereMode::Layer => "subTexture",
            };
            assert_eq!(mode, other.sphere_mode);
            assert_eq!(path(sphere.texture), other.sphere_texture_path);
        }
        match toon.ramp {
            Ramp::Shared(number) => assert_eq!(Some(number - 1), other.shared_toon_index),
            Ramp::Texture(texture) => assert_eq!(path(texture), other.toon_texture_path),
            Ramp::None => assert!(other.toon_texture_path.is_empty()),
        }
        close(material.color.truncate().to_array().map(encode), &other.diffuse[..3], 1e-5);
        assert_eq!(material.color.w, other.diffuse[3]);
        close(toon.ambient.to_array().map(encode), other.ambient, 1e-5);
        let Finish::Highlight { specular, exponent, .. } = material.finish else { panic!() };
        close(specular.to_array().map(encode), other.specular, 1e-5);
        assert_eq!(exponent, other.specular_power);
        assert_eq!(material.two_sided, other.flags.double_sided);
        assert_eq!(material.casts_shadow, other.flags.self_shadow_map);
        assert_eq!(material.receives_shadow, other.flags.self_shadow);
        assert_eq!(toon.ground_shadow, other.flags.ground_shadow);
        assert_eq!(toon.outline.map(|o| o.size), other.flags.edge.then_some(other.edge_size));
    }
    compare_bones(model, expected);
    compare_morphs(model, expected);
    compare_bodies(model, expected);
    assert_eq!(model.groups.len(), expected.display_frames.len());
}

fn compare_bones(model: &Model, expected: &PmxParsedModel) {
    let bones = &expected.skeleton.bones;
    assert_eq!(model.nodes.len(), bones.len());
    let rest = Rig::new(model).solve(&model.rest());
    for (n, bone) in bones.iter().enumerate() {
        let node = &model.nodes[n];
        assert_eq!((&node.name, &node.other_name), (&bone.name, &bone.english_name));
        assert_eq!(node.parent.map_or(-1, |parent| parent as i32), bone.parent_index);
        assert_eq!(
            (node.layer, node.after_physics),
            (bone.layer, bone.flags.transform_after_physics)
        );
        close(back(rest.nodes[n].translation.into()), bone.position, 2e-4);
        let grant = model.constraints.iter().find_map(|c| match c {
            Constraint::Grant(grant) if grant.node == n => Some(grant),
            _ => None,
        });
        assert_eq!(
            grant.map(|g| (g.source as i32, g.share)),
            bone.append_transform.as_ref().map(|a| (a.parent_index, a.weight))
        );
        if let Some(grant) = grant {
            let flags = &bone.flags;
            assert_eq!(
                (grant.rotation, grant.translation, grant.own_only),
                (flags.append_rotate, flags.append_translate, flags.append_local)
            );
        }
        let axis = model.constraints.iter().find_map(|c| match c {
            Constraint::Axis { node, axis } if *node == n => Some(SPACE.inverse().turning(*axis)),
            _ => None,
        });
        assert_eq!(axis.map(|axis| axis.to_array()), bone.fixed_axis);
        let ik = model.constraints.iter().find_map(|c| match c {
            Constraint::Ik(ik) if ik.goal == n => Some(ik),
            _ => None,
        });
        assert_eq!(ik.is_some(), bone.ik.is_some());
        let Some((ik, other)) = ik.zip(bone.ik.as_ref()) else { continue };
        assert_eq!(ik.effector as i32, other.target_index);
        assert_eq!((ik.iterations as i32, ik.step), (other.loop_count, other.limit_angle));
        assert_eq!(ik.links.len(), other.links.len());
        for (link, other) in ik.links.iter().zip(&other.links) {
            assert_eq!(link.node as i32, other.bone_index);
            let limits = link.limits.map(|[low, high]| SPACE.inverse().limits(low, high, true));
            let expected = other.limits.as_ref().map(|l| [l.lower.into(), l.upper.into()]);
            assert_eq!(limits, expected);
        }
    }
}

fn compare_morphs(model: &Model, expected: &PmxParsedModel) {
    let mesh = &model.meshes[0];
    assert_eq!(model.morphs.len(), expected.morphs.len());
    for (morph, other) in model.morphs.iter().zip(&expected.morphs) {
        assert_eq!(morph.name, other.name);
        match &morph.effect {
            MorphEffect::Shapes(shapes) => {
                let shape = &mesh.shapes[shapes[0].1];
                let count = other.vertex_offsets.len() + other.uv_offsets.len();
                assert_eq!(shape.vertices.len(), count + other.additional_uv_offsets.len());
                for (n, offset) in other.vertex_offsets.iter().enumerate() {
                    assert_eq!(shape.vertices[n], offset.vertex_index);
                    close(back(shape.positions[n].into()), offset.position, 1e-5);
                }
                for (n, offset) in other.uv_offsets.iter().enumerate() {
                    assert_eq!(shape.uvs.as_ref().unwrap().1[n], offset.uv);
                }
            }
            MorphEffect::Bones(offsets) => {
                assert_eq!(offsets.len(), other.bone_offsets.len());
                for (offset, other) in offsets.iter().zip(&other.bone_offsets) {
                    assert_eq!(offset.node as i32, other.bone_index);
                    close(back(offset.translation), other.translation, 1e-5);
                    let turn = SPACE.inverse().rotation(offset.rotation);
                    let there = Quat::from_array(other.rotation).normalize();
                    close(turn.to_array(), there.to_array(), 1e-5);
                }
            }
            MorphEffect::Group(members) => {
                assert_eq!(members.len(), other.group_offsets.len());
                for ((morph, factor), other) in members.iter().zip(&other.group_offsets) {
                    assert_eq!((*morph as i32, *factor), (other.morph_index, other.weight));
                }
            }
            MorphEffect::Flip(members) => {
                assert_eq!(members.len(), other.flip_offsets.len());
                for ((morph, factor), other) in members.iter().zip(&other.flip_offsets) {
                    assert_eq!((*morph as i32, *factor), (other.morph_index, other.weight));
                }
            }
            MorphEffect::Impulses(impulses) => {
                assert_eq!(impulses.len(), other.impulse_offsets.len());
            }
            MorphEffect::Materials(offsets) => {
                assert_eq!(offsets.len(), other.material_offsets.len());
                for (offset, other) in offsets.iter().zip(&other.material_offsets) {
                    assert_eq!(offset.color.to_array(), other.diffuse);
                    assert_eq!(offset.ambient.to_array(), other.ambient);
                }
            }
        }
    }
}

fn compare_bodies(model: &Model, expected: &PmxParsedModel) {
    // MMD turns around Z first, then X, then Y.
    let turned = |[x, y, z]: [f32; 3]| {
        Quat::from_rotation_y(y) * Quat::from_rotation_x(x) * Quat::from_rotation_z(z)
    };
    let inverse = SPACE.inverse();
    let same = |a: Quat, b: Quat| assert!(inverse.rotation(a).dot(b).abs() > 0.999_999);
    assert_eq!(model.bodies.len(), expected.rigid_bodies.len());
    for (body, other) in model.bodies.iter().zip(&expected.rigid_bodies) {
        assert_eq!(body.name, other.name);
        assert_eq!(body.node.map_or(-1, |node| node as i32), other.bone_index);
        assert_eq!((body.group, body.collides_with), (other.group, other.mask));
        close(back(body.translation), other.position, 1e-4);
        same(body.rotation, turned(other.rotation));
        let size = other.size.map(|side| side * SPACE.scale);
        match (body.shape, other.shape.as_str()) {
            (BodyShape::Ball { radius }, "sphere") => close([radius], &size[..1], 1e-6),
            (BodyShape::Box { half }, "box") => {
                close(half.to_array(), [size[0], size[2], size[1]], 1e-6);
            }
            (BodyShape::Capsule { radius, height }, "capsule") => {
                close([radius, height], &size[..2], 1e-6);
            }
            (shape, other) => panic!("{shape:?} is not a {other}"),
        }
        assert_eq!(
            [body.mass, body.linear_damping, body.angular_damping, body.bounce, body.friction],
            [
                other.mass,
                other.linear_damping,
                other.angular_damping,
                other.restitution,
                other.friction
            ]
        );
        assert_eq!(body.mode == BodyMode::Follow, other.mode == "static", "{}", other.mode);
    }
    assert_eq!(model.joints.len(), expected.joints.len());
    for (joint, other) in model.joints.iter().zip(&expected.joints) {
        assert_eq!(joint.name, other.name);
        let kind = match joint.kind {
            JointKind::Spring => "generic6dofSpring",
            JointKind::Free => "generic6dof",
            JointKind::Ball => "point2point",
            JointKind::Cone => "coneTwist",
            JointKind::Slider => "slider",
            JointKind::Hinge => "hinge",
        };
        assert_eq!(kind, other.kind);
        let bodies = joint.bodies.map(|body| body.map_or(-1, |body| body as i32));
        assert_eq!(bodies, [other.rigid_body_index_a, other.rigid_body_index_b]);
        close(back(joint.translation), other.position, 1e-4);
        same(joint.rotation, turned(other.rotation));
        let [low, high] = inverse.limits(joint.linear_limits[0], joint.linear_limits[1], false);
        close(low.to_array(), other.translation_lower_limit, 1e-5);
        close(high.to_array(), other.translation_upper_limit, 1e-5);
        let [low, high] = inverse.limits(joint.angular_limits[0], joint.angular_limits[1], true);
        close(low.to_array(), other.rotation_lower_limit, 0.0);
        close(high.to_array(), other.rotation_upper_limit, 0.0);
    }
}

/// Real files of version 2.1 are rare, so another program writes a real model as one: with other
/// sizes for indices, other text, further vectors for each vertex, all kinds of skinning and
/// joints, and one morph of each kind.
#[test]
#[ignore = "needs WSE3_MMD"]
fn a_model_in_version_2_1_holds_what_was_written() {
    use mmd_anim::format::export_pmx_model;
    use serde_json::json;
    let path = models().pop().unwrap();
    let mut model = parse_pmx_model(&std::fs::read(&path).unwrap()).unwrap();
    model.metadata.version = 2.1;
    model.metadata.encoding = "utf-8".into();
    let sizes = &mut model.metadata.index_sizes;
    for size in [
        &mut sizes.vertex,
        &mut sizes.texture,
        &mut sizes.material,
        &mut sizes.bone,
        &mut sizes.morph,
        &mut sizes.rigid_body,
    ] {
        *size = 4;
    }
    let geometry = &mut model.geometry;
    let count = geometry.positions.len() / 3;
    model.metadata.additional_uv_count = 2;
    geometry.additional_uvs =
        vec![geometry.skin_weights.clone(), (0..count * 4).map(|n| n as f32).collect()];
    let sdef = &mut geometry.sdef;
    sdef.enabled = vec![0.0; count];
    geometry.qdef.enabled = vec![0.0; count];
    for vertex in 0..count {
        let mode = &mut sdef.skinning_modes[vertex];
        match mode.as_str() {
            "bdef2" => (*mode, sdef.enabled[vertex]) = ("sdef".into(), 1.0),
            "bdef4" => (*mode, geometry.qdef.enabled[vertex]) = ("qdef".into(), 1.0),
            _ => {}
        }
    }
    let moved = |by: f32| geometry.positions.iter().map(|p| p + by).collect();
    (sdef.c, sdef.r0, sdef.r1) = (geometry.positions.clone(), moved(0.5), moved(-0.25));
    let kinds = ["generic6dof", "point2point", "coneTwist", "slider", "hinge"];
    for (joint, kind) in model.joints.iter_mut().zip(kinds) {
        joint.kind = kind.into();
    }
    let morph = |kind: &str, list: &str, offsets: serde_json::Value| {
        let mut morph = json!({
            "name": format!("表情 {kind}"), "englishName": kind, "panel": "other", "type": kind,
            "vertexOffsets": [], "groupOffsets": [], "boneOffsets": [], "uvOffsets": [],
            "additionalUvOffsets": [], "materialOffsets": [], "flipOffsets": [], "impulseOffsets": [],
        });
        morph[list] = offsets;
        serde_json::from_value(morph).unwrap()
    };
    let set = json!([{ "morphIndex": 0, "weight": 0.5 }, { "morphIndex": 3, "weight": -1.0 }]);
    let uv = json!([{ "vertexIndex": 7, "uv": [0.5, -0.25, 1.0, 2.0] }]);
    let four = [0.1, 0.2, 0.3, 0.4];
    model.morphs.extend([
        morph("group", "groupOffsets", set.clone()),
        morph("flip", "flipOffsets", set),
        morph("uv", "uvOffsets", uv),
        morph(
            "additionalUv",
            "additionalUvOffsets",
            json!([{ "vertexIndex": 9, "uvIndex": 0, "uv": four }]),
        ),
        morph(
            "material",
            "materialOffsets",
            json!([{
                "materialIndex": -1, "operation": "multiply", "diffuse": four, "specular": [1.0, 2.0, 3.0],
                "specularPower": 4.0, "ambient": [5.0, 6.0, 7.0], "edgeColor": four, "edgeSize": 8.0,
                "textureFactor": four, "sphereTextureFactor": four, "toonTextureFactor": four,
            }]),
        ),
        morph(
            "impulse",
            "impulseOffsets",
            json!([{ "rigidBodyIndex": 1, "local": true, "velocity": [1.0, 2.0, 3.0], "torque": [4.0, 5.0, 6.0] }]),
        ),
    ]);
    let bytes = export_pmx_model(&model);
    let source = Source::new("2.1.pmx", &bytes, &wse3_model::NoFiles);
    let read = Readers::default().read(&source).unwrap();
    compare_models(&read, &parse_pmx_model(&bytes).unwrap());
    let mesh = &read.meshes[0];
    assert!(mesh.spheres.len() > 1000 && mesh.dual.len() > 1000 && mesh.extras.len() == 2);
    let added = &read.morphs[read.morphs.len() - 6..];
    let MorphEffect::Impulses(impulses) = &added[5].effect else { panic!("{:?}", added[5]) };
    close(back(impulses[0].velocity), [1.0, 2.0, 3.0], 1e-5);
    let MorphEffect::Materials(offsets) = &added[4].effect else { panic!("{:?}", added[4]) };
    assert_eq!((offsets[0].material, offsets[0].multiply), (None, true));
    // Setting the group sets its members.
    let mut pose = read.rest();
    let group = read.morphs.len() - 6;
    pose.morphs[group] = 0.5;
    let solved = Rig::new(&read).solve(&pose);
    assert_eq!((solved.morphs[0], solved.morphs[3]), (0.25, -0.5));
}

/// The same motion with one key that turns the IK of the legs off.
fn without_ik(vmd: &[u8]) -> Vec<u8> {
    let count = |at: usize| u32::from_le_bytes(vmd[at..at + 4].try_into().unwrap()) as usize;
    let mut at = 50;
    for size in [111, 23, 61, 28, 9] {
        at += 4 + count(at) * size;
    }
    let mut out = vmd[..at].to_vec();
    out.extend(1u32.to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.push(1);
    let goals = ["左足ＩＫ", "右足ＩＫ", "左つま先ＩＫ", "右つま先ＩＫ"];
    out.extend((goals.len() as u32).to_le_bytes());
    for goal in goals {
        let mut name = encoding_rs::SHIFT_JIS.encode(goal).0.into_owned();
        name.resize(20, 0);
        out.extend(name);
        out.push(0);
    }
    out
}

/// Puts back the two numbers of each curve that MMD writes over with a switch. The next row of the
/// table has them again, and mmd-anim does not look there.
fn whole_curves(vmd: &[u8]) -> Vec<u8> {
    let mut out = vmd.to_vec();
    let count = u32::from_le_bytes(vmd[50..54].try_into().unwrap()) as usize;
    for key in out[54..].chunks_exact_mut(111).take(count) {
        let table = &mut key[47..];
        [table[2], table[3]] = [table[17], table[18]];
    }
    out
}

/// The largest differences, in centimetres and degrees, and where they are.
#[derive(Default)]
struct Apart {
    place: (f32, String),
    turn: (f32, String),
    /// Of the feet, whose IK only says where the toes are and not how the foot is turned around
    /// the line to them.
    foot: (f32, String),
    morph: f32,
}

fn compare_motion(model: &Model, pmx: &[u8], vmd: &[u8], frames: &[f32]) -> Apart {
    let pmx = import_pmx_runtime(pmx).unwrap();
    let motion = import_vmd_motion(&whole_curves(vmd)).unwrap();
    let their_clip = build_mmd_registered_pair_clip(
        &pmx.model,
        &motion,
        &pmx.bone_name_to_index,
        &pmx.morph_name_to_index,
        &pmx.ik_solver_bone_name_to_index,
        pmx.model.ik_count(),
    )
    .unwrap();
    let mut runtime = RuntimeInstance::new(Arc::new(pmx.model));

    let source = Source::new("motion.vmd", vmd, &wse3_model::NoFiles);
    let motion = Readers::default().read(&source).unwrap();
    let (clip, _) = motion.clips[0].bind(&motion, model);
    let rig = Rig::new(model);
    let mut apart = Apart::default();
    for frame in frames {
        // It starts IK from where the bones were before, so let it settle.
        for _ in 0..3 {
            runtime.evaluate_clip_frame(&their_clip, *frame);
        }
        let mut pose = model.rest();
        clip.apply(model, frame / 30.0, &mut pose);
        let solved = rig.solve(&pose);
        for (n, theirs) in runtime.world_matrices().iter().enumerate() {
            let columns = theirs.to_cols_array_2d();
            let columns = [0, 1, 2, 3].map(|c| [columns[c][0], columns[c][1], columns[c][2]]);
            let theirs = SPACE.affine(Affine3A::from_cols_array_2d(&columns));
            let ours = solved.nodes[n];
            let place = Vec3::from(ours.translation - theirs.translation).length() * 100.0;
            let [a, b] = [ours, theirs].map(|m| Quat::from_mat3a(&m.matrix3).normalize());
            // The arc cosine is too coarse for small angles.
            let turn = (a - b).length().min((a + b).length()) * 2.0f32.to_degrees();
            let label = || format!("{} at {frame}", model.nodes[n].name);
            if place > apart.place.0 {
                apart.place = (place, label());
            }
            let foot = ["足首", "足先", "つま先"].iter().any(|f| model.nodes[n].name.contains(f));
            let worst = if foot { &mut apart.foot } else { &mut apart.turn };
            if turn > worst.0 {
                *worst = (turn, label());
            }
        }
        for (ours, theirs) in solved.morphs.iter().zip(runtime.morph_weights()) {
            apart.morph = apart.morph.max((ours - theirs).abs());
        }
    }
    apart
}

#[test]
#[ignore = "needs WSE3_MMD"]
fn bones_are_where_another_runtime_puts_them() {
    let motions = files(&folder("WSE3_MMD"), &["vmd"]);
    assert!(!motions.is_empty());
    for path in models() {
        let pmx = std::fs::read(&path).unwrap();
        let model = open(&path);
        for motion in &motions {
            let vmd = std::fs::read(motion).unwrap();
            let keys = parse_vmd_animation(&vmd).unwrap().bone_frames;
            let last = keys.iter().map(|key| key.frame).max().unwrap() as f32;
            // Some of them between two keys.
            let frames: Vec<f32> =
                (0..=40).map(|n| (last * n as f32 / 10.0).round() / 4.0).collect();
            for (ik, vmd) in [("on", vmd.clone()), ("off", without_ik(&vmd))] {
                let apart = compare_motion(&model, &pmx, &vmd, &frames);
                println!(
                    "{} + {}, IK {ik}: {:.4} cm ({}), {:.4} degrees ({}), feet {:.4} ({}), morphs {:.0e}",
                    name(&path),
                    name(motion),
                    apart.place.0,
                    apart.place.1,
                    apart.turn.0,
                    apart.turn.1,
                    apart.foot.0,
                    apart.foot.1,
                    apart.morph,
                );
                let [place, turn] = if ik == "off" { [0.05, 0.05] } else { [1.0, 1.5] };
                assert!(apart.place.0 < place && apart.turn.0 < turn && apart.morph < 1e-5);
                assert!(ik == "on" || apart.foot.0 < turn);
            }
        }
    }
}

/// A chain of two links, each one unit long, under a parent, with a goal.
#[derive(Clone, Copy)]
struct Case {
    segment: [f32; 3],
    goal: [f32; 3],
    iterations: u32,
    step: f32,
    /// For the upper and the lower link.
    limits: [Option<[[f32; 3]; 2]>; 2],
    axis: Option<[f32; 3]>,
    /// How the upper link is turned before.
    base: Quat,
}

fn chain(case: &Case, links: &[usize]) -> Solved {
    let node = |parent: Option<usize>, place: [f32; 3]| Node {
        parent,
        rest: Transform { translation: SPACE.point(place.into()), ..Transform::IDENTITY },
        ..Node::default()
    };
    let mut model = Model {
        nodes: vec![
            node(None, [0.0; 3]),
            node(Some(0), [0.0; 3]),
            node(Some(1), case.segment),
            node(Some(2), case.segment),
            node(Some(0), case.goal),
        ],
        ..Model::default()
    };
    let limits = |link: usize| {
        case.limits[link - 1].map(|[low, high]| SPACE.limits(low.into(), high.into(), true))
    };
    model.constraints.push(Constraint::Ik(Ik {
        goal: 4,
        effector: 3,
        iterations: case.iterations,
        step: case.step,
        links: links.iter().map(|node| IkLink { node: *node, limits: limits(*node) }).collect(),
    }));
    if let Some(axis) = case.axis {
        for node in [1, 2] {
            model.constraints.push(Constraint::Axis { node, axis: SPACE.turning(axis.into()) });
        }
    }
    let mut pose = model.rest();
    pose.nodes[1].rotation = SPACE.rotation(case.base);
    Rig::new(&model).solve(&pose)
}

/// A label, a chain, and what MMD makes of it: the rotations of the links, and the place of the end.
type Measured = (&'static str, Case, [[f32; 4]; 2], [f32; 3]);

const PLAIN: Case = Case {
    segment: [1.0, 0.0, 0.0],
    goal: [0.0; 3],
    iterations: 1,
    step: 16.0,
    limits: [None; 2],
    axis: None,
    base: Quat::IDENTITY,
};

fn both(low: [f32; 3], high: [f32; 3]) -> [Option<[[f32; 3]; 2]>; 2] {
    [Some([low, high]); 2]
}

fn around_z(upper: [f32; 2], lower: [f32; 2]) -> [Option<[[f32; 3]; 2]>; 2] {
    [upper, lower].map(|[low, high]| Some([[0.0, 0.0, low], [0.0, 0.0, high]]))
}

/// Measured in MMD 9.32 by the author of mmd-anim, in whose tests the numbers are: MIT licence,
/// <https://github.com/yohawing/mmd-anim>.
fn measured_in_mmd() -> Vec<Measured> {
    let narrow = around_z([-0.13872045, 0.34116379], [-0.23500146, 2.1945855]);
    let near = Case { goal: [-0.11982713, 1.7151622, 0.0], step: 0.5, limits: narrow, ..PLAIN };
    let near_turns = [[0.0, 0.0, 0.0424746, 0.99909755], [0.0, 0.0, 0.88462116, 0.46631039]];
    let near_end = [0.43128252, 0.90988863, 0.0];
    let narrow = around_z([-0.84857164, -0.83914857], [-0.07899159, 0.88134842]);
    let behind = Case { goal: [-1.8436406, 1.1624483, 0.0], limits: narrow, ..PLAIN };
    let behind_turns = [[0.0, 0.0, -0.40737172, 0.91326245], [0.0, 0.0, -0.44311469, 0.89646496]];
    let behind_end = [1.2753955, -1.5385482, 0.0];
    let aside = Case { goal: [0.5, 1.5, 0.7], iterations: 12, step: 1.0, ..PLAIN };
    let fixed = Case { iterations: 4, axis: Some([0.0, 0.0, 1.0]), ..PLAIN };
    let half = std::f32::consts::PI;
    let quarter = std::f32::consts::FRAC_PI_2;
    vec![
        ("1 iteration becomes 25", near, near_turns, near_end),
        ("24 iterations become 25", Case { iterations: 24, ..near }, near_turns, near_end),
        ("32 iterations", Case { iterations: 32, ..near }, near_turns, near_end),
        (
            "nothing bounces in a single iteration",
            behind,
            [[0.0, 0.0, -0.40737172, 0.91326245], [0.0, 0.0, 0.021098363, 0.99977741]],
            [1.6672064, -0.70188725, 0.0],
        ),
        ("2 iterations", Case { iterations: 2, ..behind }, behind_turns, behind_end),
        ("16 iterations", Case { iterations: 16, ..behind }, behind_turns, behind_end),
        (
            "X within a quarter turn",
            Case { limits: both([-0.4, -0.7, -0.8], [0.5, 0.8, 0.9]), ..aside },
            [
                [-0.0058293014, -0.15284907, 0.33866415, 0.92839098],
                [0.0073847481, -0.33153214, 0.70750855, 0.62407023],
            ],
            [0.50292397, 1.508781, 0.70410728],
        ),
        (
            "X beyond a quarter turn",
            Case { limits: both([-2.0, -0.7, -0.8], [2.0, 0.8, 0.9]), ..aside },
            [
                [-0.020551308, -0.15127112, 0.35539074, 0.92216709],
                [-0.018166348, -0.37404438, 0.67477234, 0.63595841],
            ],
            [0.51117528, 1.5335212, 0.71562403],
        ),
        (
            "X and Y beyond a quarter turn",
            Case { limits: both([-2.0, -2.0, -0.8], [2.0, 2.0, 0.9]), ..aside },
            [
                [-0.00035498183, -0.15540926, 0.33368626, 0.92978562],
                [-0.00052965913, -0.3329063, 0.70965708, 0.62093473],
            ],
            [0.50012344, 1.5022779, 0.70143211],
        ),
        (
            "a sleeve that turns around two axes",
            Case { limits: both([0.0, -0.7853982, 0.0], [0.0, 0.7853982, 2.0943952]), ..aside },
            [
                [-0.059765754, -0.16741665, 0.33085239, 0.92678824],
                [-0.13080151, -0.48621036, 0.61234613, 0.60952668],
            ],
            [0.50228035, 1.5069485, 0.70329714],
        ),
        (
            "a fixed axis with limits",
            Case { goal: [0.5, -1.5, 0.3], limits: around_z([0.2, 1.2], [0.2, 1.2]), ..fixed },
            [[0.0, 0.0, 0.099833415, 0.99500417], [0.0, 0.0, 0.19866932, 0.98006659]],
            [1.9011277, 0.58808768, 0.0],
        ),
        (
            "a fixed axis with wide limits",
            Case { goal: [-1.0, 1.0, 0.5], limits: around_z([-2.8, 2.8], [-2.8, 2.8]), ..fixed },
            [[0.0, 0.0, 0.70179683, 0.71237716], [0.0, 0.0, 0.99997564, -0.006979691]],
            [-0.98494005, 0.98592913, 0.0],
        ),
        (
            "a fixed axis against the limits",
            Case {
                goal: [0.0, 2.0, 0.0],
                limits: around_z([-quarter, quarter], [-quarter, quarter]),
                axis: Some([0.0, 1.0, 0.0]),
                ..fixed
            },
            [[0.0, 0.0, 0.51392443, 0.85783546], [0.0, 0.0, 0.85783549, 0.51392434]],
            [-2.3841858e-07, 1.7634503, 0.0],
        ),
        (
            "a fixed axis under a turned bone",
            Case {
                goal: [0.0, 2.0, 0.0],
                iterations: 1,
                limits: both([-half; 3], [half; 3]),
                axis: Some([0.0, 1.0, 0.0]),
                base: Quat::from_rotation_x(quarter),
                ..fixed
            },
            [[0.70710675, 0.0, 0.0, 0.70710681], [0.37174805, 0.60150096, 0.60150092, 0.37174808]],
            [0.55278647, 0.89442724, -6.7527381e-08],
        ),
        (
            "a knee",
            Case {
                segment: [0.0, -1.0, 0.0],
                goal: [0.2, -1.0, 1.2],
                iterations: 4,
                step: 1.0,
                limits: both([-2.9, 0.0, 0.0], [-0.01, 0.0, 0.0]),
                ..PLAIN
            },
            [[-0.10578972, 0.0, 0.0, 0.99438853], [-0.69332368, 0.0, 0.0, 0.72062632]],
            [0.0, -1.0162218, 1.2096467],
        ),
    ]
}

#[test]
fn chains_end_where_mmd_puts_them() {
    for (label, case, turns, end) in measured_in_mmd() {
        let solved = chain(&case, &[2, 1]);
        for (n, expected) in turns.iter().enumerate() {
            let turn = SPACE.inverse().rotation(Quat::from_mat3a(&solved.nodes[n + 1].matrix3));
            let expected = Quat::from_array(*expected).normalize();
            let apart = (turn - expected).length().min((turn + expected).length());
            assert!(apart < 1e-3, "{label}: link {n} is {turn} and not {expected}");
        }
        let place = back(solved.nodes[3].translation.into());
        assert!(difference(&place, &end) < 1e-3, "{label}: {place:?} is not {end:?}");
    }
}

/// Measured in MMD like the others: it does not turn a link whose end points at the goal or away
/// from it, even if the distance is wrong.
#[test]
fn a_link_that_points_at_its_goal_stays() {
    for goal in [[-2.0, 0.0, 0.0], [3.0, 0.0, 0.0]] {
        let case = Case { goal, limits: both([-3.2; 3], [3.2; 3]), ..PLAIN };
        let turn = Quat::from_mat3a(&chain(&case, &[1]).nodes[1].matrix3);
        assert!(turn.angle_between(Quat::IDENTITY) < 1e-3, "{goal:?}: {turn}");
    }
}

/// Another program writes the keys, and says where the camera is between them.
#[test]
fn a_camera_moves_as_another_reader_says() {
    use mmd_anim::format::{export_vmd_animation, vmd::VmdParsedCameraFrame};
    // mmd-anim takes the four numbers of a curve for x1, y1, x2, y2, and everyone else, as the
    // files of MMD ask for, for x1, x2, y1, y2. With the same number in the middle it is the same.
    let mut curve = [20u8, 90, 90, 107].repeat(6);
    curve[..4].copy_from_slice(&[64, 20, 20, 110]);
    curve[16..20].copy_from_slice(&[0, 64, 64, 127]);
    let curve: [u8; 24] = curve.try_into().unwrap();
    let key = |frame, distance, position, rotation, fov| VmdParsedCameraFrame {
        frame,
        distance,
        position,
        rotation,
        fov,
        interpolation: curve,
        perspective: true,
    };
    let empty = [&b"Vocaloid Motion Data 0002\0\0\0\0\0"[..], &[0; 20], &[0; 24]].concat();
    let mut motion = parse_vmd_animation(&empty).unwrap();
    motion.camera_frames = vec![
        key(0, -45.0, [0.0, 10.0, 0.0], [0.0, 0.0, 0.0], 30),
        key(30, -20.0, [3.0, 12.0, -4.0], [0.2, 0.5, -0.1], 45),
        // A cut.
        key(31, -30.0, [0.0, 5.0, 0.0], [0.0, 3.0, 0.0], 30),
    ];
    let bytes = export_vmd_animation(&motion);
    let source = Source::new("camera.vmd", &bytes, &wse3_model::NoFiles);
    let model = Readers::default().read(&source).unwrap();
    let camera = model.clips[0].camera.as_ref().unwrap();
    for frame in [0.0f32, 7.0, 15.5, 29.0, 30.0, 31.0] {
        let time = frame / 30.0;
        let theirs = sample_vmd_camera_frames(&motion.camera_frames, frame).unwrap();
        close(back(camera.target.at(time).unwrap()), theirs.position, 1e-3);
        close([camera.distance.at(time).unwrap() / -SPACE.scale], [theirs.distance], 1e-2);
        close([camera.view.at(time).unwrap().to_degrees()], [theirs.fov], 1e-2);
        assert_eq!(camera.perspective.at(time), Some(theirs.perspective));
    }
    // At rest it stands in front of the figure and looks at its face, with the sky above.
    let turn = camera.rotation.at(0.0).unwrap();
    assert!((turn * Vec3::Y - Vec3::NEG_Y).length() < 1e-6);
    assert!((turn * Vec3::Z - Vec3::Z).length() < 1e-6);
    // Between the last two frames it has not moved yet.
    close(back(camera.target.at(30.5 / 30.0).unwrap()), [3.0, 12.0, -4.0], 1e-4);
}
