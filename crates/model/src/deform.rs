//! Skinning and morphs on the processor, with any number of joints per vertex. The renderer does
//! the same on the graphics card for the common cases; this is the reference for it.

use crate::{Mesh, Model, MorphEffect, Placement, Skin, Solved};
use glam::{Affine3A, Mat3, Quat, Vec3, Vec4};

/// The vertices of one placement in the space of the model.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Deformed {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    /// xyz, and the sign as in [`Mesh::tangents`].
    pub tangents: Vec<Vec4>,
    /// The mesh's sets of texture coordinates.
    pub uvs: Vec<Vec<[f32; 2]>>,
}

impl Skin {
    /// One matrix for each joint, from the mesh to the space of the model.
    pub fn matrices(&self, solved: &Solved) -> Vec<Affine3A> {
        self.joints
            .iter()
            .zip(&self.inverse_bind)
            .map(|(n, bind)| solved.nodes[*n] * *bind)
            .collect()
    }
}

impl Mesh {
    /// Positions, normals and texture coordinates with shapes at these weights.
    pub fn shaped(&self, weights: impl IntoIterator<Item = (usize, f32)>) -> Deformed {
        let mut out = Deformed {
            positions: self.positions.iter().map(|p| Vec3::from(*p)).collect(),
            normals: self.normals.iter().map(|n| Vec3::from(*n)).collect(),
            tangents: self.tangents.iter().map(|t| Vec4::from(*t)).collect(),
            uvs: self.uvs.clone(),
        };
        for (shape, weight) in weights {
            let shape = &self.shapes[shape];
            if weight == 0.0 {
                continue;
            }
            for (vertex, change) in shape.vertices.iter().zip(&shape.positions) {
                out.positions[*vertex as usize] += Vec3::from(*change) * weight;
            }
            if !out.normals.is_empty() {
                for (vertex, change) in shape.vertices.iter().zip(&shape.normals) {
                    out.normals[*vertex as usize] += Vec3::from(*change) * weight;
                }
            }
            if let Some((set, changes)) = &shape.uvs {
                if let Some(uvs) = out.uvs.get_mut(*set) {
                    for (vertex, change) in shape.vertices.iter().zip(changes) {
                        let uv = &mut uvs[*vertex as usize];
                        *uv = [uv[0] + change[0] * weight, uv[1] + change[1] * weight];
                    }
                }
            }
        }
        out
    }
}

impl Model {
    /// The shapes of a placement that are not at zero.
    pub fn shapes<'a>(
        &'a self,
        placement: usize,
        solved: &'a Solved,
    ) -> impl Iterator<Item = (usize, f32)> + 'a {
        self.morphs.iter().zip(&solved.morphs).filter(|(_, weight)| **weight != 0.0).flat_map(
            move |(morph, weight)| {
                let shapes = match &morph.effect {
                    MorphEffect::Shapes(shapes) => shapes.as_slice(),
                    _ => &[],
                };
                shapes
                    .iter()
                    .filter(move |(p, _)| *p == placement)
                    .map(|(_, shape)| (*shape, *weight))
            },
        )
    }

    pub fn deform(&self, placement: usize, solved: &Solved) -> Deformed {
        let Placement { mesh, node, skin } = self.placements[placement];
        let mesh = &self.meshes[mesh];
        let mut out = mesh.shaped(self.shapes(placement, solved));
        match skin {
            Some(skin) if !mesh.influences.is_empty() => {
                mesh.skin(&self.skins[skin].matrices(solved), &mut out);
            }
            _ => {
                let place = node.map_or(Affine3A::IDENTITY, |node| solved.nodes[node]);
                let turned = for_normals(place.matrix3.into());
                out.positions.iter_mut().for_each(|p| *p = place.transform_point3(*p));
                out.normals.iter_mut().for_each(|n| *n = (turned * *n).normalize_or_zero());
                for tangent in &mut out.tangents {
                    let turned = place.transform_vector3(tangent.truncate()).normalize_or_zero();
                    *tangent = turned.extend(tangent.w);
                }
            }
        }
        out
    }
}

impl Mesh {
    fn skin(&self, joints: &[Affine3A], out: &mut Deformed) {
        let place = |vertex: usize, matrix: Affine3A, out: &mut Deformed| {
            out.positions[vertex] = matrix.transform_point3(out.positions[vertex]);
            if let Some(normal) = out.normals.get_mut(vertex) {
                let turned = for_normals(matrix.matrix3.into());
                *normal = (turned * *normal).normalize_or_zero();
            }
            if let Some(tangent) = out.tangents.get_mut(vertex) {
                *tangent = matrix
                    .transform_vector3(tangent.truncate())
                    .normalize_or_zero()
                    .extend(tangent.w);
            }
        };
        let mut special = vec![false; self.positions.len()];
        for sphere in &self.spheres {
            let vertex = sphere.vertex as usize;
            special[vertex] = true;
            place(vertex, sphere.matrix(joints), out);
        }
        for vertex in &self.dual {
            let vertex = *vertex as usize;
            if !std::mem::replace(&mut special[vertex], true) {
                place(vertex, dual(self.influences.of(vertex), joints), out);
            }
        }
        for vertex in (0..self.positions.len()).filter(|v| !special[*v]) {
            let mut matrix = Affine3A::ZERO;
            for (joint, weight) in self.influences.of(vertex) {
                matrix.matrix3 += joints[joint as usize].matrix3 * weight;
                matrix.translation += joints[joint as usize].translation * weight;
            }
            place(vertex, matrix, out);
        }
    }
}

/// The inverse of the transposed matrix, but for its size, which may be close to nothing: motions
/// hide things by scaling them down.
fn for_normals(matrix: Mat3) -> Mat3 {
    let size = matrix.to_cols_array().iter().fold(1e-30f32, |m, v| m.max(v.abs()));
    let [x, y, z] = [matrix.x_axis, matrix.y_axis, matrix.z_axis].map(|axis| axis / size);
    let side = x.cross(y).dot(z).signum();
    Mat3::from_cols(y.cross(z) * side, z.cross(x) * side, x.cross(y) * side)
}

impl crate::Sphere {
    /// The transform of the vertex: a rotation between those of the joints, around a centre that
    /// moves with both.
    fn matrix(&self, joints: &[Affine3A]) -> Affine3A {
        let [a, b] = self.joints.map(|joint| joints[joint as usize]);
        let (w, v) = (self.weight, 1.0 - self.weight);
        // The two points are moved so that their weighted middle is the centre.
        let middle = self.ends[0] * w + self.ends[1] * v;
        let ends = self.ends.map(|end| self.center + (end - middle) * 0.5);
        let center = a.transform_point3(ends[0]) * w + b.transform_point3(ends[1]) * v;
        let [p, q] = [a, b].map(|m| Quat::from_mat3a(&m.matrix3));
        let turn = p.slerp(q, v);
        Affine3A::from_rotation_translation(turn, center - turn * self.center)
    }
}

/// Dual quaternion blending. Scale is left out.
fn dual(influences: impl Iterator<Item = (u16, f32)>, joints: &[Affine3A]) -> Affine3A {
    let (mut real, mut moved) = (Vec4::ZERO, Vec4::ZERO);
    for (joint, weight) in influences {
        let matrix = &joints[joint as usize];
        let turn = Quat::from_mat3a(&matrix.matrix3);
        let shift = Quat::from_vec4(Vec3::from(matrix.translation).extend(0.0)) * turn * 0.5;
        let sign = if Vec4::from(turn).dot(real) < 0.0 { -weight } else { weight };
        real += Vec4::from(turn) * sign;
        moved += Vec4::from(shift) * sign;
    }
    let length = real.length();
    if length < 1e-6 {
        return Affine3A::IDENTITY;
    }
    let turn = Quat::from_vec4(real / length);
    let shift = Quat::from_vec4(moved / length) * turn.conjugate() * 2.0;
    Affine3A::from_rotation_translation(turn, shift.xyz())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Influences, Node, Sphere};

    /// A vertex beside a bone along Z, halfway between two joints of which one is twisted.
    fn twisted(angle: f32, prepare: impl Fn(&mut Mesh)) -> Vec3 {
        let mut mesh = Mesh {
            positions: vec![[0.1, 0.0, 1.0]],
            normals: vec![[1.0, 0.0, 0.0]],
            influences: Influences::new(1),
            ..Mesh::default()
        };
        mesh.influences.push([(0, 0.5), (1, 0.5)]);
        prepare(&mut mesh);
        let model = Model {
            nodes: vec![Node::default(); 2],
            skins: vec![Skin { joints: vec![0, 1], inverse_bind: vec![Affine3A::IDENTITY; 2] }],
            placements: vec![Placement { mesh: 0, node: None, skin: Some(0) }],
            meshes: vec![mesh],
            ..Model::default()
        };
        let shift = Affine3A::from_translation(Vec3::new(3.0, 4.0, 5.0));
        let nodes = vec![shift, shift * Affine3A::from_rotation_z(angle)];
        let solved = Solved { nodes, morphs: Vec::new(), shown: true };
        model.deform(0, &solved).positions[0] - Vec3::new(3.0, 4.0, 5.0)
    }

    fn sphere(mesh: &mut Mesh) {
        let on_bone = Vec3::Z;
        mesh.spheres.push(Sphere {
            vertex: 0,
            center: on_bone,
            ends: [on_bone; 2],
            joints: [0, 1],
            weight: 0.5,
        });
    }

    #[test]
    fn plain_skinning_loses_the_distance_from_a_twisted_bone() {
        let place = twisted(2.0, |_| {});
        assert!(place.truncate().length() < 0.06);
    }

    #[test]
    fn spheres_and_dual_quaternions_keep_the_distance_from_a_twisted_bone() {
        for place in [twisted(2.0, sphere), twisted(2.0, |mesh| mesh.dual.push(0))] {
            let expected = Vec3::new(0.1 * 1.0f32.cos(), 0.1 * 1.0f32.sin(), 1.0);
            assert!((place - expected).length() < 1e-5, "{place}");
        }
    }
}
