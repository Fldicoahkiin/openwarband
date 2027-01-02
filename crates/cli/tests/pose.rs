//! Joint matrices against sources that do not share the renderer's code.

#[path = "support/python.rs"]
mod python;
mod support;

use glam::{Affine3A, Mat3, Vec3};
use openwarband::{
    scene::Person,
    stage::{Clips, Figure},
};
use openwarband_assets::Library;
use openwarband_render::Affine;
use serde_json::json;

/// Poses in every kind of action a soldier has, at times on and between key frames.
const POSES: [(&str, usize, f32); 7] = [
    ("stand", 0, 0.5),
    ("stand_single", 0, 0.25),
    ("stand_man", 0, 0.1234),
    ("walk_forward", 0, 0.6),
    ("run_forward_onehanded", 0, 0.3),
    ("run_forward_onehanded", 0, 0.987),
    ("stand_to_crouch", 0, 0.777),
];

struct Pose {
    /// From the space of each bone to that of the model.
    world: Vec<Affine3A>,
    /// From the pose at rest to this one, in the space of the model.
    joints: Vec<Affine3A>,
}

fn pose(library: &Library, action: &str, variant: usize, progress: f32) -> Pose {
    let action = action.into();
    let person = Person { action, variant, progress: Some(progress), ..Default::default() };
    let figure = Figure::new(library, &mut Clips::new(), &person).unwrap();
    let world = figure.pose(0.0);
    Pose { joints: figure.skeleton.joints(&world).collect(), world }
}

#[test]
#[ignore = "needs OPENWARBAND_GAME and Python"]
fn joints_match_the_reference() {
    let library = support::library();
    let requests: Vec<_> = POSES
        .iter()
        .map(|(action, variant, progress)| {
            json!({ "action": action, "variant": variant, "progress": f64::from(*progress) })
        })
        .collect();
    let expected = python::reference("joints", &json!(requests));
    let mut worst = 0f64;
    for ((action, variant, progress), expected) in POSES.iter().zip(expected.as_array().unwrap()) {
        let pose = pose(&library, action, *variant, *progress);
        // The values in the type that is uploaded.
        let joints: Vec<_> = pose.joints.iter().copied().map(Affine::from).collect();
        let expected: Vec<[[f64; 4]; 3]> =
            serde_json::from_value(expected["joints"].clone()).unwrap();
        assert_eq!(joints.len(), expected.len());
        for (joint, expected) in joints.iter().zip(&expected) {
            for (a, b) in joint.0.iter().flatten().zip(expected.iter().flatten()) {
                worst = worst.max((f64::from(*a) - b).abs());
            }
        }
    }
    println!("largest difference of a matrix element: {worst:e}");
    assert!(worst < 2e-5, "{worst}");
}

/// One line of `tests/reference/stand_single.txt`.
struct Measured {
    progress: f32,
    bone: usize,
    position: Vec3,
    axes: Mat3,
}

fn measured() -> Vec<Measured> {
    let text = include_str!("../../../tests/reference/stand_single.txt");
    text.lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let n: Vec<f32> = line.split(' ').map(|word| word.parse().unwrap()).collect();
            Measured {
                progress: n[0],
                bone: n[1] as usize,
                position: Vec3::from_slice(&n[2..]),
                axes: Mat3::from_cols_slice(&n[5..]),
            }
        })
        .collect()
}

/// The game answers with the same origin and axes that its files give a bone.
#[test]
#[ignore = "needs OPENWARBAND_GAME"]
fn bones_are_where_the_running_game_has_them() {
    let library = support::library();
    let measured = measured();
    assert_eq!(measured.len(), 60);
    let differences = measured.iter().map(|m| {
        let bone = pose(&library, "stand_single", 0, m.progress).world[m.bone];
        let turned = Mat3::from(bone.matrix3).transpose() * m.axes;
        let angle = (0.5 * (turned.x_axis.x + turned.y_axis.y + turned.z_axis.z - 1.0)).min(1.0);
        (Vec3::from(bone.translation).distance(m.position), angle.acos().to_degrees())
    });
    let (distance, angle) = differences.fold((0f32, 0f32), |a, b| (a.0.max(b.0), a.1.max(b.1)));
    println!("largest distance {distance} m, largest angle {angle} degrees");
    assert!(distance < 0.002 && angle < 1.0);
}

/// The first frame of `anim_human` holds the pose in which the game's meshes were modelled.
#[test]
#[ignore = "needs OPENWARBAND_GAME"]
fn the_bind_pose_in_the_animations_is_the_rest_pose_of_the_skeleton() {
    let library = support::library();
    let skeleton = library.skeleton("skel_human").unwrap();
    let clip = library.clip("anim_human").unwrap();
    let rest = skeleton.pose(None, 0.0);
    let posed = skeleton.pose(Some(&clip), 0.0);
    let mut worst = 0f32;
    for (a, b) in rest.iter().zip(&posed) {
        // A point at the length of a forearm shows rotation and position alike.
        for probe in [Vec3::X, Vec3::Y, Vec3::Z] {
            let probe = probe * 0.3;
            worst = worst.max(a.transform_point3(probe).distance(b.transform_point3(probe)));
        }
    }
    println!("largest distance: {worst} m");
    assert!(worst < 0.001, "{worst}");
}

struct Capsule {
    bone: String,
    ends: [Vec3; 2],
    radius: f32,
}

/// The game describes the body of each human bone as a capsule in the bone's own space.
fn capsules() -> Vec<Capsule> {
    let text = std::fs::read_to_string(support::game().join("Data/skeleton_bodies.xml")).unwrap();
    let human = text.split("<Skeleton ").find(|s| s.starts_with("name=\"skel_human\"")).unwrap();
    let value = |element: &str, name: &str| {
        let (_, rest) = element.split_once(&format!(" {name}=\"")).unwrap_or(("", "0\""));
        rest.split_once('"').unwrap().0.trim().to_owned()
    };
    human
        .split("<Bone ")
        .skip(1)
        .filter(|bone| bone.contains("type=\"capsule\""))
        .map(|bone| {
            let body = &bone[bone.find("<body").unwrap()..];
            let number = |name| value(body, name).parse().unwrap();
            let name = value(&format!(" {bone}"), "name");
            let name = name.trim_start_matches("hb_");
            Capsule {
                bone: match name.rsplit_once('_') {
                    Some((base, side)) => format!("{base}.{side}"),
                    None => name.to_owned(),
                },
                ends: [
                    Vec3::new(number("pos_x"), number("pos_y"), number("pos_z")),
                    Vec3::new(number("pos2_x"), number("pos2_y"), number("pos2_z")),
                ],
                radius: number("radius"),
            }
        })
        .collect()
}

fn distance(point: Vec3, [a, b]: [Vec3; 2]) -> f32 {
    let along = b - a;
    let t = (point - a).dot(along) / along.length_squared().max(1e-9);
    point.distance(a + along * t.clamp(0.0, 1.0))
}

/// Skin that belongs to a bone surrounds the body the game gives that bone. With two axes of the
/// bones swapped, or one of them reversed, the skin is 4 to 40 cm outside the capsules.
#[test]
#[ignore = "needs OPENWARBAND_GAME"]
fn skin_surrounds_the_bodies_the_game_gives_its_bones() {
    let library = support::library();
    let skeleton = library.skeleton("skel_human").unwrap();
    let rest = skeleton.pose(None, 0.0);
    let mesh = library.meshes("man_body").unwrap()[0];
    let geometry = mesh.archive.geometry(mesh.mesh, None).unwrap();
    let mut checked = 0;
    for capsule in capsules() {
        let bone = skeleton.bone(&capsule.bone).unwrap();
        let ends = capsule.ends.map(|end| rest[bone].transform_point3(end));
        let distances: Vec<_> = geometry
            .vertices
            .iter()
            .filter(|v| v.skin.bones[0] == bone as u16 && v.skin.weights[0] > 0.8)
            .map(|v| distance(v.position.into(), ends))
            .collect();
        // Hands, feet and head are separate meshes.
        if distances.len() < 8 {
            continue;
        }
        let mean = distances.iter().sum::<f32>() / distances.len() as f32;
        println!("{}: {:.3} m outside its capsule", capsule.bone, mean - capsule.radius);
        assert!(mean < capsule.radius + 0.04, "{}: {mean}", capsule.bone);
        checked += 1;
    }
    assert!(checked >= 11, "{checked}");
}
