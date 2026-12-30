//! Flames, sparks and smoke that props of a scene give off, as the module's particle systems say.
//!
//! They fly like the particles of any other effect, in steps of a fixed length. The files leave some
//! things open, which were set by pictures of the game: `gravity` is a share of that of the earth,
//! `damping` is the drag per second, the box that particles start in reaches as far as its numbers
//! say to both sides, and the front of a mesh, which is its +y side, faces the eye.

use crate::resources::Catalog;
use anyhow::Result;
use glam::{Affine3A, DVec3, Mat3, Vec3};
use openwarband_assets::{Billboard, Keys, ParticleSystem};
use openwarband_effects::{
    Birth, Blend, Cloud, Corner, Curve, Dice, Eye, Facing, Look, Motion, Nothing, Pose, STEP,
    Sprite, Throw,
};
use openwarband_render::{Camera, Stroke, StrokeCorner, StrokeKind, TextureId, TextureUse};
use std::{collections::HashMap, sync::Arc};

/// Sources in a scene, and particles of all of them.
const MOST_SOURCES: usize = 2_000;
const MOST_PARTICLES: usize = 20_000;
/// Corners of all of them in one picture. What is farthest away goes first.
const MOST_CORNERS: usize = 400_000;
/// Particles of one source.
const MOST_OF_ONE: f32 = 1_500.0;
/// Particle systems that are made ready for scripts.
const MOST_KINDS: usize = 1_000;
/// Triangles of a mesh that a particle may have.
const MOST_TRIANGLES: usize = 64;
/// Metres beyond which nobody sees a flame.
const FAR: f64 = 200.0;
/// Seconds that everything has burned when a scene begins, at most.
const BEFORE: f32 = 6.0;
/// Metres over which a particle fades in front of a surface: a share of 4096 of the way to the far plane, which
/// `far_plane_distance` in `module.ini` puts at 1250 m unless it says otherwise.
const SOFT: f32 = 1250.0 / 4096.0;
/// Particles take the current colour of a script, which `set_current_color` counts in hundredths. No script sets it
/// before it makes a fire, and it begins at 255.
pub(crate) const FIRST_COLOR: f32 = 2.55;

/// Something in a scene that gives off particles.
#[derive(Clone, Debug)]
pub struct Source {
    /// The name of the prop that it belongs to.
    pub prop: Arc<str>,
    /// Number of the particle system.
    pub system: u32,
    /// Its place, and its axes without the scale of the prop.
    pub pose: Pose,
}

impl Source {
    /// Sits at an offset, in metres along the axes of a prop.
    pub(crate) fn new(prop: Arc<str>, system: u32, place: &Affine3A, offset: [f32; 3]) -> Self {
        let axes = [place.matrix3.x_axis, place.matrix3.y_axis, place.matrix3.z_axis];
        let [x, y, z] = axes.map(|axis| Vec3::from(axis).normalize_or_zero());
        let turn = Mat3::from_cols(x, y, z);
        let place = Vec3::from(place.translation) + turn * Vec3::from(offset);
        Self { prop, system, pose: Pose { place: place.as_dvec3(), turn } }
    }
}

struct Kind {
    birth: Birth,
    motion: Motion,
    look: Look,
    rate: f32,
    /// What it gives off in a second, however long that lives.
    amount: f32,
    /// Goes on for as long as it is there. The others only burst, or pour when they are told to.
    always: bool,
    /// The velocity is one of the world.
    upright: bool,
    /// Of the catalog.
    picture: Option<TextureId>,
}

/// Whether a lamp belongs to one of these fires.
pub(crate) fn burns<'f>(fires: impl IntoIterator<Item = &'f Fire>, place: Vec3) -> bool {
    fires.into_iter().any(|fire| fire.source.distance(place) < ITS_LAMP)
}

/// Something that burns, as a lamp.
#[derive(Clone, Debug, PartialEq)]
pub struct Fire {
    /// The name of the prop that burns.
    pub prop: Arc<str>,
    /// Where its flames come from, and from where they light what is around.
    pub source: Vec3,
    pub place: Vec3,
    /// Its light on a white surface at a distance of 1 m, where white is 1.
    pub light: Vec3,
}

/// Metres within which flames are one fire.
const ONE_FIRE: f32 = 0.6;
/// Metres within which a lamp belongs to a fire. Those beside the torches of villages are up to 0.75 m from their flames.
const ITS_LAMP: f32 = 1.0;
/// The light of a torch at 1 m, and how many square metres its flames would cover next to each other.
const TORCH: f32 = 1.6;
const TORCH_FLAMES: f32 = 0.35;

struct Burning {
    prop: Arc<str>,
    kind: usize,
    pose: Pose,
    before: DVec3,
    cloud: Cloud,
}

/// Something that a script has added to the scene.
struct Guest {
    /// None for one that bursts once.
    number: Option<u64>,
    burning: Burning,
    pours: Pours,
    /// Its look, if the script has named a colour of its own.
    look: Option<Look>,
}

/// What a guest gives off from now on: so many particles a second, and how many are left if that has an end.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pours {
    rate: f32,
    left: Option<f32>,
}

/// Particles that a script has hung onto something, or that fall from the sky.
#[derive(Clone, Copy, Debug)]
pub struct Added {
    /// No other one has this number.
    pub number: u64,
    /// Number of the particle system.
    pub system: u32,
    /// Where they come from now. It has no scale.
    pub place: Affine3A,
    /// As scripts name it: 1 is a hundred.
    pub color: [f32; 3],
    pub flow: Flow,
}

/// How many particles come.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Flow {
    /// As the system says, and so many times as many. One that does not always emit gives off none.
    Usual(f32),
    /// So many in so many seconds. In no time they come as fast as the system says.
    Some { count: f32, seconds: f32 },
}

/// All sources of a scene.
///
/// Each has dice of its own, so no two of them burn alike.
#[derive(Default)]
pub(crate) struct Flames {
    kinds: Vec<Kind>,
    /// For each particle system that somebody has asked for its place among the kinds, if it can be drawn.
    known: HashMap<u32, Option<usize>>,
    sources: Vec<Burning>,
    guests: Vec<Guest>,
    /// Steps that they have taken since the scene began.
    steps: Option<u64>,
    /// Counts the guests, so that no two of them have the same dice.
    count: u64,
}

/// Particles that are drawn together.
pub struct Sprites {
    pub kind: StrokeKind,
    pub picture: Option<TextureId>,
    pub corners: Vec<StrokeCorner>,
}

impl Sprites {
    pub fn stroke(&self) -> Stroke<'_> {
        Stroke { picture: self.picture, ..Stroke::new(self.kind, &self.corners) }
    }
}

/// Where a kind of particles comes from at a place.
fn pose(kind: &Kind, place: &Affine3A) -> Pose {
    let turn = if kind.upright { Mat3::IDENTITY } else { Mat3::from(place.matrix3) };
    Pose { place: Vec3::from(place.translation).as_dvec3(), turn }
}

impl Pours {
    fn new(kind: &Kind, flow: Flow) -> Self {
        let most = MOST_OF_ONE / kind.birth.life[1];
        match flow {
            Flow::Usual(share) => {
                let rate = if kind.always { (kind.amount * share.max(0.0)).min(most) } else { 0.0 };
                Self { rate, left: None }
            }
            Flow::Some { count, seconds } => {
                let rate = if seconds > 0.0 { count / seconds } else { kind.amount };
                Self { rate: rate.clamp(0.0, most), left: Some(count) }
            }
        }
    }
}

/// Who looks through a camera.
pub fn eye(camera: &Camera) -> Eye {
    let [place, right, up, forward] =
        [camera.position, camera.right, camera.up, camera.forward].map(Vec3::from);
    Eye { place: place.as_dvec3(), right, up, forward }
}

/// Corners as strokes have them.
pub fn corner(corner: &Corner) -> StrokeCorner {
    let Corner { position, color, uv } = *corner;
    StrokeCorner { position, color, uv }
}

fn curve(keys: Keys) -> Curve<f32> {
    let [[first, a], [second, b]] = keys;
    // Two keys in the wrong order, or at the same time, are one step in the middle.
    Curve(if second > first { vec![(first, a), (second, b)] } else { vec![(0.0, a), (1.0, b)] })
}

/// Colours have keys for each channel at times of their own. They are raised to a power.
fn colors(keys: [Keys; 3], power: f32) -> Curve<[f32; 3]> {
    let curves = keys.map(curve);
    let mut times: Vec<f32> = curves.iter().flat_map(|c| c.0.iter().map(|(at, _)| *at)).collect();
    times.sort_by(f32::total_cmp);
    times.dedup();
    let at = |time: f32| {
        [0, 1, 2].map(|n: usize| curves[n].at(time).unwrap_or(1.0).max(0.0).powf(power))
    };
    Curve(times.into_iter().map(|time| (time, at(time))).collect())
}

impl Kind {
    /// Nothing for meshes that are more than a few triangles.
    fn new(catalog: &mut Catalog, system: &ParticleSystem) -> Result<Option<Self>> {
        let library = catalog.library;
        let Some(meshes) = catalog.found(library.meshes(&system.mesh))? else { return Ok(None) };
        let Some(&mesh) = meshes.first() else { return Ok(None) };
        let geometry = mesh.archive.geometry(mesh.mesh, None)?;
        if geometry.indices.len() > MOST_TRIANGLES * 3 {
            return Ok(None);
        }
        let corners = geometry.indices.iter().map(|&n| &geometry.vertices[n as usize]);
        let shape: Arc<[_]> =
            corners.map(|v| ([-v.position[0], -v.position[1], v.position[2]], v.uv)).collect();
        let Some(material) = catalog.found(library.material(mesh, &mesh.mesh.material))? else {
            return Ok(None);
        };
        let blend = if matches!(material.flags >> 8 & 7, 2 | 4) { Blend::Add } else { Blend::Mix };
        // By `soft_particle_add` and `soft_particle_modulate`: what adds light adds the numbers of the texture
        // times those of the colour, and for what covers, both are light.
        let (usage, power) = match blend {
            Blend::Add => (TextureUse::Color, 1.0),
            _ => (TextureUse::Data, 1.0 / 2.2),
        };
        let picture = match &material.diffuse {
            Some(name) => catalog.texture(name, usage)?,
            None => None,
        };

        let life = system.life.clamp(0.02, 60.0);
        let rate = system.rate.clamp(0.0, MOST_OF_ONE / life);
        // Particles come out of nothing.
        let mut alpha = curve(system.alpha);
        if alpha.0[0].0 > 0.0 {
            alpha.0.insert(0, (0.0, 0.0));
        }
        let near = |v: f32, most: f32| v.clamp(-most, most);
        Ok(Some(Self {
            birth: Birth {
                throw: Throw::Box {
                    half: Vec3::from(system.emit_box.map(|edge| near(edge, 100.0))).abs(),
                    velocity: Vec3::from(system.velocity.map(|v| near(v, 100.0))),
                    random: near(system.randomness, 100.0),
                },
                starts: [0.0; 2],
                speed: [0.0; 2],
                life: [life; 2],
                size: if system.any_size() { [0.7, 1.3] } else { [1.0; 2] },
                alpha: [1.0; 2],
                color: [1.0; 3],
                turning: near(system.rotation, 3600.0).abs().to_radians(),
                any_turn: system.any_rotation(),
            },
            motion: Motion {
                drag: system.damping.clamp(0.0, 60.0),
                turn_drag: system.rotation_damping.clamp(0.0, 60.0),
                gravity: near(system.gravity * 9.81, 100.0),
                bounce: None,
                swirl: [system.turbulence_size.clamp(0.01, 1000.0), near(system.turbulence, 100.0)],
            },
            look: Look {
                sprite: Sprite::None,
                shape,
                facing: match system.billboard() {
                    _ if system.turns_to_velocity() => Facing::Way,
                    Billboard::Full => Facing::Eye,
                    Billboard::Upright => Facing::Upright,
                    Billboard::None => Facing::Free,
                },
                blend,
                soft: SOFT,
                bright: if blend == Blend::Add { FIRST_COLOR.powf(2.4) } else { 1.0 },
                size: curve(system.scale),
                alpha,
                color: Some(colors(system.color, power)),
                shaded: false,
            },
            rate,
            amount: system.rate.clamp(0.0, MOST_OF_ONE),
            always: system.always_emits(),
            upright: system.global_direction(),
            picture,
        }))
    }

    /// Its look in a colour that a script has named.
    fn look_in(&self, color: [f32; 3]) -> Option<Look> {
        if color == [FIRST_COLOR; 3] {
            return None;
        }
        // What adds light adds numbers of the picture, as `bright` does, and what covers cannot be brighter than white.
        let share = color.map(|v| match self.look.blend {
            Blend::Add => (v.max(0.0) / FIRST_COLOR).powf(2.4),
            _ => v.clamp(0.0, 1.0),
        });
        let mut look = self.look.clone();
        let own = look.color.get_or_insert_with(|| Curve(vec![(0.0, [1.0; 3])]));
        for (_, color) in &mut own.0 {
            *color = [0, 1, 2].map(|n| color[n] * share[n]);
        }
        Some(look)
    }

    /// The colour of its light, as much as its flames cover in square metres next to each other. Smoke has none, and
    /// what is colder than white is no fire.
    fn glow(&self) -> Option<Vec3> {
        let mean = |curve: &Curve<f32>| {
            (0..8).filter_map(|n| curve.at((n as f32 + 0.5) / 8.0)).sum::<f32>() / 8.0
        };
        let color = self.look.color.as_ref()?;
        let sum = (0..8).filter_map(|n| color.at((n as f32 + 0.5) / 8.0)).map(Vec3::from);
        let color = sum.sum::<Vec3>() / 8.0;
        if self.look.blend != Blend::Add || color.x <= color.z {
            return None;
        }
        let size = mean(&self.look.size);
        let area = self.rate * self.birth.life[1] * mean(&self.look.alpha) * size * size;
        // What adds its colour adds numbers of the picture. As light they are farther apart.
        let light = (color / color.max_element().max(1e-3)).map(|number| number.max(0.0).powf(2.2));
        Some(light * area)
    }

    /// Metres above its source from where its flames light what is around. That is their upper half: the lower one is
    /// behind the edge of whatever they burn in.
    fn rises(&self) -> f32 {
        let Throw::Box { velocity, .. } = self.birth.throw else { return 0.0 };
        let size =
            (0..8).filter_map(|n| self.look.size.at((n as f32 + 0.5) / 8.0)).sum::<f32>() / 8.0;
        (velocity.z * self.birth.life[1] * 0.5 + size.min(0.6) * 0.5).clamp(0.0, 1.0)
    }
}

impl Flames {
    /// Beyond [`MOST_SOURCES`] they are left out. The answer also says how many burn.
    pub fn new(catalog: &mut Catalog, sources: &[Source]) -> Result<(Self, usize)> {
        let mut out = Self::default();
        for (n, source) in sources.iter().take(MOST_SOURCES).enumerate() {
            let kind = out.learn(catalog, source.system)?;
            let Some(kind) = kind.filter(|kind| out.kinds[*kind].always) else { continue };
            let mut pose = source.pose;
            if out.kinds[kind].upright {
                pose.turn = Mat3::IDENTITY;
            }
            let cloud = Cloud::new(pose.place, Dice::new(n as u64));
            let prop = source.prop.clone();
            out.sources.push(Burning { prop, kind, pose, before: pose.place, cloud });
        }
        let burn = out.sources.len();
        Ok((out, burn))
    }

    /// Makes a particle system ready to be drawn, unless it is already.
    fn learn(&mut self, catalog: &mut Catalog, system: u32) -> Result<Option<usize>> {
        if let Some(kind) = self.known.get(&system) {
            return Ok(*kind);
        }
        let library = catalog.library;
        let found = library.particle_systems.get(system as usize);
        let kind = found.map(|system| Kind::new(catalog, system)).transpose()?.flatten();
        let place = kind.map(|kind| {
            self.kinds.push(kind);
            self.kinds.len() - 1
        });
        self.known.insert(system, place);
        Ok(place)
    }

    /// Makes all particle systems of the module ready, for scripts that may ask for any of them.
    pub fn learn_all(&mut self, catalog: &mut Catalog) -> Result<()> {
        let count = catalog.library.particle_systems.len().min(MOST_KINDS) as u32;
        (0..count).try_for_each(|system| self.learn(catalog, system).map(drop))
    }

    fn guest(&mut self, system: u32, place: &Affine3A, color: [f32; 3]) -> Option<Guest> {
        let kind = self.known.get(&system).copied().flatten()?;
        let pose = pose(&self.kinds[kind], place);
        self.count += 1;
        let cloud = Cloud::new(pose.place, Dice::new(u64::MAX - self.count));
        let burning = Burning { prop: "".into(), kind, pose, before: pose.place, cloud };
        let look = self.kinds[kind].look_in(color);
        Some(Guest { number: None, burning, pours: Pours { rate: 0.0, left: Some(0.0) }, look })
    }

    /// What scripts have added until now. Those that are not among it any more go out.
    pub fn follow(&mut self, added: &[Added]) {
        for guest in &mut self.guests {
            if let Some(number) = guest.number
                && !added.iter().any(|own| own.number == number)
            {
                (guest.number, guest.pours) = (None, Pours { rate: 0.0, left: Some(0.0) });
            }
        }
        for own in added {
            let known = self.guests.iter().position(|guest| guest.number == Some(own.number));
            let place = match known {
                Some(place) => place,
                None if self.guests.len() >= MOST_SOURCES => continue,
                None => {
                    let Some(guest) = self.guest(own.system, &own.place, own.color) else {
                        continue;
                    };
                    let kind = &self.kinds[guest.burning.kind];
                    let pours = Pours::new(kind, own.flow);
                    self.guests.push(Guest { number: Some(own.number), pours, ..guest });
                    self.guests.len() - 1
                }
            };
            let guest = &mut self.guests[place];
            let kind = &self.kinds[guest.burning.kind];
            guest.burning.pose = pose(kind, &own.place);
            if let Flow::Usual(_) = own.flow {
                guest.pours = Pours::new(kind, own.flow);
            }
        }
    }

    /// How many particles there are in the whole scene.
    fn count(&self) -> usize {
        let guests = self.guests.iter().map(|guest| &guest.burning);
        self.sources.iter().chain(guests).map(|source| source.cloud.len()).sum()
    }

    /// Lets particles come all at once: a share of those that the system gives off in one second, as far as there is
    /// room for them in the scene.
    pub fn burst(&mut self, system: u32, place: &Affine3A, strength: f32) {
        let room = MOST_PARTICLES.saturating_sub(self.count());
        if room == 0 || self.guests.len() >= MOST_SOURCES {
            return;
        }
        let Some(mut guest) = self.guest(system, place, [FIRST_COLOR; 3]) else { return };
        let kind = &self.kinds[guest.burning.kind];
        let count = (kind.amount * strength).round().clamp(0.0, MOST_OF_ONE) as usize;
        let count = count.min(room);
        if count == 0 {
            return;
        }
        guest.burning.cloud.burst(count, &kind.birth, &guest.burning.pose);
        self.guests.push(guest);
    }

    /// Everything that burns. Flames that rise from the same place are one fire.
    pub fn fires(&self) -> Vec<Fire> {
        // Each with how bright the brightest of its flames are.
        let mut found: Vec<(f32, Fire)> = vec![];
        let guests = self.guests.iter().filter(|guest| guest.number.is_some());
        for source in self.sources.iter().chain(guests.map(|guest| &guest.burning)) {
            let kind = &self.kinds[source.kind];
            let Some(glow) = kind.glow() else { continue };
            let (place, bright) = (source.pose.place.as_vec3(), glow.element_sum());
            let middle = place + Vec3::Z * kind.rises();
            match found.iter_mut().find(|(_, fire)| fire.source.distance(place) < ONE_FIRE) {
                Some((most, fire)) => {
                    fire.light += glow;
                    if bright > *most {
                        (fire.place, *most) = (middle, bright);
                    }
                }
                None => {
                    let prop = source.prop.clone();
                    found.push((bright, Fire { prop, source: place, place: middle, light: glow }));
                }
            }
        }
        let fire = |(_, fire): (f32, Fire)| {
            // Twice as many flames hide each other, and do not give twice the light.
            let area = fire.light.max_element().max(1e-6);
            let light = fire.light / area * TORCH * (area / TORCH_FLAMES).sqrt().min(2.0);
            Fire { light, ..fire }
        };
        found.into_iter().map(fire).collect()
    }

    /// Goes on to a moment, in seconds, and gives what there is to draw then. The pictures are those
    /// of the catalog.
    pub fn draw(&mut self, camera: &Camera, time: f32) -> Vec<Sprites> {
        if self.sources.is_empty() && self.guests.is_empty() {
            return vec![];
        }
        let eye = eye(camera);
        let exact = f64::from(time.max(0.0)) / f64::from(STEP);
        // Times that are meant to be those of a step miss it by a little.
        let due = (exact - 0.01).ceil().max(0.0) as u64;
        let part = (1.0 - (due as f64 - exact) as f32).min(1.0);
        let passed = match self.steps {
            // Longer than anything burns, so it begins anew.
            Some(steps) if due >= steps && due - steps < (BEFORE / STEP) as u64 => due - steps,
            _ => {
                for (n, source) in (0..).zip(&mut self.sources) {
                    source.cloud = Cloud::new(source.pose.place, Dice::new(n));
                }
                (BEFORE / STEP) as u64
            }
        };
        self.steps = Some(due);
        let near = |source: &&mut Burning| source.pose.place.distance(eye.place) < FAR;
        let mut all = self.count();
        for source in self.sources.iter_mut().filter(near) {
            let kind = &self.kinds[source.kind];
            // A flame that burns for half a second does not have to burn for six before it is seen.
            let whole = (kind.birth.life[1] * 1.2 / STEP) as u64 + 1;
            for _ in 0..passed.min(whole.max(1)) {
                all -= source.cloud.len();
                source.cloud.step(&kind.motion, &Nothing);
                let room = MOST_PARTICLES.saturating_sub(all + source.cloud.len());
                let from = (source.before, &source.pose);
                source.cloud.pour(kind.rate, &kind.birth, from, &kind.motion, room);
                all += source.cloud.len();
            }
        }
        for guest in &mut self.guests {
            let kind = &self.kinds[guest.burning.kind];
            let source = &mut guest.burning;
            // One that is carried pours along the way that it has come.
            let whole = (kind.birth.life[1] * 1.2 / STEP) as u64 + 1;
            for _ in 0..passed.min(whole) {
                all -= source.cloud.len();
                source.cloud.step(&kind.motion, &Nothing);
                let Pours { rate, left } = &mut guest.pours;
                let room = MOST_PARTICLES.saturating_sub(all + source.cloud.len());
                if *rate > 0.0 && left.is_none_or(|left| left > 0.0) {
                    let from = (source.before, &source.pose);
                    source.cloud.pour(*rate, &kind.birth, from, &kind.motion, room);
                    if let Some(left) = left {
                        *left -= *rate * STEP;
                    }
                }
                source.before = source.pose.place;
                all += source.cloud.len();
            }
        }
        self.guests.retain(|guest| guest.number.is_some() || !guest.burning.cloud.is_empty());
        let own = self.sources.len();
        let burning = |n: usize| match n.checked_sub(own) {
            None => (&self.sources[n], &self.kinds[self.sources[n].kind].look),
            Some(n) => {
                let guest = &self.guests[n];
                let look = guest.look.as_ref();
                (&guest.burning, look.unwrap_or(&self.kinds[guest.burning.kind].look))
            }
        };
        let every = 0..own + self.guests.len();
        let mut order: Vec<(f32, usize)> = (every.map(|n| (n, burning(n).0)))
            .map(|(n, source)| ((source.pose.place - eye.place).as_vec3().dot(eye.forward), n))
            .filter(|(away, _)| *away > -5.0 && f64::from(*away) < FAR)
            .collect();
        order.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut held = 0;
        let near = order.iter().rev().take_while(|(_, n)| {
            let (source, look) = burning(*n);
            held += source.cloud.len() * look.shape.len();
            held <= MOST_CORNERS
        });
        let hidden = order.len() - near.count();
        let mut out: Vec<Sprites> = vec![];
        let mut corners = vec![];
        for &(_, n) in &order[hidden..] {
            let (source, look) = burning(n);
            let kind = &self.kinds[source.kind];
            corners.clear();
            source.cloud.draw(look, part, &eye, source.pose.turn.z_axis, &mut corners);
            let blend = match kind.look.blend {
                Blend::Mix => StrokeKind::Mix { soft: SOFT },
                Blend::Add => StrokeKind::Add { soft: SOFT },
            };
            let corners = corners.iter().map(corner);
            match out.last_mut() {
                Some(last) if (last.kind, last.picture) == (blend, kind.picture) => {
                    last.corners.extend(corners);
                }
                _ => {
                    let corners = corners.collect();
                    out.push(Sprites { kind: blend, picture: kind.picture, corners });
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two bowls that burn next to each other, without the files of the game.
    fn bowls() -> Flames {
        let look = Look {
            sprite: Sprite::None,
            shape: openwarband_effects::square(),
            facing: Facing::Eye,
            blend: Blend::Add,
            soft: SOFT,
            bright: 1.0,
            size: Curve(vec![(0.0, 1.0)]),
            alpha: Curve(vec![(0.0, 1.0)]),
            color: None,
            shaded: false,
        };
        let birth = Birth {
            throw: Throw::Box { half: Vec3::splat(0.1), velocity: Vec3::Z, random: 0.2 },
            starts: [0.0; 2],
            speed: [0.0; 2],
            life: [0.5; 2],
            size: [0.5, 1.0],
            alpha: [1.0; 2],
            color: [1.0; 3],
            turning: 1.0,
            any_turn: true,
        };
        let motion = Motion::default();
        let (rate, amount, always, upright) = (40.0, 40.0, true, false);
        let kind = Kind { birth, motion, look, rate, amount, always, upright, picture: None };
        let burning = |x: f64| {
            let pose = Pose { place: DVec3::new(x, 5.0, 0.0), turn: Mat3::IDENTITY };
            let cloud = Cloud::new(pose.place, Dice::new(0));
            Burning { prop: "bowl".into(), kind: 0, pose, before: pose.place, cloud }
        };
        Flames {
            kinds: vec![kind],
            known: [(7, Some(0))].into(),
            sources: vec![burning(-1.0), burning(1.0)],
            ..Flames::default()
        }
    }

    fn camera() -> Camera {
        Camera::look_at(Vec3::ZERO, Vec3::Y, 1.0, 1.0, 0.1, 100.0)
    }

    /// Where the particles of each bowl are, from its middle.
    fn burn(flames: &Flames) -> [Vec<Vec3>; 2] {
        [0, 1].map(|n: usize| flames.sources[n].cloud.places().collect())
    }

    fn play(flames: &mut Flames, moments: std::ops::Range<u32>) {
        moments.for_each(|n| drop(flames.draw(&camera(), n as f32 / 60.0)));
    }

    fn added(number: u64, x: f32, flow: Flow) -> Added {
        let place = Affine3A::from_translation(Vec3::new(x, 5.0, 0.0));
        Added { number, system: 7, place, color: [FIRST_COLOR; 3], flow }
    }

    #[test]
    fn what_a_script_adds_burns_until_it_is_taken_away() {
        let mut flames = bowls();
        play(&mut flames, 0..1);
        for n in 1..60 {
            // Somebody carries it to the right.
            flames.follow(&[added(3, n as f32 * 0.05, Flow::Usual(1.0))]);
            play(&mut flames, n..n + 1);
        }
        let guest = &flames.guests[0].burning;
        assert!((18..=22).contains(&guest.cloud.len()), "{}", guest.cloud.len());
        let right = guest.cloud.places().map(|place| place.x).fold(f32::MIN, f32::max);
        assert!(right > 2.0, "{right}");
        assert_eq!(flames.guests.len(), 1);
        flames.follow(&[]);
        play(&mut flames, 60..75);
        assert!(flames.guests[0].burning.cloud.len() < 12);
        play(&mut flames, 75..95);
        assert!(flames.guests.is_empty());
    }

    #[test]
    fn a_scene_has_only_room_for_so_many_particles() {
        let mut flames = bowls();
        flames.kinds[0].amount = MOST_OF_ONE;
        play(&mut flames, 0..1);
        (0..100).for_each(|_| flames.burst(7, &Affine3A::IDENTITY, 5.0));
        assert_eq!(flames.count(), MOST_PARTICLES);
        assert_eq!(flames.guests.len(), MOST_PARTICLES.div_ceil(MOST_OF_ONE as usize));
        assert!(flames.guests.iter().all(|guest| !guest.burning.cloud.is_empty()));
    }

    #[test]
    fn a_burst_comes_once_and_a_flow_ends() {
        let mut flames = bowls();
        play(&mut flames, 0..1);
        flames.burst(7, &Affine3A::from_translation(Vec3::Y * 4.0), 0.5);
        flames.burst(9, &Affine3A::IDENTITY, 0.5);
        let flow = Flow::Some { count: 5.0, seconds: 0.25 };
        flames.follow(&[added(3, 0.0, flow)]);
        assert_eq!(
            flames.guests.iter().map(|g| g.burning.cloud.len()).collect::<Vec<_>>(),
            [20, 0]
        );
        play(&mut flames, 1..20);
        let few = flames.guests[1].burning.cloud.len();
        assert!((4..=6).contains(&few), "{few}");
        for n in 20..80 {
            flames.follow(&[added(3, 0.0, flow)]);
            play(&mut flames, n..n + 1);
        }
        assert_eq!(flames.guests.len(), 1);
        assert_eq!(flames.guests[0].burning.cloud.len(), 0);
    }

    #[test]
    fn bowls_of_one_kind_do_not_burn_alike() {
        let mut flames = bowls();
        flames.draw(&camera(), 0.0);
        let [one, other] = burn(&flames);
        assert!((18..=22).contains(&one.len()) && (18..=22).contains(&other.len()));
        assert_ne!(one, other);
    }

    #[test]
    fn a_run_burns_as_the_one_before_wherever_it_begins() {
        let run = |first: f32| {
            let mut flames = bowls();
            (0..30).for_each(|n| drop(flames.draw(&camera(), first + n as f32 / 60.0)));
            burn(&flames)
        };
        assert_eq!(run(0.0), run(0.0));
        assert_eq!(run(0.0), run(100.0));
    }
}
