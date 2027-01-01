//! What plugins look at and change. It knows nothing of Lua.

use crate::{
    Body, Bone, Drawing, Event, Figure, Look, Looks, Overlook, Playing, Scene, ShapeId, SoundEvent,
    SoundId, View, Visuals, VoiceId, Whence,
    battle::Battle,
    camera::Camera,
    effects::{Effects, Ground, Voice},
    module::Module,
    people::{Bump, People},
    sound::Sounds,
    surfaces::{Surfaces, Wearer, Worn},
    watch::{self, Watch},
};
use glam::{Affine3A, DVec3, Vec3};
use openwarband_effects::{EffectId, Eye, Start};
use openwarband_layers::Desk;
use openwarband_mission::STEP;
use openwarband_script::Machine;
use openwarband_table::{By, Parameters};
use openwarband_words::{Words, say};
use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

/// One loading of a plugin. Everything it made goes when it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Owner(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BodyId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DrawingId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ModelId(pub u32);

/// A model that stands still. It is only drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub file: PathBuf,
    pub place: Affine3A,
}

/// What the engine is calling plugins for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Phase {
    /// Loading, settings and saved games.
    #[default]
    Other,
    Step,
    Frame,
}

/// The numbers of one pose, as the script handed them over.
#[derive(Clone, Debug, PartialEq)]
pub struct Posed {
    pub step: u64,
    pub body: BodyId,
    pub values: Vec<f64>,
}

#[derive(Debug, Default)]
pub struct World {
    pub scene: Scene,
    /// What the surfaces of the scene look like, if anybody can tell.
    pub looks: Option<Box<dyn Looks>>,
    /// Where people start, by number: a place, and the direction they face as in [`View::yaw`].
    pub entries: BTreeMap<u32, (DVec3, f64)>,
    shapes: BTreeMap<ShapeId, Owner>,
    figures: BTreeMap<u32, (Owner, Arc<Figure>)>,
    bodies: BTreeMap<BodyId, (Owner, Body)>,
    drawings: BTreeMap<DrawingId, (Owner, Drawing)>,
    models: BTreeMap<ModelId, (Owner, Model)>,
    sounds: Sounds,
    pub(crate) effects: Effects,
    pub(crate) surfaces: Surfaces,
    pub(crate) people: People,
    /// Values of the engine that modules, plugins and players change.
    pub parameters: Parameters,
    /// The module that is played, if the game runs its scripts.
    pub module: Option<Module>,
    /// The machine of the module while a function of a plugin decides something for it.
    pub(crate) lent: Option<Box<Machine>>,
    /// The plugins that lie over it and the setups, for whoever wants to know or to change them.
    pub desk: Option<Desk>,
    /// The mission that goes on in it, as it is seen and played.
    pub battle: Battle,
    /// What changes the picture, for whoever shows or changes that.
    pub visuals: Visuals,
    /// How the player sees its map.
    pub overlook: Overlook,
    /// [`Parameters::changes`] when the people have looked at them.
    followed: u64,
    camera: Camera,
    /// The camera of missions.
    watch: Watch,
    /// Whoever gave the camera its last view.
    director: Option<Owner>,
    next: u32,
    /// The last step that has begun.
    pub(crate) step: u64,
    /// Where the picture lies between the step before and this one.
    pub(crate) part: f64,
    pub(crate) phase: Phase,
    /// Counts the steps and frames in which plugins were called.
    pub(crate) call: u64,
    /// Every pose, for those who compare them. Off unless asked for.
    pub poses: Option<Vec<Posed>>,
    /// All poses since the last step in one number.
    mixed: u64,
}

/// Puts a number into the sum of those before it. No other number would give the same sum.
fn mix(sum: u64, number: u64) -> u64 {
    (sum.rotate_left(5) ^ number).wrapping_mul(0x517c_c1b7_2722_0a95)
}

impl World {
    fn id(&mut self) -> u32 {
        self.next += 1;
        self.next
    }

    /// Bodies in the order in which they were made.
    pub fn bodies(&self) -> impl Iterator<Item = (BodyId, &Body)> {
        self.bodies.iter().map(|(&id, (_, body))| (id, body))
    }

    pub fn body(&self, id: BodyId) -> Option<&Body> {
        self.bodies.get(&id).map(|(_, body)| body)
    }

    pub fn models(&self) -> impl Iterator<Item = (ModelId, &Model)> {
        self.models.iter().map(|(&id, (_, model))| (id, model))
    }

    /// What the surface at a point looks like that faces this way. This takes far longer than to find
    /// the point.
    pub(crate) fn look(&self, point: DVec3, normal: DVec3) -> Option<Look> {
        let models = &mut self.models.values().map(|(_, model)| model);
        self.looks.as_ref()?.look(models, point, normal)
    }

    pub(crate) fn has(&self, wearer: Wearer) -> bool {
        match wearer {
            Wearer::Body(id) => self.bodies.contains_key(&id),
            Wearer::Model(id) => self.models.contains_key(&id),
        }
    }

    /// The surfaces that plugins have put on a body or a model.
    pub fn worn(&self, wearer: Wearer) -> &[Worn] {
        self.surfaces.worn(wearer)
    }

    /// Changes a value of them.
    pub(crate) fn set_worn(
        &mut self,
        wearer: Wearer,
        name: &str,
        numbers: &[f32],
    ) -> Result<(), Words> {
        self.surfaces.set(wearer, name, numbers, (self.step, self.phase))
    }

    /// Triangles of this picture, in the order in which they are drawn.
    pub fn drawings(&self) -> impl Iterator<Item = (DrawingId, &Drawing)> {
        self.drawings.iter().map(|(&id, (_, drawing))| (id, drawing))
    }

    /// Where the picture is taken from, or what a step takes for it.
    pub fn view(&self) -> View {
        match self.phase {
            Phase::Step => self.camera.in_step(self.step),
            _ => self.camera.in_frame(self.step, self.part),
        }
    }

    /// What the last step has seen, or would see now.
    pub fn view_of_step(&self) -> View {
        self.camera.in_step(self.step)
    }

    /// What a step sees if the scripts of the module do nothing with the camera.
    pub(crate) fn view_of_engine(&self) -> View {
        self.camera.unled(self.step)
    }

    /// Where the scripts of the module want the camera.
    pub(crate) fn lead(&mut self, view: Option<View>) {
        self.camera.lead(self.step, view);
    }

    pub(crate) fn set_view(&mut self, owner: Owner, view: Option<View>) {
        self.director = view.map(|_| owner);
        match (view, self.phase) {
            (None, _) => self.camera.release(),
            (Some(view), Phase::Step) => self.camera.set_in_step(self.step, view),
            (Some(view), _) => self.camera.set(view),
        }
    }

    /// Puts the engine's own camera behind somebody who would stand here.
    pub fn start_at(&mut self, foot: DVec3, yaw: f64) {
        self.camera.start(foot + DVec3::Z * 1.4, yaw, &self.scene);
    }

    /// Whether others play the same game, who do not wait for this computer.
    pub fn is_shared(&self) -> bool {
        self.module.as_ref().is_some_and(|module| module.others.is_some())
    }

    /// Where the engine's own camera looks: to the left of +Y, and upwards.
    pub(crate) fn camera_looks(&self) -> [f64; 2] {
        if self.sight().is_some() { self.watch.looks() } else { self.camera.looks() }
    }

    /// Lets the camera of a mission begin behind somebody who looks there.
    pub(crate) fn begin_watching(&mut self, yaw: f64) {
        self.watch.begin(yaw, &watch::Rules::of(&self.parameters));
    }

    /// Before plugins are called for a step.
    pub(crate) fn begin_step(&mut self, step: u64, events: &[Event]) {
        (self.step, self.phase) = (step, Phase::Step);
        self.call += 1;
        self.sounds.step();
        let viewer = self.camera.in_step(step.saturating_sub(1)).place;
        self.effects.show.step(&Ground(&self.scene), viewer);
        self.play_effects();
        // Somebody whom a plugin moves by itself comes before those who follow a graph.
        let first = |person: bool| {
            let mut bodies = self.bodies.iter().filter(|(id, _)| self.people.has(**id) == person);
            bodies.find_map(|(_, (_, body))| body.bones().first())
        };
        let body = || first(false).or_else(|| first(true)).map(|bone| bone.place.as_dvec3());
        let place = body();
        if self.sight().is_none() {
            self.camera.step(step, events, place, &self.scene);
            return;
        }
        // A mission is seen as the original shows it.
        let (rules, seconds) = (watch::Rules::of(&self.parameters), f64::from(STEP));
        let (followed, wants) = (self.followed(), self.wants_of_camera(events));
        let view = match followed {
            Some(followed) => self.watch.step(&rules, &followed, &wants, &self.scene, seconds),
            None => {
                let [low, high] = self.battle.bounds;
                let middle = ((low + high) / 2.0).as_dvec2().extend(0.0);
                let ground = self.scene.ground(middle + DVec3::Z * 1000.0, 2000.0);
                let middle = middle.with_z(ground.map_or(0.0, |ground| ground.height));
                self.watch.alone(&rules, middle, &wants, seconds)
            }
        };
        self.camera.see_from(step, view);
    }

    /// After plugins were called for a step: everybody who follows a graph goes on.
    pub(crate) fn end_step(&mut self) {
        if self.followed != self.parameters.changes() {
            self.followed = self.parameters.changes();
            self.people.follow(&self.parameters);
            self.rule();
        }
        self.people.step(&self.scene);
        if let Some(module) = &self.module {
            let (count, random) = (module.machine.count(), module.machine.state.random);
            self.mixed = [count, random].into_iter().fold(self.mixed, mix);
            let bodies = module.machine.mission.iter().flat_map(|mission| &mission.agents.bodies);
            let bits = bodies.flat_map(|body| body.at.to_array()).map(|v| u64::from(v.to_bits()));
            self.mixed = bits.fold(self.mixed, mix);
        }
        let (bodies, mixed, step) = (&mut self.bodies, &mut self.mixed, self.step);
        self.people.show(|id, bones, cut| {
            let Some((_, body)) = bodies.get_mut(&id) else { return };
            body.pose(step, bones.iter().copied(), cut);
            *mixed = [u64::from(id.0), u64::from(cut)].into_iter().fold(*mixed, mix);
            for bone in bones {
                let (at, turn) = (bone.place.to_array(), bone.turn.to_array());
                let bits = at.iter().chain(&turn).map(|value| u64::from(value.to_bits()));
                *mixed = bits.fold(*mixed, mix);
            }
        });
    }

    /// Who has flown into what in the last step.
    pub(crate) fn take_bumps(&mut self) -> Vec<Bump> {
        self.people.take_bumps(&self.scene)
    }

    /// Before the steps that belong to a picture.
    pub(crate) fn begin_picture(&mut self) {
        for (_, drawing) in self.drawings.values_mut() {
            drawing.clear();
        }
        self.module.iter_mut().for_each(crate::Module::begin_picture);
    }

    /// Before plugins are called for a picture.
    pub(crate) fn begin_frame(&mut self, part: f64) {
        (self.part, self.phase) = (part, Phase::Frame);
        self.call += 1;
    }

    pub(crate) fn add_shape(&mut self, owner: Owner, corners: &[Vec3], material: &str) -> ShapeId {
        let id = self.scene.add_shape(corners, material);
        self.shapes.insert(id, owner);
        id
    }

    pub(crate) fn remove_shape(&mut self, id: ShapeId) -> bool {
        self.shapes.remove(&id);
        self.scene.remove_shape(id)
    }

    pub(crate) fn add_figure(&mut self, owner: Owner, figure: Figure) -> u32 {
        let id = self.id();
        self.figures.insert(id, (owner, Arc::new(figure)));
        id
    }

    /// The figure, as long as no body uses it.
    pub(crate) fn figure_mut(&mut self, id: u32) -> Option<&mut Figure> {
        Arc::get_mut(&mut self.figures.get_mut(&id)?.1)
    }

    pub(crate) fn figures(&self) -> impl Iterator<Item = (u32, Owner, &Arc<Figure>)> {
        self.figures.iter().map(|(&id, (owner, figure))| (id, *owner, figure))
    }

    pub(crate) fn add_body(&mut self, owner: Owner, figure: u32) -> Option<BodyId> {
        let figure = self.figures.get(&figure)?.1.clone();
        let id = BodyId(self.id());
        self.bodies.insert(id, (owner, Body::new(figure)));
        Some(id)
    }

    pub(crate) fn pose(&mut self, id: BodyId, values: &[f64], bones: &[Bone], cut: bool) -> bool {
        let Some((_, body)) = self.bodies.get_mut(&id) else { return false };
        body.pose(self.step, bones.iter().copied(), cut);
        self.mixed = [u64::from(id.0), u64::from(cut)].into_iter().fold(self.mixed, mix);
        self.mixed = values.iter().map(|value| value.to_bits()).fold(self.mixed, mix);
        if let Some(poses) = &mut self.poses {
            poses.push(Posed { step: self.step, body: id, values: values.to_vec() });
        }
        true
    }

    /// One number for everything that plugins gave to bodies since the last call, and for where the
    /// step was seen from. It is another one as soon as a single bit is.
    pub fn result(&mut self) -> u64 {
        let View { place, yaw, pitch, fov } = self.view_of_step();
        let view = [place.x, place.y, place.z, yaw, pitch, fov];
        view.iter().map(|value| value.to_bits()).fold(std::mem::take(&mut self.mixed), mix)
    }

    /// A number that nothing else has, for something that lives elsewhere.
    pub(crate) fn number(&mut self) -> u32 {
        self.id()
    }

    pub(crate) fn remove_body(&mut self, id: BodyId) -> bool {
        self.people.remove(id);
        self.surfaces.remove(Wearer::Body(id));
        self.bodies.remove(&id).is_some()
    }

    pub(crate) fn add_model(&mut self, owner: Owner, model: Model) -> ModelId {
        let id = ModelId(self.id());
        self.models.insert(id, (owner, model));
        id
    }

    pub(crate) fn remove_model(&mut self, id: ModelId) -> bool {
        self.surfaces.remove(Wearer::Model(id));
        self.models.remove(&id).is_some()
    }

    pub(crate) fn add_drawing(&mut self, owner: Owner) -> DrawingId {
        let id = DrawingId(self.id());
        self.drawings.insert(id, (owner, Drawing::default()));
        id
    }

    pub(crate) fn drawing_mut(&mut self, id: DrawingId) -> Option<&mut Drawing> {
        self.drawings.get_mut(&id).map(|(_, drawing)| drawing)
    }

    pub(crate) fn remove_drawing(&mut self, id: DrawingId) -> bool {
        self.drawings.remove(&id).is_some()
    }

    /// Starts an effect whose file has been read. `values` are those that it takes. The error is a
    /// sentence.
    pub(crate) fn start_effect(
        &mut self,
        owner: Owner,
        path: &str,
        at: DVec3,
        [up, way]: [Vec3; 2],
        values: &[(String, f32)],
        seed: Option<f64>,
    ) -> Result<EffectId, String> {
        let effect = self.effects.known(owner, path).ok_or_else(|| {
            say!("the file of this effect is gone", "这个特效的文件已经不在了").to_string()
        })?;
        let mut takes: Vec<f32> = effect.takes.iter().map(|take| take.start).collect();
        for (name, value) in values {
            takes[effect.take(name)?] = *value;
        }
        let owner = u64::from(owner.0);
        let start = Start { owner, at, up, way, takes, seed: 0 };
        let in_frame = self.phase == Phase::Frame;
        let id = self.effects.start(&self.scene, &effect, start, seed.map(f64::to_bits), in_frame);
        self.play_effects();
        Ok(id)
    }

    /// An effect that has ended takes no orders. That is no mistake: nobody can tell when it does.
    pub(crate) fn set_effect(
        &mut self,
        id: EffectId,
        name: &str,
        value: f32,
    ) -> Result<(), String> {
        let Some(effect) = self.effects.show.effect(id) else { return Ok(()) };
        let take = effect.take(name)?;
        self.effects.show.set(id, take, value);
        Ok(())
    }

    /// Gives the sounds of effects numbers, and lets them be heard like any others.
    fn play_effects(&mut self) {
        for voice in self.effects.heard() {
            match voice {
                Voice::Start(lasting, owner, file, seconds, playing) => {
                    let number = VoiceId(self.id());
                    let picked = (file.to_path_buf(), playing.pitch[0]);
                    let started = self.sounds.start(number, owner, picked, seconds, &playing);
                    // Beyond the most that may play, one more is not missed.
                    if let (Ok(()), Some(voice)) = (started, lasting) {
                        self.effects.name(voice, number);
                    }
                }
                Voice::Change(voice, place, volume, pitch) => {
                    let whence = Some(Whence::At(place));
                    self.sounds.change(voice, whence, Some(volume), Some(pitch));
                }
                Voice::Stop(voice, seconds) => self.sounds.stop(voice, seconds),
            }
        }
    }

    /// Triangles of effects in this picture, for somebody who looks from here.
    pub fn effects(&self, eye: &Eye) -> Vec<openwarband_effects::Batch> {
        self.effects.show.draw(self.part as f32, eye)
    }

    /// Where the picture is taken from: the view, moved by what shakes it.
    pub fn shaken_view(&self) -> View {
        let mut view = self.view();
        let moved = self.effects.show.shake(self.part as f32, view.place).as_dvec3();
        let (sin, cos) = view.yaw.sin_cos();
        let (right, forward) = (DVec3::new(cos, sin, 0.0), view.forward());
        view.place += right * moved.x + right.cross(forward) * moved.y + forward * moved.z;
        view
    }

    /// What has happened to sounds since the last call, in order.
    pub fn take_sounds(&mut self) -> Vec<SoundEvent> {
        self.sounds.take()
    }

    /// Voices that hang on a bone, and where they are in this picture.
    pub fn carried_sounds(&self) -> impl Iterator<Item = (VoiceId, DVec3)> {
        self.sounds.carried().filter_map(|(id, whence)| Some((id, self.heard_from(whence)?)))
    }

    /// Where a sound comes from in this picture. Nothing if it comes from everywhere, or from a body
    /// that is not there.
    pub fn heard_from(&self, whence: Whence) -> Option<DVec3> {
        match whence {
            Whence::Everywhere => None,
            Whence::At(place) => Some(place),
            Whence::Bone(body, bone) => {
                let place = self.body(body)?.between(self.step, self.part).nth(bone)?.place;
                Some(place.as_dvec3())
            }
        }
    }

    pub(crate) fn add_sound(&mut self, owner: Owner, files: Vec<PathBuf>) -> SoundId {
        let id = SoundId(self.id());
        self.sounds.add(id, owner, files);
        id
    }

    pub(crate) fn remove_sound(&mut self, id: SoundId) {
        self.sounds.remove(id);
    }

    /// Starts one of the files of a sound. `seconds` tells how long a file takes. The error is a
    /// sentence.
    pub(crate) fn play_sound(
        &mut self,
        owner: Owner,
        id: SoundId,
        playing: &Playing,
        seconds: impl FnOnce(&std::path::Path) -> Result<f64, String>,
    ) -> Result<VoiceId, String> {
        let picked = self.sounds.pick(id, playing, self.phase == Phase::Frame);
        let picked = picked
            .ok_or_else(|| say!("this sound has been removed", "这个声音已经移除").to_string())?;
        let seconds = seconds(&picked.0)?;
        let voice = VoiceId(self.id());
        self.sounds.start(voice, owner, picked, seconds, playing)?;
        Ok(voice)
    }

    pub(crate) fn change_sound(
        &mut self,
        voice: VoiceId,
        whence: Option<Whence>,
        volume: Option<f32>,
        pitch: Option<f32>,
    ) {
        self.sounds.change(voice, whence, volume, pitch);
    }

    pub(crate) fn stop_sound(&mut self, voice: VoiceId, seconds: f32) {
        self.sounds.stop(voice, seconds);
    }

    /// Takes away everything that one loading of a plugin made.
    pub(crate) fn drop_owner(&mut self, owner: Owner) {
        self.figures.retain(|_, (o, _)| *o != owner);
        self.bodies.retain(|_, (o, _)| *o != owner);
        self.drawings.retain(|_, (o, _)| *o != owner);
        self.models.retain(|_, (o, _)| *o != owner);
        self.sounds.drop_owner(owner);
        self.effects.drop_owner(owner);
        self.people.drop_owner(owner);
        let playing = self.module.as_mut().map(|module| &mut *module.machine);
        for machine in playing.into_iter().chain(self.lent.as_deref_mut()) {
            machine.unhook_rules(owner.0);
        }
        self.parameters.take_back(|by| matches!(by, By::Plugin(_, loading) if *loading == owner.0));
        let (bodies, models) = (&self.bodies, &self.models);
        self.surfaces.drop_owner(owner, |wearer| match wearer {
            Wearer::Body(id) => bodies.contains_key(&id),
            Wearer::Model(id) => models.contains_key(&id),
        });
        for (id, _) in self.shapes.extract_if(.., |_, o| *o == owner) {
            self.scene.remove_shape(id);
        }
        if self.director.take_if(|director| *director == owner).is_some() {
            self.camera.release();
        }
    }
}
