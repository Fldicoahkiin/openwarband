//! Meshes, materials and textures of the game on their way to the renderer.
//!
//! A [`Catalog`] collects what a scene needs, each thing once, without opening files. [`load`] then
//! reads and decodes on worker threads, and hands everything to the renderer on the calling thread,
//! a few megabytes at a time.

use crate::looks::{Kept, Small};
use anyhow::{Context, Result};
use glam::Vec3;
use openwarband_assets::{Error, Geometry, Library, Located, Part};
use openwarband_render::{
    Alpha, Cover, CoverSurface, Image, Indices, Material, MaterialId, MeshData, MeshId,
    PixelFormat, Renderer, TextureId, TextureSource, TextureUse, Vertex, from_highlight,
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

/// Share of light that iron and steel reflect. The game's highlights are often as bright as if it
/// were several times as much.
const STEEL: f32 = 0.6;

/// Flag of materials whose surfaces are as bright on every side. Leaves and grass have it.
const EVEN_LIGHT: u32 = 0x40;
/// Shares of the sun that leaves show of trees and of smaller plants, and of that what is still there in
/// the shadow of others. All leaves face straight up. From four pictures of two villages.
const TREES: [f32; 2] = [0.46, 0.18];
const PLANTS: [f32; 2] = [0.61, 0.28];
/// The shader and the way of blending of one material, that of rugs of straw. Pictures show it as
/// bright as any other out of doors, and twice as bright in a room. Nobody knows why.
const TWICE: (&str, u32) = ("tex_mul_color_alpha", 7);
/// Shader of large pieces such as walls. Of all lamps, only the one that shines brightest on the place
/// of a piece reaches it, as pictures of a tavern and a castle show piece by piece.
const ONE_LAMP: &str = "bump_static";
/// How corner colours count for ambient light. In the shade of those pictures they do with a power of
/// 1.5 of their sRGB values, and with 2.2 for lamps and for the sun.
const AMBIENT_POWER: f32 = 1.5 / 2.2;
/// Flag of materials for coarse levels of detail.
const COARSE: u32 = 0x8_0000;

#[derive(Clone, Debug, Default)]
pub struct MeshContent {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

/// A sphere around a mesh.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sphere {
    pub center: Vec3,
    pub radius: f32,
}

/// A vertex without a skeleton or a place for a normal map.
pub fn vertex(position: Vec3, normal: Vec3, uv: [f32; 2]) -> Vertex {
    Vertex {
        position: position.into(),
        normal: normal.into(),
        tangent: [0.0; 4],
        uv,
        color: [255; 4],
        joints: [0; 4],
        weights: [0.0; 4],
    }
}

impl MeshContent {
    pub(crate) fn sphere(&self) -> Sphere {
        let points = || self.vertices.iter().map(|v| Vec3::from(v.position));
        let start = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        let (low, high) = points().fold(start, |(low, high), p| (low.min(p), high.max(p)));
        let center = (low + high) * 0.5;
        Sphere { center, radius: points().map(|p| p.distance(center)).fold(0.0, f32::max) }
    }
}

/// Where a mesh comes from.
#[derive(Clone)]
pub enum MeshSource<'a> {
    Game {
        mesh: Located<'a>,
        frame: Option<i32>,
        mirror: bool,
        /// Lit from above on every side, as the game does with leaves.
        even: bool,
        /// For places that mirror, which turn the front of a triangle to its back.
        turned: bool,
    },
    Made(MeshContent),
}

pub struct MeshEntry<'a> {
    pub name: String,
    pub source: MeshSource<'a>,
}

fn vertices(geometry: &Geometry) -> Vec<Vertex> {
    let vertex = |v: &openwarband_assets::Vertex| Vertex {
        position: v.position,
        normal: v.normal,
        tangent: v.tangent,
        uv: v.uv,
        color: v.color,
        joints: v.skin.bones,
        weights: v.skin.weights,
    };
    geometry.vertices.iter().map(vertex).collect()
}

impl MeshSource<'_> {
    pub fn content(self) -> Result<MeshContent> {
        match self {
            Self::Made(content) => Ok(content),
            Self::Game { mesh, frame, mirror, even, turned } => {
                let mut geometry = mesh.archive.geometry(mesh.mesh, frame)?;
                if mirror {
                    geometry.mirror();
                }
                let mut vertices = vertices(&geometry);
                if even {
                    for vertex in &mut vertices {
                        (vertex.normal, vertex.tangent) = ([0.0, 0.0, 1.0], [0.0; 4]);
                    }
                }
                if turned {
                    geometry.indices.as_chunks_mut::<3>().0.iter_mut().for_each(|t| t.swap(1, 2));
                    vertices.iter_mut().for_each(|vertex| vertex.tangent[3] *= -1.0);
                }
                Ok(MeshContent { vertices, indices: geometry.indices })
            }
        }
    }
}

type MeshKey = (*const openwarband_assets::Mesh, Option<i32>, bool, bool);

#[derive(Clone)]
pub enum TextureEntry {
    File(PathBuf),
    /// RGBA, 8 bits each
    Pixels {
        size: [u32; 2],
        pixels: Vec<u8>,
    },
}

/// What a scene needs. Handles in it are positions in its own lists.
pub struct Catalog<'a> {
    pub library: &'a Library,
    pub meshes: Vec<MeshEntry<'a>>,
    /// With their names. That of the ground is empty: the kind of ground at a place is its name.
    pub materials: Vec<(String, Material)>,
    pub textures: Vec<(TextureEntry, TextureUse)>,
    /// Whether it is for a room.
    pub indoors: bool,
    /// Materials that a single lamp shines on.
    pub one_lamp: HashSet<MaterialId>,
    /// Names that something asked for and nothing has, with how often.
    pub missing: BTreeMap<String, u32>,
    mesh_ids: HashMap<MeshKey, MeshId>,
    material_ids: HashMap<(*const openwarband_assets::Material, bool), MaterialId>,
    texture_ids: HashMap<(PathBuf, bool), TextureId>,
}

impl<'a> Catalog<'a> {
    pub fn new(library: &'a Library) -> Self {
        Self {
            library,
            meshes: vec![],
            materials: vec![],
            textures: vec![],
            indoors: false,
            one_lamp: HashSet::new(),
            missing: BTreeMap::new(),
            mesh_ids: HashMap::new(),
            material_ids: HashMap::new(),
            texture_ids: HashMap::new(),
        }
    }

    /// `None` for what the game's files do not have, which goes on the list. Other errors stay.
    pub fn found<T>(&mut self, result: openwarband_assets::Result<T>) -> Result<Option<T>> {
        match result {
            Ok(value) => Ok(Some(value)),
            Err(Error::Missing { kind, name }) => {
                *self.missing.entry(format!("{kind} {name}")).or_default() += 1;
                Ok(None)
            }
            Err(error) => Err(error.into()),
        }
    }

    pub fn made(&mut self, name: &str, content: MeshContent) -> MeshId {
        self.meshes.push(MeshEntry { name: name.into(), source: MeshSource::Made(content) });
        MeshId(self.meshes.len() as u32 - 1)
    }

    pub fn mesh(&mut self, part: &Part<'a>) -> MeshId {
        self.placed_mesh(part, false)
    }

    /// A mesh for a place that mirrors, or for any other.
    pub fn placed_mesh(&mut self, part: &Part<'a>, turned: bool) -> MeshId {
        let (mesh, frame, mirror) = (part.mesh, part.frame, part.mirror);
        let material = self.library.material(mesh, &mesh.mesh.material);
        let even = material.is_ok_and(|material| material.flags & EVEN_LIGHT != 0);
        *self.mesh_ids.entry((mesh.mesh, frame, mirror, turned)).or_insert_with(|| {
            let source = MeshSource::Game { mesh, frame, mirror, even, turned };
            self.meshes.push(MeshEntry { name: mesh.mesh.name.clone(), source });
            MeshId(self.meshes.len() as u32 - 1)
        })
    }

    pub fn texture(&mut self, name: &str, usage: TextureUse) -> Result<Option<TextureId>> {
        let Some(path) = self.found(self.library.texture(name).map(Path::to_owned))? else {
            return Ok(None);
        };
        let key = (path, usage == TextureUse::Color);
        Ok(Some(*self.texture_ids.entry(key).or_insert_with_key(|(path, _)| {
            self.textures.push((TextureEntry::File(path.clone()), usage));
            TextureId(self.textures.len() as u32 - 1)
        })))
    }

    pub fn pixels(&mut self, size: [u32; 2], pixels: Vec<u8>, usage: TextureUse) -> TextureId {
        self.textures.push((TextureEntry::Pixels { size, pixels }, usage));
        TextureId(self.textures.len() as u32 - 1)
    }

    fn named(&mut self, name: Option<&String>, usage: TextureUse) -> Result<Option<TextureId>> {
        name.map_or(Ok(None), |name| self.texture(name, usage))
    }

    /// The material of a mesh, `worn` if people wear it. Plain where the files have none.
    pub fn material(&mut self, near: Located<'a>, name: &str, worn: bool) -> Result<MaterialId> {
        let Some(source) = self.found(self.library.material(near, name))? else {
            return Ok(self.add_material(name, Material::default()));
        };
        let key = (std::ptr::from_ref(source), worn);
        if let Some(&id) = self.material_ids.get(&key) {
            return Ok(id);
        }
        // Alpha test references of the three margins that a material can ask for.
        let cutoff = [None, Some(8.0), Some(136.0), Some(251.0)][(source.flags >> 12 & 3) as usize];
        // Materials of skin keep an aged face and its normal map in the slots that hold a second
        // texture and the reflectance elsewhere.
        let skin = source.shader.starts_with("faceshader");
        let specular = source.specular.as_ref().filter(|_| !skin);
        let even = source.flags & EVEN_LIGHT != 0;
        let [direct, through] = match source.shader.as_str() {
            "flora_shader" => TREES,
            _ if even => PLANTS,
            _ => [1.0, 0.0],
        };
        let twice = (source.shader.as_str(), source.flags >> 8 & 7) == TWICE;
        let bright = if twice && self.indoors { 2.0 } else { 1.0 };
        let plain = Material::default();
        // The game shows no highlight without a map, whatever the numbers say, and mirrors nothing there.
        // With normals that all point up, leaves would mirror the sky for an eye below them.
        let (reflectance, roughness) = match specular {
            Some(_) if !even => from_highlight(source.gloss, source.specular_color),
            _ => ([0.0; 3], plain.roughness),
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
                // Coarse levels of weapons and shields, whose alpha has nothing to do with it.
                (1, None) if source.flags & COARSE != 0 => Alpha::Opaque,
                (1, _) => Alpha::Blend,
                (2 | 4, _) => Alpha::Add,
                (3, _) => Alpha::Multiply,
                (_, Some(cutoff)) => Alpha::Mask(cutoff / 256.0),
                _ => Alpha::Opaque,
            },
            margin: cutoff.map_or(0.0, |cutoff| cutoff / 256.0),
            unlit: source.flags & 2 != 0,
            color: [bright, bright, bright, 1.0],
            direct,
            through,
            ambient_power: if worn { 1.0 } else { AMBIENT_POWER },
            writes_depth: source.flags & 8 == 0,
            ..plain
        };
        let id = self.add_material(name, material);
        self.material_ids.insert(key, id);
        if source.shader == ONE_LAMP {
            self.one_lamp.insert(id);
        }
        Ok(id)
    }

    pub fn add_material(&mut self, name: &str, material: Material) -> MaterialId {
        self.materials.push((name.to_owned(), material));
        MaterialId(self.materials.len() as u32 - 1)
    }
}

/// How long loading took, and how much there was.
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct LoadReport {
    pub meshes: usize,
    pub triangles: usize,
    pub materials: usize,
    pub textures: usize,
    pub megabytes: f64,
    /// Frames that the uploads were spread over.
    pub frames: u32,
    /// Milliseconds from the start until everything was there.
    pub milliseconds: f64,
    /// The longest that the calling thread worked on uploads in one frame.
    pub longest_frame: f64,
    pub threads: usize,
}

/// A scene's resources on a renderer, in the order of its catalog.
#[derive(Default)]
pub struct Loaded {
    pub meshes: Vec<MeshId>,
    pub spheres: Vec<Sphere>,
    pub materials: Vec<MaterialId>,
    pub textures: Vec<TextureId>,
    /// Meshes that somebody wants to have, and what there is to say about their textures.
    pub contents: Vec<Option<Arc<MeshContent>>>,
    pub kept: Vec<Option<Kept>>,
    /// In place of textures that could not be read.
    white: Option<TextureId>,
    pub report: LoadReport,
}

impl Loaded {
    pub fn destroy(self, renderer: &mut Renderer) -> openwarband_render::Result<()> {
        self.materials.into_iter().try_for_each(|id| renderer.destroy_material(id))?;
        let textures = self.textures.into_iter().filter(|&id| Some(id) != self.white);
        textures.chain(self.white).try_for_each(|id| renderer.destroy_texture(id))?;
        self.meshes.into_iter().try_for_each(|id| renderer.destroy_mesh(id))
    }
}

enum Job<'a> {
    Mesh(MeshEntry<'a>),
    Texture(TextureEntry, TextureUse),
}

enum Done {
    Mesh(MeshContent, Sphere),
    Texture(Vec<u8>, Small, TextureUse),
    Pixels([u32; 2], Vec<u8>, TextureUse),
}

impl Job<'_> {
    fn run(self) -> Result<Done> {
        match self {
            Self::Mesh(MeshEntry { name, source }) => {
                let content = source.content().with_context(|| format!("mesh {name}"))?;
                let sphere = content.sphere();
                Ok(Done::Mesh(content, sphere))
            }
            Self::Texture(TextureEntry::Pixels { size, pixels }, usage) => {
                Ok(Done::Pixels(size, pixels, usage))
            }
            Self::Texture(TextureEntry::File(path), usage) => {
                let bytes = std::fs::read(&path);
                let bytes = bytes.with_context(|| format!("texture {}", path.display()))?;
                // Damaged files are found here, where nobody waits.
                let image = Image::dds(&bytes);
                let image = image.with_context(|| format!("texture {}", path.display()))?;
                Ok(Done::Texture(bytes, Small::new(&image, usage), usage))
            }
        }
    }
}

/// How the uploads are spread.
#[derive(Clone, Copy, Debug)]
pub struct Pace {
    /// Time of the calling thread for each frame. A single large texture may take longer.
    pub per_frame: Duration,
}

/// Loads everything in a catalog, and keeps the meshes that `wanted` names. `frame` runs whenever a
/// frame's share of the uploads is done, and may draw what is there. Files that are damaged go on the
/// list of what is missing.
pub fn load(
    renderer: &mut Renderer,
    catalog: &mut Catalog,
    wanted: &HashSet<MeshId>,
    pace: Pace,
    mut frame: impl FnMut(&mut Renderer) -> Result<()>,
) -> Result<Loaded> {
    let start = Instant::now();
    let white = renderer.create_texture(
        TextureSource::Pixels { size: [1, 1], format: PixelFormat::Rgba8, levels: &[&[255; 4]] },
        TextureUse::Color,
    )?;
    let textures = catalog.textures.iter();
    let mut jobs: Vec<_> =
        textures.map(|(texture, usage)| Job::Texture(texture.clone(), *usage)).collect();
    jobs.extend(catalog.meshes.drain(..).map(Job::Mesh));
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    let mut report = LoadReport {
        meshes: jobs.len() - catalog.textures.len(),
        materials: catalog.materials.len(),
        textures: catalog.textures.len(),
        threads,
        ..Default::default()
    };
    let jobs = Mutex::new(jobs.into_iter().enumerate());
    let mut out = Loaded::default();
    let mut meshes = vec![];
    // Few enough that finished work does not pile up in memory while the calling thread is behind.
    let (sender, receiver) = mpsc::sync_channel(threads * 4);
    let missing = &mut catalog.missing;
    std::thread::scope(|scope| -> Result<()> {
        for _ in 0..threads {
            let (sender, jobs) = (sender.clone(), &jobs);
            scope.spawn(move || {
                let next = || jobs.lock().ok()?.next();
                while let Some((i, job)) = next() {
                    let texture = matches!(job, Job::Texture(..));
                    // The other end goes away when something failed.
                    if sender.send((i, texture, job.run())).is_err() {
                        break;
                    }
                }
            });
        }
        drop(sender);
        let mut spent = Duration::ZERO;
        let mut close = |spent: &mut Duration, renderer: &mut Renderer| {
            report.longest_frame = report.longest_frame.max(spent.as_secs_f64() * 1000.0);
            report.frames += 1;
            *spent = Duration::ZERO;
            frame(renderer)
        };
        // Handles come out in the order of the catalog, whichever thread is first. They decide on
        // the order of draws, and so on which of two surfaces in the same place is seen.
        let mut early = BTreeMap::new();
        let mut next = 0;
        for (i, texture, done) in receiver {
            early.insert(i, (texture, done));
            while let Some((texture, done)) = early.remove(&next) {
                next += 1;
                let begin = Instant::now();
                match done {
                    Ok(Done::Mesh(content, sphere)) => {
                        let data = MeshData {
                            vertices: &content.vertices,
                            indices: Indices::U32(&content.indices),
                            dynamic: false,
                        };
                        meshes.push(Some(renderer.create_mesh(&data)?));
                        out.spheres.push(sphere);
                        report.triangles += content.indices.len() / 3;
                        let bytes = size_of_val(&content.vertices[..]) + content.indices.len() * 4;
                        report.megabytes += bytes as f64 / 1e6;
                        let id = MeshId(out.contents.len() as u32);
                        out.contents.push(wanted.contains(&id).then(|| Arc::new(content)));
                    }
                    Ok(Done::Texture(bytes, small, usage)) => {
                        out.kept.push(Some(Kept::Small(small)));
                        let texture = TextureSource::Dds(&bytes);
                        out.textures.push(renderer.create_texture(texture, usage)?);
                        report.megabytes += bytes.len() as f64 / 1e6;
                    }
                    Ok(Done::Pixels(size, pixels, usage)) => {
                        let format = PixelFormat::Rgba8;
                        let texture = TextureSource::Pixels { size, format, levels: &[&pixels] };
                        out.textures.push(renderer.create_texture(texture, usage)?);
                        report.megabytes += pixels.len() as f64 / 1e6;
                        out.kept.push(Some(Kept::Pixels { size, pixels }));
                    }
                    Err(error) => {
                        *missing.entry(format!("damaged {error:#}")).or_default() += 1;
                        if texture {
                            out.textures.push(white);
                            out.kept.push(None);
                        } else {
                            meshes.push(None);
                            out.contents.push(None);
                            out.spheres.push(Sphere::default());
                        }
                    }
                }
                spent += begin.elapsed();
                if spent >= pace.per_frame {
                    close(&mut spent, renderer)?;
                }
            }
        }
        close(&mut spent, renderer)
    })?;
    // A mesh that could not be read is drawn as nothing.
    let nothing = MeshData {
        vertices: &[vertex(Vec3::ZERO, Vec3::Z, [0.0; 2]); 3],
        indices: Indices::U16(&[0, 1, 2]),
        dynamic: false,
    };
    for mesh in meshes {
        out.meshes.push(match mesh {
            Some(mesh) => mesh,
            None => renderer.create_mesh(&nothing)?,
        });
    }
    let made = |id: Option<TextureId>| id.map(|id| out.textures[id.0 as usize]);
    for (_, material) in &catalog.materials {
        let cover = material.cover.map(|cover| Cover {
            mask: out.textures[cover.mask.0 as usize],
            surfaces: cover.surfaces.map(|surface| {
                surface.map(|surface| CoverSurface {
                    base_color: out.textures[surface.base_color.0 as usize],
                    normal: made(surface.normal),
                    ..surface
                })
            }),
            ..cover
        });
        let material = Material {
            base_color: made(material.base_color),
            normal: made(material.normal),
            specular: made(material.specular),
            cover,
            ..*material
        };
        out.materials.push(renderer.create_material(&material)?);
    }
    out.white = Some(white);
    report.milliseconds = start.elapsed().as_secs_f64() * 1000.0;
    out.report = report;
    Ok(out)
}
