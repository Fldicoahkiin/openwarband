//! The map of a campaign on the renderer: its ground and water, trees, and the icons of parties.
//!
//! `map.txt` and `map_icons.txt` of the module say what is there. Whoever runs the campaign says where each party
//! is, see [`Chart::show`].

use crate::{
    flames::{Added, FIRST_COLOR, Flames, Flow as PourAs, Sprites},
    garment::Garment,
    map_ground::{self, Coat, Lay, Relief},
    map_light::{self, Glow, Weather},
    map_trees::{self, Growth, WOODS},
    remade::FromPacks,
    resources::{self, Catalog, LoadReport, Loaded, MeshContent, Pace, Remake},
    scene::{Effects, Scene, Shadows},
    sky,
    stage::Moment,
    techniques,
};
use anyhow::{Context, Result, ensure};
use glam::{Affine3A, Quat, Vec2, Vec3};
use openwarband_assets::{Library, Located, Part};
use openwarband_module::{Folder, Row};
use openwarband_remaster::Packs;
use openwarband_render::{
    Affine, Alpha, Camera, Draw, Frame, Indices, JointRange, Light, Material, MaterialId, MeshData,
    MeshId, PixelFormat, Previous, Renderer, SkyMap, StrokeKind, TextureId, TextureSource,
    TextureUse, TransparentOrder, Vertex,
};
use openwarband_table::{Words, say};
use std::{
    collections::{HashMap, HashSet},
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
/// How far waves of the sea move in a second, in parts of their texture.
const SEA_SPEED: Vec2 = Vec2::new(0.0, -0.02);
/// Units from the eye to the end of shadows, and over how much of one their edge fades. They fall on the ground and on
/// nothing else, as in pictures of WSE2.
const SHADOWS: f32 = 200.0;
const SOFT: f32 = 0.25;
/// Meshes of icons that move count time from here, and go round in so much of it.
const FIRST_MOMENT: f32 = 100.0;
const MOMENTS: f32 = 40.0;
/// The square of how far flags are seen to move.
const CLOTH_MOVES: f32 = 2000.0;
/// Flags wave towards the east, whichever way their town is turned.
const WAVES_TO: f32 = std::f32::consts::FRAC_PI_2;

/// What a map is made with. Another one needs another map.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Making {
    /// Units that a texture of the ground reaches.
    pub reach: f32,
    /// Degrees by which the waves of the sea are turned.
    pub sea: f32,
    /// The same for foam and for rivers, and how far they move in a second, in parts of their texture.
    pub foam: (f32, Vec2),
    pub river: (f32, Vec2),
    /// Trees on each triangle of forest, and how large they are, compared with their meshes.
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
    /// It has begun a battle, and the sign of one stands in its place. Towns are seen beside it.
    pub in_battle: bool,
    pub is_static: bool,
    /// From 0 to 1.
    pub opacity: f32,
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

/// The pictures of a mesh that moves, one after the other.
struct Gait {
    times: Vec<f32>,
    poses: Vec<Vec<Vertex>>,
    indices: Vec<u32>,
    /// One for each moment of it that is seen at once.
    meshes: Vec<MeshId>,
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
    /// The colours of its light, and for which time.
    glow: (Glow, Option<f32>),
    sky: Option<TextureId>,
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
    for Coat { material: name, over, is_water, shaded, speed, pieces } in coats {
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
        let mut look = catalog.made_of(source, false)?;
        if let Some(technique) = &mut look.technique
            && shaded
        {
            let rule = techniques::on_map(catalog.rules[technique.id.0 as usize]);
            technique.id = catalog.rule(rule);
        }
        let material = Material {
            alpha: if over { Alpha::Blend } else { Alpha::Opaque },
            margin: 0.0,
            writes_depth: !over,
            casts_shadow: false,
            ..look
        };
        let first = catalog.add_material(name, material);
        let waves = if is_water { source.normal.as_ref() } else { None };
        let materials = catalog.moved_by(waves, first)?;
        for piece in pieces {
            let mut spread = spread(catalog, piece, materials.clone());
            spread.flow = speed;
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

/// The material of something that stands on the ground: no shadow falls on it, and it casts one or not.
pub(crate) fn standing(catalog: &mut Catalog, known: MaterialId, casts_shadow: bool) -> MaterialId {
    let (name, look) = catalog.materials[known.0 as usize].clone();
    let own = (name, Material { casts_shadow, receives_shadow: false, ..look });
    let same = catalog.materials.iter().position(|other| *other == own);
    same.map_or_else(|| catalog.add_material(&own.0, own.1), |n| MaterialId(n as u32))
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
                let material = standing(catalog, material, casts);
                let gait = gaits.place(&name, n, || Moves::Remade(meshes.clone(), remake));
                icon.parts.push(IconPart { mesh, material, gait });
            }
            return Ok(icon);
        }
        for (n, source) in meshes.into_iter().enumerate() {
            // Those of people hold out their arms, and stand in their first frame.
            let part = Part { frame: source.mesh.frames.first().copied(), ..Part::plain(source) };
            let known = catalog.material(source, &source.mesh.material, false)?;
            let material = standing(catalog, known, casts);
            let gait = gaits.place(&name, n, || Moves::Original(source));
            icon.parts.push(IconPart { mesh: catalog.mesh(&part), material, gait });
        }
        Ok(icon)
    }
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
    fn learn(&mut self, at: usize) -> Result<Option<Words>> {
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
        let times = frames.iter().map(|time| *time as f32).collect();
        *gait = Some(Gait { times, poses, indices: content.indices, meshes: vec![] });
        Ok(None)
    }

    /// Makes a mesh as it is at a moment, the one with this number among those of the present picture. Nothing for
    /// one that does not move.
    fn pose(
        &mut self,
        renderer: &mut Renderer,
        at: usize,
        number: usize,
        time: f32,
    ) -> Result<Option<MeshId>> {
        let Some(Some(gait)) = &mut self.all[at].1 else { return Ok(None) };
        let vertices = gait.at(time);
        if let Some(mesh) = gait.meshes.get(number) {
            renderer.update_mesh(*mesh, &vertices)?;
            return Ok(Some(*mesh));
        }
        if vertices.len() > self.room {
            // The others that are there already have to do.
            return Ok(gait.meshes.last().copied());
        }
        self.room -= vertices.len();
        let indices = Indices::U32(&gait.indices);
        let mesh =
            renderer.create_mesh(&MeshData { vertices: &vertices, indices, dynamic: true })?;
        gait.meshes.push(mesh);
        Ok(Some(mesh))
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
        let time = time.clamp(self.times[0], self.times[self.times.len() - 1]);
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
        let Making { reach, sea, foam, river, .. } = making;
        let lay = Lay {
            reach,
            sea: sea.to_radians(),
            foam: foam.0.to_radians(),
            river: river.0.to_radians(),
            sea_speed: SEA_SPEED,
            foam_speed: foam.1,
            river_speed: river.1,
        };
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
            let part = Part::plain(mesh);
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
                && let Some(why) = gaits.learn(at)?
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
            glow: Default::default(),
            sky: None,
            standing: vec![],
            before: HashMap::new(),
        };
        chart.look_up(renderer)?;
        Ok(chart)
    }

    pub fn load_report(&self) -> &LoadReport {
        &self.loaded.report
    }

    /// What packs have in place of things on it.
    pub fn remade(&self) -> &FromPacks {
        &self.loaded.report.remaster
    }

    /// Gets the sky ready. It is the same in any weather.
    fn look_up(&mut self, renderer: &mut Renderer) -> Result<()> {
        let sky = self.library.skies.first().context("the table of skies is empty")?;
        let pixels = sky::panorama(self.library, &sky.mesh, true)?;
        let source = TextureSource::Pixels {
            size: sky::SIZE,
            format: PixelFormat::Rgba16Float,
            levels: &[&pixels],
        };
        self.sky = Some(renderer.create_texture(source, TextureUse::Color)?);
        Ok(())
    }

    /// Takes the light of an hour from here on, for a picture at some time in seconds.
    pub fn shine(&mut self, weather: &Weather, time: f32) -> Result<()> {
        let (glow, last) = &mut self.glow;
        glow.settle(weather, last.map_or(0.0, |last| time - last));
        *last = Some(time);
        map_light::light(&mut self.scene, self.library, weather, glow)?;
        self.lights = self.scene.lights();
        Ok(())
    }

    /// How high an icon reaches above its place, in units.
    pub fn top(&self, icon: i64) -> f32 {
        usize::try_from(icon).ok().and_then(|n| self.icons.get(n)).map_or(0.0, |icon| icon.top)
    }

    /// Shows these parties. `time` is that of the picture in seconds, and those who walk go through their mesh so many
    /// times in one.
    pub fn show<'t>(
        &mut self,
        renderer: &mut Renderer,
        tokens: impl IntoIterator<Item = Token<'t>>,
        eye: Vec3,
        (time, pace): (f32, f32),
    ) -> Result<()> {
        let was = std::mem::take(&mut self.standing);
        self.before = was.into_iter().map(|(name, draw)| (name, draw.transform)).collect();
        let (mut shown, mut added) = (vec![], vec![]);
        for token in tokens {
            shown.extend(self.of_party(&token, eye, (time, pace)));
            added.extend(token.particles.iter().zip(0..).filter_map(|(system, n)| {
                Some(Added {
                    number: u64::from(token.number) << 32 | n,
                    system: u32::try_from(*system).ok()?,
                    place: token.place,
                    color: [FIRST_COLOR; 3],
                    flow: PourAs::Usual(1.0),
                })
            }));
            if token.in_battle {
                let place = Affine3A::from_rotation_translation(
                    // Each battle is turned another way.
                    Quat::from_rotation_z(token.number as f32),
                    token.place.translation.into(),
                );
                for (n, (mesh, material)) in self.battle.iter().enumerate() {
                    let color = [1.0, 1.0, 1.0, token.opacity];
                    let draw = Draw { transform: place.into(), color, ..still(*mesh, *material) };
                    self.standing.push((name(BATTLES, token.number, n), draw));
                }
            }
        }
        self.flames.follow(&added);
        // Whoever is at the same moment of the same mesh shares it.
        let mut poses = HashMap::<usize, Vec<(u32, Option<MeshId>)>>::new();
        for Shown { name: (kind, number), icon, place, moment, alpha } in shown {
            let Icon { parts, scale, .. } = &self.icons[icon];
            let transform = (place * Affine3A::from_scale(Vec3::splat(*scale))).into();
            for (n, part) in parts.iter().enumerate() {
                let mut mesh = part.mesh;
                if let Some(moment) = moment {
                    if let Some(why) = self.gaits.learn(part.gait)? {
                        println!("{why}");
                    }
                    let known = poses.entry(part.gait).or_default();
                    let same = known.iter().find(|(own, _)| *own == moment.to_bits());
                    let posed = match same {
                        Some((_, posed)) => *posed,
                        None => {
                            let posed =
                                self.gaits.pose(renderer, part.gait, known.len(), moment)?;
                            known.push((moment.to_bits(), posed));
                            posed
                        }
                    };
                    mesh = posed.unwrap_or(mesh);
                }
                let color = [1.0, 1.0, 1.0, alpha];
                let draw = Draw { transform, color, ..still(mesh, part.material) };
                self.standing.push((name(kind, number, n), draw));
            }
        }
        Ok(())
    }

    /// The icon of a party, its banner, and the extra one that it may have.
    fn of_party(
        &self,
        token: &Token,
        eye: Vec3,
        (time, pace): (f32, f32),
    ) -> impl Iterator<Item = Shown> + use<> {
        let icon = |number: i64| usize::try_from(number).ok().filter(|n| *n < self.icons.len());
        let own = icon(token.icon).filter(|_| !token.in_battle || token.is_static);
        let shown = |kind, icon: Option<usize>, place, moment, alpha: f32| {
            let alpha = alpha * token.opacity;
            Some(Shown { name: (kind, token.number), icon: icon?, place, moment, alpha })
        };
        // Not everybody is at the same moment.
        let number = f64::from(token.number);
        let goes_round = |turns: f64| FIRST_MOMENT + MOMENTS * turns.fract() as f32;
        let waves = goes_round(f64::from(time) + 0.05 * number);
        let banner = Some(token.banner).filter(|banner| *banner > 0).and_then(icon);
        let beside = own.map_or(Vec3::ZERO, |own| self.icons[own].offset);
        let beside = token.place.transform_point3(beside);
        let beside = Affine3A::from_rotation_translation(Quat::from_rotation_z(WAVES_TO), beside);
        let extra = token.extra.and_then(|[number, far, rises, turns, fades]| {
            let [far, rises, turns, fades] =
                [far, rises, turns, fades].map(|value| value as f32 * HUNDREDTHS);
            let wave = |rate: f32| (time * rate * TAU).sin();
            let lifted = Affine3A::from_rotation_translation(
                Quat::from_rotation_z((time * turns).fract() * TAU),
                Vec3::Z * if rises == 0.0 { far } else { far * wave(rises) },
            );
            let alpha = if fades == 0.0 { 1.0 } else { 0.5 + 0.5 * wave(fades) };
            shown(EXTRAS, icon(number), token.place * lifted, Some(waves), alpha)
        });
        let walks = goes_round(f64::from(pace) * (f64::from(time) + number));
        let party = shown(PARTIES, own, token.place, token.walks.then_some(walks), 1.0);
        // Cloth moves in the wind, whether its party does or not, unless nobody could see that.
        let is_near = eye.distance_squared(token.place.translation.into()) < CLOTH_MOVES;
        let banner = shown(BANNERS, banner, beside, is_near.then_some(waves), 1.0);
        [party, banner, extra].into_iter().flatten()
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
                StrokeKind::Mark { .. } | StrokeKind::Letters => {}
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
        let sky_map = scene.sky_map.as_ref().and_then(|map| {
            Some(SkyMap {
                texture: self.sky?,
                strength: map.strength,
                light: map.light.unwrap_or(map.strength),
                turn: map.turn.to_radians(),
                visible: map.visible,
            })
        });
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
            sky_map,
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
            gait.meshes.into_iter().try_for_each(|mesh| renderer.destroy_mesh(mesh))?;
        }
        if let Some(sky) = self.sky {
            renderer.destroy_texture(sky)?;
        }
        Ok(self.loaded.destroy(renderer)?)
    }
}

/// Something with an icon, on its way to the renderer.
struct Shown {
    name: (u64, u32),
    icon: usize,
    place: Affine3A,
    /// Where in its mesh it is, if it moves.
    moment: Option<f32>,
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
    fn a_mesh_that_moves_is_between_its_pictures_and_ends_with_the_last_one() {
        let vertex = |x: f32| resources::vertex(Vec3::X * x, Vec3::Z, [0.0; 2]);
        let gait = Gait {
            times: vec![100.0, 110.0, 140.0],
            poses: vec![vec![vertex(0.0)], vec![vertex(1.0)], vec![vertex(0.0)]],
            indices: vec![],
            meshes: vec![],
        };
        let at = |time: f32| gait.at(time)[0].position[0];
        for (time, x) in
            [(1.0, 0.0), (100.0, 0.0), (105.0, 0.5), (110.0, 1.0), (125.0, 0.5), (150.0, 0.0)]
        {
            assert!((at(time) - x).abs() < 1e-5, "{time}: {} {x}", at(time));
        }
    }

    #[test]
    fn materials_say_when_they_are_drawn() {
        assert_eq!([0x100, 0x0f00_0100, 0x0200_2040, 0x0800_0000].map(order), [0, -1, 2, -8]);
    }
}
