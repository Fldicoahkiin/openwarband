//! Effects that are running.

use crate::{
    Around, Birth, Cloud, Corner, Dice, Effect, Eye, Flow, Line, Particles, Pose, STEP, Shake,
    Sprite, Throw, Way, What, cloud,
    mark::{Drawn, plane},
};
use glam::{DVec3, Vec3};
use std::{f32::consts::TAU, path::Path, sync::Arc};

/// Effects that run at a time.
pub const MOST_EFFECTS: usize = 256;
/// Marks on the ground at a time, of all effects.
pub const MOST_MARKS: usize = 64;
/// Things that shake the camera at a time.
const MOST_SHAKES: usize = 64;
/// Corners of all marks in one picture. Four cracks of 3 metres have 20,000.
const MOST_CORNERS: usize = 400_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EffectId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct VoiceId(pub u64);

/// How an effect begins.
#[derive(Clone, Debug)]
pub struct Start {
    /// Whom it goes away with, see [`Show::clear`].
    pub owner: u64,
    pub at: DVec3,
    /// Away from the ground.
    pub up: Vec3,
    /// For particles that are thrown ahead.
    pub way: Vec3,
    /// In the order of [`Effect::takes`]. Those that are missing have their first value.
    pub takes: Vec<f32>,
    pub seed: u64,
}

/// What is to be heard.
#[derive(Clone, Debug, PartialEq)]
pub enum Heard {
    Start {
        voice: VoiceId,
        /// See [`Start::owner`].
        owner: u64,
        file: Arc<Path>,
        place: DVec3,
        volume: f32,
        pitch: f32,
        looped: bool,
        near: f32,
        far: f32,
    },
    Change {
        voice: VoiceId,
        place: DVec3,
        volume: f32,
        pitch: f32,
    },
    /// Within this many seconds.
    Stop {
        voice: VoiceId,
        seconds: f32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BatchKind {
    Mix,
    Add,
    Mark,
}

/// Triangles that are drawn together.
#[derive(Clone, Debug)]
pub struct Batch {
    pub kind: BatchKind,
    /// Over how many metres it fades in front of a surface, or for a mark how far it reaches.
    pub metres: f32,
    pub sprite: Sprite,
    /// Three for each triangle.
    pub corners: Vec<Corner>,
}

/// What a line of a running effect is doing.
#[derive(Clone, Debug)]
enum Doing {
    Waiting,
    Done,
    Flying(Cloud),
    Sounding { voice: VoiceId, told: (DVec3, f32, f32), pitch: f32 },
}

#[derive(Clone, Debug)]
struct Running {
    id: EffectId,
    owner: u64,
    effect: Arc<Effect>,
    pose: Pose,
    /// Where it was a step ago.
    before: DVec3,
    way: Vec3,
    takes: Vec<f32>,
    dice: Dice,
    steps: u32,
    stopped: bool,
    lines: Vec<Doing>,
}

#[derive(Clone, Debug)]
struct Mark {
    owner: u64,
    effect: Arc<Effect>,
    line: usize,
    drawn: Drawn,
    steps: u32,
    /// Steps since it began to fade.
    fading: Option<u32>,
}

#[derive(Clone, Debug)]
struct Shaking {
    owner: u64,
    place: DVec3,
    strength: f32,
    falls: f32,
    reach: f32,
    steps: u32,
    phases: [f32; 5],
}

/// All effects that run, and what they leave behind.
#[derive(Clone, Debug, Default)]
pub struct Show {
    running: Vec<Running>,
    marks: Vec<Mark>,
    shaking: Vec<Shaking>,
    heard: Vec<Heard>,
    next: u64,
    next_voice: u64,
    /// Particles that there was no room for.
    lost: u64,
}

fn steps(seconds: f32) -> u32 {
    (seconds / STEP).round() as u32
}

impl Line {
    fn happens(&self, takes: &[f32]) -> bool {
        self.when.iter().all(|(take, [low, high])| (*low..=*high).contains(&takes[*take]))
    }
}

impl Particles {
    fn birth(&self, takes: &[f32]) -> Birth {
        Birth {
            throw: match self.way {
                Way::Ring { uneven, rise } => Throw::Ring { uneven, rise },
                Way::Up { aside } | Way::Ahead { aside } => Throw::Cone { aside },
                Way::Ball => Throw::Ball,
            },
            starts: self.starts.at(takes),
            speed: self.speed.at(takes),
            life: self.life.at(takes),
            size: self.size.at(takes),
            alpha: self.alpha.at(takes),
            color: self.color.at(takes),
            turning: self.turning,
            any_turn: true,
        }
    }
}

impl Show {
    /// Begins an effect. What it does at once is there when this returns. Beyond
    /// [`MOST_EFFECTS`] nothing begins.
    pub fn start(&mut self, effect: &Arc<Effect>, start: Start, around: &dyn Around) -> EffectId {
        self.next += 1;
        let id = EffectId(self.next);
        if self.running.len() >= MOST_EFFECTS {
            return id;
        }
        let takes = effect.takes.iter().enumerate();
        let takes = takes.map(|(n, take)| match start.takes.get(n) {
            Some(value) if value.is_finite() => value.clamp(take.from, take.to),
            _ => take.start,
        });
        let mut run = Running {
            id,
            owner: start.owner,
            takes: takes.collect(),
            pose: Pose::on(start.at, start.up),
            before: start.at,
            way: start.way,
            dice: Dice::new(start.seed),
            steps: 0,
            stopped: false,
            lines: vec![Doing::Waiting; effect.lines.len()],
            effect: effect.clone(),
        };
        self.advance(&mut run, around);
        self.running.push(run);
        id
    }

    /// Changes a value of an effect that runs. Whatever lasts follows it.
    pub fn set(&mut self, id: EffectId, take: usize, value: f32) {
        if let Some(run) = self.run(id)
            && let Some((known, old)) = run.effect.takes.get(take).zip(run.takes.get_mut(take))
            && value.is_finite()
        {
            *old = value.clamp(known.from, known.to);
        }
    }

    pub fn move_to(&mut self, id: EffectId, place: DVec3) {
        if let Some(run) = self.run(id).filter(|_| place.is_finite()) {
            run.pose.place = place;
        }
    }

    /// Nothing new comes of it. Particles fly on, and marks stay as long as they would.
    pub fn stop(&mut self, id: EffectId) {
        if let Some(run) = self.run(id) {
            run.stopped = true;
        }
    }

    /// The effect that runs under a number, unless it has ended.
    pub fn effect(&self, id: EffectId) -> Option<&Arc<Effect>> {
        let at = self.running.binary_search_by_key(&id, |run| run.id).ok()?;
        self.running.get(at).map(|run| &run.effect)
    }

    pub fn runs(&self, id: EffectId) -> bool {
        self.effect(id).is_some()
    }

    fn run(&mut self, id: EffectId) -> Option<&mut Running> {
        let at = self.running.binary_search_by_key(&id, |run| run.id).ok()?;
        self.running.get_mut(at)
    }

    /// Takes everything away that belongs to an owner.
    pub fn clear(&mut self, owner: u64) {
        let voices =
            self.running.iter().filter(|run| run.owner == owner).flat_map(|run| &run.lines);
        self.heard.extend(voices.filter_map(|doing| match doing {
            Doing::Sounding { voice, .. } => Some(Heard::Stop { voice: *voice, seconds: 0.05 }),
            _ => None,
        }));
        self.running.retain(|run| run.owner != owner);
        self.marks.retain(|mark| mark.owner != owner);
        self.shaking.retain(|shaking| shaking.owner != owner);
    }

    /// Goes on by [`STEP`]. `viewer` is where somebody watches from, for marks that stay until
    /// nobody is near.
    pub fn step(&mut self, around: &dyn Around, viewer: DVec3) {
        let mut running = std::mem::take(&mut self.running);
        // Kept in their order, since they share the room for particles.
        for run in &mut running {
            for (doing, line) in run.lines.iter_mut().zip(&run.effect.lines) {
                if let (Doing::Flying(cloud), What::Particles(particles)) = (doing, &line.what) {
                    cloud.step(&particles.motion, around);
                }
            }
        }
        let mut flying = running.iter().map(Running::particles).sum::<usize>();
        for run in &mut running {
            let had = run.particles();
            run.steps += 1;
            self.advance_within(run, around, flying - had);
            flying = flying - had + run.particles();
            run.before = run.pose.place;
        }
        running.retain(|run| !run.is_over());
        self.running = running;

        for mark in &mut self.marks {
            let What::Mark(look) = &mark.effect.lines[mark.line].what else { continue };
            mark.steps += 1;
            let away = viewer.distance(mark.drawn.place()) > f64::from(look.stays_within);
            match &mut mark.fading {
                Some(steps) => *steps += 1,
                None if away => mark.fading = Some(0),
                None => {}
            }
        }
        self.marks.retain(|mark| {
            let What::Mark(look) = &mark.effect.lines[mark.line].what else { return false };
            mark.fading.is_none_or(|passed| passed < steps(look.fades).max(1))
        });
        self.shaking.retain_mut(|shaking| {
            shaking.steps += 1;
            shaking.left(shaking.steps as f32 * STEP) > 2e-4
        });
    }

    fn advance(&mut self, run: &mut Running, around: &dyn Around) {
        let others = self.running.iter().map(Running::particles).sum();
        self.advance_within(run, around, others);
    }

    /// Does what is due. `others` is how many particles all other effects have.
    fn advance_within(&mut self, run: &mut Running, around: &dyn Around, others: usize) {
        let effect = run.effect.clone();
        for (n, line) in effect.lines.iter().enumerate() {
            let begins = steps(line.at);
            if run.steps < begins {
                continue;
            }
            let on = !run.stopped && line.happens(&run.takes);
            let room = cloud::MOST_PARTICLES.saturating_sub(others + run.particles());
            let dice = run.dice.part(n as u64);
            let waiting = matches!(run.lines[n], Doing::Waiting);
            match &line.what {
                What::Mark(look) if waiting => {
                    if on {
                        self.mark(run, n, look, dice, around);
                    }
                    run.lines[n] = Doing::Done;
                }
                What::Shake(shake) if waiting => {
                    if on {
                        // The oldest has calmed down the most.
                        if self.shaking.len() >= MOST_SHAKES {
                            self.shaking.remove(0);
                        }
                        self.shaking.push(Shaking::new(shake, run, dice));
                    }
                    run.lines[n] = Doing::Done;
                }
                What::Particles(particles) => {
                    self.particles_of(run, n, particles, (on, room, dice))
                }
                What::Sound(sound) => {
                    let place = run.pose.place;
                    let volume = sound.volume.at(&run.takes);
                    let [low, high] = sound.pitch.at(&run.takes);
                    match &mut run.lines[n] {
                        Doing::Sounding { voice, told, pitch } => {
                            let voice = *voice;
                            if !on {
                                self.heard.push(Heard::Stop { voice, seconds: 0.08 });
                                // One that depends on a value may begin again.
                                run.lines[n] =
                                    if run.stopped { Doing::Done } else { Doing::Waiting };
                                continue;
                            }
                            let now = (place, volume, low + (high - low) * *pitch);
                            if *told != now {
                                *told = now;
                                let (place, volume, pitch) = now;
                                self.heard.push(Heard::Change { voice, place, volume, pitch });
                            }
                        }
                        Doing::Waiting if on => {
                            let mut dice = dice.part(u64::from(run.steps));
                            let pick = (dice.share() * sound.files.len() as f32) as usize;
                            let share = dice.share();
                            let pitch = low + (high - low) * share;
                            self.next_voice += 1;
                            let voice = VoiceId(self.next_voice);
                            self.heard.push(Heard::Start {
                                voice,
                                owner: run.owner,
                                file: sound.files[pick].clone(),
                                place,
                                volume,
                                pitch,
                                looped: sound.looped,
                                near: sound.near,
                                far: sound.far,
                            });
                            run.lines[n] = if sound.looped {
                                let told = (place, volume, pitch);
                                Doing::Sounding { voice, told, pitch: share }
                            } else {
                                Doing::Done
                            };
                        }
                        Doing::Waiting if run.stopped || !sound.looped => {
                            run.lines[n] = Doing::Done
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }

    fn particles_of(
        &mut self,
        run: &mut Running,
        n: usize,
        particles: &Particles,
        (on, room, dice): (bool, usize, Dice),
    ) {
        let birth = particles.birth(&run.takes);
        let mut pose = run.pose;
        if let Way::Ahead { .. } = particles.way {
            pose = Pose::on(pose.place, run.way);
        }
        match &particles.flow {
            Flow::Burst(count) => {
                if !matches!(run.lines[n], Doing::Waiting) {
                    return;
                }
                let count = if on { count.at(&run.takes).round() as usize } else { 0 };
                self.lost += count.saturating_sub(room) as u64;
                let mut cloud = Cloud::new(pose.place, dice);
                cloud.burst(count.min(room), &birth, &pose);
                run.lines[n] = Doing::Flying(cloud);
            }
            Flow::Pour { rate, .. } => {
                if matches!(run.lines[n], Doing::Waiting) {
                    run.lines[n] = Doing::Flying(Cloud::new(pose.place, dice));
                }
                let pours = on && run.steps > 0 && run.pours(n);
                let rate = rate.at(&run.takes);
                let from = run.before;
                if let (true, Doing::Flying(cloud)) = (pours, &mut run.lines[n]) {
                    cloud.pour(rate, &birth, (from, &pose), &particles.motion, room);
                }
            }
        }
    }

    fn mark(
        &mut self,
        run: &Running,
        line: usize,
        look: &crate::Mark,
        dice: Dice,
        around: &dyn Around,
    ) {
        let radius = look.radius.at(&run.takes);
        if radius <= 0.0 {
            return;
        }
        let same = |mark: &Mark| {
            mark.line == line && mark.effect.name == run.effect.name && mark.owner == run.owner
        };
        let fresh = self.marks.iter().filter(|mark| same(mark) && mark.fading.is_none()).count();
        let oldest = self.marks.iter_mut().filter(|mark| same(mark) && mark.fading.is_none());
        for mark in oldest.take((fresh + 1).saturating_sub(look.at_once)) {
            mark.fading = Some(0);
        }
        if self.marks.len() >= MOST_MARKS {
            self.marks.remove(0);
        }
        let pose = plane(around, run.pose.place, run.pose.turn.z_axis, radius, look.reach);
        self.marks.push(Mark {
            owner: run.owner,
            effect: run.effect.clone(),
            line,
            drawn: Drawn::new(&look.lines, radius, pose, dice),
            steps: 0,
            fading: None,
        });
    }

    /// What has happened since the last time.
    pub fn heard(&mut self) -> Vec<Heard> {
        std::mem::take(&mut self.heard)
    }

    /// Where all particles are, effect by effect.
    pub fn particles(&self) -> impl Iterator<Item = DVec3> {
        self.running.iter().flat_map(|run| &run.lines).flat_map(|doing| {
            let cloud = if let Doing::Flying(cloud) = doing { Some(cloud) } else { None };
            cloud.into_iter().flat_map(|c| c.places().map(|place| c.origin() + place.as_dvec3()))
        })
    }

    pub fn marks(&self) -> usize {
        self.marks.len()
    }

    /// Particles that were not made because there were too many.
    pub fn lost(&self) -> u64 {
        self.lost
    }

    /// How far the picture is moved to the right, up and forward, in metres, for somebody who looks
    /// from here.
    pub fn shake(&self, part: f32, eye: DVec3) -> Vec3 {
        let back = (1.0 - part) * STEP;
        let shakes = self.shaking.iter().map(|shaking| {
            let time = (shaking.steps as f32 * STEP - back).max(0.0);
            let near = 1.0 - (shaking.place.distance(eye) as f32 / shaking.reach).min(1.0);
            shaking.at(time) * (near * near)
        });
        shakes.sum()
    }

    /// The triangles of a picture `part` of the way from the step before the last to the last one.
    /// Marks come first, then what is far away.
    pub fn draw(&self, part: f32, eye: &Eye) -> Vec<Batch> {
        let back = 1.0 - part;
        let mut out: Vec<Batch> = vec![];
        let mut held = 0;
        // The newest are the last ones, and have to be there.
        let all = self.marks.iter().rev().take_while(|mark| {
            held += mark.drawn.corners() * 2;
            held <= MOST_CORNERS
        });
        let hidden = self.marks.len() - all.count();
        for mark in &self.marks[hidden..] {
            let What::Mark(look) = &mark.effect.lines[mark.line].what else { continue };
            let age = (mark.steps as f32 - back).max(0.0) * STEP;
            let open = if look.opens > 0.0 { (age / look.opens).min(1.0) } else { 1.0 };
            let faded = mark.fading.map_or(0.0, |passed| {
                ((passed as f32 - back).max(0.0) * STEP / look.fades.max(STEP)).min(1.0)
            });
            let color = |[r, g, b]: [f32; 3], alpha: f32| [r, g, b, alpha * (1.0 - faded)];
            let mut layer = |wider, aside, color: [f32; 4]| {
                if color[3] > 0.0 {
                    let mut corners = vec![];
                    mark.drawn.draw(open, wider, aside, color, &mut corners);
                    let (kind, metres) = (BatchKind::Mark, look.reach);
                    out.push(Batch { kind, metres, sprite: Sprite::None, corners });
                }
            };
            layer(1.7, 0.012, color(look.rim, look.rim_alpha));
            layer(1.0, 0.0, color(look.color, look.alpha));
        }
        let mut clouds: Vec<_> = self
            .running
            .iter()
            .flat_map(|run| run.lines.iter().zip(&run.effect.lines).map(move |both| (run, both)))
            .filter_map(|(run, (doing, line))| match (doing, &line.what) {
                (Doing::Flying(cloud), What::Particles(particles)) if !cloud.is_empty() => {
                    let away = (cloud.origin() - eye.place).as_vec3().dot(eye.forward);
                    Some((away, run.pose.turn.z_axis, cloud, particles))
                }
                _ => None,
            })
            .collect();
        clouds.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, up, cloud, particles) in clouds {
            let look = &particles.look;
            let mut corners = vec![];
            cloud.draw(look, part, eye, up, &mut corners);
            if !corners.is_empty() {
                let kind = match look.blend {
                    cloud::Blend::Mix => BatchKind::Mix,
                    cloud::Blend::Add => BatchKind::Add,
                };
                out.push(Batch { kind, metres: look.soft, sprite: look.sprite.clone(), corners });
            }
        }
        out
    }
}

impl Running {
    fn particles(&self) -> usize {
        let count = |doing: &Doing| if let Doing::Flying(cloud) = doing { cloud.len() } else { 0 };
        self.lines.iter().map(count).sum()
    }

    /// Whether a line that pours is within its time.
    fn pours(&self, n: usize) -> bool {
        let line = &self.effect.lines[n];
        let What::Particles(particles) = &line.what else { return false };
        let Flow::Pour { seconds, .. } = particles.flow else { return false };
        seconds.is_none_or(|seconds| self.steps <= steps(line.at) + steps(seconds))
    }

    /// Whether nothing is left of it and nothing will come.
    fn is_over(&self) -> bool {
        self.lines.iter().enumerate().all(|(n, doing)| match doing {
            Doing::Waiting => self.stopped,
            Doing::Done => true,
            Doing::Flying(cloud) => cloud.is_empty() && (self.stopped || !self.pours(n)),
            Doing::Sounding { .. } => false,
        })
    }
}

impl Shaking {
    fn new(shake: &Shake, run: &Running, mut dice: Dice) -> Self {
        Self {
            owner: run.owner,
            place: run.pose.place,
            strength: shake.strength.at(&run.takes),
            falls: shake.falls,
            reach: shake.reach,
            steps: 0,
            phases: std::array::from_fn(|_| dice.between(0.0, TAU)),
        }
    }

    fn left(&self, time: f32) -> f32 {
        self.strength * libm::expf(-self.falls * time)
    }

    /// Right, up and forward after some seconds. It begins with a dip.
    fn at(&self, time: f32) -> Vec3 {
        let wave = |hertz: f32, phase: f32| libm::sinf(TAU * hertz * time + phase);
        let [a, b, c, d, e] = self.phases;
        // The first waves take a moment to build up, so that nothing jumps.
        let begins = (time / 0.025).min(1.0);
        let right = (0.6 * wave(12.5, a) + 0.4 * wave(21.0, b)) * begins;
        let up = -0.75 * wave(10.5, 0.0) + 0.25 * wave(19.0, c) * begins;
        let forward = 0.3 * (wave(9.0, d) + wave(17.0, e)) * 0.5 * begins;
        Vec3::new(right * 0.7, up, forward) * self.left(time)
    }
}
