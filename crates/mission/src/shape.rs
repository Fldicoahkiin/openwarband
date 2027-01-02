//! The body that weapons hit: `skeleton_bodies.xml` has capsules for each bone.

use glam::{Affine3A, Vec3};

/// One of them, in the space of its bone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Capsule {
    pub bone: usize,
    pub ends: [Vec3; 2],
    pub radius: f32,
}

/// The value of an attribute in the text of a tag.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    loop {
        let at = rest.find(name)?;
        let (before, after) = (&rest[..at], &rest[at + name.len()..]);
        // `pos_x` also ends `other_pos_x`.
        let begins = before.ends_with(|c: char| c.is_ascii_whitespace());
        let value = after.trim_start().strip_prefix('=').map(str::trim_start);
        if let Some(text) = value.filter(|_| begins).and_then(|value| value.strip_prefix('"')) {
            return text.split('"').next();
        }
        rest = after;
    }
}

/// Reads the capsules of a skeleton. Bones are numbered as they stand in the file, which is the order of the
/// skeleton itself. Those that are there only for bodies that have fallen are left out.
pub fn capsules(text: &str, skeleton: &str) -> Vec<Capsule> {
    let mut out = vec![];
    // Bones that somebody has taken out stand in comments.
    let mut parts = text.split("<!--");
    let mut text = parts.next().unwrap_or_default().to_owned();
    text.extend(parts.filter_map(|part| part.split_once("-->")).map(|(_, rest)| rest));
    let begin = format!("<Skeleton name=\"{skeleton}\"");
    let Some(own) = text.split(&begin).nth(1).and_then(|text| text.split("</Skeleton>").next())
    else {
        return out;
    };
    for (bone, text) in own.split("<Bone ").skip(1).enumerate() {
        for body in text.split("<body ").skip(1) {
            // The attributes begin right behind that.
            let tag = format!(" {}", body.split('>').next().unwrap_or_default());
            let number = |name: &str| {
                let value = attribute(&tag, name).and_then(|value| value.trim().parse().ok());
                value.filter(|value: &f32| value.is_finite()).unwrap_or(0.0)
            };
            let is_other = attribute(&tag, "type").is_some_and(|kind| kind != "capsule");
            if is_other || number("for_ragdoll_only") != 0.0 {
                continue;
            }
            let end = |name: &str| {
                Vec3::from_array(["x", "y", "z"].map(|axis| number(&format!("{name}_{axis}"))))
            };
            let radius = number("radius").clamp(0.0, 10.0);
            out.push(Capsule { bone, ends: [end("pos"), end("pos2")], radius });
        }
    }
    out
}

/// The places on two lines from one end to the other that are nearest to each other, as shares of them.
pub(crate) fn nearest(a: [Vec3; 2], b: [Vec3; 2]) -> (f32, f32) {
    let (along_a, along_b, between) = (a[1] - a[0], b[1] - b[0], a[0] - b[0]);
    let (aa, bb, ab) = (along_a.dot(along_a), along_b.dot(along_b), along_a.dot(along_b));
    let (ac, bc) = (along_a.dot(between), along_b.dot(between));
    let flat = aa * bb - ab * ab;
    let clamp = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
    let s = if flat > 1e-9 { clamp((ab * bc - bb * ac) / flat) } else { 0.0 };
    let t = clamp((ab * s + bc) / bb);
    let s = clamp((ab * t - ac) / aa);
    (s, t)
}

/// How far two lines are from each other where they are nearest.
pub(crate) fn apart(a: [Vec3; 2], b: [Vec3; 2]) -> f32 {
    let (on_a, on_b) = nearest(a, b);
    a[0].lerp(a[1], on_a).distance(b[0].lerp(b[1], on_b))
}

/// Where something thick, such as a blade, touches a body whose bones are here. The answer is the capsule
/// that it is deepest in, and the place on the blade.
pub fn touches(
    blade: [Vec3; 2],
    thick: f32,
    capsules: &[Capsule],
    bones: &[Affine3A],
) -> Option<(usize, Vec3)> {
    let deep = |(n, capsule): (usize, &Capsule)| {
        let bone = bones.get(capsule.bone)?;
        let ends = capsule.ends.map(|end| bone.transform_point3(end));
        let (s, t) = nearest(blade, ends);
        let on_blade = blade[0].lerp(blade[1], s);
        let left = on_blade.distance(ends[0].lerp(ends[1], t)) - capsule.radius - thick;
        (left <= 0.0).then_some((n, on_blade, left))
    };
    let found = capsules.iter().enumerate().filter_map(deep);
    found.min_by(|a, b| a.2.total_cmp(&b.2)).map(|(n, at, _)| (n, at))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = r#"<Data><Skeletons>
      <Skeleton name="skel_other"><Bones><Bone name="a"><Bodies><body type="capsule" radius="9"/></Bodies></Bone></Bones></Skeleton>
      <Skeleton name="skel_human"> <Bones>
      <Bone name="hb_abdomen" bone_mass="10"> <Bodies> <body type="capsule" radius="0.14" pos_x="-0.04" pos2_x="0.04" pos_y="0.08" pos2_y="0.08"/> </Bodies> </Bone>
      <Bone name="hb_foot_l"><Bodies><body for_ragdoll_only="1" type="capsule" radius="0.05"/></Bodies></Bone>
      <!--<Bone name="hb_old"><Bodies><body type="capsule" radius="7"/></Bodies></Bone>-->
      <Bone name="hb_item_l"> </Bone>
      <Bone name="hb_head"><Bodies> <body type="capsule" radius="0.08" pos_y="0.03" pos2_y="0.16"/></Bodies></Bone>
      </Bones></Skeleton></Skeletons></Data>"#;

    #[test]
    fn capsules_are_read_for_the_bones_that_have_them() {
        let all = capsules(TEXT, "skel_human");
        assert_eq!(all.iter().map(|capsule| capsule.bone).collect::<Vec<_>>(), [0, 3]);
        assert_eq!(all[0].ends, [Vec3::new(-0.04, 0.08, 0.0), Vec3::new(0.04, 0.08, 0.0)]);
        assert_eq!((all[1].radius, all[1].ends[1].y), (0.08, 0.16));
        assert!(capsules(TEXT, "skel_cow").is_empty() && capsules("<<<", "skel_human").is_empty());
    }

    #[test]
    fn a_blade_touches_what_it_goes_through() {
        let all = capsules(TEXT, "skel_human");
        let at = |z: f32| Affine3A::from_translation(Vec3::Z * z);
        let bones = [at(1.0), at(0.0), at(0.0), at(1.6)];
        let level = |z: f32| [Vec3::new(-1.0, 0.08, z), Vec3::new(1.0, 0.08, z)];
        assert_eq!(touches(level(1.6), 0.02, &all, &bones).unwrap().0, 1);
        assert_eq!(touches(level(1.05), 0.02, &all, &bones).unwrap().0, 0);
        assert!(touches(level(1.3), 0.02, &all, &bones).is_none());
        // One without any length is a point.
        assert!(touches([Vec3::Z; 2], 0.1, &all, &bones).is_some());
    }
}
