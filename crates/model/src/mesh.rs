//! Vertices, triangles, and what moves them.

use crate::Space;
use bevy_mikktspace::{Geometry, TangentSpace, generate_tangents};
use glam::Vec3;
use std::collections::HashMap;

/// One set of vertices with the surfaces drawn from it. Every list that is not empty has one entry
/// for each vertex.
#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub name: String,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// xyz along increasing u. w is the sign that makes `cross(normal, tangent) * w` point towards
    /// increasing v, which is down in the image.
    pub tangents: Vec<[f32; 4]>,
    /// Sets of texture coordinates. The origin is the top left corner of the image.
    pub uvs: Vec<Vec<[f32; 2]>>,
    /// Linear red, green, blue and alpha.
    pub colors: Vec<[f32; 4]>,
    /// Further numbers that only a shader made for the model understands.
    pub extras: Vec<Vec<[f32; 4]>>,
    /// Thickness of the outline, as a share of the material's.
    pub outline: Vec<f32>,
    pub influences: Influences,
    /// Vertices with two joints that keep their distance from the bone when it twists.
    pub spheres: Vec<Sphere>,
    /// Vertices whose joints are blended as dual quaternions.
    pub dual: Vec<u32>,
    pub shapes: Vec<Shape>,
    /// Three for each triangle, counter-clockwise seen from the front.
    pub indices: Vec<u32>,
    pub surfaces: Vec<Surface>,
}

/// A run of `Mesh::indices` with one material.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Surface {
    pub first: u32,
    pub count: u32,
    pub material: Option<usize>,
}

/// The joints that carry each vertex, in any number.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Influences {
    /// Where the joints of vertex `n` start and end: entries `n` and `n + 1`. Empty for a mesh
    /// without a skin.
    pub ends: Vec<u32>,
    /// Indices into `Skin::joints`.
    pub joints: Vec<u16>,
    /// The weights of a vertex add up to one.
    pub weights: Vec<f32>,
}

/// Up to this many joints, comparing each with each other is the fastest way.
const FEW: usize = 8;

/// Joins what has the same joint, and puts the heaviest first.
fn sort_many(joints: &mut Vec<u16>, weights: &mut Vec<f32>, start: usize) {
    let mut all: Vec<(u16, f32)> = joints.drain(start..).zip(weights.drain(start..)).collect();
    all.sort_by_key(|(joint, _)| *joint);
    all.dedup_by(|next, kept| {
        let same = next.0 == kept.0;
        if same {
            kept.1 += next.1;
        }
        same
    });
    all.sort_by(|a, b| b.1.total_cmp(&a.1));
    joints.extend(all.iter().map(|(joint, _)| joint));
    weights.extend(all.iter().map(|(_, weight)| weight));
}

impl Influences {
    pub fn new(vertices: usize) -> Self {
        let mut ends = Vec::with_capacity(vertices + 1);
        ends.push(0);
        Self { ends, joints: Vec::new(), weights: Vec::new() }
    }

    /// Appends the joints of the next vertex, heaviest first. Joints named twice are joined, and
    /// the weights are scaled to add up to one. False if there is no weight at all: the vertex then
    /// follows the first joint.
    pub fn push(&mut self, vertex: impl IntoIterator<Item = (u16, f32)>) -> bool {
        let start = self.joints.len();
        let mut first = 0;
        for (n, (joint, weight)) in vertex.into_iter().enumerate() {
            if n == 0 {
                first = joint;
            }
            if !(weight > 0.0 && weight.is_finite()) {
                continue;
            }
            let few = self.joints.len() - start <= FEW;
            match self.joints[start..].iter().position(|j| few && *j == joint) {
                Some(at) => self.weights[start + at] += weight,
                None => {
                    self.joints.push(joint);
                    self.weights.push(weight);
                }
            }
        }
        if self.joints.len() - start > FEW {
            sort_many(&mut self.joints, &mut self.weights, start);
        }
        let total: f32 = self.weights[start..].iter().sum();
        let weighted = total > 0.0 && total.is_finite();
        if weighted {
            self.weights[start..].iter_mut().for_each(|w| *w /= total);
            // Insertion sort. More than a few are in order already.
            for i in start + 1..self.weights.len() {
                let mut j = i;
                while j > start && self.weights[j - 1] < self.weights[j] {
                    self.weights.swap(j - 1, j);
                    self.joints.swap(j - 1, j);
                    j -= 1;
                }
            }
        } else {
            self.joints.truncate(start);
            self.weights.truncate(start);
            self.joints.push(first);
            self.weights.push(1.0);
        }
        self.ends.push(self.joints.len() as u32);
        weighted
    }

    pub fn is_empty(&self) -> bool {
        self.ends.is_empty()
    }

    pub fn of(&self, vertex: usize) -> impl Iterator<Item = (u16, f32)> + '_ {
        let range = self.ends[vertex] as usize..self.ends[vertex + 1] as usize;
        self.joints[range.clone()].iter().copied().zip(self.weights[range].iter().copied())
    }

    /// The most joints that any vertex has.
    pub fn most(&self) -> usize {
        self.ends.windows(2).map(|w| (w[1] - w[0]) as usize).max().unwrap_or(0)
    }
}

/// Spherical deformation (SDEF) of a vertex with two joints, as MMD does it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sphere {
    pub vertex: u32,
    /// The point that the vertex turns around.
    pub center: Vec3,
    /// One point for each joint, in the order of the file.
    pub ends: [Vec3; 2],
    /// The joints in that order, and the weight of the first.
    pub joints: [u16; 2],
    pub weight: f32,
}

/// How far some vertices move when a shape is at full strength.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    pub name: String,
    pub vertices: Vec<u32>,
    /// One for each of `vertices`, or none.
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// Changes to one of the mesh's sets, and which: texture coordinates first, then the extras.
    pub uvs: Option<(usize, Vec<[f32; 4]>)>,
}

impl Mesh {
    /// From the file's axes and unit to the engine's. Texture coordinates stay.
    pub fn convert(&mut self, space: &Space) {
        let point = |v: &mut [f32; 3]| *v = space.point(Vec3::from(*v)).into();
        let direction = |v: &mut [f32; 3]| *v = space.direction(Vec3::from(*v)).into();
        self.positions.iter_mut().for_each(point);
        self.normals.iter_mut().for_each(direction);
        let handed = if space.mirrors() { -1.0 } else { 1.0 };
        for tangent in &mut self.tangents {
            let [x, y, z, w] = *tangent;
            let v = space.direction(Vec3::new(x, y, z));
            *tangent = [v.x, v.y, v.z, w * handed];
        }
        for sphere in &mut self.spheres {
            sphere.center = space.point(sphere.center);
            sphere.ends = sphere.ends.map(|end| space.point(end));
        }
        for shape in &mut self.shapes {
            shape.positions.iter_mut().for_each(point);
            shape.normals.iter_mut().for_each(direction);
        }
        if space.mirrors() {
            self.indices.as_chunks_mut::<3>().0.iter_mut().for_each(|triangle| triangle.swap(1, 2));
        }
    }

    /// Gives every triangle vertices of its own, with the normal of its plane.
    pub(crate) fn flat_normals(&mut self) {
        let indices = std::mem::take(&mut self.indices);
        let corners: Vec<Vec3> =
            indices.iter().map(|i| Vec3::from(self.positions[*i as usize])).collect();
        self.pick(&indices);
        self.normals = corners
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|t| {
                let normal = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or(Vec3::Z);
                [normal.to_array(); 3]
            })
            .collect();
        self.indices = (0..indices.len() as u32).collect();
    }

    /// Bytes that [`Self::pick`] sets aside.
    pub(crate) fn picked_size(&self, picked: &[u32]) -> u64 {
        let vectors = 3 + self.uvs.len() + self.extras.len();
        let mut times = vec![0u64; self.positions.len()];
        picked.iter().for_each(|vertex| times[*vertex as usize] += 1);
        let joints: u64 = self
            .influences
            .ends
            .windows(2)
            .zip(&times)
            .map(|(ends, times)| u64::from(ends[1] - ends[0]) * times)
            .sum();
        let moved: u64 = self
            .shapes
            .iter()
            .map(|shape| shape.vertices.iter().map(|v| times[*v as usize]).sum::<u64>())
            .sum();
        picked.len() as u64 * (vectors as u64 * 16 + 8) + joints * 6 + moved * 44
    }

    /// Replaces the vertices by the ones listed, in that order.
    pub(crate) fn pick(&mut self, picked: &[u32]) {
        fn each<T: Copy>(values: &mut Vec<T>, picked: &[u32]) {
            if !values.is_empty() {
                *values = picked.iter().map(|i| values[*i as usize]).collect();
            }
        }
        let count = self.positions.len();
        each(&mut self.positions, picked);
        each(&mut self.normals, picked);
        each(&mut self.tangents, picked);
        self.uvs.iter_mut().for_each(|set| each(set, picked));
        each(&mut self.colors, picked);
        self.extras.iter_mut().for_each(|set| each(set, picked));
        each(&mut self.outline, picked);
        if !self.influences.is_empty() {
            let mut influences = Influences::new(picked.len());
            for i in picked {
                influences.push(self.influences.of(*i as usize));
            }
            self.influences = influences;
        }
        let place = |list: &mut Vec<u32>| {
            let set: std::collections::HashSet<u32> = list.iter().copied().collect();
            *list =
                (0..picked.len() as u32).filter(|n| set.contains(&picked[*n as usize])).collect();
        };
        place(&mut self.dual);
        if !self.spheres.is_empty() {
            let known: std::collections::HashMap<u32, Sphere> =
                self.spheres.iter().map(|s| (s.vertex, *s)).collect();
            self.spheres = (0..picked.len() as u32)
                .filter_map(|n| Some(Sphere { vertex: n, ..*known.get(&picked[n as usize])? }))
                .collect();
        }
        // Where each of the old vertices went: entries `starts[v]..starts[v + 1]` of `places`.
        if self.shapes.is_empty() {
            return;
        }
        let mut starts = vec![0u32; count + 1];
        picked.iter().for_each(|vertex| starts[*vertex as usize + 1] += 1);
        (0..count).for_each(|v| starts[v + 1] += starts[v]);
        let mut next = starts.clone();
        let mut places = vec![0u32; picked.len()];
        for (n, vertex) in picked.iter().enumerate() {
            let at = &mut next[*vertex as usize];
            places[*at as usize] = n as u32;
            *at += 1;
        }
        for shape in &mut self.shapes {
            let (mut vertices, mut from) = (Vec::new(), Vec::new());
            for (at, vertex) in shape.vertices.iter().enumerate() {
                let (start, end) = (starts[*vertex as usize], starts[*vertex as usize + 1]);
                vertices.extend(&places[start as usize..end as usize]);
                from.resize(vertices.len(), at as u32);
            }
            shape.vertices = vertices;
            each(&mut shape.positions, &from);
            each(&mut shape.normals, &from);
            if let Some((_, uvs)) = &mut shape.uvs {
                each(uvs, &from);
            }
        }
    }

    /// Works out tangents from a set of texture coordinates with MikkTSpace, as glTF asks for. Programs that
    /// make normal maps use the same method, so the bumps come out as they were meant. A vertex is split where
    /// the image is mirrored or begins anew. If the vertices would take more than `room` bytes then, all stay
    /// as they are, with one tangent each. Gives the bytes that vertices were set aside for.
    pub fn make_tangents(&mut self, set: usize, room: u64) -> u64 {
        let Some(uvs) = self.uvs.get(set).filter(|uvs| !uvs.is_empty()) else { return 0 };
        if self.normals.is_empty() {
            return 0;
        }
        // Along any way if a triangle has no size in the image, which has no bumps there either.
        let nowhere = [1.0, 0.0, 0.0, 1.0];
        let tangents = vec![nowhere; self.indices.len()];
        let mut corners = Corners { mesh: self, uvs, tangents };
        let Ok(()) = generate_tangents(&mut corners) else { return 0 };
        let corners = corners.tangents;

        // A vertex that corners want different tangents of gets a copy for each.
        let whole = self.indices.clone();
        let mut picked: Vec<u32> = (0..self.positions.len() as u32).collect();
        let mut tangents: Vec<Option<[f32; 4]>> = vec![None; picked.len()];
        let mut copies = HashMap::new();
        for (index, tangent) in self.indices.iter_mut().zip(corners) {
            let vertex = *index;
            let first = tangents[vertex as usize].get_or_insert(tangent);
            if *first != tangent {
                *index = *copies.entry((vertex, tangent.map(f32::to_bits))).or_insert_with(|| {
                    picked.push(vertex);
                    tangents.push(Some(tangent));
                    picked.len() as u32 - 1
                });
            }
        }
        let mut taken = 0;
        if picked.len() > self.positions.len() {
            let size = self.picked_size(&picked);
            if size > room {
                self.indices = whole;
                tangents.truncate(self.positions.len());
            } else {
                self.pick(&picked);
                taken = size;
            }
        }
        self.tangents = tangents.into_iter().map(|t| t.unwrap_or(nowhere)).collect();
        taken
    }
}

/// The corners of a mesh's triangles, as MikkTSpace asks for them.
struct Corners<'m> {
    mesh: &'m Mesh,
    uvs: &'m [[f32; 2]],
    /// One for each of the mesh's indices.
    tangents: Vec<[f32; 4]>,
}

impl Corners<'_> {
    fn vertex(&self, face: usize, corner: usize) -> usize {
        self.mesh.indices[face * 3 + corner] as usize
    }
}

impl Geometry for Corners<'_> {
    fn num_faces(&self) -> usize {
        self.mesh.indices.len() / 3
    }

    fn num_vertices_of_face(&self, _: usize) -> usize {
        3
    }

    fn position(&self, face: usize, corner: usize) -> [f32; 3] {
        self.mesh.positions[self.vertex(face, corner)]
    }

    fn normal(&self, face: usize, corner: usize) -> [f32; 3] {
        self.mesh.normals[self.vertex(face, corner)]
    }

    fn tex_coord(&self, face: usize, corner: usize) -> [f32; 2] {
        self.uvs[self.vertex(face, corner)]
    }

    fn set_tangent(&mut self, tangent: Option<TangentSpace>, face: usize, corner: usize) {
        if let Some(tangent) = tangent {
            self.tangents[face * 3 + corner] = tangent.tangent_encoded();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad() -> Mesh {
        // Facing +Z, with u to the right and v down.
        Mesh {
            positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]],
            normals: vec![[0.0, 0.0, 1.0]; 4],
            uvs: vec![vec![[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]],
            indices: vec![0, 1, 2, 0, 2, 3],
            ..Mesh::default()
        }
    }

    #[test]
    fn tangents_run_along_u_and_the_sign_points_down_the_image() {
        let mut mesh = quad();
        mesh.make_tangents(0, u64::MAX);
        for (tangent, normal) in mesh.tangents.iter().zip(&mesh.normals) {
            let [x, y, z, w] = *tangent;
            let t = Vec3::new(x, y, z);
            assert!((t - Vec3::X).length() < 1e-6);
            assert!((Vec3::from(*normal).cross(t) * w - Vec3::NEG_Y).length() < 1e-6);
        }
    }

    #[test]
    fn a_vertex_on_a_mirror_line_is_split() {
        let mut mesh = quad();
        mesh.positions.push([-1.0, 0.0, 0.0]);
        mesh.normals.push([0.0, 0.0, 1.0]);
        mesh.uvs[0].push([1.0, 1.0]);
        mesh.indices.extend([0, 3, 4]);
        mesh.make_tangents(0, u64::MAX);
        assert_eq!(mesh.positions.len(), 7);
        let last = mesh.indices[6] as usize;
        assert_eq!(mesh.positions[last], [0.0, 0.0, 0.0]);
        assert!(mesh.tangents[last][0] < -0.99);
    }

    /// Triangles that share one corner and nothing else, each with its image turned another way.
    #[test]
    fn copies_for_tangents_have_a_limit() {
        let count = 200;
        let mut mesh =
            Mesh { positions: vec![[0.0; 3]], uvs: vec![vec![[0.0; 2]]], ..Mesh::default() };
        for n in 0..count {
            let [a, b, c] = [0.0, 0.01, 1.0 + n as f32].map(|more| n as f32 / 40.0 + more);
            mesh.positions.extend([[a.cos(), a.sin(), 0.0], [b.cos(), b.sin(), 0.0]]);
            mesh.uvs[0].extend([[c.cos(), c.sin()], [(c + 1.0).cos(), (c + 1.0).sin()]]);
            mesh.indices.extend([0, n * 2 + 1, n * 2 + 2]);
        }
        mesh.normals = vec![[0.0, 0.0, 1.0]; mesh.positions.len()];
        let vertices = mesh.positions.len();
        // The shared corner has as many joints as a file likes.
        mesh.influences = Influences::new(vertices);
        assert!(mesh.influences.push((0..60_000).map(|joint| (joint, 1.0))));
        assert!((1..vertices).all(|_| mesh.influences.push([(0, 1.0)])));
        let mut split = mesh.clone();
        split.make_tangents(0, u64::MAX);
        assert!(split.positions.len() > vertices + 100, "{}", split.positions.len());
        mesh.make_tangents(0, 1 << 20);
        assert_eq!((mesh.positions.len(), mesh.tangents.len()), (vertices, vertices));
    }

    #[test]
    fn weights_are_joined_sorted_and_scaled() {
        let mut influences = Influences::new(1);
        assert!(influences.push([(3, 0.1), (5, 0.4), (3, 0.3), (7, 0.0)]));
        assert_eq!(influences.joints, [3, 5]);
        assert!((influences.weights[0] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn many_joints_are_joined_and_sorted_like_a_few() {
        let mut influences = Influences::new(1);
        // Every joint comes twice, and the later ones are heavier.
        influences.push((0..40_000u32).map(|n| ((n % 20_000) as u16, (n % 20_000 + 1) as f32)));
        assert_eq!(influences.joints.len(), 20_000);
        assert_eq!(influences.joints[..3], [19_999, 19_998, 19_997]);
        assert!((influences.weights.iter().sum::<f32>() - 1.0).abs() < 1e-3);
    }

    #[test]
    fn a_vertex_without_weight_follows_its_first_joint() {
        let mut influences = Influences::new(1);
        assert!(!influences.push([(4, 0.0), (9, 0.0)]));
        assert_eq!(influences.of(0).collect::<Vec<_>>(), [(4, 1.0)]);
    }
}
