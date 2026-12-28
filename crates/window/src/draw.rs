//! From what plugins have put into the world to a picture.

use crate::{
    models::{Library, Loaded},
    yard::Yard,
};
use anyhow::Result;
use glam::{Affine3A, Vec3};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use wse3_play::{Blend, BodyId, Figure, World};
use wse3_render::{
    Affine, Alpha, Camera, DeviceOptions, Draw, Effects, Fog, Frame, Indices, JointRange, Light,
    LightKind, Material, MaterialId, MeshData, MeshId, Output, PixelFormat, Previous, Renderer,
    ScreenId, Shadows, TargetDesc, TargetFormat, TargetId, TextureId, TextureSource, TextureUse,
    TransparentOrder, Vertex,
};

/// A surface on the graphics card.
#[derive(Clone)]
struct Piece {
    mesh: MeshId,
    material: MaterialId,
    tied: Option<Rc<[(usize, Affine3A)]>>,
}

type Pieces = Rc<Vec<Piece>>;

/// Where a body was in the picture before.
struct Seen {
    cuts: u64,
    first: usize,
    count: usize,
}

/// Triangles that change from picture to picture.
struct Slot {
    mesh: MeshId,
    capacity: usize,
}

pub struct Drawer {
    renderer: Renderer,
    target: TargetId,
    size: [u32; 2],
    screen: Option<ScreenId>,
    library: Library,
    files: HashMap<PathBuf, (Rc<Loaded>, Pieces)>,
    /// Figures that a script described. The key is the address of what is kept beside it.
    figures: HashMap<usize, (Arc<Figure>, Pieces)>,
    yard: Option<Pieces>,
    slots: Vec<Slot>,
    inks: [MaterialId; 3],
    seen: HashMap<BodyId, Seen>,
    transforms: HashMap<u64, Affine>,
    joints: Vec<Affine>,
    index: u32,
}

/// Draws and what they need, in the making.
#[derive(Default)]
struct List {
    draws: Vec<Draw>,
    /// Names draws from picture to picture.
    names: Vec<u64>,
    joints: Vec<Affine>,
    before: Vec<Affine>,
}

impl List {
    fn add(&mut self, name: u64, pieces: &[Piece], transform: Affine, joints: JointRange) {
        for (i, piece) in pieces.iter().enumerate() {
            self.names.push(name << 16 | i as u64);
            self.draws.push(Draw {
                mesh: piece.mesh,
                material: piece.material,
                transform,
                color: [1.0; 4],
                joints,
                uv_offset: [0.0; 2],
            });
        }
    }
}

impl Drawer {
    pub fn new(options: &DeviceOptions, size: [u32; 2], library: Library) -> Result<Self> {
        let mut renderer = Renderer::new(options)?;
        let target = Self::target(&mut renderer, size)?;
        let mut ink = |alpha| {
            renderer.create_material(&Material {
                alpha,
                unlit: true,
                two_sided: true,
                casts_shadow: false,
                receives_shadow: false,
                ..Material::default()
            })
        };
        let inks = [ink(Alpha::Blend)?, ink(Alpha::Add)?, ink(Alpha::Blend)?];
        Ok(Self {
            renderer,
            target,
            size,
            screen: None,
            library,
            files: HashMap::new(),
            figures: HashMap::new(),
            yard: None,
            slots: vec![],
            inks,
            seen: HashMap::new(),
            transforms: HashMap::new(),
            joints: vec![],
            index: 0,
        })
    }

    fn target(renderer: &mut Renderer, size: [u32; 2]) -> Result<TargetId> {
        let desc = TargetDesc { size, format: TargetFormat::Bgra8, shared: false };
        Ok(renderer.create_target(&desc)?)
    }

    pub fn adapter(&self) -> String {
        format!("{:?}", self.renderer.adapter())
    }

    pub fn resize(&mut self, size: [u32; 2]) -> Result<()> {
        if size != self.size && size[0] > 0 && size[1] > 0 {
            self.renderer.destroy_target(self.target)?;
            self.target = Self::target(&mut self.renderer, size)?;
            self.size = size;
            self.index = 0;
        }
        Ok(())
    }

    fn upload(renderer: &mut Renderer, loaded: &Loaded) -> Result<Pieces> {
        let mut images: HashMap<usize, Option<TextureId>> = HashMap::new();
        let mut pieces = vec![];
        for part in &loaded.parts {
            let mut material = part.material;
            if let Some(image) = part.image {
                let texture = match images.get(&image) {
                    Some(texture) => *texture,
                    None => {
                        let texture = texture(renderer, &loaded.model.images[image])?;
                        images.insert(image, texture);
                        texture
                    }
                };
                material.base_color = texture;
            }
            let data = MeshData {
                vertices: &part.vertices,
                indices: Indices::U32(&part.indices),
                dynamic: false,
            };
            pieces.push(Piece {
                mesh: renderer.create_mesh(&data)?,
                material: renderer.create_material(&material)?,
                tied: part.tied.as_deref().map(Into::into),
            });
        }
        Ok(Rc::new(pieces))
    }

    fn file(&mut self, path: &Path) -> Result<Pieces> {
        // Looks now and then whether the file has changed.
        let known = self.files.get(path);
        if let Some((_, pieces)) = known.filter(|_| !self.index.is_multiple_of(32)) {
            return Ok(pieces.clone());
        }
        let loaded = self.library.load(path)?;
        if let Some((_, pieces)) = known.filter(|(old, _)| Rc::ptr_eq(old, &loaded)) {
            return Ok(pieces.clone());
        }
        let pieces = Self::upload(&mut self.renderer, &loaded)?;
        if let Some((_, old)) = self.files.insert(path.to_owned(), (loaded, pieces.clone())) {
            self.destroy(&old)?;
        }
        Ok(pieces)
    }

    fn destroy(&mut self, pieces: &[Piece]) -> Result<()> {
        for piece in pieces {
            self.renderer.destroy_mesh(piece.mesh)?;
            self.renderer.destroy_material(piece.material)?;
        }
        Ok(())
    }

    fn figure(&mut self, figure: &Arc<Figure>) -> Result<Pieces> {
        if let Some(file) = &figure.file {
            return self.file(file);
        }
        let key = Arc::as_ptr(figure) as usize;
        if let Some((_, pieces)) = self.figures.get(&key) {
            return Ok(pieces.clone());
        }
        let mut pieces = vec![];
        for part in &figure.parts {
            let vertices: Vec<Vertex> = part
                .corners
                .iter()
                .map(|c| Vertex {
                    position: c.position,
                    normal: c.normal,
                    tangent: [0.0; 4],
                    uv: [0.0; 2],
                    color: [c.color[0], c.color[1], c.color[2], 255],
                    joints: c.bones,
                    weights: c.weights,
                })
                .collect();
            if vertices.is_empty() {
                continue;
            }
            let [r, g, b] = part.color;
            let material = Material {
                color: [r, g, b, 1.0],
                roughness: part.roughness.clamp(0.0, 1.0),
                reflectance: [part.reflectance; 3],
                unlit: part.glows,
                two_sided: part.two_sided,
                ..Material::default()
            };
            pieces.push(self.piece(&vertices, &material)?);
        }
        let pieces = Rc::new(pieces);
        self.figures.insert(key, (figure.clone(), pieces.clone()));
        Ok(pieces)
    }

    fn piece(&mut self, vertices: &[Vertex], material: &Material) -> Result<Piece> {
        let indices: Vec<u32> = (0..vertices.len() as u32).collect();
        let data = MeshData { vertices, indices: Indices::U32(&indices), dynamic: false };
        Ok(Piece {
            mesh: self.renderer.create_mesh(&data)?,
            material: self.renderer.create_material(material)?,
            tied: None,
        })
    }

    pub fn put_up(&mut self, yard: &Yard, two_sided: bool) -> Result<()> {
        let material = Material { roughness: 0.9, two_sided, ..Material::default() };
        self.yard = Some(Rc::new(vec![self.piece(&yard.vertices, &material)?]));
        Ok(())
    }

    /// The triangles of all drawings, in their order.
    fn strokes(&mut self, world: &World, list: &mut List) -> Result<()> {
        let mut used = 0;
        for (_, drawing) in world.drawings() {
            for batch in drawing.batches() {
                let points = &batch.points;
                let mut vertices: Vec<Vertex> = points
                    .iter()
                    .map(|p| {
                        let [r, g, b, a] = p.color;
                        Vertex {
                            position: p.position,
                            normal: [0.0, 0.0, 1.0],
                            tangent: [0.0; 4],
                            uv: [0.0; 2],
                            color: [r, g, b, a].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8),
                            joints: [0; 4],
                            weights: [0.0; 4],
                        }
                    })
                    .collect();
                let Some(last) = vertices.last().copied() else { continue };
                let fits = self.slots.get(used).is_some_and(|s| s.capacity >= vertices.len());
                let capacity = if fits {
                    self.slots[used].capacity
                } else {
                    // A multiple of three, with room to grow.
                    vertices.len().div_ceil(3).next_power_of_two().max(64) * 3
                };
                // What is left over has no area.
                vertices.resize(capacity, last);
                if fits {
                    self.renderer.update_mesh(self.slots[used].mesh, &vertices)?;
                } else {
                    let indices: Vec<u32> = (0..capacity as u32).collect();
                    let indices = Indices::U32(&indices);
                    let data = MeshData { vertices: &vertices, indices, dynamic: true };
                    let slot = Slot { mesh: self.renderer.create_mesh(&data)?, capacity };
                    match self.slots.get_mut(used) {
                        Some(old) => {
                            let old = std::mem::replace(old, slot);
                            self.renderer.destroy_mesh(old.mesh)?;
                        }
                        None => self.slots.push(slot),
                    }
                }
                let material = self.inks[match batch.blend {
                    Blend::Mix => 0,
                    Blend::Add => 1,
                    Blend::Mark => 2,
                }];
                let piece = Piece { mesh: self.slots[used].mesh, material, tied: None };
                list.add(3 << 32 | used as u64, &[piece], Affine::IDENTITY, JointRange::default());
                used += 1;
            }
        }
        Ok(())
    }

    /// Draws the moment that lies `part` of the way from the step before `step` to `step`.
    pub fn draw(&mut self, world: &World, step: u64, part: f64) -> Result<()> {
        let mut list = List::default();
        if let Some(yard) = self.yard.clone() {
            list.add(0, &yard, Affine::IDENTITY, JointRange::default());
        }
        for (id, model) in world.models() {
            let pieces = self.file(&model.file)?;
            list.add(1 << 32 | u64::from(id.0), &pieces, model.place.into(), JointRange::default());
        }
        let mut seen = HashMap::new();
        let mut moved = vec![];
        for (id, body) in world.bodies().filter(|(_, body)| body.posed()) {
            let pieces = self.figure(&body.figure)?;
            moved.clear();
            moved.extend(body.joints(step, part));
            let first = list.joints.len();
            // One block for the bones, and one for each piece whose skin was tied on elsewhere.
            list.joints.extend(moved.iter().map(|m| Affine::from(*m)));
            for (i, piece) in pieces.iter().enumerate() {
                let range = match &piece.tied {
                    None => JointRange { first: first as u32, count: moved.len() as u32 },
                    Some(ties) => {
                        let first = list.joints.len() as u32;
                        list.joints
                            .extend(ties.iter().map(|(b, tie)| Affine::from(moved[*b] * *tie)));
                        JointRange { first, count: ties.len() as u32 }
                    }
                };
                let name = 2 << 32 | u64::from(id.0) << 8 | i as u64;
                list.add(name, std::slice::from_ref(piece), Affine::IDENTITY, range);
            }
            let count = list.joints.len() - first;
            // The motion of each point leads from the last picture to this one, unless the body got
            // here without moving.
            let (cuts, now) = (body.cuts(), first..first + count);
            match self.seen.get(&id) {
                Some(old) if old.cuts == cuts && old.count == count => {
                    list.before.extend(&self.joints[old.first..old.first + count]);
                }
                _ => list.before.extend_from_slice(&list.joints[now]),
            }
            seen.insert(id, Seen { cuts, first, count });
        }
        self.strokes(world, &mut list)?;

        let before: Vec<Affine> = list
            .names
            .iter()
            .zip(&list.draws)
            .map(|(name, draw)| self.transforms.get(name).copied().unwrap_or(draw.transform))
            .collect();
        let view = world.view();
        let (eye, forward) = (view.place.as_vec3(), view.forward().as_vec3());
        let aspect = self.size[0] as f32 / self.size[1] as f32;
        let camera = Camera::look_at(eye, eye + forward, view.fov as f32, aspect, 0.08, 900.0);
        let sun = Vec3::new(0.55, -0.45, 0.72).normalize();
        let lights = [Light {
            kind: LightKind::Directional,
            place: sun.into(),
            color: [4.6, 4.1, 3.4],
            range: 0.0,
            casts_shadow: true,
        }];
        let sky = [0.42, 0.52, 0.68];
        let frame = Frame {
            lights: &lights,
            sky: [0.62, 0.72, 0.92],
            ground: [0.26, 0.23, 0.2],
            fog: Fog { color: sky, density: 0.0028 },
            background: [sky[0], sky[1], sky[2], 1.0],
            time: step as f32 / 60.0,
            index: self.index,
            effects: Effects {
                shadows: Some(Shadows { distance: 70.0, ..Shadows::default() }),
                ..Effects::default()
            },
            output: Output::default(),
            joints: &list.joints,
            draws: &list.draws,
            order: TransparentOrder::AsGiven,
            previous: (self.index > 0)
                .then_some(Previous { transforms: &before, joints: &list.before }),
            ..Frame::new(camera)
        };
        self.renderer.render(self.target, &frame)?;
        self.index += 1;
        self.seen = seen;
        self.transforms =
            list.names.iter().copied().zip(list.draws.iter().map(|d| d.transform)).collect();
        self.joints = list.joints;
        // Figures that no body uses any more.
        let gone: Vec<usize> = self
            .figures
            .iter()
            .filter(|(_, (f, _))| Arc::strong_count(f) == 1)
            .map(|(k, _)| *k)
            .collect();
        for key in gone {
            if let Some((_, pieces)) = self.figures.remove(&key) {
                self.destroy(&pieces)?;
            }
        }
        Ok(())
    }

    /// # Safety
    /// The window has to live as long as this.
    pub unsafe fn open(
        &mut self,
        window: &(impl HasWindowHandle + HasDisplayHandle),
        synced: bool,
    ) -> Result<()> {
        // SAFETY: as the caller promises.
        self.screen = Some(unsafe { self.renderer.create_screen(window, self.size, synced)? });
        Ok(())
    }

    /// Shows the last picture in the window.
    pub fn show(&mut self) -> Result<()> {
        if let Some(screen) = self.screen {
            self.renderer.show(screen, self.target)?;
        }
        Ok(())
    }

    /// Rows from the top, blue first.
    pub fn pixels(&mut self) -> Result<Vec<u8>> {
        Ok(self.renderer.read(self.target)?)
    }

    /// Prints what the driver has found, if it was asked to look.
    pub fn report(&mut self) {
        if self.renderer.adapter().validation {
            let messages = self.renderer.messages();
            println!("the driver has {} complaints", messages.len());
            messages.iter().for_each(|message| println!("{message}"));
        }
    }

    pub fn size(&self) -> [u32; 2] {
        self.size
    }
}

/// Nothing for an image that is missing. The model shows its plain colour then.
fn texture(renderer: &mut Renderer, image: &wse3_model::Image) -> Result<Option<TextureId>> {
    if let Some(dds) = image.dds() {
        return Ok(Some(renderer.create_texture(TextureSource::Dds(dds), TextureUse::Color)?));
    }
    let Ok(pixels) = image.decode(false) else { return Ok(None) };
    let levels: Vec<&[u8]> = pixels.levels.iter().map(Vec::as_slice).collect();
    let source =
        TextureSource::Pixels { size: pixels.size, format: PixelFormat::Rgba8, levels: &levels };
    Ok(Some(renderer.create_texture(source, TextureUse::Color)?))
}
