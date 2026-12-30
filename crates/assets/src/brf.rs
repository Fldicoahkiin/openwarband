//! BRF archives: meshes, materials, skeletons and animations.
//!
//! The layout follows the published template at
//! <https://github.com/Swyter/mab-tools/blob/master/mab_brf_file.bt>. The reader is adapted from
//! OpenBRF Studio (MIT), see THIRD_PARTY.md. An archive keeps its bytes and an index of its
//! records; geometry and key frames are decoded when they are asked for.

use crate::{
    Result, format,
    rig::{Bone, Clip, Skeleton},
};
use std::ops::Range;

/// Vertices carry a tangent.
const TANGENTS: u32 = 0x10000;

#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    pub name: String,
    pub flags: u32,
    pub shader: String,
    pub diffuse: Option<String>,
    /// A second colour texture.
    pub second: Option<String>,
    pub normal: Option<String>,
    pub environment: Option<String>,
    pub specular: Option<String>,
    /// Exponent of the highlight, and its colour.
    pub gloss: f32,
    pub specular_color: [f32; 3],
}

#[derive(Clone, Debug)]
pub struct Mesh {
    pub name: String,
    pub material: String,
    /// Times of the vertex animation frames.
    pub frames: Vec<i32>,
    pub skinned: bool,
    /// Half of a symmetric mesh: nothing on one side of X.
    pub half: bool,
    pub triangles: usize,
    stride: usize,
    body: Range<usize>,
}

#[derive(Clone, Debug)]
struct Animation {
    name: String,
    bones: u32,
    body: Range<usize>,
}

/// Up to four bones with weights that add up to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Weights {
    pub bones: [u16; 4],
    pub weights: [f32; 4],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    /// Along increasing u. w is the sign that makes `cross(normal, tangent) * w` point down the
    /// image. Zero when the file has no tangents.
    pub tangent: [f32; 4],
    pub uv: [f32; 2],
    pub color: [u8; 4],
    pub skin: Weights,
}

/// Counter-clockwise triangles.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Geometry {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

/// What the shader that a material names stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShaderName {
    pub name: String,
    /// The technique in the shader file, or `none`.
    pub technique: String,
    /// The name to use on graphics cards that cannot do it.
    pub instead: Option<String>,
}

#[derive(Default, Debug)]
pub struct Archive {
    pub(crate) bytes: Vec<u8>,
    pub meshes: Vec<Mesh>,
    pub materials: Vec<Material>,
    pub shaders: Vec<ShaderName>,
    pub skeletons: Vec<Skeleton>,
    animations: Vec<Animation>,
    /// Collision bodies by name, which `body.rs` decodes.
    pub(crate) bodies: Vec<(String, Range<usize>)>,
}

pub(crate) struct Reader<'a>(pub &'a [u8]);

impl<'a> Reader<'a> {
    pub fn take(&mut self, length: usize) -> Result<&'a [u8]> {
        let Some((head, tail)) = self.0.split_at_checked(length) else {
            return format("the file is cut off");
        };
        self.0 = tail;
        Ok(head)
    }

    pub fn word(&mut self) -> Result<u32> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    /// A count, followed by that many entries.
    pub fn table<const WIDTH: usize>(&mut self) -> Result<&'a [[u8; WIDTH]]> {
        let count = self.word()? as usize;
        match count.checked_mul(WIDTH) {
            Some(length) => Ok(self.take(length)?.as_chunks().0),
            None => format("a table is too long"),
        }
    }

    /// A table of vertices, whose size depends on the archive and mesh.
    fn vertices(&mut self, stride: usize) -> Result<&'a [u8]> {
        let count = self.word()? as usize;
        match count.checked_mul(stride) {
            Some(length) => self.take(length),
            None => format("a table is too long"),
        }
    }

    pub fn floats<const N: usize>(&mut self) -> Result<[f32; N]> {
        floats(self.take(N * 4)?)
    }

    pub fn text(&mut self) -> Result<String> {
        let length = self.word()? as usize;
        if length > 4096 {
            return format("a name is too long");
        }
        let bytes = self.take(length)?;
        let text = match std::str::from_utf8(bytes) {
            Ok(text) => text.into(),
            Err(_) => encoding_rs::WINDOWS_1252.decode(bytes).0,
        };
        Ok(text.trim_end_matches('\0').to_owned())
    }

    fn body(&mut self, depth: u32) -> Result<()> {
        if depth > 32 {
            return format("collision bodies are nested too deeply");
        }
        match self.text()?.as_str() {
            "composite" => {
                for _ in 0..self.word()? {
                    self.body(depth + 1)?;
                }
            }
            "sphere" => drop(self.take(20)?),
            "capsule" => drop(self.take(32)?),
            "face" => {
                self.table::<12>()?;
                self.take(4)?;
            }
            "manifold" => {
                self.table::<12>()?;
                for _ in 0..self.word()? {
                    self.take(8)?;
                    self.table::<4>()?;
                }
            }
            other => return format(format!("unknown collision body {other}")),
        }
        Ok(())
    }

    fn mesh(&mut self, name: String, warband: bool, size: usize) -> Result<Mesh> {
        let flags = self.word()?;
        let stride = match (warband, flags & TANGENTS != 0) {
            (false, _) => 36,
            (true, true) => 41,
            (true, false) => 28,
        };
        let material = self.text()?;
        let start = size - self.0.len();
        let (mut low, mut high) = (0f32, 0f32);
        for point in self.table::<12>()? {
            let x = f32::from_le_bytes([point[0], point[1], point[2], point[3]]);
            (low, high) = (low.min(x), high.max(x));
        }
        let bones = self.word()?;
        for _ in 0..bones {
            self.take(4)?;
            self.table::<8>()?;
        }
        let mut frames = vec![];
        for _ in 0..self.word()? {
            frames.push(self.word()? as i32);
            self.table::<12>()?;
            self.table::<12>()?;
        }
        self.vertices(stride)?;
        let triangles = self.table::<12>()?.len();
        Ok(Mesh {
            name,
            material,
            frames,
            skinned: bones > 0,
            half: low > -0.001 || high < 0.001,
            triangles,
            stride,
            body: start..size - self.0.len(),
        })
    }

    fn material(&mut self, name: String) -> Result<Material> {
        let flags = self.word()?;
        let shader = self.text()?;
        let mut map = || {
            let name = self.text()?;
            Ok((!name.is_empty() && !name.eq_ignore_ascii_case("none")).then_some(name))
        };
        let [diffuse, second, normal, environment, specular] =
            [map()?, map()?, map()?, map()?, map()?];
        let [gloss, r, g, b] = self.floats()?;
        Ok(Material {
            name,
            flags,
            shader,
            diffuse,
            second,
            normal,
            environment,
            specular,
            gloss,
            specular_color: [r, g, b],
        })
    }

    fn skeleton(&mut self, name: String) -> Result<Skeleton> {
        let mut bones = vec![];
        for _ in 0..self.word()? {
            let parent = self.word()? as i32;
            let name = self.text()?;
            self.take(4)?;
            bones.push(Bone {
                name,
                parent: usize::try_from(parent).ok(),
                axes: self.floats()?,
                position: self.floats()?,
            });
        }
        Skeleton::new(name, bones)
    }

    fn animation(&mut self, name: String, size: usize) -> Result<Animation> {
        let bones = self.word()?;
        let start = size - self.0.len();
        for _ in 0..bones {
            self.table::<20>()?;
        }
        self.table::<16>()?;
        Ok(Animation { name, bones, body: start..size - self.0.len() })
    }

    fn weights(&mut self, points: usize) -> Result<Vec<Weights>> {
        let mut out = vec![Weights::default(); points];
        for _ in 0..self.word()? {
            let Ok(bone) = u16::try_from(self.word()?) else {
                return format("bone index is too large");
            };
            for entry in self.table::<8>()? {
                let point = u32::from_le_bytes([entry[0], entry[1], entry[2], entry[3]]);
                let [weight] = floats(&entry[4..])?;
                match out.get_mut(point as usize) {
                    Some(weights) => weights.add(bone, weight),
                    None => return format("weight for a point that does not exist"),
                }
            }
        }
        out.iter_mut().for_each(Weights::normalize);
        Ok(out)
    }
}

impl Weights {
    /// Keeps the four largest.
    fn add(&mut self, bone: u16, weight: f32) {
        let smallest =
            (0..4).min_by(|&a, &b| self.weights[a].total_cmp(&self.weights[b])).unwrap_or(0);
        if weight > self.weights[smallest] {
            self.bones[smallest] = bone;
            self.weights[smallest] = weight;
        }
    }

    fn normalize(&mut self) {
        let sum: f32 = self.weights.iter().sum();
        if sum > 0.0 {
            self.weights = self.weights.map(|w| w / sum);
        }
    }
}

pub(crate) fn floats<const N: usize>(bytes: &[u8]) -> Result<[f32; N]> {
    let mut out = [0.0; N];
    for (value, raw) in out.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *value = f32::from_le_bytes(*raw);
        if !value.is_finite() {
            return format("BRF number is not finite");
        }
    }
    Ok(out)
}

impl Archive {
    pub fn parse(bytes: Vec<u8>) -> Result<Self> {
        let mut archive = Self::default();
        let size = bytes.len();
        let mut reader = Reader(&bytes);
        let mut warband = false;
        loop {
            let section = reader.text()?;
            match section.trim() {
                "end" => break,
                "rfver" => {
                    if reader.word()? != 1 {
                        return format("unknown BRF version");
                    }
                    warband = true;
                    continue;
                }
                section => {
                    for _ in 0..reader.word()? {
                        archive.record(section, &mut reader, warband, size)?;
                    }
                }
            }
        }
        archive.bytes = bytes;
        Ok(archive)
    }

    fn record(
        &mut self,
        section: &str,
        reader: &mut Reader,
        warband: bool,
        size: usize,
    ) -> Result<()> {
        let name = reader.text()?;
        match section {
            "mesh" => self.meshes.push(reader.mesh(name, warband, size)?),
            "material" => self.materials.push(reader.material(name)?),
            "skeleton" => self.skeletons.push(reader.skeleton(name)?),
            "skeleton_anim" => self.animations.push(reader.animation(name, size)?),
            "texture" => drop(reader.take(4)?),
            "body" => {
                let start = size - reader.0.len();
                reader.body(0)?;
                self.bodies.push((name, start..size - reader.0.len()));
            }
            "shader" => {
                reader.take(8)?;
                let technique = reader.text()?;
                let mut instead = None;
                for _ in 0..reader.word()? {
                    instead = Some(reader.text()?);
                }
                reader.table::<16>()?;
                self.shaders.push(ShaderName { name, technique, instead });
            }
            other => return format(format!("unknown BRF section {other}")),
        }
        Ok(())
    }

    /// Triangles of a mesh in this archive, in the shape of its vertex animation frame at `time`,
    /// or in its own shape if it has no such frame.
    pub fn geometry(&self, mesh: &Mesh, time: Option<i32>) -> Result<Geometry> {
        self.shaped(mesh, time, &[])
    }

    /// The same, gone towards other frames as far as `shape` says.
    pub fn shaped(&self, mesh: &Mesh, time: Option<i32>, shape: &[(i32, f32)]) -> Result<Geometry> {
        let mut reader = Reader(&self.bytes[mesh.body.clone()]);
        let mut points = reader.table::<12>()?;
        let weights = reader.weights(points.len())?;
        let chosen = time.and_then(|time| mesh.frames.iter().position(|&t| t == time));
        let mut normals = &[][..];
        let mut towards = vec![];
        for index in 0..reader.word()? as usize {
            reader.take(4)?;
            let frame = (reader.table::<12>()?, reader.table::<12>()?);
            if Some(index) == chosen && frame.0.len() == points.len() {
                (points, normals) = frame;
            } else if frame.0.len() == points.len()
                && let Some(time) = mesh.frames.get(index)
                && let Some((_, share)) = shape.iter().find(|(known, _)| known == time)
            {
                towards.push((*share, frame));
            }
        }
        let table = reader.vertices(mesh.stride)?;
        // After the point index and colour: normal, tangent with its flag byte, one or two UVs.
        let tangents = mesh.stride == 41;
        let uv = if tangents { 33 } else { 20 };
        let mut geometry = Geometry::default();
        for (i, raw) in table.chunks_exact(mesh.stride).enumerate() {
            let point = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) as usize;
            let Some(position) = points.get(point) else {
                return format("vertex of a point that does not exist");
            };
            let normal = normals.get(i).map_or(&raw[8..20], |n| &n[..]);
            let mut tangent = [0.0; 4];
            if tangents {
                let [x, y, z] = floats(&raw[20..32])?;
                tangent = [x, y, z, if raw[32] == 0 { 1.0 } else { -1.0 }];
            }
            let [u, v] = floats(&raw[uv..uv + 8])?;
            let (usual, usual_normal): ([f32; 3], [f32; 3]) = (floats(position)?, floats(normal)?);
            let (mut position, mut normal) = (usual, usual_normal);
            for (share, (points, normals)) in &towards {
                let point: [f32; 3] = floats(&points[point])?;
                let turned = normals.get(i).map_or(Ok(usual_normal), |normal| floats(normal))?;
                for n in 0..3 {
                    position[n] += share * (point[n] - usual[n]);
                    normal[n] += share * (turned[n] - usual_normal[n]);
                }
            }
            geometry.vertices.push(Vertex {
                position,
                normal,
                tangent,
                uv: [u, 1.0 - v],
                // Stored blue first.
                color: [raw[6], raw[5], raw[4], raw[7]],
                skin: weights[point],
            });
        }
        for raw in reader.table::<12>()?.as_flattened().as_chunks::<4>().0 {
            let index = u32::from_le_bytes(*raw);
            if index as usize >= geometry.vertices.len() {
                return format("triangle of a vertex that does not exist");
            }
            geometry.indices.push(index);
        }
        Ok(geometry)
    }

    pub fn animations(&self) -> impl Iterator<Item = &str> {
        self.animations.iter().map(|a| a.name.as_str())
    }

    /// Key frames of the animation at this position in `animations`.
    pub fn clip(&self, index: usize) -> Result<Clip> {
        let Some(animation) = self.animations.get(index) else {
            return format("no animation at this index");
        };
        let mut reader = Reader(&self.bytes[animation.body.clone()]);
        let mut rotations = vec![];
        for _ in 0..animation.bones {
            rotations.push(keys(&mut reader)?);
        }
        Ok(Clip { rotations, translation: keys(&mut reader)? })
    }
}

fn keys<const N: usize>(reader: &mut Reader) -> Result<Vec<(i32, [f32; N])>> {
    let mut keys = vec![];
    for _ in 0..reader.word()? {
        keys.push((reader.word()? as i32, reader.floats()?));
    }
    keys.sort_by_key(|key| key.0);
    Ok(keys)
}

impl Geometry {
    /// Adds the other half of a mesh that is symmetric in X.
    pub fn mirror(&mut self) {
        // The two halves meet at X 0, give or take a fraction of a millimetre.
        for vertex in &mut self.vertices {
            if vertex.position[0].abs() < 0.001 {
                vertex.position[0] = 0.0;
                vertex.normal[0] = 0.0;
            }
        }
        let count = self.vertices.len() as u32;
        let other: Vec<_> = self
            .vertices
            .iter()
            .map(|vertex| {
                let mut other = *vertex;
                other.position[0] *= -1.0;
                other.normal[0] *= -1.0;
                other.tangent[0] *= -1.0;
                other.tangent[3] *= -1.0;
                other
            })
            .collect();
        let faces: Vec<_> = self
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|face| [face[0] + count, face[2] + count, face[1] + count])
            .collect();
        self.vertices.extend(other);
        self.indices.extend(faces);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_off_archive_is_an_error() {
        let whole = b"\x07\0\0\0texture\x01\0\0\0\x05\0\0\0a.dds\0\0\0\0\x03\0\0\0end".to_vec();
        assert!(Archive::parse(whole.clone()).is_ok());
        for length in 0..whole.len() {
            assert!(Archive::parse(whole[..length].to_vec()).is_err(), "{length}");
        }
    }

    #[test]
    fn a_table_longer_than_memory_is_an_error() {
        let bytes = b"\x04\0\0\0mesh\x01\0\0\0\x01\0\0\0a\0\0\0\0\0\0\0\0\xff\xff\xff\xff".to_vec();
        assert!(Archive::parse(bytes).is_err());
    }

    #[test]
    fn the_four_largest_weights_are_kept() {
        let mut weights = Weights::default();
        for (bone, weight) in [(1, 0.1), (2, 0.3), (3, 0.2), (4, 0.4), (5, 0.1)] {
            weights.add(bone, weight);
        }
        weights.normalize();
        assert_eq!(weights.bones[1..], [2, 3, 4]);
        assert!((weights.weights.iter().sum::<f32>() - 1.0).abs() < 1e-6);
    }
}
