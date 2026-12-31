//! The map of a campaign on the renderer: its ground and water, trees, and the icons of parties.
//!
//! `map.txt` and `map_icons.txt` of the module say what is there. Whoever runs the campaign says where each party
//! is, see [`Chart::show`].

use crate::{
    flames::{Added, FIRST_COLOR, Flames, Flow as PourAs, Sprites},
    garment::Garment,
    map_ground::{self, Coat, Flow, Lay, Relief},
    map_light::{self, Weather},
    map_trees::{self, Growth, WOODS},
    remade::FromPacks,
    resources::{self, Catalog, LoadReport, Loaded, MeshContent, Pace, Remake},
    scene::{Effects, Scene, Shadows},
    stage::Moment,
};
use anyhow::{Context, Result, ensure};
use glam::{Affine3A, Quat, Vec2, Vec3};
use openwarband_assets::{Library, Located, Part};
use openwarband_module::{Folder, Row};
use openwarband_remaster::Packs;
use openwarband_render::{
    Affine, Alpha, Camera, Draw, Frame, Indices, JointRange, Light, Material, MaterialId, MeshData,
    MeshId, Previous, Renderer, StrokeKind, TransparentOrder, Vertex,
};
use openwarband_table::{Words, say};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    f32::consts::TAU,
    time::Duration,
};

/// `mcn_no_shadow` in `header_map_icons.py`.
const NO_SHADOW: i64 = 1;
/// Icons of a module. Prophesy of Pendor has 310.
const MOST_ICONS: usize = 10_000;
/// The mesh above a battle.
const BATTLE: &str = "battle_icon";
/// Corners of all frames of all icons that move, some 150 MB of them. Those of Native have 140,000.
const MOST_CORNERS: usize = 2_000_000;
/// Scripts count how an extra icon moves in hundredths, as they do unless they say otherwise.
const HUNDREDTHS: f32 = 0.01;
/// Pictures of moving water that are shown each second, as in scenes.
const WAVES_A_SECOND: f32 = 15.0;
/// Units from the eye to the end of shadows, and over how much of one their edge fades.
const SHADOWS: f32 = 60.0;
const SOFT: f32 = 0.01;

/// What a map is made with. Another one needs another map.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Making {
    /// Units that a texture of the ground reaches.
    pub reach: f32,
    /// Degrees by which the texture of the water is turned, and how far it moves in a second, in parts of itself.
    pub sea: (f32, Vec2),
    pub river: (f32, Vec2),
    /// Trees on a square unit of forest, and how large they are, compared with their meshes.
    pub trees: f32,
    pub tree_size: f32,
    /// How many meshes there are of the usual trees, and of those in snow, in the steppe and in the desert.
    pub tree_kinds: [usize; WOODS.len()],
}

/// What has to be known about a party to show it.
#[derive(Clone, Copy, Debug)]
pub struct Token<'t> {
    /// Tells it from the others, from picture to picture.
    pub number: u32,
    /// Where it is and which way it faces.
    pub place: Affine3A,
    /// Lines of `map_icons.txt`. The first one is no banner.
    pub icon: i64,
    pub banner: i64,
    /// See `party_set_extra_icon`.
    pub extra: Option<[i64; 5]>,
    pub walks: bool,
    /// Particle systems by their numbers, such as the smoke over a village.
    pub particles: &'t [i64],
}

/// Something of the ground that stays where it is.
struct Spread {
    mesh: MeshId,
    /// One for each picture of the waves. Land has a single one.
    materials: Vec<MaterialId>,
    flow: Vec2,
}

/// A line of `map_icons.txt`.
struct Icon {
    parts: Vec<IconPart>,
    scale: f32,
    /// Where a banner stands beside it.
    offset: Vec3,
    /// How high its mesh reaches, in units of the map.
    top: f32,
}

struct IconPart {
    mesh: MeshId,
    material: MaterialId,
    /// Its place in [`Gaits`].
    gait: usize,
}

/// Where the pictures of a mesh that moves come from.
enum Moves<'a> {
    Original(Located<'a>),
    /// A new model goes where all parts of the original go.
    Remade(Vec<Located<'a>>, Remake),
}

/// How the icons of a map move. Each mesh is there once, however many icons have it.
struct Gaits<'a> {
    known: HashMap<(String, usize), usize>,
    /// Where its frames come from, and what it is like once it has moved. Many meshes do not.
    all: Vec<(Moves<'a>, Option<Option<Gait>>)>,
    /// Corners that there is still room for.
    room: usize,
}

/// The pictures of a mesh that moves, one after the other. Everybody with the same icon walks in step.
struct Gait {
    times: Vec<f32>,
    poses: Vec<Vec<Vertex>>,
    mesh: MeshId,
}

/// The map of a module, ready to be drawn.
pub struct Chart<'a> {
    pub making: Making,
    /// Its light and what is done to its picture.
    pub scene: Scene,
    library: &'a Library,
    loaded: Loaded,
    lights: Vec<Light>,
    ground: Vec<Spread>,
    icons: Vec<Icon>,
    gaits: Gaits<'a>,
    battle: Vec<(MeshId, MaterialId)>,
    flames: Flames,
    /// What stands on the map now, by names that stay from picture to picture.
    standing: Vec<(u64, Draw)>,
    /// Where all of that was in the last picture.
    before: HashMap<u64, Affine>,
}

/// The signed four bits of a material that say when it is drawn. Lower ones come first.
fn order(flags: u32) -> i8 {
    ((flags >> 24 & 0xf) as i8) << 4 >> 4
}

fn still(mesh: MeshId, material: MaterialId) -> Draw {
    Draw {
        mesh,
        material,
        transform: Affine::IDENTITY,
        color: [1.0; 4],
        joints: JointRange::default(),
        uv_offset: [0.0; 2],
    }
}

/// Puts the ground into the catalog: for each piece its order, what it is, and how its water flows.
fn lay_ground(catalog: &mut Catalog, coats: Vec<Coat>) -> Result<Vec<Spread>> {
    let library = catalog.library;
    let mut out = vec![];
    for Coat { material: name, over, flow, pieces } in coats {
        // The last one of this name counts, so that a module can bring its own.
        let source = library.materials().filter(|m| m.name.eq_ignore_ascii_case(name)).last();
        let Some(source) = source else {
            *catalog.missing.entry(format!("material {name}")).or_default() += 1;
            // Only what lies below everything else must not be a hole.
            if !over {
                let material = catalog.add_material(name, Material::default());
                out.extend(
                    pieces.into_iter().map(|piece| (0, spread(catalog, piece, vec![material]))),
                );
            }
            continue;
        };
        let water = flow != Flow::default();
        let material = Material {
            alpha: if over { Alpha::Blend } else { Alpha::Opaque },
            margin: 0.0,
            writes_depth: !over,
            casts_shadow: false,
            ..catalog.made_of(source, false)?
        };
        let first = catalog.add_material(name, material);
        let waves = if water { source.normal.as_ref() } else { None };
        let materials = catalog.moved_by(waves, first)?;
        for piece in pieces {
            let mut spread = spread(catalog, piece, materials.clone());
            spread.flow = flow.speed;
            out.push((order(source.flags), spread));
        }
    }
    // Those of the same order stay as they are.
    out.sort_by_key(|(order, _)| *order);
    Ok(out.into_iter().map(|(_, spread)| spread).collect())
}

fn spread(catalog: &mut Catalog, piece: MeshContent, materials: Vec<MaterialId>) -> Spread {
    Spread { mesh: catalog.made("the ground of the map", piece), materials, flow: Vec2::ZERO }
}

impl Icon {
    fn new<'a>(catalog: &mut Catalog<'a>, gaits: &mut Gaits<'a>, row: &Row) -> Result<Self> {
        let library = catalog.library;
        let real = |name| row.real(name).unwrap_or(0.0) as f32;
        let mut icon = Self {
            parts: vec![],
            scale: real("scale"),
            offset: Vec3::from(["x", "y", "z"].map(real)),
            top: 0.0,
        };
        let name = row.text("mesh").map(|name| name.show().into_owned()).unwrap_or_default();
        let casts = row.whole("flags").unwrap_or(0) & NO_SHADOW == 0;
        let meshes = catalog.found(library.meshes(&name))?.unwrap_or_default();
        if let Some((_, finest)) =
            catalog.remade_levels(&name, false).and_then(|levels| levels.into_iter().next())
        {
            let parts = finest.into_iter().zip(catalog.finest_of(&name));
            for (n, ((mesh, material), remake)) in parts.enumerate() {
                let material = if casts { material } else { without_shadow(catalog, material) };
                let gait = gaits.place(&name, n, || Moves::Remade(meshes.clone(), remake));
                icon.parts.push(IconPart { mesh, material, gait });
            }
            return Ok(icon);
        }
        for (n, source) in meshes.into_iter().enumerate() {
            let part = Part {
                mesh: source,
                bone: None,
                frame: None,
                mirror: false,
                material: None,
                color: !0,
                shape: None,
            };
            let known = catalog.material(source, &source.mesh.material, false)?;
            let material = if casts { known } else { without_shadow(catalog, known) };
            let gait = gaits.place(&name, n, || Moves::Original(source));
            icon.parts.push(IconPart { mesh: catalog.mesh(&part), material, gait });
        }
        Ok(icon)
    }
}

/// The same material on something that throws no shadow.
fn without_shadow(catalog: &mut Catalog, material: MaterialId) -> MaterialId {
    let (name, look) = catalog.materials[material.0 as usize].clone();
    let look = Material { casts_shadow: false, ..look };
    let same = catalog.materials.iter().position(|other| *other == (name.clone(), look));
    same.map(|n| MaterialId(n as u32)).unwrap_or_else(|| catalog.add_material(&name, look))
}

impl<'a> Gaits<'a> {
    /// The place of a part of a mesh of this name. All icons that have it go through it together.
    fn place(&mut self, name: &str, part: usize, source: impl FnOnce() -> Moves<'a>) -> usize {
        let next = self.all.len();
        *self.known.entry((name.to_ascii_lowercase(), part)).or_insert_with(|| {
            self.all.push((source(), None));
            next
        })
    }

    /// Reads all pictures of a mesh, unless they are there. One that has too many corners in all of them stands still,
    /// and the answer says so.
    fn learn(&mut self, renderer: &mut Renderer, at: usize) -> Result<Option<Words>> {
        let (source, gait @ None) = &mut self.all[at] else { return Ok(None) };
        let gait = gait.insert(None);
        let Some((part, frames)) = source.frames() else { return Ok(None) };
        let content = match source {
            Moves::Original(part) => MeshContent::of_game(*part, Some(frames[0]))?,
            Moves::Remade(_, remake) => remake.clone().content(),
        };
        let corners = content.vertices.len().saturating_mul(frames.len());
        if corners > self.room {
            let (name, room, count) = (&part.mesh.name, self.room, frames.len());
            return Ok(Some(say!(
                "the icon {name} stands still: {corners} corners in its {count} frames are too many, and there is room for {room}",
                "图标 {name} 不会动：{count} 帧一共 {corners} 个顶点，太多了，只剩 {room} 个的位置"
            )));
        }
        self.room -= corners;
        let poses = match source {
            Moves::Original(part) => {
                let others =
                    frames[1..].iter().map(|frame| MeshContent::of_game(*part, Some(*frame)));
                let others = others.map(|content| Ok(content?.vertices));
                [Ok(content.vertices)].into_iter().chain(others).collect::<Result<Vec<_>>>()?
            }
            Moves::Remade(parts, _) => Garment::poses(parts, &content, frames)?,
        };
        let indices = Indices::U32(&content.indices);
        let mesh =
            renderer.create_mesh(&MeshData { vertices: &poses[0], indices, dynamic: true })?;
        let times = frames.iter().map(|time| *time as f32).collect();
        *gait = Some(Gait { times, poses, mesh });
        Ok(None)
    }

    /// The mesh of something that moves.
    fn mesh(&self, at: usize) -> Option<MeshId> {
        self.all[at].1.as_ref()?.as_ref().map(|gait| gait.mesh)
    }
}

impl<'a> Moves<'a> {
    /// The frames of a mesh that moves, but for the first one, which is that of somebody who stands. The others go
    /// round.
    fn frames(&self) -> Option<(Located<'a>, &'a [i32])> {
        let part = match self {
            Self::Original(part) => *part,
            Self::Remade(parts, _) => *parts.first()?,
        };
        let [_, frames @ ..] = &part.mesh.frames[..] else { return None };
        let goes_round = frames.len() > 1
            && frames.is_sorted_by(|a, b| a <= b)
            && frames.first() != frames.last();
        goes_round.then_some((part, frames))
    }
}

impl Gait {
    /// The mesh at a moment, in the unit in which its file counts time.
    fn at(&self, time: f32) -> Vec<Vertex> {
        let (first, last) = (self.times[0], self.times[self.times.len() - 1]);
        let time = first + time.rem_euclid(last - first);
        let next = self.times.partition_point(|own| *own <= time).clamp(1, self.times.len() - 1);
        let (from, to) = (self.times[next - 1], self.times[next]);
        let share = if to > from { (time - from) / (to - from) } else { 0.0 };
        let mix = |a: [f32; 3], b: [f32; 3]| Vec3::from(a).lerp(b.into(), share);
        let pairs = self.poses[next - 1].iter().zip(&self.poses[next]);
        pairs
            .map(|(a, b)| Vertex {
                position: mix(a.position, b.position).into(),
                normal: mix(a.normal, b.normal).normalize_or(Vec3::Z).into(),
                ..*a
            })
            .collect()
    }
}

impl<'a> Chart<'a> {
    /// Loads the map of a module.
    pub fn load(
        renderer: &mut Renderer,
        library: &'a Library,
        module: &Folder,
        packs: Packs,
        making: Making,
    ) -> Result<Self> {
        let table = |file| module.table(file).map_err(|problem| anyhow::anyhow!("{problem}"));
        let relief = Relief::read(&table("map.txt")?).context("map.txt")?;
        let flow = |(turn, speed): (f32, Vec2)| Flow { turn: turn.to_radians(), speed };
        let lay = Lay { reach: making.reach, sea: flow(making.sea), river: flow(making.river) };
        let mut catalog = Catalog::with(library, packs);
        let mut ground = lay_ground(&mut catalog, map_ground::coats(&relief, &lay))?;
        let growth =
            Growth { dense: making.trees, size: making.tree_size, kinds: making.tree_kinds };
        for (mesh, material) in map_trees::plant(&mut catalog, &relief, &growth)? {
            ground.push(Spread { mesh, materials: vec![material], flow: Vec2::ZERO });
        }
        let icons = table("map_icons.txt")?;
        let rows = icons.rows("icons");
        ensure!(rows.len() <= MOST_ICONS, "{} icons in map_icons.txt", rows.len());
        let names: Vec<String> =
            rows.iter().filter_map(|row| Some(row.text("mesh")?.show().into_owned())).collect();
        catalog.look_ahead(&names.iter().map(String::as_str).collect());
        let mut gaits = Gaits { known: HashMap::new(), all: vec![], room: MOST_CORNERS };
        let icons: Result<Vec<Icon>> =
            rows.iter().map(|row| Icon::new(&mut catalog, &mut gaits, row)).collect();
        let mut icons = icons?;
        let mut battle = vec![];
        for mesh in catalog.found(library.meshes(BATTLE))?.unwrap_or_default() {
            let part = Part {
                mesh,
                bone: None,
                frame: None,
                mirror: false,
                material: None,
                color: !0,
                shape: None,
            };
            let material = catalog.material(mesh, &mesh.mesh.material, false)?;
            battle.push((catalog.mesh(&part), material));
        }
        let (mut flames, _) = Flames::new(&mut catalog, &[])?;
        flames.learn_all(&mut catalog)?;
        // The heights of icons say where their names stand.
        let wanted: HashSet<MeshId> =
            icons.iter().flat_map(|icon| icon.parts.iter().map(|part| part.mesh)).collect();
        let pace = Pace { per_frame: Duration::MAX };
        let mut loaded = resources::load(renderer, &mut catalog, &wanted, pace, |_, _| Ok(()))?;
        if !catalog.missing.is_empty() {
            println!("not in the game: {:?}", catalog.missing);
        }
        let mesh = |id: MeshId| loaded.meshes[id.0 as usize];
        let material = |id: MaterialId| loaded.materials[id.0 as usize];
        for spread in &mut ground {
            spread.mesh = mesh(spread.mesh);
            spread.materials.iter_mut().for_each(|id| *id = material(*id));
        }
        for icon in &mut icons {
            for part in &mut icon.parts {
                let content = loaded.contents[part.mesh.0 as usize].as_ref();
                let heights = content.iter().flat_map(|content| &content.vertices);
                let top = heights.map(|vertex| vertex.position[2]).fold(0.0, f32::max);
                icon.top = icon.top.max(top * icon.scale);
                (part.mesh, part.material) = (mesh(part.mesh), material(part.material));
            }
        }
        for at in 0..gaits.all.len() {
            // Fitting a new model takes longer than a picture has time for.
            if matches!(gaits.all[at].0, Moves::Remade(..))
                && let Some(why) = gaits.learn(renderer, at)?
            {
                loaded.report.remaster.tell(why);
            }
        }
        for (id, look) in &mut battle {
            (*id, *look) = (mesh(*id), material(*look));
        }
        let scene = Scene {
            effects: Effects {
                shadows: Some(Shadows { distance: SHADOWS, softness: SOFT, ..Shadows::default() }),
                ..Effects::default()
            },
            ..Scene::default()
        };
        let mut chart = Self {
            making,
            scene,
            library,
            loaded,
            lights: vec![],
            ground,
            icons,
            gaits,
            battle,
            flames,
            standing: vec![],
            before: HashMap::new(),
        };
        chart.shine(&Weather { hour: 12.0, ..Weather::default() })?;
        Ok(chart)
    }

    pub fn load_report(&self) -> &LoadReport {
        &self.loaded.report
    }

    /// What packs have in place of things on it.
    pub fn remade(&self) -> &FromPacks {
        &self.loaded.report.remaster
    }

    /// Takes the light of an hour from here on.
    pub fn shine(&mut self, weather: &Weather) -> Result<()> {
        map_light::light(&mut self.scene, self.library, weather)?;
        self.lights = self.scene.lights();
        Ok(())
    }

    /// How high an icon reaches above its place, in units.
    pub fn top(&self, icon: i64) -> f32 {
        usize::try_from(icon).ok().and_then(|n| self.icons.get(n)).map_or(0.0, |icon| icon.top)
    }

    /// Shows these parties, and battles at these places. `time` is that of the picture in seconds, and those who
    /// move go through so much of their mesh in one, as its file counts time.
    pub fn show<'t>(
        &mut self,
        renderer: &mut Renderer,
        tokens: impl IntoIterator<Item = Token<'t>>,
        battles: &[Vec3],
        (time, pace): (f32, f32),
    ) -> Result<()> {
        let was = std::mem::take(&mut self.standing);
        self.before = was.into_iter().map(|(name, draw)| (name, draw.transform)).collect();
        let (mut shown, mut added) = (vec![], vec![]);
        for token in tokens {
            shown.extend(self.of_party(&token, time));
            added.extend(token.particles.iter().zip(0..).filter_map(|(system, n)| {
                Some(Added {
                    number: u64::from(token.number) << 32 | n,
                    system: u32::try_from(*system).ok()?,
                    place: token.place,
                    color: [FIRST_COLOR; 3],
                    flow: PourAs::Usual(1.0),
                })
            }));
        }
        self.flames.follow(&added);
        let walking: BTreeSet<usize> =
            shown.iter().filter(|shown| shown.moves).map(|shown| shown.icon).collect();
        let parts = walking.into_iter().flat_map(|icon| &self.icons[icon].parts);
        for at in parts.map(|part| part.gait).collect::<BTreeSet<_>>() {
            if let Some(why) = self.gaits.learn(renderer, at)? {
                println!("{why}");
            }
            if let (_, Some(Some(gait))) = &self.gaits.all[at] {
                renderer.update_mesh(gait.mesh, &gait.at(time * pace))?;
            }
        }
        for Shown { name: (kind, number), icon, place, moves, alpha } in shown {
            let Icon { parts, scale, .. } = &self.icons[icon];
            let transform = (place * Affine3A::from_scale(Vec3::splat(*scale))).into();
            for (n, part) in parts.iter().enumerate() {
                let mesh = self.gaits.mesh(part.gait).filter(|_| moves).unwrap_or(part.mesh);
                let color = [1.0, 1.0, 1.0, alpha];
                let draw = Draw { transform, color, ..still(mesh, part.material) };
                self.standing.push((name(kind, number, n), draw));
            }
        }
        for (place, number) in battles.iter().zip(0..) {
            let transform = Affine3A::from_translation(*place).into();
            for (n, (mesh, material)) in self.battle.iter().enumerate() {
                self.standing.push((
                    name(BATTLES, number, n),
                    Draw { transform, ..still(*mesh, *material) },
                ));
            }
        }
        Ok(())
    }

    /// The icon of a party, its banner, and the extra one that it may have.
    fn of_party(&self, token: &Token, time: f32) -> impl Iterator<Item = Shown> + use<> {
        let icon = |number: i64| usize::try_from(number).ok().filter(|n| *n < self.icons.len());
        let own = icon(token.icon);
        let shown = |kind, icon: Option<usize>, place, moves, alpha| {
            Some(Shown { name: (kind, token.number), icon: icon?, place, moves, alpha })
        };
        let banner = Some(token.banner).filter(|banner| *banner > 0).and_then(icon);
        let beside = own.map_or(Vec3::ZERO, |own| self.icons[own].offset);
        let beside = token.place * Affine3A::from_translation(beside);
        let extra = token.extra.and_then(|[number, far, rises, turns, fades]| {
            let [far, rises, turns, fades] =
                [far, rises, turns, fades].map(|value| value as f32 * HUNDREDTHS);
            let wave = |rate: f32| (time * rate * TAU).sin();
            let lifted = Affine3A::from_rotation_translation(
                Quat::from_rotation_z((time * turns).fract() * TAU),
                Vec3::Z * if rises == 0.0 { far } else { far * wave(rises) },
            );
            let alpha = if fades == 0.0 { 1.0 } else { 0.5 + 0.5 * wave(fades) };
            shown(EXTRAS, icon(number), token.place * lifted, true, alpha)
        });
        let party = shown(PARTIES, own, token.place, token.walks, 1.0);
        // Cloth moves in the wind, whether its party does or not.
        [party, shown(BANNERS, banner, beside, true, 1.0), extra].into_iter().flatten()
    }

    /// Smoke and fire over parties at a time, which go over a frame.
    pub fn flames(&mut self, camera: &Camera, time: f32) -> Vec<Sprites> {
        // Particles fade in front of a surface over a share of the way to the end of the picture.
        let near = camera.far / 4096.0;
        let mut sprites = self.flames.draw(camera, time);
        for Sprites { kind, picture, .. } in &mut sprites {
            *picture = picture.map(|id| self.loaded.textures[id.0 as usize]);
            match kind {
                StrokeKind::Mix { soft } | StrokeKind::Add { soft } => *soft = near,
                StrokeKind::Mark { .. } => {}
            }
        }
        sprites
    }

    /// What there is to draw at a moment. `before` is the time of the picture before, if there was one.
    pub fn moment(&self, time: f32, before: Option<f32>) -> Moment {
        let wave = (time.max(0.0) * WAVES_A_SECOND) as usize;
        let ground = self.ground.iter().map(|spread| {
            // The normal map lies eight times as dense, so whole steps are not seen in it either.
            let uv_offset = (spread.flow * time).fract_gl().to_array();
            let material = spread.materials[wave % spread.materials.len()];
            Draw { uv_offset, ..still(spread.mesh, material) }
        });
        let mut moment = Moment::default();
        moment.draws.extend(ground);
        let count = moment.draws.len();
        moment.draws.extend(self.standing.iter().map(|(_, draw)| *draw));
        if before.is_some() {
            moment.transforms_before.resize(count, Affine::IDENTITY);
            let was = |(name, draw): &(u64, Draw)| {
                self.before.get(name).copied().unwrap_or(draw.transform)
            };
            moment.transforms_before.extend(self.standing.iter().map(was));
        }
        moment
    }

    /// The frame that shows a moment. The moment may have got more to draw since the map gave it.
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
        Frame {
            lights: &self.lights,
            sky: scene.sky,
            ground: scene.ground,
            fog: scene.fog(),
            background: scene.background,
            time,
            index,
            effects: scene.effects(),
            output: scene.output(),
            encoded: scene.encoded,
            gloss: scene.gloss,
            joints: &moment.joints,
            draws: &moment.draws,
            only_light: &moment.only_light,
            order: TransparentOrder::AsGiven,
            previous: before.map(|_| previous),
            ..Frame::new(camera)
        }
    }

    /// Frees everything that the map has on the renderer.
    pub fn destroy(self, renderer: &mut Renderer) -> Result<()> {
        for gait in self.gaits.all.into_iter().filter_map(|(_, gait)| gait.flatten()) {
            renderer.destroy_mesh(gait.mesh)?;
        }
        Ok(self.loaded.destroy(renderer)?)
    }
}

/// Something with an icon, on its way to the renderer.
struct Shown {
    name: (u64, u32),
    icon: usize,
    place: Affine3A,
    moves: bool,
    alpha: f32,
}

/// Kinds of things that stand on the map, for their names.
const PARTIES: u64 = 1;
const BANNERS: u64 = 2;
const EXTRAS: u64 = 3;
const BATTLES: u64 = 4;

/// The name that a draw keeps from picture to picture.
fn name(kind: u64, number: u32, part: usize) -> u64 {
    kind << 40 | u64::from(number) << 8 | part as u64 & 0xff
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn somebody_who_walks_goes_through_the_pictures_of_a_mesh_and_begins_anew() {
        let vertex = |x: f32| resources::vertex(Vec3::X * x, Vec3::Z, [0.0; 2]);
        let gait = Gait {
            times: vec![100.0, 110.0, 140.0],
            poses: vec![vec![vertex(0.0)], vec![vertex(1.0)], vec![vertex(0.0)]],
            mesh: MeshId(0),
        };
        let at = |time: f32| gait.at(time)[0].position[0];
        for (time, x) in
            [(0.0, 0.0), (5.0, 0.5), (10.0, 1.0), (25.0, 0.5), (40.0, 0.0), (45.0, 0.5)]
        {
            assert!((at(time) - x).abs() < 1e-5, "{time}: {} {x}", at(time));
        }
    }

    #[test]
    fn materials_say_when_they_are_drawn() {
        assert_eq!([0x100, 0x0f00_0100, 0x0200_2040, 0x0800_0000].map(order), [0, -1, 2, -8]);
    }
}
