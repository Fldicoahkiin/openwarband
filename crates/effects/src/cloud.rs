//! Particles: how they are thrown, how they fly, and the triangles they make.

use crate::{Around, Curve, Dice, STEP};
use glam::{DVec3, Mat3, Vec3};
use std::{f32::consts::TAU, path::Path, sync::Arc};

/// Particles that a show has at a time.
pub const MOST_PARTICLES: usize = 10_000;

/// Slower than this after a bounce, in metres a second, a particle stays where it is.
const REST: f32 = 0.35;
/// It lies this far above the surface.
const ABOVE: f32 = 0.004;

/// Where particles start, and in which direction. Directions belong to the pose of the cloud, whose
/// z axis points away from the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Throw {
    /// Out along the ground to all sides. The edge is ragged by the share `uneven`, and the slower
    /// particles stay behind and fill the ring. They rise by a share of their speed.
    Ring { uneven: f32, rise: [f32; 2] },
    /// Upwards, or along the way of the cloud, at most this many radians aside.
    Cone { aside: f32 },
    /// To all sides.
    Ball,
    /// From anywhere in a box with these half edges, with this velocity and that much of a random one.
    Box { half: Vec3, velocity: Vec3, random: f32 },
}

/// What a particle gets at its start. Of two numbers, each gets one between them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Birth {
    pub throw: Throw,
    /// Metres from the middle.
    pub starts: [f32; 2],
    /// Metres a second.
    pub speed: [f32; 2],
    /// Seconds.
    pub life: [f32; 2],
    /// Metres across.
    pub size: [f32; 2],
    pub alpha: [f32; 2],
    /// sRGB.
    pub color: [f32; 3],
    /// Radians a second, to either side.
    pub turning: f32,
    /// Whether they start turned by any angle.
    pub any_turn: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Motion {
    /// The share of its speed that air takes from a particle in a very short time, per second.
    pub drag: f32,
    /// The same for its turning.
    pub turn_drag: f32,
    /// Metres a second squared, downwards.
    pub gravity: f32,
    /// The share of its speed that a particle keeps when it hits something. Without it they fly
    /// through everything.
    pub bounce: Option<f32>,
    /// Swirls in the air: how large they are in metres, and how hard they push in metres a second
    /// squared.
    pub swirl: [f32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blend {
    /// Covers what is behind it.
    Mix,
    /// Adds light to it.
    Add,
}

/// The picture on a particle.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Sprite {
    /// Plain triangles.
    None,
    /// One of the tufts of [`crate::puffs`].
    Puff,
    /// A round light of [`crate::puffs`].
    Glow,
    /// An image, by the path that whoever draws knows it by.
    Named(Arc<Path>),
}

/// Which way a particle faces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Facing {
    /// The eye.
    Eye,
    /// The eye, but only turned about the z axis of the cloud.
    Upright,
    /// Along its way, turned to the eye.
    Way,
    /// Any way, and it tumbles.
    Free,
}

/// Corners of triangles, three for each. x is to the right, z up, and y away from who looks at it,
/// with 1 for the size of the particle. The other two numbers are the place in the picture.
pub type Shape = Arc<[([f32; 3], [f32; 2])]>;

#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub sprite: Sprite,
    pub shape: Shape,
    pub facing: Facing,
    pub blend: Blend,
    /// Metres over which a particle fades in front of a surface.
    pub soft: f32,
    /// How many times as bright as its colour.
    pub bright: f32,
    // Over the life of a particle, from 0 to 1.
    pub size: Curve<f32>,
    pub alpha: Curve<f32>,
    /// Takes the place of the colour from the start.
    pub color: Option<Curve<[f32; 3]>>,
    /// Faces of tumbling pieces are darker the more they look down.
    pub shaded: bool,
}

#[derive(Clone, Copy, Debug)]
struct Particle {
    /// From the origin of the cloud.
    place: Vec3,
    before: Vec3,
    speed: Vec3,
    age: f32,
    life: f32,
    size: f32,
    alpha: f32,
    color: [f32; 3],
    turn: f32,
    turning: f32,
    /// What it tumbles about.
    axis: Vec3,
    kind: u32,
    still: bool,
}

/// The place and the directions of what throws particles: its z axis is up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub place: DVec3,
    pub turn: Mat3,
}

impl Pose {
    /// Stands on a surface that faces this way.
    pub fn on(place: DVec3, normal: Vec3) -> Self {
        let up = normal.try_normalize().unwrap_or(Vec3::Z);
        let aside = if up.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
        let y = up.cross(aside).normalize();
        Self { place, turn: Mat3::from_cols(y.cross(up), y, up) }
    }
}

/// Who looks at it.
#[derive(Clone, Copy, Debug)]
pub struct Eye {
    pub place: DVec3,
    pub right: Vec3,
    pub up: Vec3,
    pub forward: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corner {
    pub position: [f32; 3],
    /// sRGB, with linear alpha. What is brighter than white goes on above 1.
    pub color: [f32; 4],
    pub uv: [f32; 2],
}

/// Particles of one kind.
#[derive(Clone, Debug)]
pub struct Cloud {
    origin: DVec3,
    dice: Dice,
    /// A part of a particle that is still to come.
    owed: f32,
    list: Vec<Particle>,
}

/// Air that turns in eddies and neither gathers nor thins anywhere: the flow of Arnold, Beltrami and
/// Childress.
fn eddies(at: Vec3) -> Vec3 {
    let ([sx, sy, sz], [cx, cy, cz]) =
        (at.to_array().map(libm::sinf), at.to_array().map(libm::cosf));
    Vec3::new(sz + cy, sx + cz, sy + cx)
}

/// Turns a direction to `v` about another one of length 1.
fn turned(v: Vec3, axis: Vec3, angle: f32) -> Vec3 {
    let (sin, cos) = (libm::sinf(angle), libm::cosf(angle));
    v * cos + axis.cross(v) * sin + axis * axis.dot(v) * (1.0 - cos)
}

impl Cloud {
    pub fn new(origin: DVec3, dice: Dice) -> Self {
        Self { origin, dice, owed: 0.0, list: vec![] }
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn origin(&self) -> DVec3 {
        self.origin
    }

    /// Where each particle is, from the origin.
    pub fn places(&self) -> impl Iterator<Item = Vec3> {
        self.list.iter().map(|particle| particle.place)
    }

    /// Throws particles, all at the same time.
    pub fn burst(&mut self, count: usize, birth: &Birth, pose: &Pose) {
        // The ragged edge of this ring.
        let mut dice = self.dice.part(self.dice.throw());
        let bumps = [2.0, 3.0, 5.0].map(|n| (n, dice.between(0.0, TAU), dice.between(0.2, 0.5)));
        for _ in 0..count {
            let particle = self.throw(birth, pose, &bumps);
            self.list.push(particle);
        }
    }

    /// Throws particles for the length of a step, at a rate for each second. `room` is how many there
    /// may be.
    /// `from` is where the cloud was a step ago.
    pub fn pour(
        &mut self,
        rate: f32,
        birth: &Birth,
        (from, pose): (DVec3, &Pose),
        motion: &Motion,
        room: usize,
    ) {
        self.owed += rate.max(0.0) * STEP;
        let count = self.owed as usize;
        self.owed -= count as f32;
        for n in 0..count.min(room) {
            // They leave one after the other, and have come as far as that lets them.
            let share = (n as f32 + self.dice.share()) / count as f32;
            let late = STEP * share;
            let place = pose.place.lerp(from, f64::from(share));
            let mut particle = self.throw(birth, &Pose { place, ..*pose }, &[]);
            particle.age = late;
            particle.speed.z -= motion.gravity * late;
            particle.place += particle.speed * late;
            self.list.push(particle);
        }
    }

    fn throw(&mut self, birth: &Birth, pose: &Pose, bumps: &[(f32, f32, f32)]) -> Particle {
        let dice = &mut self.dice;
        let between = |dice: &mut Dice, [low, high]: [f32; 2]| dice.between(low, high);
        let speed = between(dice, birth.speed);
        let out = between(dice, birth.starts);
        let size = between(dice, birth.size);
        let (place, speed) = match birth.throw {
            Throw::Ring { uneven, rise } => {
                let angle = dice.between(0.0, TAU);
                let ragged: f32 =
                    bumps.iter().map(|(n, at, by)| by * libm::sinf(n * angle + at)).sum();
                let reach = (1.0 + uneven * (ragged + dice.between(-0.4, 0.4))).max(0.0);
                let share = 0.3 + 0.7 * dice.share().sqrt();
                let way = Vec3::new(libm::cosf(angle), libm::sinf(angle), 0.0);
                let up = Vec3::Z * between(dice, rise);
                // Its lower edge touches the ground, so that the ground does not cut it in half.
                let above = Vec3::Z * (0.45 * size);
                (way * out + above, (way + up) * (speed * reach * share))
            }
            Throw::Cone { aside } => {
                // Alike for every part of the cap.
                let cos = dice.between(libm::cosf(aside), 1.0);
                let (level, angle) = ((1.0 - cos * cos).max(0.0).sqrt(), dice.between(0.0, TAU));
                let around = Vec3::new(libm::cosf(angle), libm::sinf(angle), 0.0);
                (around * out, (around * level + Vec3::Z * cos) * speed)
            }
            Throw::Ball => {
                let way = dice.direction();
                (way * out, way * speed)
            }
            Throw::Box { half, velocity, random } => {
                let place = Vec3::from_array(half.to_array().map(|edge| dice.between(-edge, edge)));
                (place, velocity + dice.direction() * (random * dice.share()))
            }
        };
        let place = (pose.place - self.origin).as_vec3() + pose.turn * place;
        let turning = dice.between(-birth.turning, birth.turning);
        Particle {
            place,
            before: place,
            speed: pose.turn * speed,
            age: 0.0,
            // Never none at all, since ages are divided by it.
            life: between(dice, birth.life).max(1e-3),
            size,
            alpha: between(dice, birth.alpha),
            color: birth.color,
            turn: if birth.any_turn { dice.between(0.0, TAU) } else { 0.0 },
            turning,
            axis: dice.direction(),
            kind: (dice.throw() >> 32) as u32,
            still: false,
        }
    }

    pub fn step(&mut self, motion: &Motion, around: &dyn Around) {
        let left = libm::expf(-motion.drag * STEP);
        let turn_left = libm::expf(-motion.turn_drag * STEP);
        let [size, push] = motion.swirl;
        let origin = self.origin;
        self.list.retain_mut(|p| {
            p.age += STEP;
            p.before = p.place;
            if p.age >= p.life {
                return false;
            }
            if p.still {
                return true;
            }
            p.turn += p.turning * STEP;
            p.turning *= turn_left;
            if push != 0.0 {
                // Each one a little aside, or a tuft would go as one.
                let aside = Vec3::splat((p.kind & 0xff) as f32 / 256.0);
                p.speed += eddies(p.place * (TAU / size) + aside) * (push * STEP);
            }
            p.speed.z -= motion.gravity * STEP;
            p.speed *= left;
            let way = p.speed * STEP;
            let hit = motion.bounce.and_then(|kept| {
                let hit = around.ray(origin + p.place.as_dvec3(), way.as_dvec3())?;
                Some((hit, kept))
            });
            let Some(((share, normal), kept)) = hit else {
                p.place += way;
                return true;
            };
            p.place += way * share as f32 + normal * ABOVE;
            let into = p.speed.dot(normal).min(0.0);
            // What goes along the surface loses less than what goes into it.
            let along = p.speed - normal * into;
            p.speed = along * (0.4 + 0.6 * kept) - normal * (into * kept);
            p.turning *= kept;
            p.still = normal.z > 0.6 && p.speed.length_squared() < REST * REST;
            true
        });
    }

    /// Adds the triangles of all particles, `part` of a step after the one before the last.
    pub fn draw(&self, look: &Look, part: f32, eye: &Eye, up: Vec3, out: &mut Vec<Corner>) {
        let from_eye = (self.origin - eye.place).as_vec3();
        let origin = self.origin.as_vec3();
        // What covers others has to come after them.
        let mut order: Vec<(f32, usize)> = self
            .list
            .iter()
            .enumerate()
            .map(|(n, p)| {
                let away = (from_eye + p.before.lerp(p.place, part)).dot(eye.forward);
                (away, n)
            })
            .collect();
        if look.blend == Blend::Mix {
            order.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        }
        // Colours are stored with a power close to this one.
        let bright = libm::powf(look.bright, 1.0 / 2.4);
        for (away, n) in order {
            let p = &self.list[n];
            let age = ((p.age - (1.0 - part) * STEP) / p.life).max(0.0);
            let size = p.size * look.size.at(age).unwrap_or(1.0);
            let alpha = p.alpha * look.alpha.at(age).unwrap_or(1.0);
            if alpha <= 0.0 || size <= 0.0 || away < -size {
                continue;
            }
            let color = look.color.as_ref().and_then(|curve| curve.at(age)).unwrap_or(p.color);
            let color = color.map(|c| c * bright);
            let place = p.before.lerp(p.place, part);
            let turn = p.turn - p.turning * ((1.0 - part) * STEP);
            let toward = -(from_eye + place).normalize_or(-eye.forward);
            let [right, up, front] = axes(look.facing, p, (turn, toward), eye, up);
            // A picture for each kind of tuft.
            let tile = [(p.kind & 1) as f32, (p.kind >> 1 & 1) as f32];
            for triangle in look.shape.as_chunks::<3>().0 {
                let light = if look.shaded { shade(triangle, [right, up, front]) } else { 1.0 };
                for ([x, y, z], [u, v]) in *triangle {
                    let corner = right * (x * size) + up * (z * size) - front * (y * size);
                    let [r, g, b] = color.map(|c| c * light);
                    let uv = match look.sprite {
                        Sprite::Puff => [(u + tile[0]) * 0.5, (v + tile[1]) * 0.25],
                        Sprite::Glow => [u * 0.5, 0.5 + v * 0.25],
                        _ => [u, v],
                    };
                    let position = (origin + place + corner).to_array();
                    out.push(Corner { position, color: [r, g, b, alpha], uv });
                }
            }
        }
    }
}

/// Right, up and forward of a particle.
fn axes(
    facing: Facing,
    p: &Particle,
    (turn, toward): (f32, Vec3),
    eye: &Eye,
    up: Vec3,
) -> [Vec3; 3] {
    let standing = |up: Vec3| {
        let right = up.cross(toward).normalize_or(eye.right);
        [right, up, right.cross(up)]
    };
    match facing {
        Facing::Eye => {
            let (sin, cos) = (libm::sinf(turn), libm::cosf(turn));
            [eye.right * cos + eye.up * sin, eye.up * cos - eye.right * sin, toward]
        }
        Facing::Upright => standing(up),
        Facing::Way => standing(p.speed.normalize_or(up)),
        Facing::Free => {
            let [x, y, z] = [Vec3::X, Vec3::Y, Vec3::Z].map(|v| turned(v, p.axis, turn));
            [x, z, -y]
        }
    }
}

fn shade(triangle: &[([f32; 3], [f32; 2]); 3], [right, up, front]: [Vec3; 3]) -> f32 {
    let [a, b, c] = triangle.map(|([x, y, z], _)| right * x + up * z - front * y);
    0.72 + 0.28 * (b - a).cross(c - a).normalize_or_zero().z
}
