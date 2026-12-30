//! People who follow graphs of movements, for plugins: whose they are, the files they come from, and
//! the bodies that show them.

use crate::{BodyId, Bone, Scene, ShapeId, plugin::files, world::Owner};
use glam::{DVec3, Vec3, Vec3A};
use openwarband_motion as motion;
use openwarband_motion::{
    Graph, GraphFile, PARAMETERS, Parameter, Person, PersonId, SolidId, Target, TargetId, Whom,
};
use openwarband_words::{Words, say};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

/// People and targets that all plugins may have together.
const MOST_PEOPLE: usize = 2000;
const MOST_TARGETS: usize = 2000;
/// Files of graphs and models that one loading of a plugin may use.
const MOST_FILES: usize = 200;

/// Somebody who can be hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Who {
    Person(BodyId),
    Target(u32),
}

impl Who {
    /// Whether it is a person, and the number that plugins have for him or for the target.
    pub fn number(self) -> (bool, u32) {
        match self {
            Self::Person(body) => (true, body.0),
            Self::Target(number) => (false, number),
        }
    }
}

/// The lower bits of the number of a blow count the blows of one person. The others are his own number.
const BLOW_BITS: u32 = 21;

/// A blow as a plugin hears of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Blow {
    pub who: BodyId,
    pub other: Who,
    pub at: Vec3,
    pub way: Vec3,
    pub speed: f32,
    pub bone: Option<String>,
    pub with: String,
    pub state: String,
    pub number: u64,
}

/// Somebody who has flown into something, as a plugin hears of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Bump {
    pub who: BodyId,
    /// Nobody for something solid.
    pub other: Option<Who>,
    pub at: Vec3,
    pub way: Vec3,
    pub speed: f32,
    pub push: Option<f32>,
    pub with: String,
    pub bone: Option<String>,
    /// Who has thrown him, and the number of that blow.
    pub by: Option<Who>,
    pub blow: Option<f64>,
    /// Which way something solid faces, and what it is made of.
    pub surface: Option<(Vec3, String)>,
}

/// Somebody whom a ball touches.
#[derive(Clone, Debug, PartialEq)]
pub struct Met {
    pub who: Who,
    pub at: Vec3,
    pub bone: Option<String>,
    pub share: f32,
}

struct Someone {
    owner: Owner,
    id: PersonId,
    /// The path of his graph, as the plugin wrote it.
    graph: String,
    /// For each bone of the body that shows him, the bone that moves it.
    bones: Vec<usize>,
}

/// A model that has been read, and when it was saved.
struct Model {
    saved: Option<SystemTime>,
    figure: Arc<motion::Figure>,
}

#[derive(Default)]
pub struct People {
    world: motion::World,
    everybody: BTreeMap<BodyId, Someone>,
    of_person: BTreeMap<PersonId, BodyId>,
    targets: BTreeMap<u32, (Owner, TargetId)>,
    of_target: BTreeMap<TargetId, u32>,
    models: BTreeMap<(Owner, PathBuf), Model>,
    /// By the paths of the graph and of the model.
    graphs: BTreeMap<(Owner, PathBuf, PathBuf), GraphFile>,
    /// What stands in the scene, as people see it, and which state of the scene that is.
    solid: BTreeMap<ShapeId, Option<SolidId>>,
    changes: Option<u64>,
    /// Parameters that plugins have set. Of several for the same one, the last counts.
    parameters: Vec<(Owner, &'static Parameter, f32)>,
}

impl std::fmt::Debug for People {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_struct("People").field("everybody", &self.everybody.keys()).finish_non_exhaustive()
    }
}

/// Where somebody comes from.
pub struct Origin<'a> {
    pub owner: Owner,
    /// The folder of the plugin, and the paths of its files as it wrote them: the graph, and a model
    /// instead of the one that the graph names.
    pub folder: &'a Path,
    pub graph: &'a str,
    pub model: Option<&'a str>,
}

/// What somebody is made of.
pub struct Made {
    pub model: PathBuf,
    pub figure: Arc<motion::Figure>,
    pub graph: Arc<Graph>,
}

/// Why somebody could not be made, and files whose change may help.
pub type Refused = (String, Vec<PathBuf>);

impl People {
    /// Reads the files of somebody, unless that has been done.
    pub fn read(&mut self, from: &Origin) -> Result<Made, Refused> {
        let find = |path: &str| {
            files::within(from.folder, path)
                .map_err(|refusal| (refusal.why, refusal.place.into_iter().collect::<Vec<_>>()))
        };
        let full = |what: Words| Err((what.to_string(), vec![]));
        let graph = find(from.graph)?;
        let model = match from.model {
            Some(model) => find(model)?,
            None => {
                let wrong = |why: String| (why, vec![graph.clone()]);
                let named = GraphFile::model(&graph, from.graph);
                let named = named.map_err(|error| wrong(error.to_string()))?.ok_or_else(|| {
                    let path = from.graph;
                    let why = say!(
                        "{path}: the graph names no model. Write `model = \"man.glb\"` in it, or pass \
                         {{ model = \"man.glb\" }}",
                        "{path}：动画图没有写模型。在里面写 `model = \"man.glb\"`，或者传 \
                         {{ model = \"man.glb\" }}"
                    );
                    wrong(why.to_string())
                })?;
                // The graph sees it from its own folder.
                let folder = from.graph.rfind(['/', '\\']).map_or("", |at| &from.graph[..=at]);
                find(&format!("{folder}{named}")).map_err(|(why, mut places)| {
                    places.push(graph.clone());
                    (format!("{}: {why}", from.graph), places)
                })?
            }
        };
        let saved = files::changed(&model);
        let key = (from.owner, model.clone());
        let known = self.models.get(&key).filter(|known| known.saved == saved);
        let figure = match known {
            Some(known) => known.figure.clone(),
            None => {
                let own = self.models.keys().filter(|(owner, _)| *owner == from.owner).count();
                if own >= MOST_FILES {
                    return full(say!(
                        "a plugin has people of at most {MOST_FILES} models",
                        "一个插件的人最多用 {MOST_FILES} 个模型"
                    ));
                }
                let figure = motion::Figure::open(&model).map_err(|error| {
                    let name = model.strip_prefix(from.folder).unwrap_or(&model).display();
                    (format!("{name}: {error}"), vec![graph.clone(), model.clone()])
                })?;
                let figure = Arc::new(figure);
                self.models.insert(key, Model { saved, figure: figure.clone() });
                // Whoever comes from now on has the new model.
                self.graphs.retain(|(owner, _, of), _| (owner, of) != (&from.owner, &model));
                figure
            }
        };
        let key = (from.owner, graph.clone(), model.clone());
        if let Some(known) = self.graphs.get(&key) {
            return Ok(Made { model, figure, graph: known.graph().clone() });
        }
        if self.graphs.keys().filter(|(owner, ..)| *owner == from.owner).count() >= MOST_FILES {
            return full(say!(
                "a plugin has at most {MOST_FILES} graphs",
                "一个插件最多用 {MOST_FILES} 个动画图"
            ));
        }
        let file = GraphFile::open(&graph, from.graph, figure.clone())
            .map_err(|error| (error.to_string(), vec![graph.clone(), model.clone()]))?;
        let graph = file.graph().clone();
        self.graphs.insert(key, file);
        Ok(Made { model, figure, graph })
    }

    /// Puts somebody into the world. `body` shows him, and `names` are its bones.
    pub fn add(
        &mut self,
        from: &Origin,
        made: Made,
        body: BodyId,
        names: &[String],
        (place, yaw): (DVec3, f64),
    ) -> Result<(), Words> {
        if self.everybody.len() >= MOST_PEOPLE {
            return Err(say!(
                "there are {MOST_PEOPLE} people, and no more are possible",
                "已经有 {MOST_PEOPLE} 个人，不能再多了"
            ));
        }
        let bone = |name: &String| {
            made.figure
                .bone(name)
                .ok_or_else(|| say!("the model has no bone {name}", "模型里没有骨头 {name}"))
        };
        let bones = names.iter().map(bone).collect::<Result<Vec<usize>, Words>>()?;
        let person = Person::new(made.figure, made.graph, place.as_vec3(), yaw as f32);
        let id = self.world.add(person);
        self.of_person.insert(id, body);
        let graph = from.graph.to_owned();
        self.everybody.insert(body, Someone { owner: from.owner, id, graph, bones });
        Ok(())
    }

    pub fn has(&self, body: BodyId) -> bool {
        self.everybody.contains_key(&body)
    }

    pub fn person(&self, body: BodyId) -> Option<&Person> {
        self.world.person(self.everybody.get(&body)?.id)
    }

    pub fn person_mut(&mut self, body: BodyId) -> Option<&mut Person> {
        self.world.person_mut(self.everybody.get(&body)?.id)
    }

    /// The path of somebody's graph.
    pub fn graph_of(&self, body: BodyId) -> Option<&str> {
        self.everybody.get(&body).map(|one| one.graph.as_str())
    }

    pub fn remove(&mut self, body: BodyId) -> bool {
        let Some(one) = self.everybody.remove(&body) else { return false };
        self.of_person.remove(&one.id);
        self.world.remove(one.id)
    }

    /// `number` is what plugins call it.
    pub fn add_target(&mut self, owner: Owner, number: u32, target: Target) -> Result<(), Words> {
        if self.targets.len() >= MOST_TARGETS {
            return Err(say!(
                "there are {MOST_TARGETS} targets, and no more are possible",
                "已经有 {MOST_TARGETS} 个 target，不能再多了"
            ));
        }
        let id = self.world.add_target(target);
        self.targets.insert(number, (owner, id));
        self.of_target.insert(id, number);
        Ok(())
    }

    pub fn target_mut(&mut self, number: u32) -> Option<&mut Target> {
        self.world.target_mut(self.targets.get(&number)?.1)
    }

    pub fn remove_target(&mut self, number: u32) -> bool {
        let Some((_, id)) = self.targets.remove(&number) else { return false };
        self.of_target.remove(&id);
        self.world.remove_target(id)
    }

    /// Every parameter with its present value.
    pub fn parameters(&self) -> impl Iterator<Item = (&'static Parameter, f32)> {
        let value = |parameter: &Parameter| self.world.parameter(parameter.name);
        PARAMETERS.iter().map(move |one| (one, value(one).unwrap_or(one.start)))
    }

    /// Changes one for as long as the plugin runs that asks for it.
    pub fn set_parameter(&mut self, owner: Owner, parameter: &'static Parameter, value: f32) {
        self.parameters.retain(|(o, p, _)| *o != owner || p.name != parameter.name);
        self.parameters.push((owner, parameter, value));
        self.apply(parameter);
    }

    fn apply(&mut self, parameter: &'static Parameter) {
        let last = self.parameters.iter().rfind(|(_, p, _)| p.name == parameter.name);
        let value = last.map_or(parameter.start, |(.., value)| *value);
        self.world.set_parameter(parameter.name, value);
    }

    fn who(&self, whom: Whom) -> Option<Who> {
        match whom {
            Whom::Person(id) => self.of_person.get(&id).copied().map(Who::Person),
            Whom::Target(id) => self.of_target.get(&id).copied().map(Who::Target),
        }
    }

    fn bone_of(&self, whom: Whom, bone: Option<usize>) -> Option<String> {
        let Whom::Person(id) = whom else { return None };
        Some(self.world.person(id)?.figure.bones[bone?].name.clone())
    }

    /// The blows of the last step that have hit somebody who is still there.
    pub fn take_blows(&mut self) -> Vec<Blow> {
        let hits = self.world.take_hits();
        let of = |hit: motion::Hit| {
            let striker = self.world.person(hit.who)?;
            let who = *self.of_person.get(&hit.who)?;
            Some(Blow {
                who,
                other: self.who(hit.whom)?,
                at: hit.at,
                way: hit.way,
                speed: hit.speed,
                bone: self.bone_of(hit.whom, hit.bone),
                with: striker.figure.bones[hit.with].name.clone(),
                state: striker.graph().states[hit.state].name.clone(),
                // No two people have a blow of the same number, and Lua keeps every bit of it.
                number: u64::from(who.0) << BLOW_BITS | hit.blow & ((1 << BLOW_BITS) - 1),
            })
        };
        hits.into_iter().filter_map(of).collect()
    }

    /// Who has flown into what in the last step.
    pub fn take_bumps(&mut self, scene: &Scene) -> Vec<Bump> {
        let bumps = self.world.take_bumps();
        let of = |bump: motion::Bump| {
            let who = *self.of_person.get(&bump.who)?;
            let other = match bump.whom {
                Some(whom) => Some(self.who(whom)?),
                None => None,
            };
            let blow = bump.cause.blow.map(f64::from_bits);
            let by = bump.cause.by.and_then(|by| self.who(by));
            let surface = bump.normal.map(|normal| {
                let (at, up) = (bump.at.as_dvec3(), normal.as_dvec3());
                let hit = scene.ray(at + up * 0.1, up * -0.3);
                (normal, hit.map_or(String::new(), |hit| scene.material(hit.material).to_owned()))
            });
            Some(Bump {
                who,
                other,
                at: bump.at,
                way: bump.way,
                speed: bump.speed,
                push: other.is_some().then_some(bump.push),
                with: self.world.person(bump.who)?.figure.bones[bump.with].name.clone(),
                bone: bump.whom.and_then(|whom| self.bone_of(whom, bump.bone)),
                by: by.or_else(|| self.striker(blow?)),
                blow,
                surface,
            })
        };
        bumps.into_iter().filter_map(of).collect()
    }

    /// Whose blow has a number that [`Self::take_blows`] has given.
    fn striker(&self, blow: f64) -> Option<Who> {
        let whole = blow.fract() == 0.0 && blow >= f64::from(1 << BLOW_BITS);
        let id = BodyId(u32::try_from(blow as u64 >> BLOW_BITS).ok().filter(|_| whole)?);
        self.everybody.contains_key(&id).then_some(Who::Person(id))
    }

    /// Whom a plugin means, for [`motion::Cause`].
    pub fn whom(&self, who: Who) -> Option<Whom> {
        match who {
            Who::Person(id) => Some(Whom::Person(self.everybody.get(&id)?.id)),
            Who::Target(number) => Some(Whom::Target(self.targets.get(&number)?.1)),
        }
    }

    /// Everybody whom a ball touches on its way, the first ones first.
    pub fn touched(&self, start: DVec3, radius: f64, way: DVec3) -> Vec<Met> {
        let touched = self.world.touched(start.as_vec3(), radius as f32, way.as_vec3());
        let of = |touch: motion::Touch| {
            let bone = self.bone_of(touch.whom, touch.bone);
            Some(Met { who: self.who(touch.whom)?, at: touch.at, bone, share: touch.share })
        };
        touched.into_iter().filter_map(of).collect()
    }

    /// Everybody goes on by a step.
    pub fn step(&mut self, scene: &Scene) {
        if self.everybody.is_empty() {
            return;
        }
        if self.changes != Some(scene.changes()) {
            self.changes = Some(scene.changes());
            let world = &mut self.world;
            for (_, solid) in self.solid.extract_if(.., |id, _| !scene.has_shape(*id)) {
                solid.map(|solid| world.remove_solid(solid));
            }
            for (id, corners) in scene.shapes() {
                self.solid.entry(id).or_insert_with(|| world.add_solid(corners.as_flattened()));
            }
        }
        self.world.step();
    }

    /// The bones of somebody's body as they are at this moment.
    pub fn bones(&self, body: BodyId, out: &mut Vec<Bone>) {
        if let Some(one) = self.everybody.get(&body)
            && let Some(person) = self.world.person(one.id)
        {
            bones(one, person, out);
        }
    }

    /// Tells the bones of everybody's body, and whether he has not come there by moving.
    pub fn show(&mut self, mut body: impl FnMut(BodyId, &[Bone], bool)) {
        let mut list = vec![];
        for (id, one) in &self.everybody {
            let Some(person) = self.world.person_mut(one.id) else { continue };
            let cut = person.jumped();
            list.clear();
            bones(one, person, &mut list);
            body(*id, &list, cut);
        }
    }

    /// Reads graphs again that have been saved, and lets everybody follow them. The answers are the
    /// mistakes in them, with whose they are.
    pub fn refresh(&mut self) -> Vec<(Owner, motion::Error)> {
        let mut problems = vec![];
        for ((owner, ..), file) in &mut self.graphs {
            let old = file.graph().clone();
            match file.refresh() {
                Some(Ok(new)) => self.world.change_graph(&old, &new),
                Some(Err(error)) => problems.push((*owner, error)),
                None => {}
            }
        }
        problems
    }

    pub fn drop_owner(&mut self, owner: Owner) {
        let of = |(body, one): (&BodyId, &Someone)| (one.owner == owner).then_some(*body);
        let people: Vec<BodyId> = self.everybody.iter().filter_map(of).collect();
        people.into_iter().for_each(|body| _ = self.remove(body));
        let of = |(number, of): (&u32, &(Owner, TargetId))| (of.0 == owner).then_some(*number);
        let targets: Vec<u32> = self.targets.iter().filter_map(of).collect();
        targets.into_iter().for_each(|number| _ = self.remove_target(number));
        let own: Vec<_> = self.parameters.extract_if(.., |(o, ..)| *o == owner).collect();
        own.iter().for_each(|(_, parameter, _)| self.apply(parameter));
        self.models.retain(|(o, _), _| *o != owner);
        self.graphs.retain(|(o, ..), _| *o != owner);
    }
}

/// Bodies count turns from the pose of the model, whatever axes its file gives the bones.
fn bones(one: &Someone, person: &Person, out: &mut Vec<Bone>) {
    let (world, rest) = (person.bones(), &person.figure.stands);
    out.extend(one.bones.iter().map(|bone| Bone {
        place: world[*bone].at.into(),
        turn: (world[*bone].turn * rest[*bone].turn.conjugate()).normalize(),
        size: Vec3A::ONE,
    }));
}

/// The bones that the mesh of a figure hangs on, and where they start: those of a body that nobody has
/// read from its file.
pub fn skeleton(figure: &motion::Figure) -> Vec<(String, Vec3)> {
    let mut seen = vec![false; figure.bones.len()];
    let joints = figure.model.skins.iter().flat_map(|skin| &skin.joints);
    let held = figure.model.placements.iter().filter_map(|placement| placement.node.as_ref());
    for node in joints.chain(held) {
        seen[figure.of_node[*node]] = true;
    }
    let bones = figure.bones.iter().zip(&figure.stands).zip(seen);
    bones.filter(|(_, seen)| *seen).map(|((bone, at), _)| (bone.name.clone(), at.at)).collect()
}
