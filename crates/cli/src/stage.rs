//! Turns a scene into resources and draws for the renderer.

use crate::scene::{Person, Scene};
use anyhow::{Context, Result, ensure};
use glam::{Affine3A, Quat, Vec3};
use std::{collections::HashMap, path::PathBuf};
use wse3_assets::{Geometry, Library, Located, Outfit, Part, Skeleton};
use wse3_render::{
    Affine, Alpha, Draw, Frame, Indices, JointRange, Material, MaterialId, MeshData, MeshId,
    Renderer, Report, TargetId, TextureId, TextureSource, TextureUse, Vertex,
};

/// A person standing in the scene, before anything is drawn.
pub struct Figure<'a> {
    pub outfit: Outfit<'a>,
    pub skeleton: &'a Skeleton,
    /// Bone space to model space.
    pub pose: Vec<Affine3A>,
    /// Rest pose to pose, in model space. This is what the graphics card gets.
    pub joints: Vec<Affine3A>,
    pub transform: Affine3A,
}

pub fn figure<'a>(library: &'a Library, person: &Person, time: f32) -> Result<Figure<'a>> {
    let skin = match person.skin.as_str() {
        "" => &library.skins.first().context("the module has no skins")?.name,
        name => name,
    };
    let items: Vec<_> = person.items.iter().map(String::as_str).collect();
    let outfit = library.dress(skin, &items)?;
    let skeleton = library.skeleton(&outfit.skin.skeleton)?;
    let pose = if person.action.is_empty() {
        skeleton.pose(None, 0.0)
    } else {
        let action = library.action(&person.action)?;
        let sequence = action
            .sequences
            .get(person.variant)
            .with_context(|| format!("{} has {} variants", action.name, action.sequences.len()))?;
        let clip = library.clip(&sequence.clip)?;
        ensure!(
            clip.rotations.len() == skeleton.bones.len(),
            "clip {} moves {} bones, skeleton {} has {}",
            sequence.clip,
            clip.rotations.len(),
            skeleton.name,
            skeleton.bones.len()
        );
        let progress = person.progress.unwrap_or((time / sequence.seconds).rem_euclid(1.0));
        ensure!(progress.is_finite(), "progress of {} is not a number", action.name);
        skeleton.pose(Some(&clip), sequence.time(progress))
    };
    let transform = Affine3A::from_scale_rotation_translation(
        Vec3::splat(outfit.skin.scale),
        Quat::from_rotation_z(person.heading.to_radians()),
        person.position.into(),
    );
    let joints = skeleton.joints(&pose);
    Ok(Figure { outfit, skeleton, pose, joints, transform })
}

/// Geometry of a part as it is uploaded.
pub fn geometry(part: &Part) -> Result<Geometry> {
    let mut geometry = part.mesh.archive.geometry(part.mesh.mesh, part.frame)?;
    if part.mirror {
        geometry.mirror();
    }
    Ok(geometry)
}

type MeshKey = (*const wse3_assets::Mesh, Option<i32>, bool);

/// Uploads each resource once, however many people share it.
#[derive(Default)]
struct Uploads {
    meshes: HashMap<MeshKey, MeshId>,
    materials: HashMap<*const wse3_assets::Material, MaterialId>,
    textures: HashMap<(PathBuf, bool), TextureId>,
}

impl Uploads {
    fn mesh(&mut self, renderer: &mut Renderer, part: &Part) -> Result<MeshId> {
        let key = (std::ptr::from_ref(part.mesh.mesh), part.frame, part.mirror);
        if let Some(&id) = self.meshes.get(&key) {
            return Ok(id);
        }
        let name = &part.mesh.mesh.name;
        let geometry = geometry(part).with_context(|| format!("mesh {name}"))?;
        let vertices: Vec<_> = geometry
            .vertices
            .iter()
            .map(|v| Vertex {
                position: v.position,
                normal: v.normal,
                tangent: v.tangent,
                uv: v.uv,
                color: v.color,
                joints: v.skin.bones,
                weights: v.skin.weights,
            })
            .collect();
        let id = renderer
            .create_mesh(&MeshData {
                vertices: &vertices,
                indices: Indices::U32(&geometry.indices),
                dynamic: false,
            })
            .with_context(|| format!("mesh {name}"))?;
        self.meshes.insert(key, id);
        Ok(id)
    }

    fn texture(
        &mut self,
        renderer: &mut Renderer,
        library: &Library,
        name: Option<&String>,
        usage: TextureUse,
    ) -> Result<Option<TextureId>> {
        let Some(name) = name else { return Ok(None) };
        let path = library.texture(name)?;
        let key = (path.to_owned(), usage == TextureUse::Color);
        if let Some(&id) = self.textures.get(&key) {
            return Ok(Some(id));
        }
        let id = renderer
            .create_texture(TextureSource::File(path), usage)
            .with_context(|| format!("texture {}", path.display()))?;
        self.textures.insert(key, id);
        Ok(Some(id))
    }

    fn material(
        &mut self,
        renderer: &mut Renderer,
        library: &Library,
        near: Located,
        name: &str,
    ) -> Result<MaterialId> {
        let source = library.material(near, name)?;
        let key = std::ptr::from_ref(source);
        if let Some(&id) = self.materials.get(&key) {
            return Ok(id);
        }
        // Alpha test references of the three margins that a material can ask for.
        let cutoff = [None, Some(8.0), Some(136.0), Some(251.0)][(source.flags >> 12 & 3) as usize];
        let base_color = source.diffuse.as_ref();
        let base_color = self.texture(renderer, library, base_color, TextureUse::Color)?;
        let normal = source.normal.as_ref();
        let normal = self.texture(renderer, library, normal, TextureUse::Data)?;
        let id = renderer.create_material(&Material {
            base_color,
            normal,
            alpha: match (source.flags >> 8 & 7, cutoff) {
                (1, _) => Alpha::Blend,
                (_, Some(cutoff)) => Alpha::Mask(cutoff / 256.0),
                _ => Alpha::Opaque,
            },
            ..Default::default()
        })?;
        self.materials.insert(key, id);
        Ok(id)
    }
}

/// Everything about a scene that stays the same from frame to frame, uploaded and ready to draw.
pub struct Stage<'a> {
    scene: &'a Scene,
    joints: Vec<Affine>,
    draws: Vec<Draw>,
}

fn linear(color: u32) -> [f32; 4] {
    let channel = |shift: u32| {
        let c = (color >> shift & 255) as f32 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    [channel(16), channel(8), channel(0), 1.0]
}

fn floor(renderer: &mut Renderer, side: f32) -> Result<Draw> {
    let half = side / 2.0;
    let vertices =
        [[-half, -half], [half, -half], [half, half], [-half, half]].map(|[x, y]| Vertex {
            position: [x, y, 0.0],
            normal: [0.0, 0.0, 1.0],
            tangent: [0.0; 4],
            uv: [0.0; 2],
            color: [255; 4],
            joints: [0; 4],
            weights: [0.0; 4],
        });
    let mesh = MeshData {
        vertices: &vertices,
        indices: Indices::U16(&[0, 1, 2, 0, 2, 3]),
        dynamic: false,
    };
    Ok(Draw {
        mesh: renderer.create_mesh(&mesh)?,
        material: renderer.create_material(&Material::default())?,
        transform: Affine::IDENTITY,
        color: [0.22, 0.21, 0.19, 1.0],
        joints: JointRange::default(),
        uv_offset: [0.0; 2],
    })
}

impl<'a> Stage<'a> {
    pub fn new(renderer: &mut Renderer, library: &Library, scene: &'a Scene) -> Result<Self> {
        let mut uploads = Uploads::default();
        let mut stage = Self { scene, joints: vec![], draws: vec![] };
        if scene.floor > 0.0 {
            stage.draws.push(floor(renderer, scene.floor)?);
        }
        for (i, person) in scene.people.iter().enumerate() {
            let figure = figure(library, person, scene.time);
            let figure = figure.with_context(|| format!("person {i}"))?;
            let joints =
                JointRange { first: stage.joints.len() as u32, count: figure.joints.len() as u32 };
            stage.joints.extend(figure.joints.iter().copied().map(Affine::from));
            for part in &figure.outfit.parts {
                let material = part.material.as_ref().unwrap_or(&part.mesh.mesh.material);
                let (transform, joints) = match part.bone {
                    Some(name) => {
                        let bone = figure.skeleton.bone(name);
                        let bone = bone.with_context(|| format!("no bone named {name}"))?;
                        (figure.transform * figure.pose[bone], JointRange::default())
                    }
                    None => (figure.transform, joints),
                };
                stage.draws.push(Draw {
                    mesh: uploads.mesh(renderer, part)?,
                    material: uploads.material(renderer, library, part.mesh, material)?,
                    transform: transform.into(),
                    color: linear(part.color),
                    joints,
                    uv_offset: [0.0; 2],
                });
            }
        }
        Ok(stage)
    }

    pub fn render(&self, renderer: &mut Renderer, target: TargetId) -> Result<Report> {
        let scene = self.scene;
        Ok(renderer.render(
            target,
            &Frame {
                camera: scene.camera(),
                lights: &scene.lights(),
                sky: scene.sky,
                ground: scene.ground,
                fog: scene.fog(),
                background: scene.background,
                time: scene.time,
                output: scene.output(),
                joints: &self.joints,
                draws: &self.draws,
            },
        )?)
    }
}
