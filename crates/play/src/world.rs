//! What plugins look at and change. It knows nothing of Lua.

use crate::{Body, Bone, Drawing, Event, Figure, Scene, ShapeId, View, camera::Camera};
use glam::{Affine3A, DVec3, Vec3};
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
    /// Where people start, by number: a place, and the direction they face as in [`View::yaw`].
    pub entries: BTreeMap<u32, (DVec3, f64)>,
    shapes: BTreeMap<ShapeId, Owner>,
    figures: BTreeMap<u32, (Owner, Arc<Figure>)>,
    bodies: BTreeMap<BodyId, (Owner, Body)>,
    drawings: BTreeMap<DrawingId, (Owner, Drawing)>,
    models: BTreeMap<ModelId, (Owner, Model)>,
    camera: Camera,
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

    /// Before plugins are called for a step.
    pub(crate) fn begin_step(&mut self, step: u64, events: &[Event]) {
        (self.step, self.phase) = (step, Phase::Step);
        self.call += 1;
        let body = self.bodies.values().find_map(|(_, body)| body.bones().first());
        let place = body.map(|bone| bone.place.as_dvec3());
        self.camera.step(step, events, place, &self.scene);
    }

    /// Before the steps that belong to a picture.
    pub(crate) fn begin_picture(&mut self) {
        for (_, drawing) in self.drawings.values_mut() {
            drawing.clear();
        }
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
        if let Some(poses) = &mut self.poses {
            poses.push(Posed { step: self.step, body: id, values: values.to_vec() });
        }
        true
    }

    pub(crate) fn remove_body(&mut self, id: BodyId) -> bool {
        self.bodies.remove(&id).is_some()
    }

    pub(crate) fn add_model(&mut self, owner: Owner, model: Model) -> ModelId {
        let id = ModelId(self.id());
        self.models.insert(id, (owner, model));
        id
    }

    pub(crate) fn remove_model(&mut self, id: ModelId) -> bool {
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

    /// Takes away everything that one loading of a plugin made.
    pub(crate) fn drop_owner(&mut self, owner: Owner) {
        self.figures.retain(|_, (o, _)| *o != owner);
        self.bodies.retain(|_, (o, _)| *o != owner);
        self.drawings.retain(|_, (o, _)| *o != owner);
        self.models.retain(|_, (o, _)| *o != owner);
        for (id, _) in self.shapes.extract_if(.., |_, o| *o == owner) {
            self.scene.remove_shape(id);
        }
        if self.director.take_if(|director| *director == owner).is_some() {
            self.camera.release();
        }
    }
}
