//! Draws people and plain surfaces with `openwarband-render`, without a window.

use crate::Result;
use glam::{Affine3A, Vec3};
use openwarband_model::{AlphaMode, Finish};
use openwarband_motion::{Figure, Rigid};
use openwarband_render::{self as render, MaterialId, MeshId, Renderer, TargetId};
use std::{collections::HashMap, sync::Arc};

/// Pictures are drawn at twice their size and halved, which smooths the edges.
const SHARPER: u32 = 2;

struct Part {
    mesh: MeshId,
    material: MaterialId,
    /// Which skin moves it, or else which bone.
    skin: Option<usize>,
    bone: usize,
}

pub struct Painter {
    renderer: Renderer,
    target: TargetId,
    size: [u32; 2],
    parts: HashMap<*const Figure, Vec<Part>>,
    still: Vec<(MeshId, MaterialId)>,
    draws: Vec<render::Draw>,
    joints: Vec<render::Affine>,
}

/// sRGB with linear alpha.
fn display([r, g, b, a]: [f32; 4]) -> [u8; 4] {
    let curve = |c: f32| {
        let c = c.clamp(0.0, 1.0);
        if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
    };
    [curve(r), curve(g), curve(b), a.clamp(0.0, 1.0)].map(|v| (v * 255.0).round() as u8)
}

fn material(from: &openwarband_model::Material, average: Vec3) -> render::Material {
    let mut color = (from.color.truncate() * average).extend(from.color.w);
    let mut metal = None;
    let (reflectance, roughness) = match from.finish {
        Finish::Metal { metallic, roughness, reflectance, .. } => {
            let reflected = (color.truncate() * 0.55).to_array();
            metal = Some(render::Metal { color: reflected, share: metallic });
            color = (color.truncate() * (1.0 - 0.75 * metallic)).extend(color.w);
            (reflectance, roughness)
        }
        Finish::Gloss { specular, glossiness, .. } => (specular, 1.0 - glossiness),
        Finish::Highlight { specular, exponent, .. } => {
            let (reflectance, roughness) = render::from_highlight(exponent, specular.to_array());
            (Vec3::from(reflectance), roughness)
        }
    };
    render::Material {
        color: color.to_array(),
        reflectance: reflectance.to_array(),
        metal,
        roughness: roughness.clamp(0.05, 1.0),
        alpha: match from.alpha {
            AlphaMode::Mask(edge) => render::Alpha::Mask(edge),
            _ => render::Alpha::Opaque,
        },
        two_sided: from.two_sided,
        ..render::Material::default()
    }
}

impl Painter {
    pub fn new(size: [u32; 2], api: render::Api) -> Result<Self> {
        let mut renderer = Renderer::new(&render::DeviceOptions { api, ..Default::default() })?;
        let target = renderer.create_target(&render::TargetDesc {
            size: size.map(|side| side * SHARPER),
            format: render::TargetFormat::Rgba8,
            shared: false,
        })?;
        Ok(Self {
            renderer,
            target,
            size,
            parts: HashMap::new(),
            still: vec![],
            draws: vec![],
            joints: vec![],
        })
    }

    /// Adds triangles that stay where they are, in one colour.
    pub fn add_still(&mut self, corners: &[Vec3], color: [f32; 3]) -> Result<()> {
        let mut vertices = vec![];
        for triangle in corners.as_chunks::<3>().0 {
            let normal = (triangle[1] - triangle[0]).cross(triangle[2] - triangle[0]);
            let normal = normal.normalize_or(Vec3::Z).to_array();
            vertices.extend(triangle.map(|corner| render::Vertex {
                position: corner.to_array(),
                normal,
                tangent: [0.0; 4],
                uv: [0.0; 2],
                color: [255; 4],
                joints: [0; 4],
                weights: [0.0; 4],
            }));
        }
        let indices: Vec<u32> = (0..vertices.len() as u32).collect();
        let mesh = self.renderer.create_mesh(&render::MeshData {
            vertices: &vertices,
            indices: render::Indices::U32(&indices),
            dynamic: false,
        })?;
        let [r, g, b] = color;
        let material = self.renderer.create_material(&render::Material {
            color: [r, g, b, 1.0],
            two_sided: true,
            ..render::Material::default()
        })?;
        self.still.push((mesh, material));
        Ok(())
    }

    fn load(&mut self, figure: &Figure) -> Result<Vec<Part>> {
        let model = &figure.model;
        let mut out = vec![];
        for placement in &model.placements {
            let mesh = &model.meshes[placement.mesh];
            let skin = placement.skin.filter(|_| !mesh.influences.is_empty());
            for surface in &mesh.surfaces {
                let range = surface.first as usize..(surface.first + surface.count) as usize;
                if range.is_empty() {
                    continue;
                }
                let mut known = HashMap::new();
                let mut vertices = vec![];
                let indices: Vec<u32> = mesh.indices[range]
                    .iter()
                    .map(|index| {
                        *known.entry(*index).or_insert_with(|| {
                            let v = *index as usize;
                            let mut vertex = render::Vertex {
                                position: mesh.positions[v],
                                normal: mesh.normals.get(v).copied().unwrap_or([0.0, 0.0, 1.0]),
                                tangent: [0.0; 4],
                                uv: [0.0; 2],
                                color: mesh.colors.get(v).map_or([255; 4], |c| display(*c)),
                                joints: [0; 4],
                                weights: [0.0; 4],
                            };
                            if skin.is_some() {
                                for (n, (joint, weight)) in
                                    mesh.influences.of(v).take(4).enumerate()
                                {
                                    (vertex.joints[n], vertex.weights[n]) = (joint, weight);
                                }
                                let sum: f32 = vertex.weights.iter().sum();
                                vertex.weights = vertex.weights.map(|weight| weight / sum);
                            }
                            vertices.push(vertex);
                            vertices.len() as u32 - 1
                        })
                    })
                    .collect();
                let plain = openwarband_model::Material::default();
                let of = surface.material.map_or(&plain, |n| &model.materials[n]);
                // Images are left out. A surface that has one gets a middling grey.
                let average = if of.texture.is_some() { Vec3::splat(0.35) } else { Vec3::ONE };
                out.push(Part {
                    mesh: self.renderer.create_mesh(&render::MeshData {
                        vertices: &vertices,
                        indices: render::Indices::U32(&indices),
                        dynamic: false,
                    })?,
                    material: self.renderer.create_material(&material(of, average))?,
                    skin,
                    bone: placement.node.map_or(0, |node| figure.of_node[node]),
                });
            }
        }
        Ok(out)
    }

    pub fn start(&mut self) {
        self.draws.clear();
        self.joints.clear();
        for (mesh, material) in &self.still {
            self.draws.push(render::Draw {
                mesh: *mesh,
                material: *material,
                transform: render::Affine::IDENTITY,
                color: [1.0; 4],
                joints: render::JointRange::default(),
                uv_offset: [0.0; 2],
            });
        }
    }

    pub fn person(&mut self, figure: &Arc<Figure>, bones: &[Rigid], color: [f32; 3]) -> Result<()> {
        let key = Arc::as_ptr(figure);
        if !self.parts.contains_key(&key) {
            let parts = self.load(figure)?;
            self.parts.insert(key, parts);
        }
        let mut ranges: HashMap<usize, render::JointRange> = HashMap::new();
        for part in &self.parts[&key] {
            let mut joints = render::JointRange::default();
            let mut transform = render::Affine::IDENTITY;
            match part.skin {
                Some(skin) => {
                    joints = *ranges.entry(skin).or_insert_with(|| {
                        let first = self.joints.len() as u32;
                        let mut matrices: Vec<Affine3A> = vec![];
                        figure.matrices(skin, bones, &mut matrices);
                        self.joints.extend(matrices.into_iter().map(render::Affine::from));
                        render::JointRange { first, count: self.joints.len() as u32 - first }
                    });
                }
                None => transform = figure.sized(part.bone, bones[part.bone]).into(),
            }
            let [r, g, b] = color;
            self.draws.push(render::Draw {
                mesh: part.mesh,
                material: part.material,
                transform,
                color: [r, g, b, 1.0],
                joints,
                uv_offset: [0.0; 2],
            });
        }
        Ok(())
    }

    /// The picture as red, green, blue and alpha, from a camera that looks at a place.
    pub fn picture(&mut self, eye: Vec3, at: Vec3, view: f32) -> Result<Vec<u8>> {
        let aspect = self.size[0] as f32 / self.size[1] as f32;
        let camera = render::Camera::look_at(eye, at, view.to_radians(), aspect, 0.05, 200.0);
        let mut frame = render::Frame::new(camera);
        let lights = [render::Light {
            kind: render::LightKind::Directional,
            place: Vec3::new(0.45, -0.35, 0.8).normalize().into(),
            color: [2.6, 2.4, 2.15],
            range: 0.0,
            casts_shadow: true,
        }];
        frame.lights = &lights;
        frame.sky = [0.55, 0.65, 0.85];
        frame.ground = [0.35, 0.32, 0.28];
        frame.background = [0.42, 0.50, 0.60, 1.0];
        frame.joints = &self.joints;
        frame.draws = &self.draws;
        frame.effects.temporal_antialiasing = false;
        frame.effects.shadows = Some(render::Shadows { distance: 40.0, ..Default::default() });
        self.renderer.render(self.target, &frame)?;
        let large = self.renderer.read(self.target)?;
        let [width, height] = self.size.map(|side| side as usize);
        let row = width * SHARPER as usize * 4;
        let mut out = Vec::with_capacity(width * height * 4);
        for y in 0..height {
            for x in 0..width {
                for c in 0..4 {
                    let texel = |i: usize, j: usize| {
                        u32::from(large[(y * 2 + j) * row + (x * 2 + i) * 4 + c])
                    };
                    out.push(
                        ((texel(0, 0) + texel(1, 0) + texel(0, 1) + texel(1, 1) + 2) / 4) as u8,
                    );
                }
            }
        }
        Ok(out)
    }
}
