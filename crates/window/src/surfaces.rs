//! Surfaces that plugins have written, on the graphics card.
//!
//! Their shaders are made on threads of their own, which takes about a second for Direct3D 11. The model is
//! drawn with what it had until then: the surface as it was before its file was saved, or its material.

use crate::{draw::Piece, painter::Turn};
use openwarband_play::{BodyId, ModelId, Wearer, World};
use openwarband_render::{
    Api, BodyValues, Job, Material, MaterialId, Renderer, SurfaceCode, SurfaceFile, SurfaceId,
};
use openwarband_words::say;
use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc::{Receiver, TryRecvError, sync_channel},
    },
};

enum State {
    Making(Receiver<openwarband_render::Result<SurfaceCode>>),
    Ready(SurfaceId),
    Broken,
}

struct Known {
    /// Kept so that no other file gets the same address.
    file: Arc<SurfaceFile>,
    state: State,
}

/// What something was drawn with.
struct Shown {
    file: Arc<SurfaceFile>,
    numbers: Vec<[f32; 4]>,
}

/// Values for a draw of this picture.
struct Values {
    draw: u32,
    seed: f32,
    now: Vec<[f32; 4]>,
    before: Vec<[f32; 4]>,
}

/// The values of the surfaces in one picture.
#[derive(Default)]
pub(crate) struct Painted {
    values: Vec<Values>,
    /// The time of this picture, and of the one before.
    time: [f32; 2],
}

impl Painted {
    /// So much of the way from the picture before to this one, and where the one that was drawn last stood.
    pub fn between(&self, shares: [f32; 2]) -> Self {
        let mix = |from: f32, to: f32, share: f32| from * (1.0 - share) + to * share;
        let [to, from] = self.time;
        let values = self.values.iter().map(|own| {
            let [now, before] = shares.map(|share| {
                let all = own.before.iter().zip(&own.now);
                let four = |(from, to): (&[f32; 4], &[f32; 4])| {
                    [0, 1, 2, 3].map(|n| mix(from[n], to[n], share))
                };
                all.map(four).collect()
            });
            Values { draw: own.draw, seed: own.seed, now, before }
        });
        Self { values: values.collect(), time: shares.map(|share| mix(from, to, share)) }
    }

    pub fn values(&self) -> Vec<BodyValues<'_>> {
        let values = self.values.iter().map(|own| BodyValues {
            draw: own.draw,
            seed: own.seed,
            time: self.time,
            now: &own.now,
            before: &own.before,
        });
        values.collect()
    }
}

pub(crate) struct Surfaces {
    api: Api,
    /// Pictures wait for shaders. For those that are kept, and have to be the same every time.
    pub patient: bool,
    /// By the address of the file.
    known: HashMap<usize, Known>,
    /// Materials of models with a surface in place of their own.
    painted: HashMap<(MaterialId, SurfaceId), MaterialId>,
    /// By the names of draws: what they had in the picture before, and in this one.
    shown: HashMap<u64, Shown>,
    showing: HashMap<u64, Shown>,
    values: Vec<Values>,
    complaints: Vec<String>,
}

/// Runs a job on half of the processor, so that the game goes on.
fn on_threads(count: usize, job: Job) {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().div_ceil(2));
    let next = AtomicUsize::new(0);
    let work = || {
        while let Some(n) = Some(next.fetch_add(1, Ordering::Relaxed)).filter(|n| *n < count) {
            job(n);
        }
    };
    std::thread::scope(|scope| (0..threads.min(count)).for_each(|_| _ = scope.spawn(work)));
}

fn make(file: &Arc<SurfaceFile>, api: Api) -> Receiver<openwarband_render::Result<SurfaceCode>> {
    let (sender, receiver) = sync_channel(1);
    let file = file.clone();
    std::thread::spawn(move || {
        // Nobody may be waiting any more.
        let _ = sender.send(SurfaceCode::new(&file, api, on_threads));
    });
    receiver
}

/// Another start for the patterns of each.
fn seed(wearer: Wearer) -> f32 {
    let (Wearer::Body(BodyId(id)) | Wearer::Model(ModelId(id))) = wearer;
    // Neighbours are far apart in multiples of the golden ratio.
    (f64::from(id) * 0.618_033_988_749_895).fract() as f32
}

impl Surfaces {
    pub fn new(api: Api) -> Self {
        Self {
            api,
            patient: true,
            known: HashMap::new(),
            painted: HashMap::new(),
            shown: HashMap::new(),
            showing: HashMap::new(),
            values: vec![],
            complaints: vec![],
        }
    }

    fn complain(&mut self, file: &SurfaceFile, why: &dyn std::fmt::Display) {
        let name = &file.name;
        let text = say!(
            "{name}: {why}. The surface from before is drawn until this is put right.",
            "{name}：{why}。改好以前，继续用上一个好的表面。"
        );
        self.complaints.push(text.to_string());
    }

    /// A surface on the graphics card, if it is ready.
    fn ready(&mut self, turn: &mut Turn, file: &Arc<SurfaceFile>) -> Option<SurfaceId> {
        let api = self.api;
        let known = self
            .known
            .entry(Arc::as_ptr(file) as usize)
            .or_insert_with(|| Known { file: file.clone(), state: State::Making(make(file, api)) });
        let made = match &known.state {
            State::Ready(id) => return Some(*id),
            State::Broken => return None,
            State::Making(coming) if self.patient => coming.recv().ok(),
            State::Making(coming) => match coming.try_recv() {
                Err(TryRecvError::Empty) => return None,
                made => made.ok(),
            },
        };
        let why = match made {
            Some(Ok(code)) => {
                let id = turn.renderer().create_surface(code);
                known.state = State::Ready(id);
                return Some(id);
            }
            Some(Err(error)) => error.to_string(),
            None => say!("its shaders could not be made", "没能编译出着色器").to_string(),
        };
        known.state = State::Broken;
        self.complain(file, &why);
        None
    }

    /// The material for a piece of a model, which is the `draw`-th of the picture and is called `name`.
    pub fn material(
        &mut self,
        turn: &mut Turn,
        world: &World,
        wearer: Wearer,
        piece: &Piece,
        (name, draw): (u64, u32),
        (step, part): (u64, f64),
    ) -> MaterialId {
        let worn = world.worn(wearer);
        let own = worn.iter().find(|worn| worn.material.is_some() && worn.material == piece.name);
        let Some(worn) = own.or_else(|| worn.iter().find(|worn| worn.material.is_none())) else {
            return piece.material;
        };
        let old = self.shown.get(&name).map(|shown| shown.file.clone());
        let old = old.filter(|old| !Arc::ptr_eq(old, &worn.file));
        for file in [Some(worn.file.clone()), old].into_iter().flatten() {
            let Some(surface) = self.ready(turn, &file) else { continue };
            let material = match self.painted.get(&(piece.material, surface)) {
                Some(material) => *material,
                None => {
                    let look = Material { surface: Some(surface), ..piece.look };
                    match turn.renderer().create_material(&look) {
                        Ok(material) => {
                            self.painted.insert((piece.material, surface), material);
                            material
                        }
                        Err(error) => {
                            if let Some(known) = self.known.get_mut(&(Arc::as_ptr(&file) as usize))
                            {
                                known.state = State::Broken;
                            }
                            self.complain(&file, &error);
                            continue;
                        }
                    }
                }
            };
            let now = worn.numbers_for(&file, step, part);
            let before = self.shown.get(&name).filter(|shown| Arc::ptr_eq(&shown.file, &file));
            let before = before.map_or_else(|| now.clone(), |shown| shown.numbers.clone());
            self.showing.insert(name, Shown { file, numbers: now.clone() });
            self.values.push(Values { draw, seed: seed(wearer), now, before });
            return material;
        }
        piece.material
    }

    /// The values of this picture. `first` draws come before those that got materials here, and `time` is
    /// the time of this picture and of the one before.
    pub fn values(&mut self, first: u32, time: [f32; 2]) -> Painted {
        let mut values = std::mem::take(&mut self.values);
        values.iter_mut().for_each(|own| own.draw += first);
        Painted { values, time }
    }

    /// After a picture. Lets go of surfaces that nothing has any more.
    pub fn end(&mut self, turn: &mut Turn) -> openwarband_render::Result<()> {
        self.shown = std::mem::take(&mut self.showing);
        let gone: Vec<Known> = self
            .known
            .extract_if(|_, known| Arc::strong_count(&known.file) == 1)
            .map(|(_, known)| known)
            .collect();
        for known in gone {
            if let State::Ready(id) = known.state {
                for (_, material) in self.painted.extract_if(|(_, surface), _| *surface == id) {
                    turn.renderer().destroy_material(material)?;
                }
                turn.renderer().destroy_surface(id)?;
            }
        }
        Ok(())
    }

    /// Before a material of a model is destroyed.
    pub fn forget(
        &mut self,
        renderer: &mut Renderer,
        material: MaterialId,
    ) -> openwarband_render::Result<()> {
        for (_, painted) in self.painted.extract_if(|(plain, _), _| *plain == material) {
            renderer.destroy_material(painted)?;
        }
        Ok(())
    }

    /// What was wrong with shaders since the last call, a sentence for each.
    pub fn complaints(&mut self) -> Vec<String> {
        std::mem::take(&mut self.complaints)
    }
}
