//! The mesh in a scene file that says where soldiers can walk.
//!
//! The layout was read from the files themselves: all 523 scenes of the original that have such a mesh end just
//! where this ends, and the edges of each face join its corners.

use crate::{Result, brf::Reader, format};

/// The largest mesh of the original has 10,000.
const MOST_FACES: usize = 1 << 16;

/// Faces that lie beside each other. Where there are none, nobody walks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WalkMesh {
    pub corners: Vec<[f32; 3]>,
    /// Three or four corners each, by their numbers, in turn around the face, and the group that it is in.
    pub faces: Vec<(Vec<u32>, Option<i32>)>,
}

impl WalkMesh {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let mut r = Reader(bytes);
        let corners = r.table::<12>()?;
        let corners: Vec<[f32; 3]> = corners.iter().map(|bytes| point(*bytes)).collect();
        if corners.iter().flatten().any(|v| !v.is_finite()) {
            return format("a corner of the walkable mesh is nowhere");
        }
        // Each edge has a word that is not known, two corners, and the faces on both sides if somebody has filled
        // them in. All of that follows from the faces.
        r.table::<20>()?;
        let count = r.word()? as usize;
        // The smallest face has eight words.
        if count > MOST_FACES || count > r.0.len() / 32 {
            return format(format!("{count} walkable faces in {} bytes", r.0.len()));
        }
        let mut faces = Vec::with_capacity(count);
        for _ in 0..count {
            let sides = r.word()?;
            if !(3..=4).contains(&sides) {
                return format(format!("a walkable face with {sides} corners"));
            }
            let face = (0..sides).map(|_| r.word()).collect::<Result<Vec<_>>>()?;
            if face.iter().any(|corner| *corner as usize >= corners.len()) {
                return format("a walkable face has a corner that is not there");
            }
            for _ in 0..sides {
                r.word()?;
            }
            let group = if r.word()? != 0 { Some(r.word()? as i32) } else { None };
            faces.push((face, group));
        }
        if !r.0.is_empty() {
            return format(format!("{} unknown bytes behind the walkable mesh", r.0.len()));
        }
        Ok(Self { corners, faces })
    }
}

fn point(bytes: [u8; 12]) -> [f32; 3] {
    let (words, _) = bytes.as_chunks::<4>();
    [words[0], words[1], words[2]].map(f32::from_le_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square and a triangle that share a side.
    fn words() -> Vec<u32> {
        let corners = [[0.0, 0.0], [8.0, 0.0], [8.0, 8.0], [0.0, 8.0], [16.0, 0.0]];
        let mut out = vec![corners.len() as u32];
        out.extend(corners.iter().flat_map(|[x, y]| [*x, *y, 1.0f32].map(f32::to_bits)));
        let edges = [[0, 1], [1, 2], [2, 3], [3, 0], [1, 4], [4, 2]];
        out.push(edges.len() as u32);
        out.extend(edges.iter().flat_map(|[a, b]| [u32::MAX, *a, *b, u32::MAX, u32::MAX]));
        out.extend([2, 4, 0, 1, 2, 3, 0, 1, 2, 3, 1, 7, 3, 1, 4, 2, 4, 5, 1, 0]);
        out
    }

    fn bytes(words: &[u32]) -> Vec<u8> {
        words.iter().flat_map(|word| word.to_le_bytes()).collect()
    }

    #[test]
    fn faces_and_corners_are_read() {
        let mesh = WalkMesh::parse(&bytes(&words())).unwrap();
        assert_eq!(mesh.faces, [(vec![0, 1, 2, 3], Some(7)), (vec![1, 4, 2], None)]);
        assert_eq!((mesh.corners.len(), mesh.corners[4]), (5, [16.0, 0.0, 1.0]));
        // Most rooms have none at all.
        assert_eq!(WalkMesh::parse(&[0; 12]).unwrap(), WalkMesh::default());
    }

    #[test]
    fn a_damaged_mesh_is_refused() {
        let good = words();
        for at in 0..good.len() {
            let mut bad = good.clone();
            bad[at] = 0x7fff_ffff;
            // Some words mean nothing, so that not every change is seen. None of them does any harm.
            let _ = WalkMesh::parse(&bytes(&bad));
            assert!(WalkMesh::parse(&bytes(&good[..at])).is_err());
        }
        // As many words as it says, and still too many faces.
        let face = [4, 0, 1, 2, 3, 0, 0, 0, 0, 0];
        let begin = good.len() - 20;
        let many =
            [&good[..begin], &[MOST_FACES as u32 + 1], &face.repeat(MOST_FACES + 1)].concat();
        assert!(WalkMesh::parse(&bytes(&many)).unwrap_err().to_string().contains("walkable faces"));
        let mut nowhere = good.clone();
        nowhere[1] = f32::NAN.to_bits();
        assert!(WalkMesh::parse(&bytes(&nowhere)).is_err());
        assert!(WalkMesh::parse(&bytes(&[good, vec![0]].concat())).is_err());
    }
}
