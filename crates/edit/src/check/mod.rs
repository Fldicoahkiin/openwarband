//! Looks for mistakes in a scene that somebody would only find by walking through it.
//!
//! Every finding names the object and the place, says what is wrong, and has the command that mends it
//! where there is an obvious one. Scenes of the game have things in them that look like mistakes and are
//! meant so. [`Report::since`] therefore gives what a change has brought in.

mod find;
mod plan;
mod shape;
mod ways;

pub use find::{Found, Mark, Query};
pub use plan::Plan;

use crate::{Command, Draft, ObjectId, Problem, Ran, Result, Spot, What, command::Target};
use glam::{Affine3A, Mat3, Vec2, Vec3};
use openwarband_assets::{BodyShape, Error, Library, Object, ObjectKind, Scene};
use openwarband_words::{Words, say};
use shape::{Bounds, Shape, placed};
use std::{collections::HashMap, rc::Rc};

/// Metres from the edge of a generated ground at which the player is stopped.
const MARGIN: f32 = 24.0;
/// Metres between two things that still hold each other.
const GAP: f32 = 0.1;
/// Metres that something may stick in something else. Scenes are full of things that do so by less.
const STUCK: f32 = 0.2;
/// The part of a thing that has to be in another one. Walls that cross at a corner share less.
const SHARE: f32 = 0.25;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Fault {
    /// The module does not have it, so the game shows nothing there.
    Unknown,
    /// It touches nothing that stands on the ground.
    Floating,
    /// All of it is below the ground.
    Sunken,
    /// The same thing is in the same place twice.
    Twice,
    /// It sticks in something else.
    Stuck,
    /// It lies beyond the ground, or a person starts where the player cannot go.
    Outside,
    /// Nobody who starts elsewhere can get to this point.
    Unreachable,
    /// It is what closes the way to such a point.
    Blocks,
}

impl Fault {
    pub const ALL: [Self; 8] = [
        Self::Unknown,
        Self::Floating,
        Self::Sunken,
        Self::Twice,
        Self::Stuck,
        Self::Outside,
        Self::Unreachable,
        Self::Blocks,
    ];

    /// A word for programs.
    pub fn code(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Floating => "floating",
            Self::Sunken => "sunken",
            Self::Twice => "twice",
            Self::Stuck => "stuck",
            Self::Outside => "outside",
            Self::Unreachable => "unreachable",
            Self::Blocks => "blocks",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Other {
    pub object: ObjectId,
    pub name: String,
    pub at: [f32; 3],
}

/// Something that is probably wrong.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub fault: Fault,
    pub object: ObjectId,
    pub name: String,
    pub at: [f32; 3],
    /// Another object that has to do with it.
    pub other: Option<Other>,
    pub what: Words,
    /// What to do about it.
    pub help: Words,
    /// The same as a command, if there is one that surely mends it.
    pub mend: Option<Command>,
}

impl Finding {
    /// The whole of it in one text, without the name of the object.
    pub fn words(&self) -> Words {
        let mut words = crate::sentences(&self.what, &self.help);
        crate::capital(&mut words);
        words
    }
}

/// What a scene looks like to these checks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub findings: Vec<Finding>,
    /// What could not be looked at, and why.
    pub unchecked: Vec<Words>,
}

impl Report {
    /// What is there now and was not before. The numbers of objects may be others by now, as they are in
    /// another file, so it goes by what is wrong with what and where.
    pub fn since<'a>(&'a self, before: &Self) -> Vec<&'a Finding> {
        type Place<'a> = (&'a str, [u32; 3]);
        fn key(finding: &Finding) -> (Fault, Place<'_>, Option<Place<'_>>) {
            let place = |at: [f32; 3]| at.map(f32::to_bits);
            let other = finding.other.as_ref().map(|other| (&*other.name, place(other.at)));
            (finding.fault, (&*finding.name, place(finding.at)), other)
        }
        let mut known: HashMap<_, usize> = HashMap::new();
        before.findings.iter().for_each(|finding| *known.entry(key(finding)).or_default() += 1);
        let mut new = vec![];
        for finding in &self.findings {
            match known.get_mut(&key(finding)) {
                Some(left) if *left > 0 => *left -= 1,
                _ => new.push(finding),
            }
        }
        new
    }
}

pub type Triangles = Rc<Vec<[Vec3; 3]>>;

/// What an object looks like and what of it stops people, in its own space.
#[derive(Clone, Debug, Default)]
pub struct Looks {
    pub seen: Triangles,
    pub stops: Triangles,
    /// The tables or the files do not have it.
    pub missing: bool,
}

/// Knows what the objects of a scene look like.
pub trait Source {
    fn scene(&self) -> &Scene;
    fn looks(&self, object: &Object) -> Result<Looks>;
    /// The scene itself, where it is a room.
    fn room(&self) -> Result<Looks>;
    /// In how many ways an object can look, by its first free number.
    fn variants(&self, _object: &Object) -> u32 {
        1
    }
}

/// A scene of a module.
pub struct Module<'a> {
    library: &'a Library,
    scene: &'a Scene,
}

/// An object in its place.
struct Thing {
    id: ObjectId,
    name: String,
    object: Object,
    looks: Looks,
    place: Affine3A,
    /// What is seen of it. Empty for what only works.
    shape: Shape,
}

/// Checks the drafts of one scene. It keeps what it has read of the module, so the second time is fast.
pub struct Checker<S> {
    source: S,
    looks: HashMap<(ObjectKind, String, u32), Looks>,
}

fn unreadable(error: impl std::fmt::Display) -> Problem {
    Problem::new(
        "bad_module",
        say!("the module cannot be read: {error}", "读不了这个模组：{error}"),
        say!("look at the file that is named", "看看它提到的那个文件"),
    )
}

/// Corners of a body, as far as a check needs them: round things are boxes.
fn corners(shape: &BodyShape) -> Vec<[Vec3; 3]> {
    let around = |low: Vec3, high: Vec3| {
        let corner = |i: usize| {
            let of =
                |bit: usize, axis: usize| if i >> bit & 1 == 0 { low[axis] } else { high[axis] };
            Vec3::new(of(0, 0), of(1, 1), of(2, 2))
        };
        let sides =
            [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        let halves = sides.into_iter().flat_map(|[a, b, c, d]| [[a, b, c], [a, c, d]]);
        halves.map(|t| t.map(corner)).collect()
    };
    match shape {
        BodyShape::Surface { points, triangles } => {
            triangles.iter().map(|t| t.map(|corner| points[corner as usize].into())).collect()
        }
        BodyShape::Sphere { center, radius } => {
            around(Vec3::from(*center) - *radius, Vec3::from(*center) + *radius)
        }
        BodyShape::Capsule { ends, radius } => {
            let [a, b] = ends.map(Vec3::from);
            around(a.min(b) - *radius, a.max(b) + *radius)
        }
    }
}

fn placement(object: &Object) -> Affine3A {
    let [right, front, up] = object.axes.map(Vec3::from);
    let [x, y, z] = object.scale;
    let axes = Mat3::from_cols(right * x, front * y, up * z);
    Affine3A::from_mat3_translation(axes, object.position.into())
}

/// Points all over something: its corners, and more on large triangles.
fn points(shape: &Shape) -> Vec<Vec3> {
    const MOST: usize = 4000;
    let mut points: Vec<Vec3> = vec![];
    for [a, b, c] in shape.triangles() {
        points.extend([*a, *b, *c]);
        let longest = a.distance(*b).max(b.distance(*c)).max(c.distance(*a));
        let parts = longest.min(20.0) as usize;
        for i in 1..parts {
            for j in 0..parts - i {
                let (u, v) = (i as f32 / parts as f32, j as f32 / parts as f32);
                points.push(*a + (*b - *a) * u + (*c - *a) * v);
            }
        }
    }
    let every = points.len().div_ceil(MOST).max(1);
    points.into_iter().step_by(every).collect()
}

impl<'a> Module<'a> {
    pub fn new(library: &'a Library, scene: &str) -> Result<Self> {
        Ok(Self { library, scene: library.scene(scene).map_err(unreadable)? })
    }

    /// Triangles of a mesh, or nothing if the module does not have it.
    fn mesh(&self, name: &str) -> Result<Option<Triangles>> {
        let parts = match self.library.meshes(name) {
            Ok(parts) => parts,
            Err(Error::Missing { .. }) => return Ok(None),
            Err(error) => return Err(unreadable(error)),
        };
        let mut triangles = vec![];
        for part in parts {
            let geometry = part.archive.geometry(part.mesh, None).map_err(unreadable)?;
            let corner = |i: &u32| Vec3::from(geometry.vertices[*i as usize].position);
            triangles.extend(
                geometry
                    .indices
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|t| [0, 1, 2].map(|i| corner(&t[i]))),
            );
        }
        Ok(Some(triangles.into()))
    }

    fn body(&self, name: &str) -> Result<Option<Triangles>> {
        match self.library.body(name) {
            Ok(shapes) => Ok(Some(Rc::new(shapes.iter().flat_map(corners).collect()))),
            Err(Error::Missing { .. }) => Ok(None),
            Err(error) => Err(unreadable(error)),
        }
    }
}

impl Source for Module<'_> {
    fn scene(&self) -> &Scene {
        self.scene
    }

    fn room(&self) -> Result<Looks> {
        let seen = self.scene.mesh.as_ref().map(|name| self.mesh(name)).transpose()?;
        let stops = self.scene.body.as_ref().map(|name| self.body(name)).transpose()?;
        let or_none =
            |triangles: Option<Option<Triangles>>| triangles.flatten().unwrap_or_default();
        Ok(Looks { seen: or_none(seen), stops: or_none(stops), missing: false })
    }

    fn variants(&self, object: &Object) -> u32 {
        match object.kind {
            ObjectKind::Plant => {
                self.library.plant(&object.name).map_or(1, |plant| plant.meshes.len() as u32)
            }
            _ => 1,
        }
    }

    fn looks(&self, object: &Object) -> Result<Looks> {
        let missing = Looks { missing: true, ..Looks::default() };
        let (seen, stops) = match object.kind {
            ObjectKind::Prop => match self.library.prop(&object.name) {
                Ok(prop) => {
                    let mesh = prop.mesh.as_ref().filter(|_| !prop.invisible());
                    (mesh.cloned(), prop.body.clone().filter(|_| !prop.only_for_soldiers()))
                }
                Err(_) => return Ok(missing),
            },
            ObjectKind::Item => match self.library.item(&object.name) {
                Ok(item) => (Some(item.mesh.clone()), None),
                Err(_) => return Ok(missing),
            },
            ObjectKind::Plant => match self.library.plant(&object.name) {
                Ok(plant) => {
                    let at = |count: usize| (object.entry as usize).min(count.saturating_sub(1));
                    let mesh = plant.meshes.get(at(plant.meshes.len())).cloned();
                    (mesh, plant.bodies.get(at(plant.bodies.len())).cloned().flatten())
                }
                Err(_) => return Ok(missing),
            },
            ObjectKind::Entry | ObjectKind::Passage | ObjectKind::Unused => (None, None),
        };
        let mut looks = Looks::default();
        if let Some(name) = &seen {
            match self.mesh(name)? {
                Some(mesh) => looks.seen = mesh,
                None => looks.missing = true,
            }
        }
        if let Some(name) = &stops {
            looks.stops = self.body(name)?.unwrap_or_default();
        }
        Ok(looks)
    }
}

impl<S: Source> Checker<S> {
    pub fn new(source: S) -> Self {
        Self { source, looks: HashMap::new() }
    }

    fn looks(&mut self, object: &Object) -> Result<Looks> {
        let key = (object.kind, object.name.to_ascii_lowercase(), object.entry);
        if let Some(looks) = self.looks.get(&key) {
            return Ok(looks.clone());
        }
        let looks = self.source.looks(object)?;
        self.looks.insert(key, looks.clone());
        Ok(looks)
    }

    /// Everything in a scene, in its place.
    fn things(&mut self, draft: &Draft) -> Result<Vec<Thing>> {
        let mut things = vec![];
        for (id, object) in draft.objects() {
            let looks = self.looks(object)?;
            let place = placement(object);
            let shape = Shape::new(placed(&looks.seen, place));
            let name = draft.names().what(object).to_string();
            things.push(Thing { id, name, object: object.clone(), looks, place, shape });
        }
        Ok(things)
    }

    /// Where the player can go at most, as the lowest and the highest place.
    fn limits(&self, draft: &Draft) -> [Vec2; 2] {
        let scene = self.source.scene();
        match draft.heights().filter(|_| scene.mesh.is_none()) {
            Some(heights) => [Vec2::splat(MARGIN), heights.size() - MARGIN],
            None => scene.limits.map(Vec2::from),
        }
    }

    /// Does what a script says, also its lines that stand for many commands.
    pub fn run(&mut self, draft: &mut Draft, script: &str) -> Result<Ran> {
        draft.run_script_with(script, |draft, line| self.plan(draft, line))
    }

    /// Looks at everything in a scene as it is now.
    pub fn check(&mut self, draft: &Draft) -> Result<Report> {
        let (things, limits) = (self.things(draft)?, self.limits(draft));
        let room = self.source.room()?;
        let mut check = Check {
            scene: self.source.scene(),
            draft,
            limits,
            things,
            room: Shape::new(room.seen.to_vec()),
            report: Report::default(),
        };
        check.unknown();
        check.outside();
        check.sunken();
        let near = check.neighbours();
        check.floating(&near);
        check.stuck(&near);
        check.ways(&room.stops);
        let mut report = check.report;
        report.findings.sort_by_key(|finding| {
            (finding.object, finding.fault, finding.other.as_ref().map(|other| other.object))
        });
        Ok(report)
    }
}

/// One look at one scene.
struct Check<'a> {
    scene: &'a Scene,
    draft: &'a Draft,
    limits: [Vec2; 2],
    things: Vec<Thing>,
    /// The scene itself, where it is a room.
    room: Shape,
    report: Report,
}

/// Three digits, which are a millimetre.
fn round(value: f32) -> f32 {
    (value * 1000.0).round() / 1000.0
}

impl Check<'_> {
    fn find(
        &mut self,
        fault: Fault,
        thing: usize,
        what: Words,
        help: Words,
        mend: Option<Command>,
    ) {
        let Thing { id, name, object, .. } = &self.things[thing];
        self.report.findings.push(Finding {
            fault,
            object: *id,
            name: name.clone(),
            at: object.position,
            other: None,
            what,
            help,
            mend,
        });
    }

    /// Says which other thing the last finding has to do with.
    fn with(&mut self, thing: usize) {
        let Thing { id, name, object, .. } = &self.things[thing];
        let other = Other { object: *id, name: name.clone(), at: object.position };
        self.report.findings.last_mut().expect("just found").other = Some(other);
    }

    fn target(&self, thing: usize) -> Target {
        let Thing { id, name, .. } = &self.things[thing];
        Target { id: *id, name: Some(name.clone()) }
    }

    fn lift(&self, thing: usize, by: f32) -> Option<Command> {
        // A little deeper than needed, so that rounding leaves no gap.
        let by = round(by - 0.01);
        Some(Command::MoveBy { object: self.target(thing), by: [0.0, 0.0, by] })
    }

    /// Metres above the ground, or nothing beside it.
    fn above(&self, point: Vec3) -> Option<f32> {
        let heights = self.draft.heights()?;
        heights.has(point.truncate()).then(|| point.z - heights.at(point.truncate()))
    }

    fn unknown(&mut self) {
        for i in 0..self.things.len() {
            let Thing { name, object, looks, .. } = &self.things[i];
            if !looks.missing {
                continue;
            }
            let what = say!(
                "the module has no {name}, so the game shows nothing here",
                "模组里没有 {name}，游戏在这里什么也不显示"
            );
            let near = self.draft.names().resolve(&What::Named(None, object.name.clone()));
            let help = match near {
                Err(problem) => problem.help().clone(),
                // It is in the tables, and the mesh is not in the files.
                Ok(_) => say!(
                    "load the file that has its mesh, or delete it",
                    "加载含有它网格的文件，或者删掉它"
                ),
            };
            self.find(Fault::Unknown, i, what, help, None);
        }
    }

    fn outside(&mut self) {
        let ground = self.draft.heights().map(|heights| [Vec2::ZERO, heights.size()]);
        let limits = self.limits;
        for i in 0..self.things.len() {
            let place = Vec3::from(self.things[i].object.position);
            let within = |[low, high]: [Vec2; 2]| {
                place.truncate().cmpge(low).all() && place.truncate().cmple(high).all()
            };
            let nearest = |[low, high]: [Vec2; 2]| place.truncate().clamp(low + 1.0, high - 1.0);
            let entry = self.things[i].object.kind == ObjectKind::Entry;
            let back = |area: [Vec2; 2]| {
                let to = nearest(area);
                Spot { x: round(to.x), y: round(to.y), z: crate::Height::Ground(0.0) }
            };
            if let Some(ground) = ground.filter(|ground| !within(*ground)) {
                let what = say!("it lies beyond the ground", "它在地面范围之外");
                let help = say!("bring it back, or delete it", "移回来，或者删掉");
                let to = back(if entry { limits } else { ground });
                let mend = Command::Move { object: self.target(i), to };
                self.find(Fault::Outside, i, what, help, Some(mend));
            } else if entry && limits[0] != limits[1] && !within(limits) {
                let [low, high] = limits;
                let what = say!(
                    "people start here where the player cannot go: the way ends at {low} and {high}",
                    "有人从这里开始，玩家却走不到：能走的范围是 {low} 到 {high}"
                );
                let help = say!("move it inside of that", "移到这个范围里");
                // Without ground there is no height that it could be put at.
                let mend =
                    ground.map(|_| Command::Move { object: self.target(i), to: back(limits) });
                self.find(Fault::Outside, i, what, help, mend);
            }
        }
    }

    fn sunken(&mut self) {
        if self.draft.heights().is_none() {
            if !self.scene.indoors() {
                self.report.unchecked.push(say!(
                    "nobody knows how high the ground is, so nothing was compared with it",
                    "不知道地面有多高，所以没有和地面比较"
                ));
            }
            return;
        }
        for i in 0..self.things.len() {
            let above = |point: Vec3| self.above(point);
            let heights = points(&self.things[i].shape).into_iter().filter_map(above);
            let (low, high) = heights.fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), v| {
                (low.min(v), high.max(v))
            });
            if high > 0.02 || low > -STUCK {
                continue;
            }
            let deep = round(-high);
            let what = say!(
                "all of it is under the ground, the highest point by {deep} m",
                "它整个埋在地下，最高的一点也在地面下 {deep} 米"
            );
            let up = round(-low);
            let help = say!("lift it by {up} m, or delete it", "抬高 {up} 米，或者删掉");
            let mend = self.lift(i, -low);
            self.find(Fault::Sunken, i, what, help, mend);
        }
    }

    /// Pairs of things whose boxes come close to each other.
    fn neighbours(&self) -> Vec<(usize, usize)> {
        let boxes = self.things.iter().enumerate();
        let mut boxes: Vec<(usize, Bounds)> =
            boxes.filter_map(|(i, thing)| Some((i, thing.shape.bounds()?))).collect();
        boxes.sort_by(|a, b| a.1.low.x.total_cmp(&b.1.low.x));
        let mut pairs = vec![];
        for (at, (i, one)) in boxes.iter().enumerate() {
            let rest =
                boxes[at + 1..].iter().take_while(|(_, other)| other.low.x <= one.high.x + GAP);
            let near = rest.filter(|(_, other)| one.near(other, GAP));
            pairs.extend(near.map(|(j, _)| (*i.min(j), *i.max(j))));
        }
        pairs
    }

    fn floating(&mut self, near: &[(usize, usize)]) {
        let outdoors = self.draft.heights();
        if self.room.is_empty() && outdoors.is_none() {
            return;
        }
        // Things that hold each other, each group named by one of them.
        let mut group: Vec<usize> = (0..self.things.len()).collect();
        fn top(group: &mut [usize], mut i: usize) -> usize {
            while group[i] != i {
                group[i] = group[group[i]];
                i = group[i];
            }
            i
        }
        for &(i, j) in near {
            let (a, b) = (top(&mut group, i), top(&mut group, j));
            if a != b && self.things[i].shape.touches(&self.things[j].shape, GAP) {
                group[a.max(b)] = a.min(b);
            }
        }
        let water = self.scene.water;
        let held = |thing: &Thing| {
            let Some(bounds) = thing.shape.bounds() else { return true };
            let swims = bounds.low.z <= water + GAP && bounds.high.z >= water;
            let stands = || {
                points(&thing.shape).iter().any(|&point| match self.above(point) {
                    Some(above) => above <= GAP,
                    // Beside the ground there is another mistake to tell.
                    None => outdoors.is_some() && self.room.is_empty(),
                })
            };
            swims || stands() || thing.shape.touches(&self.room, GAP)
        };
        let mut holds = vec![false; self.things.len()];
        for (i, thing) in self.things.iter().enumerate() {
            let group = top(&mut group, i);
            holds[group] = holds[group] || held(thing);
        }
        let groups: Vec<usize> = (0..group.len()).map(|i| top(&mut group, i)).collect();
        for i in (0..self.things.len()).filter(|&i| !holds[groups[i]]) {
            let deep = self.drop(i, &groups);
            let others: Vec<String> = (0..self.things.len())
                .filter(|&j| j != i && groups[j] == groups[i])
                .map(|j| self.things[j].id.to_string())
                .collect();
            let what = match deep {
                Some(deep) => {
                    let deep = round(deep);
                    say!(
                        "it hangs {deep} m above what is below it",
                        "它悬空，离下面的东西 {deep} 米"
                    )
                }
                None => {
                    say!("it hangs in the air, with nothing below it", "它悬空，下面什么也没有")
                }
            };
            let what = match others.len() {
                0 => what,
                1..=5 => {
                    let others = others.join(" ");
                    say!(
                        "{what}, together with {others}",
                        "{what}，和 {others} 连在一起",
                        what = what
                    )
                }
                count => say!(
                    "{what}, together with {count} others",
                    "{what}，和另外 {count} 个物件连在一起",
                    what = what
                ),
            };
            let help = say!("let it down, or hang it onto something", "放下来，或者挂到别的东西上");
            let mend = deep.and_then(|deep| self.lift(i, -deep));
            self.find(Fault::Floating, i, what, help, mend);
        }
    }

    /// How far something can fall until it touches the ground or something that is not of its group.
    fn drop(&self, thing: usize, groups: &[usize]) -> Option<f32> {
        const MOST: f32 = 200.0;
        let shape = &self.things[thing].shape;
        let bounds = shape.bounds()?;
        let below = Bounds { low: bounds.low - Vec3::Z * MOST, high: bounds.high };
        let others: Vec<&Shape> = self
            .things
            .iter()
            .enumerate()
            .filter(|(i, _)| groups[*i] != groups[thing])
            .map(|(_, other)| &other.shape)
            .chain([&self.room])
            .filter(|other| other.bounds().is_some_and(|b| b.near(&below, 0.0)))
            .collect();
        let points = points(shape);
        let every = points.len().div_ceil(400).max(1);
        let falls = points.into_iter().step_by(every).filter_map(|point| {
            let others = others.iter().filter_map(|other| other.ray(point, Vec3::NEG_Z, MOST));
            others.chain(self.above(point).filter(|above| *above >= 0.0)).reduce(f32::min)
        });
        falls.reduce(f32::min)
    }

    fn stuck(&mut self, near: &[(usize, usize)]) {
        for &(i, j) in near {
            let (one, other) = (&self.things[i], &self.things[j]);
            let volume = |thing: &Thing| {
                thing
                    .shape
                    .bounds()
                    .map_or(0.0, |b| b.size().max(Vec3::splat(0.01)).element_product())
            };
            if one.name == other.name && self.same_place(i, j) {
                let before = one.id;
                let what = say!(
                    "{before} is the same thing in the same place",
                    "{before} 是同一样东西，在同一个位置"
                );
                let help = say!("delete one of them", "删掉其中一个");
                let mend = Command::Delete { object: self.target(j) };
                self.find(Fault::Twice, j, what, help, Some(mend));
                self.with(i);
                continue;
            }
            // Bushes and trees grow into each other, and into fences.
            if [one, other].iter().any(|thing| thing.object.kind == ObjectKind::Plant) {
                continue;
            }
            // The smaller one is the one to move.
            let (small, large) = if volume(one) <= volume(other) { (i, j) } else { (j, i) };
            if self.shared(small, large) < SHARE {
                continue;
            }
            let Some((deep, way)) = self.depth(small, large) else { continue };
            let (id, name) = (self.things[large].id, self.things[large].name.clone());
            let deep = round(deep);
            let what = say!(
                "it sticks {deep} m deep in {id} {name}",
                "它插进 {id} {name} 里，深 {deep} 米"
            );
            let by = way.map(round);
            let help = say!(
                "move it by {way}",
                "移开 {way}",
                way = Words::same(format!("{} {} {}", by[0], by[1], by[2]))
            );
            let mend = Command::MoveBy { object: self.target(small), by };
            self.find(Fault::Stuck, small, what, help, Some(mend));
            self.with(large);
        }
    }

    /// The part of the box around one thing that lies in the box around another one.
    fn shared(&self, small: usize, large: usize) -> f32 {
        let [one, other] = [small, large].map(|i| self.things[i].shape.bounds());
        let (Some(one), Some(other)) = (one, other) else { return 0.0 };
        let both = one.high.min(other.high) - one.low.max(other.low);
        let shares = both.max(Vec3::ZERO) / one.size().max(Vec3::splat(0.01));
        // Flat things have no volume.
        shares.min(Vec3::ONE).element_product()
    }

    fn same_place(&self, i: usize, j: usize) -> bool {
        let numbers = |i: usize| {
            let Object { axes, position, scale, .. } = &self.things[i].object;
            axes.as_flattened().iter().chain(position).chain(scale).copied().collect::<Vec<f32>>()
        };
        numbers(i).iter().zip(numbers(j)).all(|(a, b)| (a - b).abs() < 0.02)
    }

    /// How far something has to be moved so that it does not cut another thing any more, and where to.
    /// Nothing if it is not deep in it.
    fn depth(&self, small: usize, large: usize) -> Option<(f32, [f32; 3])> {
        let (one, other) = (&self.things[small].shape, &self.things[large].shape);
        let inside = |by: Vec3| {
            other.cuts(one, by) || {
                let bounds = one.bounds().map(|b| b.moved(by));
                bounds.is_some_and(|b| other.has_inside(b.middle()))
            }
        };
        if !inside(Vec3::ZERO) {
            return None;
        }
        let ways = [Vec3::Z, Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::NEG_Z];
        // As deep as this is no accident of how it was made.
        if ways.iter().any(|way| !inside(*way * (STUCK - 0.01))) {
            return None;
        }
        let mut deep = STUCK * 1.5;
        while deep < 50.0 {
            if let Some(way) = ways.iter().find(|way| !inside(**way * deep)) {
                let (mut stuck, mut free) = (deep / 1.5, deep);
                while free - stuck > 0.02 {
                    let middle = (stuck + free) * 0.5;
                    if inside(*way * middle) { stuck = middle } else { free = middle }
                }
                return Some((free, (*way * free).into()));
            }
            deep *= 1.5;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{shape::tests::cube, *};
    use crate::{Names, Site};
    use openwarband_stage::ground::Heights;

    /// A meadow of 200 by 200 metres at a height of 5.
    struct Meadow(Scene);

    const LEVEL: f32 = 5.0;

    impl Source for Meadow {
        fn scene(&self) -> &Scene {
            &self.0
        }

        fn room(&self) -> Result<Looks> {
            Ok(Looks::default())
        }

        fn looks(&self, object: &Object) -> Result<Looks> {
            let cube = |low, high| Rc::new(cube(low, high));
            let (seen, stops) = match object.name.as_str() {
                "spr_crate" => (cube([-0.5, -0.5, 0.0], [0.5, 0.5, 1.0]), true),
                "spr_wall" => (cube([-5.0, -0.2, 0.0], [5.0, 0.2, 3.0]), true),
                "spr_carpet" => (cube([-1.0, -1.0, 0.0], [1.0, 1.0, 0.01]), false),
                // Two metres long, one deep, and its origin at one end.
                "spr_bench" => (cube([0.0, 0.0, 0.0], [2.0, 1.0, 0.5]), true),
                "" => return Ok(Looks::default()),
                _ => return Ok(Looks { missing: true, ..Looks::default() }),
            };
            let stops = if stops { seen.clone() } else { Triangles::default() };
            Ok(Looks { seen, stops, missing: false })
        }
    }

    fn meadow() -> Meadow {
        Meadow(Scene {
            name: "scn_meadow".into(),
            flags: 0x100,
            mesh: None,
            body: None,
            limits: [[0.0; 2]; 2],
            terrain: String::new(),
            water: -100.0,
            surroundings: None,
        })
    }

    fn site() -> Site {
        let props = ["spr_crate", "spr_wall", "spr_carpet", "spr_bench"].map(Into::into).into();
        Site {
            names: Names { props, ..Names::default() },
            grid: None,
            heights: Some(Heights::flat(2.0, 101, 101, LEVEL)),
        }
    }

    fn draft() -> Draft {
        let corners = 101u32;
        let words = [0xffff_fd33, 4, 0, 0, 0xff4a_d1a6, 12, 0, corners, corners];
        let bytes: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
        Draft::open(&bytes, site()).unwrap()
    }

    /// Words for all that is found after a script.
    fn found(script: &str) -> (Draft, Report) {
        let mut draft = draft();
        draft.run_script(script).unwrap();
        let report = Checker::new(meadow()).check(&draft).unwrap();
        (draft, report)
    }

    fn told(report: &Report) -> Vec<String> {
        let finding = |f: &Finding| format!("{} {} {}", f.fault.code(), f.object, f.name);
        report.findings.iter().map(finding).collect()
    }

    /// Does what the findings say until there are none left.
    fn mended(draft: &mut Draft) -> Report {
        let mut checker = Checker::new(meadow());
        for _ in 0..5 {
            let report = checker.check(draft).unwrap();
            let mends: Vec<Command> =
                report.findings.iter().filter_map(|f| f.mend.clone()).collect();
            if mends.is_empty() {
                return report;
            }
            draft.run("mend", &mends[..1]).unwrap();
        }
        checker.check(draft).unwrap()
    }

    #[test]
    fn a_good_scene_has_nothing_to_tell() {
        let (_, report) = found(
            "place spr_crate at 50 50 ground\nplace spr_crate at 50 50 6 turned 20\nplace spr_crate at 80 50 ground-0.15
place spr_carpet at 60 60 ground\nplace spr_wall at 90 90 ground-0.1\nplace entry:0 at 40 40 5.6\nplace entry:1 at 120 120 ground",
        );
        assert_eq!(told(&report), [""; 0]);
        assert_eq!(report.unchecked, []);
    }

    #[test]
    fn what_hangs_in_the_air_is_let_down() {
        let (mut draft, report) = found(
            "place spr_crate at 50 50 ground+1.5\nplace spr_crate at 50.2 50 ground+2.5\nplace spr_crate at 90 50 ground",
        );
        assert_eq!(told(&report), ["floating #0 spr_crate", "floating #1 spr_crate"]);
        assert!(report.findings[0].what.en.contains("it hangs 1.5 m above"), "{report:?}");
        assert!(report.findings[0].what.zh.contains("和 #1 连在一起"), "{report:?}");
        assert_eq!(told(&mended(&mut draft)), [""; 0]);
    }

    #[test]
    fn what_is_buried_is_lifted_out() {
        let (mut draft, report) = found("place spr_crate at 50 50 ground-3");
        assert_eq!(told(&report), ["sunken #0 spr_crate"]);
        assert!(report.findings[0].what.en.contains("by 2 m"), "{report:?}");
        assert_eq!(told(&mended(&mut draft)), [""; 0]);
    }

    #[test]
    fn the_same_thing_twice_and_one_in_another_are_told_apart() {
        let (mut draft, report) = found(
            "place spr_crate at 50 50 ground\nplace spr_crate at 50 50 ground\nplace spr_wall at 80 80 ground\nplace spr_crate at 80 80 ground turned 30",
        );
        assert_eq!(told(&report), ["twice #1 spr_crate", "stuck #3 spr_crate"]);
        assert_eq!(report.findings[1].other.as_ref().unwrap().object, ObjectId(2));
        assert_eq!(told(&mended(&mut draft)), [""; 0]);
    }

    #[test]
    fn somebody_who_starts_between_walls_is_found_with_the_wall_that_closes_them_in() {
        let around = "place entry:0 at 40 40 ground\nplace entry:7 at 100 100 ground
place spr_wall at 100 103 ground\nplace spr_wall at 100 97 ground\nplace spr_wall at 95.5 100 ground turned 90 scaled 1.2 1 1\n";
        assert_eq!(told(&found(around).1), [""; 0]);
        let (_, report) =
            found(&format!("{around}place spr_wall at 104.5 100 ground turned 90 scaled 1.2 1 1"));
        let ways: Vec<String> =
            told(&report).into_iter().filter(|t| !t.starts_with("stuck")).collect();
        assert!(ways.contains(&"unreachable #1 entry:7".to_owned()), "{ways:?}");
        assert!(ways.iter().any(|t| t.starts_with("blocks")), "{ways:?}");
    }

    #[test]
    fn what_lies_beyond_the_ground_comes_back() {
        let (mut draft, report) =
            found("place spr_crate at 250 50 5\nplace entry:3 at 10 100 ground");
        assert_eq!(told(&report), ["outside #0 spr_crate", "outside #1 entry:3"]);
        assert_eq!(told(&mended(&mut draft)), [""; 0]);
    }

    #[test]
    fn a_ray_finds_what_it_meets_first() {
        let (draft, _) = found(
            "raise at 100 100 radius 20 soft 1 by 4\nplace spr_crate at 100 60 ground\nplace entry:3 at 104 60 ground\nplace spr_crate at 100 150 ground",
        );
        let mut checker = Checker::new(meadow());
        let mut pick = |eye: [f32; 3], to: [f32; 3]| {
            // Heights are those above the meadow.
            let [eye, to] = [eye, to].map(|at| Vec3::from(at) + Vec3::Z * LEVEL);
            let (eye, way) = (eye.into(), (to - eye).normalize().into());
            let hit = checker.pick(&draft, eye, way).unwrap().map(|(id, _)| id);
            (hit, checker.surface(&draft, eye, way).unwrap())
        };
        let (hit, ground) = pick([100.0, 50.0, 6.0], [100.0, 60.0, 0.5]);
        assert_eq!(hit, Some(ObjectId(0)));
        assert!((ground.unwrap()[2] - LEVEL).abs() < 0.01, "{ground:?}");
        // An entry point cannot be seen and still be taken.
        assert_eq!(pick([104.0, 50.0, 6.0], [104.0, 60.0, 0.5]).0, Some(ObjectId(1)));
        // The hill hides what lies behind it.
        let (hit, ground) = pick([100.0, 70.0, 1.0], [100.0, 150.0, 0.5]);
        assert!(hit.is_none() && ground.unwrap()[1] < 100.0, "{ground:?}");
        assert_eq!(pick([100.0, 50.0, 6.0], [100.0, 60.0, 20.0]), (None, None));
    }

    #[test]
    fn a_name_that_the_module_does_not_have_is_found() {
        let (_, report) = found("place prop:spr_gone at 50 50 ground");
        assert_eq!(told(&report), ["unknown #0 prop:spr_gone"]);
    }

    #[test]
    fn only_what_a_change_has_brought_in_can_be_asked_for() {
        let mut draft = draft();
        let mut checker = Checker::new(meadow());
        draft.run_script("place spr_crate at 50 50 ground+2").unwrap();
        let before = checker.check(&draft).unwrap();
        draft.run_script("place spr_crate at 70 50 ground-3").unwrap();
        let after = checker.check(&draft).unwrap();
        let new: Vec<ObjectId> =
            after.since(&before).iter().map(|finding| finding.object).collect();
        assert_eq!((after.findings.len(), new), (2, vec![ObjectId(1)]));
        // In a file that has less in it, the same things have other numbers.
        draft
            .run_script("place spr_crate at 20 20 ground\nplace spr_crate at 40 50 ground+3")
            .unwrap();
        draft.run_script("delete #0\ndelete #2").unwrap();
        let again = Draft::open(&draft.bytes().unwrap(), site()).unwrap();
        let last = checker.check(&again).unwrap();
        let new: Vec<[f32; 3]> = last.since(&after).iter().map(|finding| finding.at).collect();
        assert_eq!((last.findings.len(), new), (2, vec![[40.0, 50.0, LEVEL + 3.0]]));
    }

    #[test]
    fn without_heights_it_says_what_it_has_not_looked_at() {
        let bytes = draft().bytes().unwrap();
        let draft = Draft::open(&bytes, Site::default()).unwrap();
        assert_eq!(Checker::new(meadow()).check(&draft).unwrap().unchecked.len(), 2);
    }

    /// Everything of a name in a scene after a script, as its place, its front and its size.
    fn put(script: &str) -> (Vec<(Vec2, Vec2, f32)>, Ran, Draft) {
        let mut draft = draft();
        let ran = Checker::new(meadow()).run(&mut draft, script).unwrap();
        let things = draft.objects().filter_map(|(_, object)| {
            let place = placement(object);
            let looks = Meadow::looks(&meadow(), object).unwrap();
            let middle = Shape::new(placed(&looks.seen, place)).bounds()?.middle();
            Some((middle.truncate(), Vec3::from(object.axes[1]).truncate(), object.scale[0]))
        });
        (things.collect(), ran, draft)
    }

    fn near(a: Vec2, b: Vec2) -> bool {
        a.distance(b) < 0.02
    }

    #[test]
    fn a_ring_looks_at_its_middle_and_leaves_a_way_open() {
        let (things, ran, draft) = put("ring spr_bench at 100 100 radius 10 count 8");
        assert_eq!((things.len(), ran.left_out.len()), (8, 0));
        let middle = Vec2::splat(100.0);
        for (place, front, _) in &things {
            assert!((place.distance(middle) - 10.0).abs() < 0.02, "{place}");
            assert!(front.dot((middle - place).normalize()) > 0.999, "{place} {front}");
        }
        assert!(Checker::new(meadow()).check(&draft).unwrap().findings.is_empty());
        // Towards the north, four metres wide: the bench that stood there is gone, and no other.
        let (open, ..) = put("ring spr_bench at 100 100 radius 10 count 8 open 100 180 4");
        assert_eq!(open.len(), 7);
        assert!(open.iter().all(|(place, ..)| place.y < 109.0), "{open:?}");
        let (out, ..) = put("ring spr_bench at 100 100 radius 10 count 4 facing out turned 90");
        // Out of the ring and then a quarter to the left.
        let (place, front, _) = out[0];
        assert!(near(place, Vec2::new(110.0, 100.0)) && front.distance(Vec2::Y) < 0.01, "{front}");
    }

    #[test]
    fn a_fence_follows_a_road_and_its_parts_meet() {
        let (things, ran, draft) = put("row spr_wall along 40 40 70 40 70 60 beside 4 beside -4");
        // Fifty metres of walls that are ten long, on both sides.
        assert_eq!((things.len(), ran.left_out.len()), (10, 0), "{ran:?}");
        assert!(
            near(things[0].0, Vec2::new(45.0, 44.0)) && near(things[5].0, Vec2::new(45.0, 36.0))
        );
        // Its long side goes along the road, first to the east and then to the north.
        assert!(things[0].1.x.abs() < 0.01 && things[4].1.y.abs() < 0.01, "{things:?}");
        assert!(draft.script().iter().all(|line| !matches!(line, crate::Line::Arrange(_))));
        let (gate, ..) = put("row spr_wall along 40 40 90 40 open 65 40 6");
        let left: Vec<f32> = gate.iter().map(|(place, ..)| place.x).collect();
        assert_eq!(left, [45.0, 55.0, 75.0, 85.0].map(|x: f32| x));
    }

    #[test]
    fn an_area_is_filled_by_chance_and_the_same_way_each_time() {
        let line = "fill spr_crate at 100 100 radius 20 every 4 vary scale 0.5 2 vary turn 180";
        let (things, ..) = put(line);
        assert!((40..=90).contains(&things.len()), "{}", things.len());
        for (i, (place, ..)) in things.iter().enumerate() {
            assert!(place.distance(Vec2::splat(100.0)) < 20.1);
            assert!(things[..i].iter().all(|(other, ..)| other.distance(*place) > 3.97));
        }
        assert!(things.iter().any(|t| t.2 < 0.8) && things.iter().any(|t| t.2 > 1.7));
        assert_eq!(put(line).0, things);
        assert_ne!(put(&format!("{line} seed 2")).0, things);
        let (inside, ..) = put("fill spr_crate inside 50 50 90 50 90 90 count 12");
        assert_eq!(inside.len(), 12);
        assert!(inside.iter().all(|(place, ..)| place.x > place.y - 0.1), "{inside:?}");
    }

    #[test]
    fn what_stands_there_already_stays_and_is_named() {
        let (things, ran, draft) = put(
            "place spr_wall at 110 100 ground\nplace entry:4 at 90 100 ground\nring spr_crate at 100 100 radius 10 count 4",
        );
        assert_eq!((draft.objects().count(), things.len()), (4, 3));
        let why: Vec<&str> = ran.left_out.iter().map(|left| left.why.en.as_str()).collect();
        assert_eq!(why, ["#0 spr_wall is there", "#1 entry:4 is there"]);
        assert_eq!(ran.left_out[0].line, 3);
        let (all, ..) = put(
            "place spr_wall at 110 100 ground\nring spr_crate at 100 100 radius 10 count 4 crowded",
        );
        assert_eq!(all.len(), 5);
        // Nobody gets to the edge of a ground, so nothing is put there.
        let (_, ran, _) = put("ring spr_crate at 30 100 radius 10 count 4");
        assert_eq!(ran.left_out.len(), 1);
    }

    #[test]
    fn something_stands_with_its_back_to_the_wall() {
        for (from, wanted) in [("100 95", 99.8 - 0.52), ("100 105", 100.2 + 0.52)] {
            let (things, _, draft) = put(&format!(
                "place spr_wall at 100 100 ground\nplace spr_bench against #0 spr_wall from {from}\nplace spr_crate at 40 40 ground"
            ));
            let (place, front, _) = things[1];
            assert!(near(place, Vec2::new(100.0, wanted)), "{place}");
            // It looks at whoever comes from there.
            assert!((front.y < 0.0) == (wanted < 100.0) && front.x.abs() < 0.01, "{front}");
            assert_eq!(told(&Checker::new(meadow()).check(&draft).unwrap()), [""; 0]);
        }
        let mut draft = draft();
        let line = "place spr_bench against any from 100 100";
        let problem = Checker::new(meadow()).run(&mut draft, line).unwrap_err();
        assert!(problem.to_string().contains("no wall is seen"), "{problem}");
        assert_eq!(draft.objects().count(), 0);
    }

    #[test]
    fn on_a_slope_nothing_hangs_and_what_leans_lies_flat() {
        let mut checker = Checker::new(meadow());
        let mut placed = |height: f32, line: &str| {
            let mut draft = draft();
            let slope = format!("raise at 100 100 radius 30 soft 1 by {height}");
            let script = format!("{slope}\nring spr_bench at 100 100 radius 15 count 9 {line}");
            let ran = checker.run(&mut draft, &script).unwrap();
            assert_eq!(told(&checker.check(&draft).unwrap()), [""; 0], "{line}");
            let up = draft.objects().map(|(_, object)| object.axes[2][2]).fold(1.0, f32::min);
            (draft.objects().count(), up, ran.left_out)
        };
        let (count, up, _) = placed(3.0, "");
        assert_eq!((count, up), (9, 1.0));
        let (count, up, _) = placed(10.0, "tilted");
        assert!(count == 9 && up < 0.97, "{up}");
        // Upright on ground so steep, one side of them would be buried.
        let (count, _, left) = placed(10.0, "");
        assert!(count == 0 && left[0].why.en.contains("write tilted"), "{left:?}");
    }

    #[test]
    fn things_are_found_by_name_size_and_place() {
        let mut draft = draft();
        let script = "place spr_crate at 50 50 ground\nplace spr_crate at 60 50 ground scaled 3\nplace spr_wall at 55 52 ground\nplace entry:7 at 52 50 ground";
        draft.run_script(script).unwrap();
        let mut checker = Checker::new(meadow());
        let mut found = |query: &Query| -> Vec<String> {
            let found = checker.objects(&draft, query).unwrap();
            found.iter().map(|f| format!("{} {}", f.id.unwrap(), f.name)).collect()
        };
        let all = Query::default();
        assert_eq!(
            found(&Query { name: "CRATE".into(), ..all.clone() }),
            ["#0 spr_crate", "#1 spr_crate"]
        );
        assert_eq!(found(&Query { name: "spr all".into(), ..all.clone() }), ["#2 spr_wall"]);
        assert_eq!(found(&Query { size: [2.0, 5.0], ..all.clone() }), ["#1 spr_crate"]);
        // The nearest first.
        let near = Query { near: Some(([51.0, 50.0], 5.0)), ..all.clone() };
        assert_eq!(found(&near), ["#0 spr_crate", "#3 entry:7", "#2 spr_wall"]);
        assert_eq!(found(&Query { kind: Some(ObjectKind::Entry), ..all.clone() }), ["#3 entry:7"]);
        // What the module has, whether the scene has it or not.
        let known = checker.known(draft.names(), &Query { size: [1.5, 3.0], ..all }).unwrap();
        let names: Vec<(&str, [f32; 3])> = known.iter().map(|f| (&*f.name, f.size)).collect();
        assert_eq!(names, [("spr_bench", [2.0, 1.0, 0.5]), ("spr_carpet", [2.0, 2.0, 0.01])]);
    }

    #[test]
    fn a_line_that_would_be_too_much_is_refused_as_a_whole() {
        let mut draft = draft();
        let mut checker = Checker::new(meadow());
        for (line, why) in [
            ("fill spr_crate at 100 100 radius 90 every 0.5", "2000 are the most"),
            ("ring spr_crate at 100 100 radius 10 count 5000", "2000 are the most"),
            ("ring spr_gone at 100 100 radius 10", "no prop, item or plant named spr_gone"),
            ("ring entry:4 at 100 100 radius 10", "cannot be put there many times"),
        ] {
            let script = format!("place spr_crate at 50 50 ground\n{line}");
            let problem = checker.run(&mut draft, &script).unwrap_err();
            assert!(problem.to_string().contains(why) && problem.line == Some(2), "{problem}");
            assert_eq!(draft.objects().count(), 0);
        }
        assert_eq!(
            draft.run_script("ring spr_crate at 9 9 radius 3").unwrap_err().code,
            "needs_module"
        );
    }
}
