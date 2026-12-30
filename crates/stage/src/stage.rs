//! Turns a scene into resources and draws for the renderer.

use crate::{
    army, day,
    flames::{Added, Fire, Flames, Sprites},
    looks::Looks,
    place::{self, Placed, Static},
    resources::{self, Catalog, LoadReport, Loaded, Pace, Sphere},
    scene::{Person, Place, Prop, Scene},
    sky, techniques,
    things::Things,
    visuals::{self, Visuals},
};
use anyhow::{Context, Result, ensure};
use glam::{Affine3A, Quat, Vec3};
use openwarband_assets::{Clip, FaceCode, Library, Outfit, Part, Skeleton};
use openwarband_render::{
    Affine, Camera, Draw, EVERY_LIGHT, Frame, JointRange, Light, MaterialId, MeshId, Over,
    PixelFormat, Previous, Renderer, Report, SkyMap, TargetId, TextureSource, TextureUse,
};
use openwarband_table::Parameters;
use std::{collections::HashMap, num::NonZero, sync::Arc, time::Duration};

/// Clips by name, for everyone who plays the same.
pub type Clips = HashMap<String, Arc<Clip>>;

/// How a person moves.
struct Motion {
    clip: Arc<Clip>,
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
    ahead: f32,
    /// How much larger he is than his skeleton.
    scale: f32,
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
    pub fn new(library: &'a Library, clips: &mut Clips, person: &Person) -> Result<Self> {
        let skin = match person.skin.as_str() {
            "" => &library.skins.first().context("the module has no skins")?.name,
            name => name,
        };
        let items: Vec<_> = person.items.iter().map(String::as_str).collect();
        let (outfit, skeleton, scale) = if person.horse {
            let pieces = library.saddle(items.first().context("a horse without an item")?)?;
            (Outfit { skin: library.skin(skin)?, pieces }, library.skeleton("skel_horse")?, 1.0)
        } else {
            let outfit = library.dress(skin, &items, person.face.map(FaceCode))?;
            let (skeleton, scale) = (library.skeleton(&outfit.skin.skeleton)?, outfit.skin.scale);
            (outfit, skeleton, scale)
        };
        let motion = match person.action.as_str() {
            "" => None,
            name => Some(motion(library, clips, skeleton, name, person.variant)?),
        };
        if let Some(progress) = person.progress {
            ensure!(progress.is_finite(), "progress of {} is not a number", person.action);
        }
        let transform = Affine3A::from_scale_rotation_translation(
            Vec3::splat(scale),
            Quat::from_rotation_z(person.heading.to_radians()),
            person.position.into(),
        );
        let Person { progress, ahead, .. } = *person;
        Ok(Self { outfit, skeleton, motion, progress, ahead, scale, transform })
    }

    pub fn pose(&self, time: f32) -> Pose {
        let world = match &self.motion {
            None => self.skeleton.pose(None, 0.0),
            Some(motion) => {
                let passed = || ((time + self.ahead) / motion.seconds).rem_euclid(1.0);
                let progress = self.progress.unwrap_or_else(passed);
                let [first, last] = motion.range;
                self.skeleton.pose(Some(&motion.clip), first + (last - first) * progress)
            }
        };
        let joints = self.skeleton.joints(&world);
        Pose { world, joints }
    }
}

fn motion(
    library: &Library,
    clips: &mut Clips,
    skeleton: &Skeleton,
    name: &str,
    variant: usize,
) -> Result<Motion> {
    let action = library.action(name)?;
    let sequence = action
        .sequences
        .get(variant)
        .with_context(|| format!("{} has {} variants", action.name, action.sequences.len()))?;
    let clip = match clips.get(&sequence.clip) {
        Some(clip) => clip.clone(),
        None => {
            let clip = Arc::new(library.clip(&sequence.clip)?);
            clips.insert(sequence.clip.clone(), clip.clone());
            clip
        }
    };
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
    Skeleton,
    /// One of its bones.
    Bone(usize),
}

/// Something that a person wears or holds.
struct Piece {
    /// Levels of detail by number, with parts that are complete but for the transforms.
    levels: Vec<(usize, Vec<(Anchor, Draw)>)>,
    /// The place of its item in [`Person::items`].
    item: Option<usize>,
    /// It sits on his head, or is his head.
    head: bool,
}

/// Where somebody is whom others move, and his bones as seen from there.
#[derive(Clone, Debug)]
pub struct Stand {
    pub place: Affine3A,
    pub bones: Vec<Affine3A>,
    /// Items that are not to be seen now, by their places in [`Person::items`].
    pub hidden: Vec<usize>,
    /// His head is not to be seen, with what he wears on it. The picture shows what he sees.
    pub headless: bool,
}

/// The place of a person and his pose.
type Posed = (Affine3A, Pose);

/// Where somebody else has put a person in the last picture and the one before. He is not seen without a place.
#[derive(Default)]
struct Given {
    now: Option<Stand>,
    before: Option<Stand>,
}

impl Given {
    /// Takes the next place, for somebody with so many bones. One with another number of them does not fit him.
    fn take(&mut self, stand: Option<Stand>, bones: usize) {
        let stand = stand.filter(|stand| stand.bones.len() == bones);
        self.before = std::mem::replace(&mut self.now, stand);
    }
}

/// A person with everything on.
struct Dressed<'a> {
    figure: Figure<'a>,
    pieces: Vec<Piece>,
    /// Who is moved by somebody else, and not by the action of the scene.
    given: Option<Given>,
}

impl Dressed<'_> {
    fn at(anchor: Anchor, (place, pose): &Posed) -> Affine3A {
        match anchor {
            Anchor::Skeleton => *place,
            Anchor::Bone(bone) => *place * pose.world[bone],
        }
    }

    /// Whether something that he has is not to be seen now, such as a sword that he does not hold.
    fn hides(&self, piece: &Piece) -> bool {
        let Some(Given { now: Some(now), .. }) = &self.given else { return false };
        now.headless && piece.head || piece.item.is_some_and(|item| now.hidden.contains(&item))
    }

    /// Where he is, and how, in the picture and in the one before. Nothing if he is not to be seen.
    fn stands(&self, time: f32, before: Option<f32>) -> Option<(Posed, Option<Posed>)> {
        let given = |stand: &Stand| {
            let world = stand.bones.clone();
            let joints = self.figure.skeleton.joints(&world);
            let scale = Affine3A::from_scale(Vec3::splat(self.figure.scale));
            (stand.place * scale, Pose { world, joints })
        };
        match &self.given {
            None => {
                let at = |time: f32| (self.figure.transform, self.figure.pose(time));
                Some((at(time), before.map(at)))
            }
            Some(Given { now, before: was }) => {
                let now = now.as_ref()?;
                let was = before.map(|_| given(was.as_ref().unwrap_or(now)));
                Some((given(now), was))
            }
        }
    }
}

/// People for whom it is worth to start another thread.
const SQUAD: usize = 64;
/// Pictures of moving water that are shown each second. No source says how many the original shows.
const WAVES_A_SECOND: f32 = 15.0;

/// Everything in a scene, before it is on a renderer. Handles are positions in the catalog.
pub struct Content<'a> {
    pub catalog: Catalog<'a>,
    people: Vec<Dressed<'a>>,
    /// What can fly, and each of those that do.
    missiles: Vec<Vec<(MeshId, MaterialId)>>,
    flying: Vec<(usize, Affine3A)>,
    pub(crate) things: Things,
    clips: Clips,
    statics: Vec<Static>,
    /// Lights that belong to things in the scene.
    lights: Vec<Light>,
    /// For each of `statics` the lamp that shines brightest on it, as a position in the lights of the
    /// stage.
    lamps: Vec<u32>,
    flames: Flames,
    pub place: Option<Placed>,
}

/// What is drawn at one moment from one place.
#[derive(Default)]
pub struct Moment {
    pub draws: Vec<Draw>,
    /// So many of the draws, from the first one on, never move.
    pub still: usize,
    /// The one lamp that shines on each of the first draws, as in [`Frame::only_light`].
    pub only_light: Vec<u32>,
    pub joints: Vec<Affine>,
    /// Where the same draws and joints were in the frame before, if there was one.
    pub transforms_before: Vec<Affine>,
    pub joints_before: Vec<Affine>,
}

impl Moment {
    fn append(&mut self, other: Self) {
        self.draws.extend(other.draws);
        self.joints.extend(other.joints);
        self.transforms_before.extend(other.transforms_before);
        self.joints_before.extend(other.joints_before);
    }
}

/// The eye, and what decides on how large things look to it.
#[derive(Clone, Copy)]
pub struct Eye {
    position: Vec3,
    /// Size on the image, in halves of its height, of something a metre large and a metre away.
    scale: f32,
    /// How much smaller than usual things look before coarser levels take over.
    detail: f32,
}

impl Eye {
    pub fn new(camera: &Camera, detail: f32) -> Self {
        Self { position: camera.position.into(), scale: camera.near / camera.top_edge, detail }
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
            people: vec![],
            missiles: vec![],
            flying: vec![],
            things: Things::default(),
            clips: Clips::new(),
            statics: vec![],
            lights: vec![],
            lamps: vec![],
            flames: Flames::default(),
            place: None,
        };
        if scene.floor > 0.0 && scene.place.is_none() {
            content.statics.push(place::floor(&mut content.catalog, scene.floor));
        }
        if let Some(wanted) = &scene.place {
            let mut placed = place::put_up(&mut content.catalog, wanted)?;
            content.statics.append(&mut placed.statics);
            content.lights.append(&mut placed.lights);
            let (flames, burn) = Flames::new(&mut content.catalog, &placed.sources)?;
            placed.report.particles_drawn = burn as u32;
            content.flames = flames;
            content.place = Some(placed);
        }
        for prop in &scene.props {
            content.prop(prop)?;
        }
        if let Some(wanted) = &scene.army {
            let soldiers = army::muster(library, content.place.as_ref(), wanted)?;
            for soldier in &soldiers {
                content.person(soldier).with_context(|| format!("{soldier:?}"))?;
            }
        }
        for (i, person) in scene.people.iter().enumerate() {
            content.person(person).with_context(|| format!("person {i}"))?;
        }
        Ok(content)
    }

    /// Finds the lamp for each static thing. In the lights of the stage they begin at `first`.
    fn choose_lamps(&mut self, first: u32) {
        let bright = |light: &Light, place: Vec3| {
            let most = light.color.into_iter().fold(0.0, f32::max);
            most / place.distance_squared(light.place.into()).max(1e-4)
        };
        let lamps = &self.lights;
        let choose = |object: &Static| {
            let place = object.place.translation.into();
            let shines = lamps.iter().enumerate().map(|(i, lamp)| (i, bright(lamp, place)));
            let best = shines.max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)));
            best.map_or(EVERY_LIGHT, |(i, _)| first + i as u32)
        };
        self.lamps = self.statics.iter().map(choose).collect();
    }

    fn prop(&mut self, prop: &Prop) -> Result<()> {
        let turn = Quat::from_rotation_z(prop.heading.to_radians());
        let place = Affine3A::from_rotation_translation(turn, prop.position.into());
        let mut parts = vec![];
        for mesh in self.catalog.library.meshes(&prop.mesh)? {
            let part = Part {
                mesh,
                bone: None,
                frame: None,
                shape: None,
                mirror: false,
                material: None,
                color: !0,
            };
            let material = self.catalog.material(mesh, &mesh.mesh.material, false)?;
            parts.push((self.catalog.mesh(&part), material));
        }
        self.statics.push(Static::plain(place, parts));
        Ok(())
    }

    /// Dresses somebody whom others move, see [`Stage::stand`]. They have to know as many bones as he has.
    pub fn bring(&mut self, person: &Person, bones: usize) -> Result<()> {
        self.person(person)?;
        let Some(dressed) = self.people.last_mut() else { return Ok(()) };
        let Skeleton { name, bones: own, .. } = dressed.figure.skeleton;
        if own.len() != bones {
            let (skin, own) = (&dressed.figure.outfit.skin.name, own.len());
            let error = anyhow::anyhow!(
                "the skeleton {name} of the skin {skin} has {own} bones, and movements are for {bones}"
            );
            self.people.pop();
            return Err(error);
        }
        dressed.given = Some(Given::default());
        Ok(())
    }

    /// Dresses somebody who stands as his action says.
    pub fn person(&mut self, person: &Person) -> Result<()> {
        let figure = Figure::new(self.catalog.library, &mut self.clips, person)?;
        let bones = |dressed: &Dressed| dressed.figure.skeleton.bones.len() as u32;
        let first = self.people.iter().map(bones).sum();
        let mut pieces = vec![];
        let joints = JointRange { first, count: figure.skeleton.bones.len() as u32 };
        for piece in &figure.outfit.pieces {
            let mut levels = vec![];
            for (level, parts) in &piece.levels {
                let mut drawn = vec![];
                for part in parts {
                    let material = part.material.as_ref().unwrap_or(&part.mesh.mesh.material);
                    let material = self.catalog.material(part.mesh, material, true)?;
                    let mut draw = plain(self.catalog.mesh(part), material);
                    draw.color = linear(part.color);
                    let anchor = match part.bone {
                        Some(name) => {
                            let bone = figure.skeleton.bone(name);
                            let bone = bone.with_context(|| format!("no bone named {name}"))?;
                            Anchor::Bone(bone)
                        }
                        None => {
                            draw.joints = joints;
                            Anchor::Skeleton
                        }
                    };
                    drawn.push((anchor, draw));
                }
                levels.push((*level, drawn));
            }
            pieces.push(Piece { levels, item: piece.item, head: piece.head });
        }
        self.people.push(Dressed { figure, pieces, given: None });
        Ok(())
    }

    /// What there is to draw. `spheres` belong to the meshes of the catalog. Without them, nothing is
    /// left out, and everything has its finest level.
    pub fn moment(&self, time: f32, before: Option<f32>, view: Option<(Eye, &[Sphere])>) -> Moment {
        let mut moment = Moment::default();
        let waves = self.place.as_ref().map_or(&[][..], |place| &place.waves);
        let wave = (time.max(0.0) * WAVES_A_SECOND) as usize % waves.len().max(1);
        let wave = waves.get(wave).copied().unwrap_or(MaterialId(0));
        let all = std::iter::repeat(&EVERY_LIGHT);
        for (object, &lamp) in self.statics.iter().zip(self.lamps.iter().chain(all)) {
            if object.thing.is_some_and(|thing| self.things.hidden.contains(&thing)) {
                continue;
            }
            let sphere = |&(mesh, _): &(MeshId, MaterialId)| (object.place, mesh);
            let Some(parts) = level(&object.levels, view, sphere) else { continue };
            let transform = object.place.into();
            for &(mesh, material) in parts {
                let material = if waves.first() == Some(&material) { wave } else { material };
                moment.draws.push(Draw { transform, ..plain(mesh, material) });
                let one = self.catalog.one_lamp.contains(&material);
                moment.only_light.push(if one { lamp } else { EVERY_LIGHT });
            }
        }
        moment.still = moment.draws.len();
        for (model, place) in &self.things.shown {
            let sphere = |&(mesh, _): &(MeshId, MaterialId)| (*place, mesh);
            let Some(parts) = level(&self.things.levels[*model], view, sphere) else { continue };
            for &(mesh, material) in parts {
                moment.draws.push(Draw { transform: (*place).into(), ..plain(mesh, material) });
                moment.only_light.push(EVERY_LIGHT);
            }
        }
        if before.is_some() {
            moment.transforms_before = moment.draws.iter().map(|draw| draw.transform).collect();
        }
        let threads = std::thread::available_parallelism().map_or(1, NonZero::get);
        let share = self.people.len().div_ceil(threads).max(SQUAD);
        std::thread::scope(|scope| {
            let mut squads = self.people.chunks(share);
            let own = squads.next();
            let squads: Vec<_> =
                squads.map(|squad| scope.spawn(move || crowd(squad, time, before, view))).collect();
            moment.append(own.map(|squad| crowd(squad, time, before, view)).unwrap_or_default());
            for squad in squads {
                match squad.join() {
                    Ok(squad) => moment.append(squad),
                    Err(panic) => std::panic::resume_unwind(panic),
                }
            }
        });
        for (kind, place) in &self.flying {
            for &(mesh, material) in self.missiles.get(*kind).into_iter().flatten() {
                moment.draws.push(Draw { transform: (*place).into(), ..plain(mesh, material) });
                // They are too thin and too fast for anybody to see where they were before.
                moment.transforms_before.extend(before.map(|_| Affine::from(*place)));
            }
        }
        moment
    }

    /// Makes all particles of the module ready, for scripts that may ask for any of them.
    pub fn bring_particles(&mut self) -> Result<()> {
        self.flames.learn_all(&mut self.catalog)
    }

    /// A material like that of this name with another picture on it, red, green, blue and alpha from the upper left
    /// corner.
    pub fn painted(&mut self, name: &str, size: [u32; 2], pixels: Vec<u8>) -> Result<MaterialId> {
        self.catalog.painted(name, size, pixels)
    }

    /// Gives an item of whoever came last this material. `item` is its place in the list of those that he has.
    pub fn wear(&mut self, item: usize, material: MaterialId) {
        let pieces = self.people.last_mut().into_iter().flat_map(|person| &mut person.pieces);
        for piece in pieces.filter(|piece| piece.item == Some(item)) {
            let parts = piece.levels.iter_mut().flat_map(|(_, parts)| parts);
            parts.for_each(|(_, draw)| draw.material = material);
        }
    }

    /// Makes ready how an item looks when it flies. The answer is its number for [`Stage::fly`].
    pub fn bring_missile(&mut self, item: &str) -> Result<usize> {
        let mut parts = vec![];
        for mesh in self.catalog.library.meshes(&self.catalog.library.item(item)?.flying)? {
            let part = Part {
                mesh,
                bone: None,
                frame: None,
                shape: None,
                mirror: false,
                material: None,
                color: !0,
            };
            let material = self.catalog.material(mesh, &mesh.mesh.material, false)?;
            parts.push((self.catalog.mesh(&part), material));
        }
        self.missiles.push(parts);
        Ok(self.missiles.len() - 1)
    }
}

/// What there is to draw of some people. Their joints follow those of the people before them.
fn crowd(
    people: &[Dressed],
    time: f32,
    before: Option<f32>,
    view: Option<(Eye, &[Sphere])>,
) -> Moment {
    let mut moment = Moment::default();
    for person in people {
        let Some((now, earlier)) = person.stands(time, before) else {
            // The joints of those behind him keep their places.
            let count = person.figure.skeleton.bones.len();
            moment.joints.extend(std::iter::repeat_n(Affine::IDENTITY, count));
            let count = if before.is_some() { count } else { 0 };
            moment.joints_before.extend(std::iter::repeat_n(Affine::IDENTITY, count));
            continue;
        };
        for piece in person.pieces.iter().filter(|piece| !person.hides(piece)) {
            let sphere = |&(anchor, draw): &(Anchor, Draw)| (Dressed::at(anchor, &now), draw.mesh);
            let Some(parts) = level(&piece.levels, view, sphere) else { continue };
            for &(anchor, draw) in parts {
                let transform = Dressed::at(anchor, &now).into();
                moment.draws.push(Draw { transform, ..draw });
                let earlier = earlier.as_ref().map(|was| Affine::from(Dressed::at(anchor, was)));
                moment.transforms_before.extend(earlier);
            }
        }
        moment.joints.extend(now.1.joints.into_iter().map(Affine::from));
        let earlier = earlier.into_iter().flat_map(|(_, pose)| pose.joints);
        moment.joints_before.extend(earlier.map(Affine::from));
    }
    moment
}

/// The level of detail that something is drawn with, if it is large enough for that. `at` gives the
/// place of a part and its mesh.
fn level<'l, T>(
    levels: &'l [(usize, Vec<T>)],
    view: Option<(Eye, &[Sphere])>,
    at: impl Fn(&T) -> (Affine3A, MeshId),
) -> Option<&'l [T]> {
    let finest = &levels.first()?.1;
    let Some((eye, spheres)) = view else { return Some(finest) };
    let size = |part: &T| {
        let (place, mesh) = at(part);
        let sphere = spheres[mesh.0 as usize];
        let [x, y, z] = [place.matrix3.x_axis, place.matrix3.y_axis, place.matrix3.z_axis];
        let radius = sphere.radius * x.length().max(y.length()).max(z.length());
        let distance = place.transform_point3(sphere.center).distance(eye.position);
        // Inside of it, it is as large as can be.
        radius * eye.scale / (distance - radius).max(1e-3)
    };
    let size = finest.iter().map(size).fold(0.0, f32::max);
    if size < TINY {
        return None;
    }
    levels.iter().rfind(|level| size * eye.detail < COARSER[level.0]).map(|level| &*level.1)
}

/// A scene on a renderer, ready to draw at any time.
pub struct Stage<'a> {
    pub scene: Scene,
    content: Content<'a>,
    loaded: Loaded,
    sky_map: Option<SkyMap>,
    /// Those of the scene and of the things in it, and behind them those that scripts have added.
    lights: Vec<Light>,
    /// How many of them are the sun and the sky, and how many no script has added.
    of_sky: usize,
    own: usize,
    fires: Vec<Fire>,
    /// What its pictures have beyond its own light. Nothing, unless somebody puts something here.
    pub visuals: Visuals,
}

impl<'a> Stage<'a> {
    pub fn new(renderer: &mut Renderer, library: &'a Library, scene: &Scene) -> Result<Self> {
        Self::spread(renderer, library, scene, Pace { per_frame: Duration::MAX }, |_| Ok(()))
    }

    /// Loads with some of the uploads at a time, and runs `frame` after each of them.
    pub fn spread(
        renderer: &mut Renderer,
        library: &'a Library,
        scene: &Scene,
        pace: Pace,
        frame: impl FnMut(&mut Renderer) -> Result<()>,
    ) -> Result<Self> {
        Self::load(renderer, Content::new(library, scene)?, scene, pace, frame)
    }

    /// Loads what a scene holds. Whoever makes the content himself can put more into it before.
    pub fn load(
        renderer: &mut Renderer,
        mut content: Content<'a>,
        scene: &Scene,
        pace: Pace,
        frame: impl FnMut(&mut Renderer) -> Result<()>,
    ) -> Result<Self> {
        let library = content.catalog.library;
        let touched = content.statics.iter().filter(|object| object.solid);
        let finest = touched.filter_map(|object| object.levels.first());
        let wanted = finest.flat_map(|(_, parts)| parts.iter().map(|part| part.0)).collect();
        let loaded = resources::load(renderer, &mut content.catalog, &wanted, pace, frame)?;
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
        let mut lights = scene.lights();
        let of_sky = lights.len();
        content.choose_lamps(of_sky as u32);
        lights.extend(&content.lights);
        let own = lights.len();
        let fires = content.flames.fires();
        let visuals = Visuals::default();
        let scene = scene.clone();
        Ok(Self { scene, content, loaded, sky_map, lights, of_sky, own, fires, visuals })
    }

    pub(crate) fn content_mut(&mut self) -> &mut Content<'a> {
        &mut self.content
    }

    pub fn content(&self) -> &Content<'a> {
        &self.content
    }

    /// Moves the people whom somebody else has brought, in the order in which they came. Whoever has no stand
    /// is not seen.
    pub fn stand(&mut self, stands: impl IntoIterator<Item = Option<Stand>>) {
        let brought = self.content.people.iter_mut().filter_map(|person| {
            Some((person.given.as_mut()?, person.figure.skeleton.bones.len()))
        });
        for ((given, bones), stand) in brought.zip(stands) {
            given.take(stand, bones);
        }
    }

    /// Shows these missiles, by the numbers of [`Content::bring_missile`]. They point along their Y.
    pub fn fly(&mut self, missiles: impl IntoIterator<Item = (usize, Affine3A)>) {
        self.content.flying.clear();
        self.content.flying.extend(missiles);
    }

    /// Changes the light and the air of a place, but not its sky, which is loaded with the scene. False if they are
    /// as they were.
    pub fn change_weather(&mut self, place: &Place) -> Result<bool> {
        if self.scene.place.as_ref() == Some(place) {
            return Ok(false);
        }
        self.scene.place = Some(place.clone());
        day::light(&mut self.scene, self.content.catalog.library)?;
        let sky = self.scene.lights();
        self.own = self.own - self.of_sky + sky.len();
        self.lights.splice(..self.of_sky, sky);
        self.of_sky = self.scene.lights.len();
        Ok(true)
    }

    /// Shows the particles and lamps that scripts have added until now, in place of those from before.
    pub fn decorate(&mut self, added: &[Added], lamps: &[Light]) {
        self.content.flames.follow(added);
        let is_new = self.lights.len() > self.own || !(lamps.is_empty() && added.is_empty());
        self.lights.truncate(self.own);
        self.lights.extend(lamps);
        if is_new {
            self.fires = self.content.flames.fires();
            self.visuals.light(&self.lights, self.own, &self.fires);
        }
    }

    /// Lets the particles of a system come all at once: a share of those that it gives off in one second.
    pub fn burst(&mut self, system: u32, place: &Affine3A, strength: f32) {
        self.content.flames.burst(system, place, strength);
    }

    /// Where an item is that somebody has: his place among those whom somebody else has brought, and its place
    /// among his items. Nothing for one that is not to be seen.
    pub fn item(&self, person: usize, item: usize) -> Option<Affine3A> {
        let person =
            self.content.people.iter().filter(|person| person.given.is_some()).nth(person)?;
        let piece = person.pieces.iter().find(|piece| piece.item == Some(item))?;
        let (anchor, _) = piece.levels.first()?.1.first()?;
        let (now, _) = person.stands(0.0, None).filter(|_| !person.hides(piece))?;
        let (_, turn, place) = Dressed::at(*anchor, &now).to_scale_rotation_translation();
        Some(Affine3A::from_rotation_translation(turn, place))
    }

    /// What the surfaces look like that can be touched.
    pub fn looks(&self) -> Looks {
        let Loaded { contents, spheres, kept, .. } = &self.loaded;
        let Content { statics, catalog, .. } = &self.content;
        let soils = self.content.place.as_ref().map(|place| place.soils.clone());
        let (mut materials, textures) = (catalog.materials.clone(), kept.clone());
        for (_, material) in &mut materials {
            if let Some(technique) = material.technique {
                // It counts on the numbers of the texture.
                let share = techniques::straight(catalog.rules[technique.id.0 as usize]);
                let darken = |color: &mut f32| *color *= share.powf(1.0 / 2.2);
                material.color[..3].iter_mut().for_each(darken);
                let covers = material.cover.iter_mut().flat_map(|cover| &mut cover.surfaces);
                covers.flatten().flat_map(|surface| &mut surface.color).for_each(darken);
            }
        }
        Looks::new(statics, contents, spheres, materials, textures, soils.unwrap_or_default())
    }

    pub fn load_report(&self) -> &LoadReport {
        &self.loaded.report
    }

    /// Frees everything that the scene has on the renderer.
    pub fn destroy(self, renderer: &mut Renderer) -> Result<()> {
        let Self { mut visuals, loaded, sky_map, .. } = self;
        visuals.remove(renderer)?;
        loaded.destroy(renderer)?;
        if let Some(map) = sky_map {
            renderer.destroy_texture(map.texture)?;
        }
        Ok(())
    }

    /// What there is to draw, for a camera. `before` is the time of the frame before this one, if
    /// there was one.
    pub fn moment(&self, camera: &Camera, time: f32, before: Option<f32>) -> Moment {
        let view = Some((Eye::new(camera, self.scene.detail), &self.loaded.spheres[..]));
        let mut moment = self.content.moment(time, before, view);
        for draw in &mut moment.draws {
            draw.mesh = self.loaded.meshes[draw.mesh.0 as usize];
            draw.material = self.loaded.materials[draw.material.0 as usize];
        }
        moment
    }

    /// Flames, sparks and smoke of the scene at a time, which go over a frame.
    pub fn flames(&mut self, camera: &Camera, time: f32) -> Vec<Sprites> {
        let mut sprites = self.content.flames.draw(camera, time);
        for Sprites { picture, .. } in &mut sprites {
            *picture = picture.map(|id| self.loaded.textures[id.0 as usize]);
        }
        sprites
    }

    /// The frame that shows a moment in the light of the scene. The moment may have got more to draw
    /// since the scene gave it.
    pub fn frame<'f>(
        &'f self,
        camera: Camera,
        moment: &'f Moment,
        index: u32,
        time: f32,
        before: Option<f32>,
    ) -> Frame<'f> {
        let scene = &self.scene;
        let previous =
            Previous { transforms: &moment.transforms_before, joints: &moment.joints_before };
        let frame = Frame {
            lights: &self.lights,
            sky: scene.sky,
            ground: scene.ground,
            sky_map: self.sky_map,
            fog: scene.fog(),
            background: scene.background,
            time,
            index,
            effects: scene.effects(),
            output: scene.output(),
            encoded: scene.encoded,
            mirror: self.content.place.as_ref().and_then(|place| place.water),
            gloss: scene.gloss,
            joints: &moment.joints,
            draws: &moment.draws,
            only_light: &moment.only_light,
            order: scene.order(),
            previous: before.map(|_| previous),
            occlusion_culling: scene.occlusion_culling,
            ..Frame::new(camera)
        };
        self.visuals.over(frame, moment, self.indoors())
    }

    /// Those of the scene and of the things in it.
    pub fn lights(&self) -> &[Light] {
        &self.lights
    }

    /// Everything in the scene that burns.
    pub fn fires(&self) -> &[Fire] {
        &self.fires
    }

    /// Looks up what the parameters of the picture are at present, for the hour and the weather of the scene.
    pub fn follow(&mut self, parameters: &Parameters) {
        let place = self.scene.place.clone().unwrap_or_default();
        let weights = visuals::weights_of(&place, self.indoors());
        self.visuals.follow(parameters, &weights);
        self.visuals.light(&self.lights, self.own, &self.fires);
    }

    /// The scene is a room.
    pub fn indoors(&self) -> bool {
        self.content.place.as_ref().is_some_and(|place| place.report.indoors)
    }

    /// Draws one frame as the scene's own camera sees it.
    pub fn render(
        &mut self,
        renderer: &mut Renderer,
        target: TargetId,
        index: u32,
        time: f32,
        before: Option<f32>,
    ) -> Result<Report> {
        let camera = self.scene.camera();
        let flames = self.flames(&camera, time);
        let strokes: Vec<_> = flames.iter().map(Sprites::stroke).collect();
        let moment = self.moment(&camera, time, before);
        let frame = self.frame(camera, &moment, index, time, before);
        Ok(renderer.render_over(target, &frame, Over { strokes: &strokes, ..Over::default() })?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stand(bones: usize) -> Option<Stand> {
        Some(Stand {
            place: Affine3A::IDENTITY,
            bones: vec![Affine3A::IDENTITY; bones],
            hidden: vec![],
            headless: false,
        })
    }

    #[test]
    fn a_stand_for_another_skeleton_is_not_taken() {
        let mut given = Given::default();
        given.take(stand(20), 20);
        assert!(given.now.is_some() && given.before.is_none());
        for wrong in [stand(19), stand(21), stand(0), None] {
            given.take(stand(20), 20);
            given.take(wrong, 20);
            assert!(given.now.is_none() && given.before.is_some());
        }
    }
}
