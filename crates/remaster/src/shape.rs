//! Models from GLB files, as the game would have them.

use crate::folder::{MOST_MODEL, bytes};
use glam::{Affine3A, Vec3, Vec3A};
use openwarband_model::{AlphaMode, Limits, Model, NoFiles, Readers, Rig, Source, guarded};
use openwarband_render::Vertex;
use openwarband_table::{Words, say, short};
use std::{collections::HashMap, path::Path};

/// Levels of detail, from 0 for the finest.
const LEVELS: usize = 5;
/// Bytes that a model may unpack to.
const MOST_UNPACKED: u64 = 1 << 30;
/// Triangles of one level, and materials that they have.
const MOST_TRIANGLES: usize = 4_000_000;
const MOST_PARTS: usize = 256;
/// Pieces that all levels are put together from.
const MOST_PIECES: usize = 1_000_000;
/// Bytes that copies of vertices may take for the tangents of a whole model.
const MOST_COPIES: u64 = 256 << 20;

/// The triangles of one material. Lengths are metres, X points to the right, Y to the front and Z up.
#[derive(Clone, Debug, Default)]
pub struct Part {
    /// The name that the model has for it, such as `materials/old_planks`.
    pub material: String,
    pub two_sided: bool,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

/// A model with its levels of detail by their numbers.
#[derive(Clone, Debug, Default)]
pub struct Shape {
    pub levels: Vec<(usize, Vec<Part>)>,
    /// Objects of the file that are no level of this mesh.
    pub unused: Vec<String>,
}

/// The number of the level that an object of a file is, if it is one of this mesh.
fn level(object: &str, mesh: &str) -> Option<usize> {
    let object = object.to_ascii_lowercase();
    match object.strip_prefix(&mesh.to_ascii_lowercase())? {
        "" => Some(0),
        rest => rest.strip_prefix(".lod")?.parse().ok().filter(|level| (1..LEVELS).contains(level)),
    }
}

/// Reads the model that takes the place of a mesh.
pub fn read(path: &Path, mesh: &str) -> Result<Shape, Words> {
    let bytes = bytes(path, MOST_MODEL)?;
    let shown = path.file_name().unwrap_or_default().to_string_lossy();
    let limits = Limits { file: MOST_MODEL, most: MOST_UNPACKED, ..Limits::default() };
    // Whatever it needs is in it. It names no other files.
    let mut source = Source::new(&shown, &bytes, &NoFiles);
    source.limits = limits;
    let shape = Readers::default()
        .read(&source)
        .and_then(|model| guarded(&shown, || Ok(shape_of(model, mesh, &shown))));
    shape.map_err(|error| say!("{error}", "{error}"))?
}

/// What putting a mesh somewhere adds: triangles, pieces, and bytes.
fn weight(mesh: &openwarband_model::Mesh) -> [u64; 3] {
    let bytes = |surface: &openwarband_model::Surface| {
        let corners = u64::from(surface.count);
        let vertices = corners.min(mesh.positions.len() as u64);
        vertices * size_of::<Vertex>() as u64 + corners * 4
    };
    let corners: u64 = mesh.surfaces.iter().map(|surface| u64::from(surface.count)).sum();
    [corners / 3, mesh.surfaces.len() as u64, mesh.surfaces.iter().map(bytes).sum()]
}

/// Compares what a model comes to with the limits, before any of it is made. A small file can put the same mesh in a
/// great many places.
fn fits(model: &Model, mesh: &str, shown: &str) -> Result<(), Words> {
    let weights: Vec<_> = model.meshes.iter().map(weight).collect();
    let (mut triangles, mut pieces, mut bytes) = ([0u64; LEVELS], 0u64, 0u64);
    for placement in &model.placements {
        let object = placement.node.map_or("", |node| &*model.nodes[node].name);
        if let Some(level) = level(object, mesh) {
            let [more, surfaces, size] = weights[placement.mesh];
            triangles[level] = triangles[level].saturating_add(more);
            (pieces, bytes) = (pieces.saturating_add(surfaces), bytes.saturating_add(size));
        }
    }
    if let Some((level, count)) =
        triangles.iter().enumerate().find(|(_, count)| **count > MOST_TRIANGLES as u64)
    {
        return Err(say!(
            "{shown}: level {level} has {count} triangles, and {MOST_TRIANGLES} are the most",
            "{shown}：第 {level} 级有 {count} 个三角形，最多 {MOST_TRIANGLES} 个"
        ));
    }
    if pieces > MOST_PIECES as u64 || bytes > MOST_UNPACKED {
        let (mb, most) = (bytes >> 20, MOST_UNPACKED >> 20);
        return Err(say!(
            "{shown}: its objects come to {pieces} pieces with {mb} MB, and {MOST_PIECES} pieces with {most} MB are the most",
            "{shown}：里面的物体合起来有 {pieces} 块、{mb} MB，最多 {MOST_PIECES} 块、{most} MB"
        ));
    }
    Ok(())
}

fn shape_of(mut model: Model, mesh: &str, shown: &str) -> Result<Shape, Words> {
    fits(&model, mesh, shown)?;
    let mut room = MOST_COPIES;
    for mesh in &mut model.meshes {
        if mesh.tangents.is_empty() {
            room -= mesh.make_tangents(0, room);
        }
    }
    // Copies for tangents have made some of them larger.
    fits(&model, mesh, shown)?;
    let rest = Rig::new(&model).solve(&model.rest()).nodes;
    let mut shape = Shape::default();
    for placement in &model.placements {
        let node = placement.node.map(|node| (&*model.nodes[node].name, rest[node]));
        let (object, place) = node.unwrap_or(("", Affine3A::IDENTITY));
        let Some(number) = level(object, mesh) else {
            shape.unused.push(short(object));
            continue;
        };
        let parts = match shape.levels.iter().position(|(known, _)| *known == number) {
            Some(at) => &mut shape.levels[at].1,
            None => {
                shape.levels.push((number, vec![]));
                &mut shape.levels.last_mut().expect("it was just added").1
            }
        };
        if !add(parts, &model, &model.meshes[placement.mesh], place) {
            return Err(say!(
                "{shown}: level {number} has more than {MOST_PARTS} materials",
                "{shown}：第 {number} 级的材质超过 {MOST_PARTS} 种"
            ));
        }
    }
    shape.levels.sort_by_key(|(level, _)| *level);
    if shape.levels.first().is_none_or(|(level, _)| *level != 0) {
        let there: Vec<_> = shape.unused.iter().take(5).map(|name| format!("`{name}`")).collect();
        let there = there.join(", ");
        return Err(say!(
            "{shown} has no object `{mesh}`, but {there}",
            "{shown} 里没有叫 `{mesh}` 的物体，有 {there}"
        ));
    }
    Ok(shape)
}

/// Adds the triangles of a mesh to the parts with the same materials. False if there are too many of these.
fn add(
    parts: &mut Vec<Part>,
    model: &openwarband_model::Model,
    mesh: &openwarband_model::Mesh,
    place: Affine3A,
) -> bool {
    let straight = place.matrix3.inverse().transpose();
    let handed = place.matrix3.determinant().signum();
    let vertex = |v: usize| {
        let normal = mesh.normals.get(v).map_or(Vec3A::Z, |normal| Vec3::from(*normal).into());
        let tangent = mesh.tangents.get(v).map_or([0.0; 4], |&[x, y, z, w]| {
            let along = place.transform_vector3(Vec3::new(x, y, z)).normalize_or_zero();
            along.extend(w * handed).to_array()
        });
        Vertex {
            position: place.transform_point3(mesh.positions[v].into()).to_array(),
            normal: Vec3::from(straight * normal).normalize_or(Vec3::Z).to_array(),
            tangent,
            uv: mesh.uvs.first().and_then(|uvs| uvs.get(v)).copied().unwrap_or_default(),
            color: [255; 4],
            joints: [0; 4],
            weights: [0.0; 4],
        }
    };
    for surface in &mesh.surfaces {
        let material = surface.material.map(|material| &model.materials[material]);
        let name = material.map_or("", |material| &*material.name);
        let two_sided = material
            .is_some_and(|material| material.two_sided || material.alpha != AlphaMode::Opaque);
        let known =
            parts.iter().position(|part| part.material == name && part.two_sided == two_sided);
        let part = match known {
            Some(at) => &mut parts[at],
            None => {
                if parts.len() >= MOST_PARTS {
                    return false;
                }
                parts.push(Part { material: name.to_owned(), two_sided, ..Part::default() });
                parts.last_mut().expect("it was just added")
            }
        };
        let first = surface.first as usize;
        let mut picked: HashMap<u32, u32> = HashMap::new();
        for triangle in mesh.indices[first..first + surface.count as usize].as_chunks::<3>().0 {
            // A place that mirrors turns the front of a triangle to its back.
            let [a, b, c] = *triangle;
            for corner in if handed < 0.0 { [a, c, b] } else { [a, b, c] } {
                let place = *picked.entry(corner).or_insert_with(|| {
                    part.vertices.push(vertex(corner as usize));
                    part.vertices.len() as u32 - 1
                });
                part.indices.push(place);
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file with triangles, each an object of its own with this name and the corners x, y and z.
    fn glb(objects: &[(&str, &str, [[f32; 3]; 3])], turn: &str) -> Vec<u8> {
        let mut binary = vec![];
        let [mut nodes, mut meshes, mut accessors, mut views] = [const { vec![] }; 4];
        for (n, (name, material, corners)) in objects.iter().enumerate() {
            let bytes = corners.as_flattened().iter().flat_map(|c| c.to_le_bytes());
            views.push(format!(r#"{{"buffer":0,"byteOffset":{},"byteLength":36}}"#, binary.len()));
            binary.extend(bytes);
            accessors.push(format!(
                r#"{{"bufferView":{n},"componentType":5126,"count":3,"type":"VEC3","min":[-9,-9,-9],"max":[9,9,9]}}"#
            ));
            nodes.push(format!(r#"{{"name":"{name}","mesh":{n}{turn}}}"#));
            meshes.push(format!(
                r#"{{"primitives":[{{"attributes":{{"POSITION":{n}}},"material":{n}}}],"name":"{material}"}}"#
            ));
        }
        let materials: Vec<_> =
            objects.iter().map(|(_, material, _)| format!(r#"{{"name":"{material}"}}"#)).collect();
        let list: Vec<_> = (0..objects.len()).map(|n| n.to_string()).collect();
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[{}]}}],"nodes":[{}],"meshes":[{}],"materials":[{}],"accessors":[{}],"bufferViews":[{}],"buffers":[{{"byteLength":{}}}]}}"#,
            list.join(","),
            nodes.join(","),
            meshes.join(","),
            materials.join(","),
            accessors.join(","),
            views.join(","),
            binary.len(),
        );
        packed(json, &binary)
    }

    /// Both parts of a file, one behind the other.
    fn packed(mut json: String, binary: &[u8]) -> Vec<u8> {
        json.push_str(&" ".repeat(json.len().next_multiple_of(4) - json.len()));
        let word = |n: usize| (n as u32).to_le_bytes();
        let head = [word(2), word(28 + json.len() + binary.len()), word(json.len())].concat();
        let end = word(binary.len());
        [b"glTF", &head[..], b"JSON", json.as_bytes(), &end, b"BIN\0", binary].concat()
    }

    fn written(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("openwarband-{}-{name}", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        path
    }

    /// One metre to the left of the object itself, two up, and three to its front.
    const CORNERS: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 2.0, 0.0], [0.0, 0.0, 3.0]];

    #[test]
    fn the_front_of_a_model_is_the_front_in_the_game() {
        let path = written("front.glb", &glb(&[("chair", "wood", CORNERS)], ""));
        let shape = read(&path, "Chair").unwrap();
        std::fs::remove_file(path).unwrap();
        let (level, parts) = &shape.levels[0];
        assert_eq!((*level, parts.len(), &*parts[0].material), (0, 1, "wood"));
        let corners: Vec<_> =
            parts[0].indices.iter().map(|i| parts[0].vertices[*i as usize].position).collect();
        // X points to the right of the object, Y to its front, and Z up.
        assert_eq!(corners, [[-1.0, 0.0, 0.0], [0.0, 0.0, 2.0], [0.0, 3.0, 0.0]]);
    }

    #[test]
    fn a_model_that_was_mirrored_keeps_its_outside() {
        let facing = |turn: &str, name: &str| {
            let path = written(name, &glb(&[("chair", "wood", CORNERS)], turn));
            let shape = read(&path, "chair").unwrap();
            std::fs::remove_file(path).unwrap();
            let part = &shape.levels[0].1[0];
            let [a, b, c] =
                [0, 1, 2].map(|n| Vec3::from(part.vertices[part.indices[n] as usize].position));
            (b - a).cross(c - a)
        };
        let plain = facing("", "plain.glb");
        let mirrored = facing(r#","scale":[-1,1,1]"#, "mirrored.glb");
        assert_eq!(mirrored, plain * Vec3::new(-1.0, 1.0, 1.0));
    }

    fn refused(name: &str, bytes: &[u8]) -> String {
        let path = written(name, bytes);
        let start = std::time::Instant::now();
        let why = read(&path, "chair").unwrap_err().to_string();
        std::fs::remove_file(path).unwrap();
        // Before anything is made, there is not much to do.
        assert!(start.elapsed().as_secs() < 20, "{why}");
        why
    }

    #[test]
    fn what_a_model_comes_to_is_known_before_it_is_made() {
        // One mesh of 100,000 triangles, all of the same three corners, in a hundred places.
        let count = 300_000;
        let node = r#"{"name":"chair","mesh":0}"#;
        let nodes = [node; 100].join(",");
        let list: Vec<_> = (0..100).map(|n| n.to_string()).collect();
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[{}]}}],"nodes":[{nodes}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,2,3]}},{{"bufferView":1,"componentType":5121,"count":{count},"type":"SCALAR"}}],"bufferViews":[{{"buffer":0,"byteLength":36}},{{"buffer":0,"byteOffset":36,"byteLength":{count}}}],"buffers":[{{"byteLength":{}}}]}}"#,
            list.join(","),
            count + 36,
        );
        let mut binary: Vec<u8> =
            CORNERS.as_flattened().iter().flat_map(|c| c.to_le_bytes()).collect();
        binary.extend([0, 1, 2].repeat(count / 3));
        let why = refused("many.glb", &packed(json, &binary));
        assert!(why.contains("10000000 triangles"), "{why}");
    }

    #[test]
    fn a_model_has_no_more_materials_than_can_be_drawn() {
        let names: Vec<_> = (0..300).map(|n| format!("m{n}")).collect();
        let objects: Vec<_> = names.iter().map(|name| ("chair", &**name, CORNERS)).collect();
        let why = refused("materials.glb", &glb(&objects, ""));
        assert!(why.contains("256 materials"), "{why}");
    }

    #[test]
    fn a_model_whose_texture_coordinates_are_missing_is_no_crash() {
        let mut model = {
            let bytes = glb(&[("chair", "wood", CORNERS)], "");
            Readers::default().read(&Source::new("chair.glb", &bytes, &NoFiles)).unwrap()
        };
        // Readers let a list pass that is empty.
        model.meshes[0].uvs = vec![vec![]];
        let shape = shape_of(model, "chair", "chair.glb").unwrap();
        assert!(shape.levels[0].1[0].vertices.iter().all(|vertex| vertex.uv == [0.0; 2]));
    }

    #[test]
    fn objects_are_levels_by_their_names() {
        let objects = [
            ("chair.lod2", "wood", CORNERS),
            ("chair", "wood", CORNERS),
            ("chair", "iron", CORNERS),
            ("Chair.LOD1", "wood", CORNERS),
            ("lamp", "wood", CORNERS),
        ];
        let path = written("levels.glb", &glb(&objects, ""));
        let shape = read(&path, "chair").unwrap();
        let missing = read(&path, "table").unwrap_err().to_string();
        std::fs::remove_file(path).unwrap();
        let levels: Vec<_> =
            shape.levels.iter().map(|(level, parts)| (*level, parts.len())).collect();
        assert_eq!(levels, [(0, 2), (1, 1), (2, 1)]);
        assert_eq!(shape.unused, ["lamp"]);
        assert!(missing.contains("`table`") && missing.contains("`chair.lod2`"), "{missing}");
    }
}
