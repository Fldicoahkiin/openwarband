//! Models from files, as plugins move them and as the renderer draws them.

use anyhow::{Context, Result};
use glam::{Affine3A, Vec3};
use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
    time::SystemTime,
};
use wse3_model::{AlphaMode, Finish, Model, Readers, Rig};
use wse3_play::Skeleton;
use wse3_render::{Alpha, Material, Metal, Vertex};

/// Triangles of one material. The vertices are where they are while the model is at rest, and their
/// joints are the bones of the model.
pub struct Part {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub material: Material,
    /// The image of the material's colour.
    pub image: Option<usize>,
    /// For a skin that was tied on in another pose than that of rest: the bone of each joint, and
    /// what brings the mesh from there to rest.
    pub tied: Option<Vec<(usize, Affine3A)>>,
}

pub struct Loaded {
    pub bones: Skeleton,
    pub parts: Vec<Part>,
    pub model: Model,
}

/// Every file is read once, until it changes.
#[derive(Clone, Default)]
pub struct Library(Rc<RefCell<HashMap<PathBuf, Known>>>);

struct Known {
    changed: Option<SystemTime>,
    loaded: Rc<Loaded>,
}

impl Library {
    pub fn load(&self, path: &Path) -> Result<Rc<Loaded>> {
        let time = std::fs::metadata(path).and_then(|about| about.modified()).ok();
        if let Some(known) = self.0.borrow().get(path).filter(|known| known.changed == time) {
            return Ok(known.loaded.clone());
        }
        let model = Readers::default().open(path)?;
        let loaded = Rc::new(Loaded::new(model).with_context(|| path.display().to_string())?);
        let known = Known { changed: time, loaded: loaded.clone() };
        self.0.borrow_mut().insert(path.to_owned(), known);
        Ok(loaded)
    }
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

fn material(from: &wse3_model::Material) -> Material {
    let mut color = from.color;
    let mut metal = None;
    let (mut reflectance, roughness) = match from.finish {
        Finish::Metal { metallic, roughness, reflectance, .. } => {
            // A metal has no colour but that of what it reflects.
            let reflected = (color.truncate() * 0.55).to_array();
            metal = Some(Metal { color: reflected, share: metallic });
            color = (color.truncate() * (1.0 - 0.75 * metallic)).extend(color.w);
            (reflectance, roughness)
        }
        Finish::Gloss { specular, glossiness, .. } => (specular, 1.0 - glossiness),
        Finish::Highlight { specular, exponent, .. } => {
            let (reflectance, roughness) =
                wse3_render::from_highlight(exponent, specular.to_array());
            (Vec3::from(reflectance), roughness)
        }
    };
    let glows = from.emission.max_element() > 0.0;
    if glows {
        color = from.emission.extend(color.w);
        reflectance = Vec3::ZERO;
        metal = None;
    }
    Material {
        color: color.to_array(),
        reflectance: reflectance.to_array(),
        metal,
        roughness: roughness.clamp(0.05, 1.0),
        alpha: match from.alpha {
            AlphaMode::Opaque => Alpha::Opaque,
            AlphaMode::Mask(edge) => Alpha::Mask(edge),
            AlphaMode::Blend | AlphaMode::Ordered => Alpha::Blend,
        },
        unlit: glows || from.unlit,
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
    fn new(model: Model) -> Result<Self> {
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
            let place = if tied { Affine3A::IDENTITY } else { first };
            let straight = place.matrix3.inverse().transpose();
            for surface in &mesh.surfaces {
                let from = surface.first as usize;
                let list = &mesh.indices[from..from + surface.count as usize];
                if list.is_empty() {
                    continue;
                }
                let look = surface.material.map(|m| &model.materials[m]);
                let set = look.and_then(|m| m.texture).map_or(0, |t| t.set);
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
                                tangent: [0.0; 4],
                                uv: mesh.uvs.get(set).map_or([0.0; 2], |uvs| uvs[v]),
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
                    image: look.and_then(|m| m.texture).map(|t| model.textures[t.texture].image),
                    tied: tied.then(|| ties.clone()),
                });
            }
        }
        Ok(Self { bones, parts, model })
    }
}
