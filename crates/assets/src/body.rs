//! Collision bodies: the simple shapes that stop people and things.
//!
//! The layout is that of the template named in `brf.rs`. Faces, spheres and capsules also carry
//! numbers whose meaning is not known. In the game's own files they make no difference: they are the
//! same on every face that something uses, and otherwise only set on chests, barrels, tables and the
//! like.

use crate::{
    Archive, Result,
    brf::{Reader, floats},
    format,
};

/// A part of a body, in the space of its owner's mesh.
#[derive(Clone, Debug, PartialEq)]
pub enum BodyShape {
    /// A surface of triangles, which may be open.
    Surface {
        points: Vec<[f32; 3]>,
        triangles: Vec<[u32; 3]>,
    },
    Sphere {
        center: [f32; 3],
        radius: f32,
    },
    Capsule {
        ends: [[f32; 3]; 2],
        radius: f32,
    },
}

fn points(reader: &mut Reader) -> Result<Vec<[f32; 3]>> {
    reader.table::<12>()?.iter().map(|raw| floats(raw)).collect()
}

/// Faces have three or four corners in the game's files, and may have more.
fn fan(corners: &[u32], out: &mut Vec<[u32; 3]>) {
    if let [first, rest @ ..] = corners {
        out.extend(rest.windows(2).map(|pair| [*first, pair[0], pair[1]]));
    }
}

fn shapes(reader: &mut Reader, out: &mut Vec<BodyShape>) -> Result<()> {
    match reader.text()?.as_str() {
        // `Archive::parse` has checked how deeply they are nested.
        "composite" => {
            for _ in 0..reader.word()? {
                shapes(reader, out)?;
            }
        }
        "sphere" => {
            let [radius, x, y, z] = reader.floats()?;
            reader.take(4)?;
            out.push(BodyShape::Sphere { center: [x, y, z], radius });
        }
        "capsule" => {
            let [radius, a, b, c, d, e, f] = reader.floats()?;
            reader.take(4)?;
            out.push(BodyShape::Capsule { ends: [[a, b, c], [d, e, f]], radius });
        }
        "face" => {
            let points = points(reader)?;
            reader.take(4)?;
            let corners: Vec<u32> = (0..points.len() as u32).collect();
            let mut triangles = vec![];
            fan(&corners, &mut triangles);
            out.push(BodyShape::Surface { points, triangles });
        }
        "manifold" => {
            let points = points(reader)?;
            let mut triangles = vec![];
            for _ in 0..reader.word()? {
                reader.take(8)?;
                let raw = reader.table::<4>()?;
                let corners: Vec<u32> = raw.iter().map(|raw| u32::from_le_bytes(*raw)).collect();
                if corners.iter().any(|&corner| corner as usize >= points.len()) {
                    return format("face of a point that does not exist");
                }
                fan(&corners, &mut triangles);
            }
            out.push(BodyShape::Surface { points, triangles });
        }
        other => return format(format!("unknown collision body {other}")),
    }
    Ok(())
}

impl Archive {
    /// The shapes of the body at this position in `bodies`.
    pub(crate) fn body(&self, index: usize) -> Result<Vec<BodyShape>> {
        let mut reader = Reader(&self.bytes[self.bodies[index].1.clone()]);
        let mut out = vec![];
        shapes(&mut reader, &mut out)?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(out: &mut Vec<u8>, text: &str) {
        out.extend((text.len() as u32).to_le_bytes());
        out.extend(text.bytes());
    }

    fn numbers(out: &mut Vec<u8>, numbers: &[f32]) {
        out.extend(numbers.iter().flat_map(|n| n.to_le_bytes()));
    }

    fn words(out: &mut Vec<u8>, words: &[u32]) {
        out.extend(words.iter().flat_map(|n| n.to_le_bytes()));
    }

    /// An archive with one body: a square, a ball and a capsule.
    fn archive(last_corner: u32) -> Archive {
        let mut bytes = vec![];
        text(&mut bytes, "body");
        words(&mut bytes, &[1]);
        text(&mut bytes, "bo_well");
        text(&mut bytes, "composite");
        words(&mut bytes, &[3]);
        text(&mut bytes, "manifold");
        words(&mut bytes, &[4]);
        numbers(&mut bytes, &[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 0.0]);
        words(&mut bytes, &[1, u32::MAX, 0, 4, 0, 1, 2, last_corner]);
        text(&mut bytes, "sphere");
        numbers(&mut bytes, &[0.5, 1.0, 2.0, 3.0]);
        words(&mut bytes, &[0]);
        text(&mut bytes, "capsule");
        numbers(&mut bytes, &[0.25, 0.0, 0.0, 0.0, 0.0, 0.0, 2.0]);
        words(&mut bytes, &[0]);
        text(&mut bytes, "end");
        Archive::parse(bytes).unwrap()
    }

    #[test]
    fn a_body_is_a_list_of_its_shapes() {
        let archive = archive(3);
        assert_eq!(archive.bodies[0].0, "bo_well");
        let [BodyShape::Surface { points, triangles }, sphere, capsule] =
            &archive.body(0).unwrap()[..]
        else {
            panic!("other shapes");
        };
        assert_eq!((points[2], &triangles[..]), ([1.0, 1.0, 0.0], &[[0, 1, 2], [0, 2, 3]][..]));
        assert_eq!(*sphere, BodyShape::Sphere { center: [1.0, 2.0, 3.0], radius: 0.5 });
        let ends = [[0.0; 3], [0.0, 0.0, 2.0]];
        assert_eq!(*capsule, BodyShape::Capsule { ends, radius: 0.25 });
    }

    #[test]
    fn a_face_of_a_point_that_does_not_exist_is_an_error() {
        assert!(archive(4).body(0).is_err());
    }
}
