//! Models from files, as plugins move them and as the renderer draws them.

use anyhow::{Context, Result};
use glam::{Affine3A, Vec3, Vec3A};
use openwarband_model::{AlphaMode, Finish, Model, Readers, Rig, TextureRef};
use openwarband_play::{Saved, Skeleton};
use openwarband_render::{Alpha, Image, Material, PixelFormat, TextureId, TextureUse, Vertex};
use openwarband_stage::{Looks, resources::MeshContent};
use std::{
    cell::{OnceCell, RefCell},
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
};

/// Triangles of one material. The vertices are where they are while the model is at rest, and their
/// joints are the bones of the model.
pub struct Part {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub material: Material,
    /// Its position in the model.
    pub look: Option<usize>,
    pub maps: Maps,
    /// For a skin that was tied on in another pose than that of rest: the bone of each joint, and
    /// what brings the mesh from there to rest.
    pub tied: Option<Vec<(usize, Affine3A)>>,
}

/// Bytes that the vertices of a mesh may take when some are split for their tangents.
const COPIES: u64 = 512 << 20;

/// The images of a material, all of which lie on the surface in the same way.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Maps {
    pub color: Option<usize>,
    pub normal: Option<usize>,
    /// What [`Material::specular`] is, and whether it holds colours or numbers.
    pub specular: Option<(usize, TextureUse)>,
    pub occlusion: Option<usize>,
    pub emission: Option<usize>,
    /// How many images there are besides, which lie in another way.
    apart: usize,
}

impl Maps {
    /// Those of a material, and how they lie on the surface. A corner has one place in all images, so one
    /// that lies in another way than the colour is left out.
    fn of(model: &Model, from: &openwarband_model::Material) -> (Self, TextureRef) {
        let (specular, usage) = match from.finish {
            Finish::Metal { texture, .. } => (texture, TextureUse::Data),
            Finish::Gloss { texture, .. } | Finish::Highlight { texture, .. } => {
                (texture, TextureUse::Color)
            }
        };
        let normal = from.normal.map(|normal| normal.texture);
        let occlusion = from.occlusion.map(|(texture, _)| texture);
        let all = [from.texture, normal, specular, occlusion, from.emission_texture];
        let first = all.into_iter().flatten().next().unwrap_or(TextureRef::new(0));
        let fits = |map: &TextureRef| (map.set, map.transform) == (first.set, first.transform);
        let apart = all.iter().flatten().filter(|map| !fits(map)).count();
        let [color, normal, specular, occlusion, emission] =
            all.map(|map| Some(model.textures[map.filter(fits)?.texture].image));
        let specular = specular.map(|image| (image, usage));
        (Self { color, normal, specular, occlusion, emission, apart }, first)
    }
}

pub struct Loaded {
    pub bones: Skeleton,
    pub parts: Vec<Part>,
    pub model: Model,
    /// The box around it at rest.
    pub reach: [Vec3A; 2],
    /// What its materials are called that have no name.
    name: String,
    looks: OnceCell<Looks>,
}

/// Every file is read once, until it changes.
#[derive(Clone, Default)]
pub struct Library(Rc<RefCell<HashMap<PathBuf, Known>>>);

struct Known {
    saved: Saved,
    loaded: Rc<Loaded>,
}

impl std::fmt::Debug for Library {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} models", self.0.borrow().len())
    }
}

impl Library {
    pub fn load(&self, path: &Path) -> Result<Rc<Loaded>> {
        let known = self.0.borrow().get(path).map(|known| known.saved);
        let mut saved = known.unwrap_or_default();
        let changed = saved.changed(path);
        if let Some(known) = self.0.borrow_mut().get_mut(path).filter(|_| !changed) {
            known.saved = saved;
            return Ok(known.loaded.clone());
        }
        let model = Readers::default().open(path)?;
        let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let loaded = Loaded::new(model, name).with_context(|| path.display().to_string())?;
        for part in &loaded.parts {
            if let (Some(look), 1..) = (part.look, part.maps.apart) {
                let (count, look) = (part.maps.apart, &loaded.model.materials[look].name);
                eprintln!(
                    "{}: {count} of the images of `{look}` are left out, because they lie in another way \
                     than its colour. Give them the same texture coordinates",
                    path.display()
                );
            }
        }
        let loaded = Rc::new(loaded);
        let known = Known { saved, loaded: loaded.clone() };
        self.0.borrow_mut().insert(path.to_owned(), known);
        Ok(loaded)
    }

    /// The names of the materials of a model.
    pub fn materials(&self, path: &Path) -> Result<Vec<String>> {
        let loaded = self.load(path)?;
        let used = loaded.parts.iter().filter_map(|part| part.look);
        Ok(used.map(|look| loaded.model.materials[look].name.clone()).collect())
    }

    /// As it was when it was loaded last.
    pub fn known(&self, path: &Path) -> Option<Rc<Loaded>> {
        self.0.borrow().get(path).map(|known| known.loaded.clone())
    }
}

/// The colours of an image. Nothing if it cannot be read.
fn colors(image: &openwarband_model::Image) -> Option<Image> {
    if let Some(dds) = image.dds() {
        return Image::dds(dds).ok();
    }
    let pixels = image.decode(false, &openwarband_model::Room::default()).ok()?;
    Some(Image { size: pixels.size, format: PixelFormat::Rgba8, levels: pixels.levels })
}

/// sRGB with linear alpha.
pub fn srgb(linear: [f32; 4]) -> [u8; 4] {
    let curve = |v: f32| {
        let v = v.clamp(0.0, 1.0);
        if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
    };
    let [r, g, b, a] = linear;
    [curve(r), curve(g), curve(b), a.clamp(0.0, 1.0)].map(|v| (v * 255.0).round() as u8)
}

fn material(from: &openwarband_model::Material) -> Material {
    let (finish, reflectance, roughness) = match from.finish {
        Finish::Metal { metallic, roughness, reflectance, .. } => {
            (openwarband_render::Finish::Metallic(metallic), reflectance, roughness)
        }
        Finish::Gloss { specular, glossiness, .. } => {
            (openwarband_render::Finish::Glossy, specular, 1.0 - glossiness)
        }
        Finish::Highlight { specular, exponent, .. } => {
            let (reflectance, roughness) =
                openwarband_render::from_highlight(exponent, specular.to_array());
            (openwarband_render::Finish::Plain, Vec3::from(reflectance), roughness)
        }
    };
    // The renderer has green pointing down.
    let slope = |normal: openwarband_model::NormalMap| {
        [normal.strength, if normal.green_up { -normal.strength } else { normal.strength }]
    };
    Material {
        color: from.color.to_array(),
        finish,
        reflectance: reflectance.to_array(),
        roughness: roughness.clamp(0.05, 1.0),
        normal_scale: from.normal.map_or([1.0; 2], slope),
        occlusion_strength: from.occlusion.map_or(1.0, |(_, strength)| strength),
        emission: from.emission.to_array(),
        alpha: match from.alpha {
            AlphaMode::Opaque => Alpha::Opaque,
            AlphaMode::Mask(edge) => Alpha::Mask(edge),
            AlphaMode::Blend | AlphaMode::Ordered => Alpha::Blend,
        },
        unlit: from.unlit,
        two_sided: from.two_sided,
        writes_depth: from.alpha == AlphaMode::Ordered,
        casts_shadow: from.casts_shadow,
        receives_shadow: from.receives_shadow,
        ..Material::default()
    }
}

/// The same to a hundredth of a millimetre, for anything the size of a person.
fn same(a: &Affine3A, b: &Affine3A) -> bool {
    a.abs_diff_eq(*b, 1e-5)
}

impl Loaded {
    fn new(mut model: Model, name: String) -> Result<Self> {
        for mesh in 0..model.meshes.len() {
            let bumps = model.meshes[mesh].surfaces.iter().find_map(|surface| {
                let (maps, place) = Maps::of(&model, &model.materials[surface.material?]);
                maps.normal.map(|_| place.set)
            });
            if let Some(set) = bumps
                && model.meshes[mesh].tangents.is_empty()
            {
                model.meshes[mesh].make_tangents(set, COPIES);
            }
        }
        let rest = Rig::new(&model).solve(&model.rest()).nodes;
        // Joints in the order of the skins, then whatever else carries a mesh.
        let mut nodes: Vec<usize> = vec![];
        let mut number: HashMap<usize, usize> = HashMap::new();
        let carriers = model.placements.iter().filter(|p| p.skin.is_none()).filter_map(|p| p.node);
        for node in model.skins.iter().flat_map(|s| s.joints.iter().copied()).chain(carriers) {
            number.entry(node).or_insert_with(|| {
                nodes.push(node);
                nodes.len() - 1
            });
        }
        let mut bones: Skeleton = nodes
            .iter()
            .map(|&n| (model.nodes[n].name.clone(), rest[n].translation.into()))
            .collect();
        if bones.is_empty() {
            bones.push(("root".into(), Vec3::ZERO));
        }

        let mut parts = vec![];
        for placement in &model.placements {
            let mesh = &model.meshes[placement.mesh];
            let skin = placement.skin.map(|s| &model.skins[s]);
            // From the mesh to rest, for each joint.
            let ties: Vec<(usize, Affine3A)> = match (skin, placement.node) {
                (Some(skin), _) => skin
                    .joints
                    .iter()
                    .zip(&skin.inverse_bind)
                    .map(|(joint, inverse)| (number[joint], rest[*joint] * *inverse))
                    .collect(),
                (None, Some(node)) => vec![(number[&node], rest[node])],
                (None, None) => vec![(0, Affine3A::IDENTITY)],
            };
            let first = ties.first().map_or(Affine3A::IDENTITY, |t| t.1);
            let tied = !ties.iter().all(|(_, tie)| same(tie, &first));
            // Even then its first joint brings it near to rest, and to metres.
            let place = if first.matrix3.determinant() == 0.0 { Affine3A::IDENTITY } else { first };
            let back = place.inverse();
            let ties: Vec<(usize, Affine3A)> =
                ties.into_iter().map(|(bone, tie)| (bone, tie * back)).collect();
            let straight = place.matrix3.inverse().transpose();
            let handed = place.matrix3.determinant().signum();
            for surface in &mesh.surfaces {
                let from = surface.first as usize;
                let list = &mesh.indices[from..from + surface.count as usize];
                if list.is_empty() {
                    continue;
                }
                let look = surface.material.map(|m| &model.materials[m]);
                let (maps, lies) = look
                    .map_or((Maps::default(), TextureRef::new(0)), |look| Maps::of(&model, look));
                // Only the vertices of this surface.
                let mut picked: HashMap<u32, u32> = HashMap::new();
                let mut vertices = vec![];
                let indices = list
                    .iter()
                    .map(|&i| {
                        *picked.entry(i).or_insert_with(|| {
                            let v = i as usize;
                            let normal = mesh.normals.get(v).map_or(Vec3::Z, |n| Vec3::from(*n));
                            let color = mesh.colors.get(v).copied().unwrap_or([1.0; 4]);
                            let (mut joints, mut weights) = ([0u16; 4], [0.0f32; 4]);
                            if mesh.influences.is_empty() || skin.is_none() {
                                (joints[0], weights[0]) = (ties[0].0 as u16, 1.0);
                            } else {
                                for (k, (joint, weight)) in
                                    mesh.influences.of(v).take(4).enumerate()
                                {
                                    let bone = ties[joint as usize].0 as u16;
                                    joints[k] = if tied { joint } else { bone };
                                    weights[k] = weight;
                                }
                                let sum: f32 = weights.iter().sum();
                                weights = weights.map(|w| w / sum);
                            }
                            vertices.push(Vertex {
                                position: place
                                    .transform_point3(mesh.positions[v].into())
                                    .to_array(),
                                normal: Vec3::from(straight * glam::Vec3A::from(normal))
                                    .normalize_or(Vec3::Z)
                                    .to_array(),
                                tangent: mesh.tangents.get(v).map_or([0.0; 4], |tangent| {
                                    let [x, y, z, w] = *tangent;
                                    let along = place.transform_vector3(Vec3::new(x, y, z));
                                    along.normalize_or_zero().extend(w * handed).to_array()
                                }),
                                uv: mesh.uvs.get(lies.set).map_or([0.0; 2], |uvs| {
                                    lies.transform.apply(uvs[v].into()).to_array()
                                }),
                                color: srgb(color),
                                joints,
                                weights,
                            });
                            vertices.len() as u32 - 1
                        })
                    })
                    .collect();
                parts.push(Part {
                    vertices,
                    indices,
                    material: look.map_or_else(Material::default, material),
                    look: surface.material,
                    maps,
                    tied: tied.then(|| ties.clone()),
                });
            }
        }
        let mut loaded = Self {
            bones,
            parts,
            model,
            reach: [Vec3A::INFINITY, Vec3A::NEG_INFINITY],
            name,
            looks: OnceCell::new(),
        };
        let places = loaded.parts.iter().flat_map(|part| part.at_rest());
        loaded.reach = places.fold(loaded.reach, |[low, high], (place, _)| {
            [low.min(place.into()), high.max(place.into())]
        });
        Ok(loaded)
    }

    /// What its surfaces look like at rest. The images are read when somebody asks for the first time.
    pub fn looks(&self) -> &Looks {
        self.looks.get_or_init(|| {
            let mut images = vec![None; self.model.images.len()];
            let mut materials = vec![];
            let mut meshes = vec![];
            for (n, part) in self.parts.iter().enumerate() {
                let look = part.look.map(|look| &self.model.materials[look]);
                if let Some(image) = part.maps.color
                    && images[image].is_none()
                {
                    images[image] = colors(&self.model.images[image]);
                }
                let name = look.map(|look| look.name.clone()).filter(|name| !name.is_empty());
                // As the file has it, and not as the renderer splits it between metal and paint.
                let color = look.map_or(part.material.color, |look| {
                    // A lamp has no colour but that of its light.
                    let color = look.color.truncate().max(look.emission);
                    color.extend(look.color.w).to_array()
                });
                let base_color = part.maps.color.map(|image| TextureId(image as u32));
                let material = Material { color, base_color, ..part.material };
                materials.push((name.unwrap_or_else(|| self.name.clone()), material));
                let vertices =
                    part.vertices.iter().zip(part.at_rest()).map(|(vertex, (place, normal))| {
                        Vertex { position: place.to_array(), normal: normal.to_array(), ..*vertex }
                    });
                let content =
                    MeshContent { vertices: vertices.collect(), indices: part.indices.clone() };
                meshes.push((content, n));
            }
            Looks::of(meshes, materials, &images)
        })
    }
}

impl Part {
    /// Where each corner is at rest, and the way that it faces there.
    fn at_rest(&self) -> impl Iterator<Item = (Vec3, Vec3)> {
        self.vertices.iter().map(|vertex| {
            let (place, normal) = (Vec3::from(vertex.position), Vec3::from(vertex.normal));
            let Some(ties) = &self.tied else { return (place, normal) };
            let joints = vertex.joints.iter().zip(vertex.weights).filter(|(_, share)| *share > 0.0);
            joints.fold((Vec3::ZERO, Vec3::ZERO), |(there, faces), (joint, share)| {
                let tie = &ties[usize::from(*joint)].1;
                (
                    there + tie.transform_point3(place) * share,
                    faces + tie.transform_vector3(normal) * share,
                )
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{Engine, prelude::BASE64_STANDARD};

    /// A slab of two by two metres, whose top lies at the height of 0. Its one texture is grey.
    fn slab() -> String {
        let corners = [[-1.0f32, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 0.0, -1.0], [-1.0, 0.0, -1.0]];
        let order = [0u16, 1, 2, 0, 2, 3];
        let places = corners.as_flattened().iter().flat_map(|v| v.to_le_bytes());
        let uvs = [0.5f32; 8];
        let uvs = uvs.iter().flat_map(|v| v.to_le_bytes());
        let order = order.iter().flat_map(|v| v.to_le_bytes());
        let buffer = BASE64_STANDARD.encode(places.chain(uvs).chain(order).collect::<Vec<u8>>());
        let mut png = vec![];
        let mut picture = png::Encoder::new(&mut png, 1, 1);
        picture.set_color(png::ColorType::Rgb);
        picture.write_header().unwrap().write_image_data(&[188; 3]).unwrap();
        let picture = BASE64_STANDARD.encode(png);
        serde_json::json!({
            "asset": { "version": "2.0" },
            "scene": 0, "scenes": [{ "nodes": [0] }], "nodes": [{ "mesh": 0 }],
            "meshes": [{ "primitives": [{
                "attributes": { "POSITION": 0, "TEXCOORD_0": 1 }, "indices": 2, "material": 0
            }] }],
            "materials": [{ "name": "slate", "pbrMetallicRoughness": {
                "baseColorFactor": [0.5, 0.25, 1.0, 1.0],
                "baseColorTexture": { "index": 0 }, "metallicFactor": 1.0
            } }],
            "textures": [{ "source": 0 }],
            "images": [{ "uri": format!("data:image/png;base64,{picture}") }],
            "buffers": [{
                "uri": format!("data:application/octet-stream;base64,{buffer}"), "byteLength": 92
            }],
            "bufferViews": [
                { "buffer": 0, "byteOffset": 0, "byteLength": 48 },
                { "buffer": 0, "byteOffset": 48, "byteLength": 32 },
                { "buffer": 0, "byteOffset": 80, "byteLength": 12 }
            ],
            "accessors": [
                { "bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3",
                  "min": [-1, 0, -1], "max": [1, 0, 1] },
                { "bufferView": 1, "componentType": 5126, "count": 4, "type": "VEC2" },
                { "bufferView": 2, "componentType": 5123, "count": 6, "type": "SCALAR" }
            ]
        })
        .to_string()
    }

    /// Reads a file that only lives in memory.
    fn read(name: &str, file: &serde_json::Value) -> Loaded {
        let path =
            std::env::temp_dir().join(format!("openwarband-{name}-{}.gltf", std::process::id()));
        std::fs::write(&path, file.to_string()).unwrap();
        let model = Readers::default().open(&path);
        std::fs::remove_file(&path).unwrap();
        Loaded::new(model.unwrap(), name.into()).unwrap()
    }

    #[test]
    fn the_images_of_a_material_reach_the_renderer_as_the_file_means_them() {
        let mut file: serde_json::Value = serde_json::from_str(&slab()).unwrap();
        let shine = &mut file["materials"][0];
        shine["pbrMetallicRoughness"]["roughnessFactor"] = 0.5.into();
        shine["pbrMetallicRoughness"]["metallicRoughnessTexture"] =
            serde_json::json!({ "index": 0 });
        shine["normalTexture"] = serde_json::json!({ "index": 0, "scale": 0.7 });
        shine["occlusionTexture"] = serde_json::json!({ "index": 0, "strength": 0.4 });
        shine["emissiveFactor"] = serde_json::json!([0.0, 0.5, 1.0]);
        let loaded = read("shine", &file);
        let Part { material, maps, vertices, .. } = &loaded.parts[0];
        let numbers = Some((0, TextureUse::Data));
        assert_eq!((maps.normal, maps.specular, maps.occlusion), (Some(0), numbers, Some(0)));
        assert_eq!((maps.color, maps.emission), (Some(0), None));
        assert_eq!(material.finish, openwarband_render::Finish::Metallic(1.0));
        // glTF has green pointing up, and the renderer down.
        assert_eq!((material.normal_scale, material.occlusion_strength), ([0.7, -0.7], 0.4));
        assert_eq!((material.roughness, material.emission), (0.5, [0.0, 0.5, 1.0]));
        assert!(!material.unlit && material.color == [0.5, 0.25, 1.0, 1.0]);
        assert!(vertices.iter().all(|vertex| vertex.tangent[3] != 0.0), "bumps need tangents");
    }

    #[test]
    fn an_image_that_lies_in_another_way_is_left_out() {
        let mut file: serde_json::Value = serde_json::from_str(&slab()).unwrap();
        let turned = serde_json::json!({
            "index": 0, "extensions": { "KHR_texture_transform": { "scale": [8, 8] } }
        });
        file["materials"][0]["normalTexture"] = turned.clone();
        let maps = read("detail", &file).parts[0].maps;
        assert_eq!((maps.normal, maps.apart), (None, 1));
        // Where the colour lies in that way, both do.
        file["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"] = turned;
        let loaded = read("both", &file);
        assert_eq!(loaded.parts[0].maps.normal, Some(0));
        assert_eq!(loaded.parts[0].vertices[0].uv, [4.0, 4.0]);
    }

    #[test]
    fn a_model_has_the_colours_of_its_file() {
        let file =
            std::env::temp_dir().join(format!("openwarband-slab-{}.gltf", std::process::id()));
        std::fs::write(&file, slab()).unwrap();
        let library = Library::default();
        let loaded = library.load(&file);
        std::fs::remove_file(&file).unwrap();
        let loaded = loaded.unwrap();
        assert_eq!(loaded.reach, [Vec3A::new(-1.0, -1.0, 0.0), Vec3A::new(1.0, 1.0, 0.0)]);
        let looks = loaded.looks();
        let look = looks.at(Vec3::new(0.2, 0.3, 0.05), Vec3::Z).unwrap();
        assert_eq!(looks.names().collect::<Vec<_>>(), ["slate"]);
        // 188 of 255 is half of the light.
        let near = look.color.iter().zip([0.25, 0.125, 0.5]).all(|(a, b)| (a - b).abs() < 0.005);
        assert!(near, "{:?}", look.color);
    }
}
