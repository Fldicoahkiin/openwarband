//! Turns a scene into resources and draws for the renderer.

use crate::{
    scene::{Person, Prop, Scene},
    sky,
};
use anyhow::{Context, Result, ensure};
use glam::{Affine3A, Quat, Vec3};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};
use wse3_assets::{Clip, Geometry, Library, Located, Outfit, Part, Skeleton};
use wse3_render::{
    Affine, Alpha, Draw, Frame, Indices, JointRange, Material, MaterialId, MeshData, MeshId,
    PixelFormat, Previous, Renderer, Report, SkyMap, TargetId, TextureId, TextureSource,
    TextureUse, Vertex, from_highlight,
};

/// How a person moves.
struct Motion {
    clip: Clip,
    /// Position in the clip at a share of the sequence, by first and last.
    range: [f32; 2],
    seconds: f32,
}

/// A person in the scene, before anything is drawn.
pub struct Figure<'a> {
    pub outfit: Outfit<'a>,
    pub skeleton: &'a Skeleton,
    motion: Option<Motion>,
    progress: Option<f32>,
    pub transform: Affine3A,
}

/// A person at one moment.
pub struct Pose {
    /// Bone space to model space.
    pub world: Vec<Affine3A>,
    /// Rest pose to pose, in model space. This is what the graphics card gets.
    pub joints: Vec<Affine3A>,
}

impl<'a> Figure<'a> {
    pub fn new(library: &'a Library, person: &Person) -> Result<Self> {
        let skin = match person.skin.as_str() {
            "" => &library.skins.first().context("the module has no skins")?.name,
            name => name,
        };
        let items: Vec<_> = person.items.iter().map(String::as_str).collect();
        let outfit = library.dress(skin, &items)?;
        let skeleton = library.skeleton(&outfit.skin.skeleton)?;
        let motion = match person.action.as_str() {
            "" => None,
            name => Some(motion(library, skeleton, name, person.variant)?),
        };
        if let Some(progress) = person.progress {
            ensure!(progress.is_finite(), "progress of {} is not a number", person.action);
        }
        let transform = Affine3A::from_scale_rotation_translation(
            Vec3::splat(outfit.skin.scale),
            Quat::from_rotation_z(person.heading.to_radians()),
            person.position.into(),
        );
        Ok(Self { outfit, skeleton, motion, progress: person.progress, transform })
    }

    pub fn pose(&self, time: f32) -> Pose {
        let world = match &self.motion {
            None => self.skeleton.pose(None, 0.0),
            Some(motion) => {
                let progress =
                    self.progress.unwrap_or_else(|| (time / motion.seconds).rem_euclid(1.0));
                let [first, last] = motion.range;
                self.skeleton.pose(Some(&motion.clip), first + (last - first) * progress)
            }
        };
        let joints = self.skeleton.joints(&world);
        Pose { world, joints }
    }
}

fn motion(library: &Library, skeleton: &Skeleton, name: &str, variant: usize) -> Result<Motion> {
    let action = library.action(name)?;
    let sequence = action
        .sequences
        .get(variant)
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
    ensure!(sequence.seconds > 0.0, "{name} takes no time");
    let range = [sequence.time(0.0), sequence.time(1.0)];
    Ok(Motion { clip, range, seconds: sequence.seconds })
}

/// Geometry of a part as it is uploaded.
pub fn geometry(part: &Part) -> Result<Geometry> {
    let mut geometry = part.mesh.archive.geometry(part.mesh.mesh, part.frame)?;
    if part.mirror {
        geometry.mirror();
    }
    Ok(geometry)
}

/// What a draw's transform hangs from.
#[derive(Clone, Copy)]
enum Anchor {
    World(Affine3A),
    Person(usize),
    /// A person's bone.
    Bone(usize, usize),
}

pub struct MeshContent {
    pub name: String,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

/// Everything a scene uploads and draws. The handles in it are positions in its own lists.
#[derive(Default)]
pub struct Content<'a> {
    figures: Vec<Figure<'a>>,
    anchors: Vec<Anchor>,
    pub meshes: Vec<MeshContent>,
    pub textures: Vec<(PathBuf, TextureUse)>,
    pub materials: Vec<Material>,
    /// Complete but for the transforms.
    draws: Vec<Draw>,
}

/// The parts of a frame that change with time.
pub struct Moment {
    pub draws: Vec<Draw>,
    pub transforms: Vec<Affine>,
    pub joints: Vec<Affine>,
}

/// Share of light that iron and steel reflect. The game's highlights are often as bright as if it
/// were several times as much.
const STEEL: f32 = 0.6;

type MeshKey = (*const wse3_assets::Mesh, Option<i32>, bool);

/// Adds each resource once, however many people share it.
struct Builder<'a> {
    library: &'a Library,
    content: Content<'a>,
    meshes: HashMap<MeshKey, MeshId>,
    materials: HashMap<(*const wse3_assets::Material, bool), MaterialId>,
    textures: HashMap<(PathBuf, bool), TextureId>,
}

impl Builder<'_> {
    fn mesh(&mut self, part: &Part) -> Result<MeshId> {
        let key = (std::ptr::from_ref(part.mesh.mesh), part.frame, part.mirror);
        if let Some(&id) = self.meshes.get(&key) {
            return Ok(id);
        }
        let name = part.mesh.mesh.name.clone();
        let geometry = geometry(part).with_context(|| format!("mesh {name}"))?;
        let vertices = geometry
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
        let id = MeshId(self.content.meshes.len() as u32);
        self.content.meshes.push(MeshContent { name, vertices, indices: geometry.indices });
        self.meshes.insert(key, id);
        Ok(id)
    }

    fn texture(&mut self, path: &Path, usage: TextureUse) -> TextureId {
        let key = (path.to_owned(), usage == TextureUse::Color);
        *self.textures.entry(key).or_insert_with(|| {
            self.content.textures.push((path.to_owned(), usage));
            TextureId(self.content.textures.len() as u32 - 1)
        })
    }

    fn named(&mut self, name: Option<&String>, usage: TextureUse) -> Result<Option<TextureId>> {
        let Some(name) = name else { return Ok(None) };
        let path = self.library.texture(name)?;
        Ok(Some(self.texture(path, usage)))
    }

    /// `worn` for what people wear.
    fn material(&mut self, near: Located, name: &str, worn: bool) -> Result<MaterialId> {
        let source = self.library.material(near, name)?;
        let key = (std::ptr::from_ref(source), worn);
        if let Some(&id) = self.materials.get(&key) {
            return Ok(id);
        }
        // Alpha test references of the three margins that a material can ask for.
        let cutoff = [None, Some(8.0), Some(136.0), Some(251.0)][(source.flags >> 12 & 3) as usize];
        // Materials of skin keep an aged face and its normal map in the slots that hold a second
        // texture and the reflectance elsewhere.
        let skin = source.shader.starts_with("faceshader");
        let specular = source.specular.as_ref().filter(|_| !skin);
        let plain = Material::default();
        // The game shows no highlight without a map, whatever the numbers say.
        let (reflectance, roughness) = match specular {
            Some(_) => from_highlight(source.gloss, source.specular_color),
            None => (plain.reflectance, plain.roughness),
        };
        let material = Material {
            base_color: self.named(source.diffuse.as_ref(), TextureUse::Color)?,
            normal: self.named(source.normal.as_ref(), TextureUse::Data)?,
            specular: self.named(specular, TextureUse::Color)?,
            reflectance,
            reflectance_limit: STEEL,
            roughness,
            alpha: match (source.flags >> 8 & 7, cutoff) {
                // Clothes blend at their hems. As masks they still hide what is behind them, and
                // temporal antialiasing smooths the hem.
                (1, _) if worn => Alpha::Mask(0.5),
                (1, _) => Alpha::Blend,
                (2 | 4, _) => Alpha::Add,
                (3, _) => Alpha::Multiply,
                (_, Some(cutoff)) => Alpha::Mask(cutoff / 256.0),
                _ => Alpha::Opaque,
            },
            unlit: source.flags & 2 != 0,
            writes_depth: source.flags & 8 == 0,
            ..plain
        };
        let id = MaterialId(self.content.materials.len() as u32);
        self.content.materials.push(material);
        self.materials.insert(key, id);
        Ok(id)
    }

    fn draw(&mut self, anchor: Anchor, draw: Draw) {
        self.content.anchors.push(anchor);
        self.content.draws.push(draw);
    }

    fn floor(&mut self, side: f32) {
        let half = side / 2.0;
        let corners = [[-half, -half], [half, -half], [half, half], [-half, half]];
        let vertex = |[x, y]: [f32; 2]| Vertex {
            position: [x, y, 0.0],
            normal: [0.0, 0.0, 1.0],
            tangent: [0.0; 4],
            uv: [0.0; 2],
            color: [255; 4],
            joints: [0; 4],
            weights: [0.0; 4],
        };
        self.content.meshes.push(MeshContent {
            name: "floor".into(),
            vertices: corners.map(vertex).to_vec(),
            indices: vec![0, 1, 2, 0, 2, 3],
        });
        self.content.materials.push(Material { roughness: 0.9, ..Default::default() });
        let mut draw = plain(MeshId(0), MaterialId(0));
        draw.color = [0.22, 0.21, 0.19, 1.0];
        self.draw(Anchor::World(Affine3A::IDENTITY), draw);
    }

    fn prop(&mut self, prop: &Prop) -> Result<()> {
        let turn = Quat::from_rotation_z(prop.heading.to_radians());
        let place = Affine3A::from_rotation_translation(turn, prop.position.into());
        for mesh in self.library.meshes(&prop.mesh)? {
            let part =
                Part { mesh, bone: None, frame: None, mirror: false, material: None, color: !0 };
            let draw = plain(self.mesh(&part)?, self.material(mesh, &mesh.mesh.material, false)?);
            self.draw(Anchor::World(place), draw);
        }
        Ok(())
    }
}

fn plain(mesh: MeshId, material: MaterialId) -> Draw {
    Draw {
        mesh,
        material,
        transform: Affine::IDENTITY,
        color: [1.0; 4],
        joints: JointRange::default(),
        uv_offset: [0.0; 2],
    }
}

fn linear(color: u32) -> [f32; 4] {
    let channel = |shift: u32| {
        let c = (color >> shift & 255) as f32 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    [channel(16), channel(8), channel(0), 1.0]
}

impl<'a> Content<'a> {
    pub fn new(library: &'a Library, scene: &Scene) -> Result<Self> {
        let mut builder = Builder {
            library,
            content: Content::default(),
            meshes: HashMap::new(),
            materials: HashMap::new(),
            textures: HashMap::new(),
        };
        if scene.floor > 0.0 {
            builder.floor(scene.floor);
        }
        for prop in &scene.props {
            builder.prop(prop)?;
        }
        let mut joint = 0;
        for (i, person) in scene.people.iter().enumerate() {
            let figure = Figure::new(library, person).with_context(|| format!("person {i}"))?;
            let joints = JointRange { first: joint, count: figure.skeleton.bones.len() as u32 };
            joint += joints.count;
            for part in &figure.outfit.parts {
                let material = part.material.as_ref().unwrap_or(&part.mesh.mesh.material);
                let mut draw =
                    plain(builder.mesh(part)?, builder.material(part.mesh, material, true)?);
                draw.color = linear(part.color);
                let anchor = match part.bone {
                    Some(name) => {
                        let bone = figure.skeleton.bone(name);
                        Anchor::Bone(i, bone.with_context(|| format!("no bone named {name}"))?)
                    }
                    None => {
                        draw.joints = joints;
                        Anchor::Person(i)
                    }
                };
                builder.draw(anchor, draw);
            }
            builder.content.figures.push(figure);
        }
        Ok(builder.content)
    }

    pub fn moment(&self, time: f32) -> Moment {
        let poses: Vec<_> = self.figures.iter().map(|figure| figure.pose(time)).collect();
        let transform = |anchor: &Anchor| match *anchor {
            Anchor::World(place) => place,
            Anchor::Person(i) => self.figures[i].transform,
            Anchor::Bone(i, bone) => self.figures[i].transform * poses[i].world[bone],
        };
        let transforms: Vec<Affine> =
            self.anchors.iter().map(|anchor| transform(anchor).into()).collect();
        let place = |(draw, &transform): (&Draw, &Affine)| Draw { transform, ..*draw };
        let draws = self.draws.iter().zip(&transforms).map(place).collect();
        let joints = poses.iter().flat_map(|pose| &pose.joints).copied().map(Affine::from);
        Moment { draws, transforms, joints: joints.collect() }
    }
}

/// A scene on a renderer, ready to draw at any time.
pub struct Stage<'a> {
    scene: &'a Scene,
    content: Content<'a>,
    sky_map: Option<SkyMap>,
}

impl<'a> Stage<'a> {
    pub fn new(renderer: &mut Renderer, library: &'a Library, scene: &'a Scene) -> Result<Self> {
        let mut content = Content::new(library, scene)?;
        let mut textures = vec![];
        for (path, usage) in &content.textures {
            let made = renderer.create_texture(TextureSource::File(path), *usage);
            textures.push(made.with_context(|| format!("texture {}", path.display()))?);
        }
        let mut materials = vec![];
        for material in &content.materials {
            let made = |id: Option<TextureId>| id.map(|id| textures[id.0 as usize]);
            materials.push(renderer.create_material(&Material {
                base_color: made(material.base_color),
                normal: made(material.normal),
                specular: made(material.specular),
                ..*material
            })?);
        }
        let mut meshes = vec![];
        for mesh in &content.meshes {
            let data = MeshData {
                vertices: &mesh.vertices,
                indices: Indices::U32(&mesh.indices),
                dynamic: false,
            };
            let made = renderer.create_mesh(&data);
            meshes.push(made.with_context(|| format!("mesh {}", mesh.name))?);
        }
        for draw in &mut content.draws {
            draw.mesh = meshes[draw.mesh.0 as usize];
            draw.material = materials[draw.material.0 as usize];
        }
        let sky_map = match &scene.sky_map {
            None => None,
            Some(map) => {
                let pixels = sky::panorama(library, &map.mesh)?;
                let source = TextureSource::Pixels {
                    size: sky::SIZE,
                    format: PixelFormat::Rgba8,
                    levels: &[&pixels],
                };
                Some(SkyMap {
                    texture: renderer.create_texture(source, TextureUse::Color)?,
                    strength: map.strength,
                    turn: map.turn.to_radians(),
                    visible: map.visible,
                })
            }
        };
        Ok(Self { scene, content, sky_map })
    }

    /// Draws one frame. `before` is the time of the frame before it, if there was one.
    pub fn render(
        &self,
        renderer: &mut Renderer,
        target: TargetId,
        index: u32,
        time: f32,
        before: Option<f32>,
    ) -> Result<Report> {
        let scene = self.scene;
        let now = self.content.moment(time);
        let before = before.map(|time| self.content.moment(time));
        let previous =
            before.as_ref().map(|m| Previous { transforms: &m.transforms, joints: &m.joints });
        Ok(renderer.render(
            target,
            &Frame {
                lights: &scene.lights(),
                sky: scene.sky,
                ground: scene.ground,
                sky_map: self.sky_map,
                fog: scene.fog(),
                background: scene.background,
                time,
                index,
                effects: scene.effects(),
                output: scene.output(),
                joints: &now.joints,
                draws: &now.draws,
                order: scene.order(),
                previous,
                ..Frame::new(scene.camera())
            },
        )?)
    }
}
