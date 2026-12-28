//! Turns a scene into resources and draws for the renderer.

use crate::{
    place::{self, Placed, Static},
    resources::{self, Catalog, LoadReport, Loaded, Pace, Sphere},
    scene::{Person, Prop, Scene},
    sky,
};
use anyhow::{Context, Result, ensure};
use glam::{Affine3A, Quat, Vec3};
use wse3_assets::{Clip, Library, Outfit, Part, Skeleton};
use wse3_render::{
    Affine, Draw, Frame, JointRange, Light, MaterialId, MeshId, PixelFormat, Previous, Renderer,
    Report, SkyMap, TargetId, TextureSource, TextureUse,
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

/// What a part of a person hangs from.
#[derive(Clone, Copy)]
enum Anchor {
    /// The skeleton itself, by the person's number.
    Person(usize),
    /// One of its bones.
    Bone(usize, usize),
}

/// Everything in a scene, before it is on a renderer. Handles are positions in the catalog.
pub struct Content<'a> {
    pub catalog: Catalog<'a>,
    figures: Vec<Figure<'a>>,
    /// Parts of people, complete but for the transforms.
    parts: Vec<(Anchor, Draw)>,
    statics: Vec<Static>,
    /// Lights that belong to things in the scene.
    lights: Vec<Light>,
    pub place: Option<Placed>,
}

/// What is drawn at one moment from one place.
#[derive(Default)]
pub struct Moment {
    pub draws: Vec<Draw>,
    pub joints: Vec<Affine>,
    /// Where the same draws and joints were in the frame before.
    transforms_before: Vec<Affine>,
    joints_before: Vec<Affine>,
}

/// The eye, and what decides on how large things look to it.
#[derive(Clone, Copy)]
pub struct Eye {
    position: Vec3,
    /// Size on the image, in halves of its height, of something a metre large and a metre away.
    scale: f32,
}

impl Eye {
    pub fn new(scene: &Scene) -> Self {
        let camera = scene.camera();
        Self { position: camera.position.into(), scale: camera.near / camera.top_edge }
    }
}

/// Radius on the image, in halves of its height, below which the level of each number may be used.
/// Those of the game are made for afar: level 3 of a round shield is a square.
const COARSER: [f32; 5] = [f32::INFINITY, 0.12, 0.05, 0.022, 0.011];
/// Things that look smaller than this are not drawn.
const TINY: f32 = 0.0015;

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
        let mut content = Self {
            catalog: Catalog::new(library),
            figures: vec![],
            parts: vec![],
            statics: vec![],
            lights: vec![],
            place: None,
        };
        if scene.floor > 0.0 && scene.place.is_none() {
            content.statics.push(place::floor(&mut content.catalog, scene.floor));
        }
        if let Some(wanted) = &scene.place {
            let mut placed = place::put_up(&mut content.catalog, wanted)?;
            content.statics.append(&mut placed.statics);
            content.lights.append(&mut placed.lights);
            content.place = Some(placed);
        }
        for prop in &scene.props {
            content.prop(prop)?;
        }
        for (i, person) in scene.people.iter().enumerate() {
            content.person(person).with_context(|| format!("person {i}"))?;
        }
        Ok(content)
    }

    fn prop(&mut self, prop: &Prop) -> Result<()> {
        let turn = Quat::from_rotation_z(prop.heading.to_radians());
        let place = Affine3A::from_rotation_translation(turn, prop.position.into());
        let mut parts = vec![];
        for mesh in self.catalog.library.meshes(&prop.mesh)? {
            let part =
                Part { mesh, bone: None, frame: None, mirror: false, material: None, color: !0 };
            let material = self.catalog.material(mesh, &mesh.mesh.material, false)?;
            parts.push((self.catalog.mesh(&part), material));
        }
        self.statics.push(Static::plain(place, parts));
        Ok(())
    }

    fn person(&mut self, person: &Person) -> Result<()> {
        let figure = Figure::new(self.catalog.library, person)?;
        let number = self.figures.len();
        let first = self.figures.iter().map(|f| f.skeleton.bones.len() as u32).sum();
        let joints = JointRange { first, count: figure.skeleton.bones.len() as u32 };
        for part in &figure.outfit.parts {
            let material = part.material.as_ref().unwrap_or(&part.mesh.mesh.material);
            let material = self.catalog.material(part.mesh, material, true)?;
            let mut draw = plain(self.catalog.mesh(part), material);
            draw.color = linear(part.color);
            let anchor = match part.bone {
                Some(name) => {
                    let bone = figure.skeleton.bone(name);
                    Anchor::Bone(number, bone.with_context(|| format!("no bone named {name}"))?)
                }
                None => {
                    draw.joints = joints;
                    Anchor::Person(number)
                }
            };
            self.parts.push((anchor, draw));
        }
        self.figures.push(figure);
        Ok(())
    }

    fn poses(&self, time: f32) -> Vec<Pose> {
        self.figures.iter().map(|figure| figure.pose(time)).collect()
    }

    fn part(&self, anchor: Anchor, poses: &[Pose]) -> Affine {
        let transform = match anchor {
            Anchor::Person(i) => self.figures[i].transform,
            Anchor::Bone(i, bone) => self.figures[i].transform * poses[i].world[bone],
        };
        transform.into()
    }

    /// What there is to draw. `spheres` belong to the meshes of the catalog. Without them, nothing is
    /// left out, and everything has its finest level.
    pub fn moment(&self, time: f32, before: Option<f32>, view: Option<(Eye, &[Sphere])>) -> Moment {
        let mut moment = Moment::default();
        for object in &self.statics {
            let level = view.map_or(Some(0), |(eye, spheres)| level(object, eye, spheres));
            let Some(level) = level else { continue };
            let transform = object.place.into();
            for &(mesh, material) in &object.levels[level].1 {
                moment.draws.push(Draw { transform, ..plain(mesh, material) });
            }
        }
        if before.is_some() {
            moment.transforms_before = moment.draws.iter().map(|draw| draw.transform).collect();
        }
        let poses = self.poses(time);
        for &(anchor, draw) in &self.parts {
            moment.draws.push(Draw { transform: self.part(anchor, &poses), ..draw });
        }
        let joints = |poses: &[Pose]| {
            poses.iter().flat_map(|pose| &pose.joints).copied().map(Affine::from).collect()
        };
        moment.joints = joints(&poses);
        if let Some(before) = before {
            let poses = self.poses(before);
            let transforms = self.parts.iter().map(|&(anchor, _)| self.part(anchor, &poses));
            moment.transforms_before.extend(transforms);
            moment.joints_before = joints(&poses);
        }
        moment
    }
}

/// Position of the level of detail that something is drawn with, if it is large enough for that.
fn level(object: &Static, eye: Eye, spheres: &[Sphere]) -> Option<usize> {
    let largest = object.place.matrix3.x_axis.length().max(object.place.matrix3.y_axis.length());
    let scale = largest.max(object.place.matrix3.z_axis.length());
    let size = |&(mesh, _): &(MeshId, MaterialId)| {
        let sphere = spheres[mesh.0 as usize];
        let radius = sphere.radius * scale;
        let center = object.place.transform_point3(sphere.center);
        // Inside of it, it is as large as can be.
        radius * eye.scale / (center.distance(eye.position) - radius).max(1e-3)
    };
    let size = object.levels.first()?.1.iter().map(size).fold(0.0, f32::max);
    let fits = |(number, _): &(usize, _)| size < COARSER[*number];
    if size < TINY { None } else { object.levels.iter().rposition(fits) }
}

/// A scene on a renderer, ready to draw at any time.
pub struct Stage<'a> {
    scene: &'a Scene,
    content: Content<'a>,
    loaded: Loaded,
    sky_map: Option<SkyMap>,
}

impl<'a> Stage<'a> {
    pub fn new(renderer: &mut Renderer, library: &'a Library, scene: &'a Scene) -> Result<Self> {
        Self::spread(renderer, library, scene, Pace { milliseconds: f64::INFINITY }, |_| Ok(()))
    }

    /// Loads with some of the uploads at a time, and runs `frame` after each of them.
    pub fn spread(
        renderer: &mut Renderer,
        library: &'a Library,
        scene: &'a Scene,
        pace: Pace,
        frame: impl FnMut(&mut Renderer) -> Result<()>,
    ) -> Result<Self> {
        let mut content = Content::new(library, scene)?;
        let loaded = resources::load(renderer, &mut content.catalog, pace, frame)?;
        let sky_map = match &scene.sky_map {
            None => None,
            Some(map) => {
                let pixels = sky::panorama(library, &map.mesh, map.high_range)?;
                let source = TextureSource::Pixels {
                    size: sky::SIZE,
                    format: PixelFormat::Rgba16Float,
                    levels: &[&pixels],
                };
                Some(SkyMap {
                    texture: renderer.create_texture(source, TextureUse::Color)?,
                    strength: map.strength,
                    light: map.light.unwrap_or(map.strength),
                    turn: map.turn.to_radians(),
                    visible: map.visible,
                })
            }
        };
        Ok(Self { scene, content, loaded, sky_map })
    }

    pub fn content(&self) -> &Content<'a> {
        &self.content
    }

    pub fn load_report(&self) -> &LoadReport {
        &self.loaded.report
    }

    /// Frees everything that the scene has on the renderer.
    pub fn destroy(self, renderer: &mut Renderer) -> Result<()> {
        self.loaded.destroy(renderer)?;
        if let Some(map) = self.sky_map {
            renderer.destroy_texture(map.texture)?;
        }
        Ok(())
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
        let view = Some((Eye::new(scene), &self.loaded.spheres[..]));
        let mut now = self.content.moment(time, before, view);
        for draw in &mut now.draws {
            draw.mesh = self.loaded.meshes[draw.mesh.0 as usize];
            draw.material = self.loaded.materials[draw.material.0 as usize];
        }
        let previous = before
            .map(|_| Previous { transforms: &now.transforms_before, joints: &now.joints_before });
        let mut lights = scene.lights();
        lights.extend(&self.content.lights);
        Ok(renderer.render(
            target,
            &Frame {
                lights: &lights,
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
