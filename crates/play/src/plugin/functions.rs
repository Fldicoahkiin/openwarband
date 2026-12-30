//! The functions of the list that are Rust, and what `prelude.lua` needs besides.
//!
//! `prelude.lua` has checked the types of all arguments. A function that cannot do its work answers
//! `false` and a sentence.

use super::{files, texts, watchdog::Watchdog};
use crate::{
    Blend, BodyId, Bone, Corner, Drawing, DrawingId, Figure, MaterialId, Model, ModelId, Part,
    Playing, ShapeId, SoundId, View, VoiceId, Walker, Whence, World,
    body::{NUMBERS, read_bones},
    effects::Readers,
    people::{self, Origin, Who},
    sound::MOST_FILES,
    surfaces::{self, Wearer},
    tuned::{Tunable, Tuned, stem},
    world::Owner,
};
use glam::{Affine3A, DVec2, DVec3, Quat, Vec3};
use mlua::{IntoLuaMulti, Lua, LuaString, MultiValue, Result, Table, Value};
use openwarband_effects::{EffectId, Number};
use openwarband_motion::{Cause, Person, Target, Told};
use openwarband_table::{By, Form, Given, Watched};
use openwarband_words::{Words, say};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    fmt::Display,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

/// The bones in a model file: their names, and where they start at rest.
pub type Skeleton = Vec<(String, Vec3)>;

/// Reads the bones of a model file. The error is a sentence.
pub type Models = Box<dyn Fn(&Path) -> std::result::Result<Skeleton, String>>;

/// Names the materials of a model file. The error is a sentence.
pub type Materials = Box<dyn Fn(&Path) -> std::result::Result<Vec<String>, String>>;

/// Reads a sound file. The answer is how many seconds it takes. The error is a sentence.
pub type SoundFiles = Box<dyn Fn(&Path) -> std::result::Result<f64, String>>;

/// Reads a picture for whoever draws it. The error is a sentence.
pub type ImageFiles = Box<dyn Fn(&Path) -> std::result::Result<(), String>>;

/// A line of the log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub plugin: String,
    pub text: String,
}

/// What the functions share with the host.
#[derive(Default)]
pub struct Shared {
    /// How long a function of a plugin may take.
    pub step_limit: Duration,
    /// How long the rules that each plugin decides have taken in this step.
    pub rule_time: BTreeMap<Owner, Duration>,
    pub world: World,
    pub log: Vec<Line>,
    /// Errors in functions that one plugin passed to another.
    pub problems: Vec<(Owner, Table)>,
    pub sources: BTreeMap<Owner, Source>,
    pub models: Option<Models>,
    pub materials: Option<Materials>,
    pub sounds: Option<SoundFiles>,
    pub images: Option<ImageFiles>,
    bones: Vec<Bone>,
}

impl Shared {
    /// Adds a line to the log, unless nobody has read it for a long time.
    pub fn log_line(&mut self, plugin: &str, text: &str) {
        if self.log.len() < MOST_LINES {
            let text = texts::start_of(text.as_bytes(), LONGEST_LINE);
            self.log.push(Line { plugin: plugin.to_owned(), text });
        }
    }

    /// Reads the files of effects again that have changed. The answers are the mistakes in them, with
    /// whose they are.
    pub fn refresh_effects(&mut self) -> Vec<(Owner, openwarband_effects::Problem)> {
        let readers = Readers { sounds: self.sounds.as_deref(), images: self.images.as_deref() };
        let sources = &self.sources;
        let source = |owner| sources.get(&owner).map(|s: &Source| (s.folder.as_path(), &s.tuned));
        self.world.effects.refresh(source, readers)
    }
}

impl Shared {
    /// Reads the files of surfaces again that have changed. The answers are the mistakes in them, with
    /// whose they are and the path.
    pub fn refresh_surfaces(
        &mut self,
    ) -> Vec<(Owner, String, openwarband_surface::SurfaceProblem)> {
        let sources = &self.sources;
        let source = |owner| sources.get(&owner).map(|s: &Source| (s.folder.as_path(), &s.tuned));
        self.world.surfaces.refresh(source)
    }

    /// The numbers in the files that a plugin has read, for whoever tries out others.
    pub fn numbers(&self, owner: Owner) -> Vec<Tunable> {
        let Some(Source { tuned, .. }) = self.sources.get(&owner) else { return vec![] };
        let mut out = vec![];
        let mut add = |path: &str, name: &str, written: f64, limits, text: &Words, line, at| {
            let name = format!("{}.{name}", stem(path));
            let value = tuned.get(&name).copied().unwrap_or(written);
            let (file, text) = (path.to_owned(), text.clone());
            out.push(Tunable { name, value, written, limits, text, file, line, at });
        };
        for (path, numbers) in self.world.effects.numbers(owner) {
            for number in numbers {
                let Number { name, value, limits, line, at } = number;
                add(path, name, *value, *limits, &Words::default(), *line, at.clone());
            }
        }
        // As people write them: 0.05, and not the nearest number that 32 bits have.
        let wide = |v: f32| v.to_string().parse().unwrap_or(f64::from(v));
        for (path, file) in self.world.surfaces.files(owner) {
            for parameter in &file.parameters {
                let starts = parameter.start.iter().zip(&parameter.at);
                for (name, (start, at)) in surfaces::names(parameter).zip(starts) {
                    let limits = parameter.range.map(wide);
                    let at = at.clone();
                    add(path, &name, wide(*start), limits, &parameter.text, parameter.line, at);
                }
            }
        }
        out
    }

    /// Uses what is tried in a file. The error is a sentence.
    pub fn retune(&mut self, owner: Owner, path: &str) -> std::result::Result<(), String> {
        let Some(source) = self.sources.get(&owner) else { return Ok(()) };
        let readers = Readers { sounds: self.sounds.as_deref(), images: self.images.as_deref() };
        let Source { folder, tuned, .. } = source;
        self.world.effects.retune(owner, folder, path, readers, tuned)?;
        self.world.surfaces.retune(owner, path, tuned);
        Ok(())
    }

    /// Whether a model has a material of this name. The error is a sentence. If nobody can read the
    /// file, any name will do.
    fn knows_material(&self, wearer: Wearer, name: &str) -> std::result::Result<(), String> {
        let named = |file: &PathBuf| match &self.materials {
            Some(materials) => materials(file).map(Some),
            None => Ok(None),
        };
        let known = match wearer {
            Wearer::Model(id) => {
                self.world.models().find(|(known, _)| *known == id).map(|(_, m)| named(&m.file))
            }
            Wearer::Body(id) => self.world.body(id).map(|body| match &*body.figure {
                Figure { file: Some(file), .. } => named(file),
                Figure { parts, .. } => {
                    Ok(Some(parts.iter().map(|part| part.material.clone()).collect()))
                }
            }),
        };
        let Some(mut known) = known.transpose()?.flatten() else { return Ok(()) };
        if known.iter().any(|known| known == name) {
            return Ok(());
        }
        known.retain(|name| !name.is_empty());
        known.sort_unstable();
        known.dedup();
        let whose = say!("this model", "这个模型");
        Err(unknown(whose, say!("material", "材质"), name, &known).to_string())
    }

    /// What a model file is drawn as. Bodies of one model share it. `known` are its bones, if somebody
    /// has read them already and nobody else can.
    fn figure_of(
        &mut self,
        owner: Owner,
        place: PathBuf,
        shown: &str,
        known: Option<Skeleton>,
    ) -> std::result::Result<u32, String> {
        let same = |(_, o, f): &(u32, Owner, &std::sync::Arc<Figure>)| {
            *o == owner && f.file.as_ref() == Some(&place)
        };
        if let Some((id, ..)) = self.world.figures().find(same) {
            return Ok(id);
        }
        let bones = match (&self.models, known) {
            (Some(models), _) => models(&place).map_err(|why| format!("{shown}: {why}"))?,
            (None, Some(known)) => known,
            (None, None) => {
                let why = say!(
                    "this program cannot read model files; pass a table with bones and parts",
                    "这个程序不能读模型文件，请传一张写明骨头和部件的表"
                );
                return Err(why.to_string());
            }
        };
        let (names, rest) = bones.into_iter().unzip();
        let figure = Figure { names, rest, parts: vec![], file: Some(place) };
        Ok(self.world.add_figure(owner, figure))
    }

    /// The number of a figure, the names of its bones and where they start at rest, as a script gets
    /// them.
    fn bones_of(&self, id: u32) -> (u32, Vec<String>, Vec<[f32; 3]>) {
        let figure = self.world.figures().find(|(known, ..)| *known == id);
        let figure = figure.map(|(.., figure)| figure.clone()).unwrap_or_default();
        (id, figure.names.clone(), figure.rest.iter().map(Vec3::to_array).collect())
    }

    /// Reads graphs of movements again that have changed. The answers are the mistakes in them, with
    /// whose they are.
    pub fn refresh_graphs(&mut self) -> Vec<(Owner, openwarband_motion::Error)> {
        self.world.people.refresh()
    }
}

/// Somebody who is asked for has been removed.
fn nobody(lua: &Lua) -> Result<MultiValue> {
    no(lua, say!("this person has been removed", "这个人已经移除"))
}

/// Why a name cannot be used, with those that can.
fn unknown(whose: Words, what: Words, name: &str, known: &[impl AsRef<str>]) -> Words {
    let known = known.iter().map(|name| format!("\"{}\"", name.as_ref()));
    let known = known.collect::<Vec<_>>().join(", ");
    if known.is_empty() {
        return say!(
            "{whose} has no {what} called \"{name}\", and no other",
            "{whose}里没有叫 \"{name}\" 的{what}，一个也没有",
            whose = whose,
            what = what
        );
    }
    say!(
        "{whose} has no {what} called \"{name}\"; it has {known}",
        "{whose}里没有叫 \"{name}\" 的{what}，有的是 {known}",
        whose = whose,
        what = what
    )
}

/// The same for something of somebody's graph.
fn not_in_graph(what: Words, name: &str, known: &[&str]) -> Words {
    unknown(say!("his graph", "他的动画图"), what, name, known)
}

/// The numbers of a value for a surface: one, or a list. The error is a sentence.
fn numbers(name: &str, value: &Value) -> std::result::Result<Vec<f32>, Words> {
    let number = |value: &Value| match value {
        Value::Number(number) if number.is_finite() => Some(*number as f32),
        Value::Integer(number) => Some(*number as f32),
        _ => None,
    };
    let list = match value {
        Value::Table(list) => (1..=5).map_while(|i| list.raw_get::<Value>(i).ok()).collect(),
        value => vec![value.clone()],
    };
    let list = list.iter().filter(|value| !value.is_nil()).map(number).collect::<Option<Vec<_>>>();
    list.filter(|list| !list.is_empty()).ok_or_else(|| {
        say!(
            "{name} takes a number, or a list of numbers such as {{ 1, 0.1, 0 }}",
            "{name} 要数字，或一列数字，例如 {{ 1, 0.1, 0 }}"
        )
    })
}

/// For a value that no surface on a model has.
fn no_such_value(name: &str, known: &[&str]) -> Words {
    if known.is_empty() {
        return say!(
            "\"{name}\" is a value of no surface: nothing here has one with values",
            "没有叫 \"{name}\" 的数值：这里没有带数值的表面"
        );
    }
    let known = known.iter().map(|name| format!("\"{name}\"")).collect::<Vec<_>>().join(", ");
    say!(
        "no surface here has a value called \"{name}\"; there are {known}",
        "这里的表面没有叫 \"{name}\" 的数值，有的是 {known}"
    )
}

fn wearer(model: bool, id: u32) -> Wearer {
    if model { Wearer::Model(ModelId(id)) } else { Wearer::Body(BodyId(id)) }
}

/// The same for a value of somebody's graph, and for an event.
fn no_value(person: &Person, name: &str) -> Words {
    let mut known: Vec<&str> = person.graph().takes.iter().map(|take| take.name.as_str()).collect();
    known.push("alive");
    not_in_graph(say!("value", "数值"), name, &known)
}

fn no_event(person: &Person, name: &str) -> Option<Words> {
    let known = person.graph().events();
    (!known.contains(&name)).then(|| not_in_graph(say!("event", "事件"), name, &known))
}

/// Where the files of one loading come from, and which of them it has read.
pub struct Source {
    pub id: String,
    pub folder: PathBuf,
    pub read: Watched,
    /// Numbers that somebody tries instead of those in its files.
    pub tuned: Tuned,
}

/// Files that are looked at now and then for each loading.
const MOST_WATCHED: usize = 10_000;
/// Lines of the log that wait to be written, and bytes of one.
const MOST_LINES: usize = 10_000;
const LONGEST_LINE: usize = 10_000;
/// Bytes of a name, such as that of a bone.
const LONGEST_NAME: usize = 200;

impl Source {
    /// Looks at a file now and then. If it changes, the plugin loads again. The place comes from
    /// [`files`], which has checked it.
    fn watch(&mut self, place: PathBuf) {
        if self.read.len() < MOST_WATCHED || self.read.has(&place) {
            self.read.watch(place);
        }
    }

    /// The place of a file that is there. One that is missing may come later, so it is watched.
    fn find(&mut self, path: &LuaString) -> std::result::Result<PathBuf, String> {
        let path = texts::path(path)?;
        files::within(&self.folder, &path).map_err(|refusal| self.refused(refusal))
    }

    fn refused(&mut self, refusal: files::Refusal) -> String {
        if let Some(place) = refusal.place {
            self.watch(place);
        }
        refusal.why
    }
}

fn no(lua: &Lua, why: impl Display) -> Result<MultiValue> {
    (false, why.to_string()).into_lua_multi(lua)
}

/// A list of numbers that `prelude.lua` has put into its buffer.
///
/// # Safety
/// Only `prelude.lua` can call the functions that use this. It passes the address and the length of
/// an array of doubles that it keeps, and nothing changes the array during the call.
unsafe fn list<'a>(address: f64, count: f64) -> &'a [f64] {
    if count <= 0.0 {
        return &[];
    }
    // SAFETY: as above.
    unsafe { std::slice::from_raw_parts(address as usize as *const f64, count as usize) }
}

/// The first number that is none, counted from 1.
fn no_number(values: &[f64]) -> Option<usize> {
    values.iter().position(|v| !v.is_finite()).map(|i| i + 1)
}

fn not_finite(list: &str, i: usize) -> Words {
    say!("number {i} of {list} is not a finite number", "{list} 的第 {i} 个数不是有限的数字")
}

/// For functions that a plugin has left behind.
fn gone() -> String {
    say!("this plugin is gone", "这个插件已经不在了").to_string()
}

fn corners(values: &[f64]) -> Vec<Vec3> {
    values.as_chunks::<3>().0.iter().map(|&c| DVec3::from(c).as_vec3()).collect()
}

fn color(value: f64) -> u8 {
    (value * 255.0).round().clamp(0.0, 255.0) as u8
}

/// What is wrong with a pose, in the words of whoever wrote it.
fn bad_pose(figure: &Figure, values: &[f64], at: usize) -> Words {
    const WHAT: [(&str, &str); NUMBERS] = [
        ("place x", "位置 x"),
        ("place y", "位置 y"),
        ("place z", "位置 z"),
        ("turn x", "旋转 x"),
        ("turn y", "旋转 y"),
        ("turn z", "旋转 z"),
        ("turn w", "旋转 w"),
        ("size x", "大小 x"),
        ("size y", "大小 y"),
        ("size z", "大小 z"),
    ];
    let (bone, part) = (at / NUMBERS, at % NUMBERS);
    let name = figure.names.get(bone).map_or("", String::as_str);
    let (bone, value, at) = (bone + 1, values[at], at + 1);
    let of = say!("bone {bone} \"{name}\"", "第 {bone} 根骨头 \"{name}\"");
    if value.is_finite() && part == 3 {
        return say!(
            "{of} has a turn of 0 0 0 0, which is no direction; 0 0 0 1 is no turn",
            "{of}的旋转是 0 0 0 0，这不是方向；不转写 0 0 0 1",
            of = of
        );
    }
    let what = Words { en: WHAT[part].0.into(), zh: WHAT[part].1.into() };
    say!(
        "number {at} of values is {value} ({of}, {what})",
        "values 的第 {at} 个数是 {value}（{of}，{what}）",
        of = of,
        what = what
    )
}

pub fn raw(lua: &Lua, shared: &Rc<RefCell<Shared>>, watchdog: &Rc<Watchdog>) -> Result<Table> {
    let raw = lua.create_table()?;
    // Each function borrows what is shared for as long as it runs, and none calls back into Lua.
    macro_rules! function {
        ($name:literal, |$lua:ident, $shared:ident, $($arg:tt : $kind:ty),*| $body:expr) => {{
            let shared = shared.clone();
            let f = move |$lua: &Lua, ($($arg,)*): ($($kind,)*)| {
                #[allow(unused_mut)]
                let mut $shared = shared.borrow_mut();
                $body
            };
            raw.raw_set($name, lua.create_function(f)?)?;
        }};
    }

    super::game::add(lua, &raw, shared, watchdog)?;

    // Files and errors.
    function!("read", |lua, s, owner: u32, path: LuaString| {
        let Some(source) = s.sources.get_mut(&Owner(owner)) else {
            return (Value::Nil, gone()).into_lua_multi(lua);
        };
        let path = match texts::path(&path) {
            Ok(path) => path,
            Err(why) => return (Value::Nil, why).into_lua_multi(lua),
        };
        match files::read(&source.folder, &path) {
            Ok((place, bytes)) => {
                source.watch(place);
                lua.create_string(bytes)?.into_lua_multi(lua)
            }
            Err(refusal) => (Value::Nil, source.refused(refusal)).into_lua_multi(lua),
        }
    });
    function!("log", |_lua, s, owner: u32, text: LuaString| {
        let plugin = s.sources.get(&Owner(owner)).map_or_else(String::new, |s| s.id.clone());
        s.log_line(&plugin, &text.to_string_lossy());
        Ok(())
    });
    function!("problem", |_lua, s, owner: u32, problem: Table| {
        s.problems.push((Owner(owner), problem));
        Ok(())
    });
    function!("drop", |_lua, s, owner: u32| {
        s.world.drop_owner(Owner(owner));
        Ok(())
    });
    {
        let watchdog = watchdog.clone();
        raw.raw_set("late", lua.create_function(move |_, ()| Ok(watchdog.late()))?)?;
    }

    // The scene.
    function!("material", |_lua, s, id: u32| Ok(s.world.scene.material(MaterialId(id)).to_owned()));
    function!("plugin.scene.ground", |lua, s, _owner: u32, x: f64, y: f64, z: f64, reach: f64| {
        let Some(g) = s.world.scene.ground(DVec3::new(x, y, z), reach) else {
            return ().into_lua_multi(lua);
        };
        (g.height, g.normal.x, g.normal.y, g.normal.z, g.material.0).into_lua_multi(lua)
    });
    function!("plugin.scene.surface", |lua,
                                       s,
                                       _owner: u32,
                                       x: f64,
                                       y: f64,
                                       z: f64,
                                       reach: Option<f64>| {
        let s = &mut *s;
        let Some(g) = s.world.scene.ground(DVec3::new(x, y, z), reach.unwrap_or(1.0)) else {
            return ().into_lua_multi(lua);
        };
        let look = s.world.look(DVec3::new(x, y, g.height), g.normal);
        let looks = s.world.looks.as_ref();
        let soil = looks.and_then(|looks| looks.soil(DVec2::new(x, y)));
        let soil = soil.map(|name| s.world.scene.material_id(name).0);
        let (material, color) = look.map(|look| (look.material, look.color)).unzip();
        let material = material.map(|name| s.world.scene.material_id(&name).0);
        let [red, green, blue] = [0, 1, 2].map(|c| color.map(|color| color[c]));
        (g.height, soil, material, red, green, blue).into_lua_multi(lua)
    });
    function!("plugin.scene.walk", |lua,
                                    s,
                                    _owner: u32,
                                    x: f64,
                                    y: f64,
                                    z: f64,
                                    radius: f64,
                                    height: f64,
                                    dx: f64,
                                    dy: f64,
                                    dz: f64| {
        let walker = Walker { radius, height, ..Walker::default() };
        let way = DVec3::new(dx, dy, dz);
        let walk = s.world.scene.walk(DVec3::new(x, y, z), &walker, way);
        let (at, ground) = (walk.foot, walk.ground.map(|ground| ground.material.0));
        let wall = walk.wall.map(|hit| hit.material.0);
        let away = walk.wall.map(|hit| hit.normal);
        let [nx, ny, nz] = [0, 1, 2].map(|axis| away.map(|normal| normal[axis]));
        (at.x, at.y, at.z, ground, wall, nx, ny, nz).into_lua_multi(lua)
    });
    function!("plugin.scene.sweep", |lua,
                                     s,
                                     _owner: u32,
                                     x: f64,
                                     y: f64,
                                     z: f64,
                                     radius: f64,
                                     height: f64,
                                     dx: f64,
                                     dy: f64,
                                     dz: f64| {
        let foot = DVec3::new(x, y, z);
        match s.world.scene.sweep(foot, radius, height, DVec3::new(dx, dy, dz)) {
            Some(h) => {
                let (p, n) = (h.point, h.normal);
                let out = h.out.map(|out| (out.normalize_or_zero(), out.length()));
                (h.share, p.x, p.y, p.z, n.x, n.y, n.z, h.material.0).into_lua_multi(lua).map(
                    |mut list| {
                        if let Some((d, far)) = out {
                            for value in [d.x, d.y, d.z, far] {
                                list.push_back(Value::Number(value));
                            }
                        }
                        list
                    },
                )
            }
            None => ().into_lua_multi(lua),
        }
    });
    function!("plugin.scene.ray", |lua,
                                   s,
                                   _owner: u32,
                                   x: f64,
                                   y: f64,
                                   z: f64,
                                   dx: f64,
                                   dy: f64,
                                   dz: f64,
                                   reach: f64| {
        let way = DVec3::new(dx, dy, dz).normalize_or_zero() * reach;
        match s.world.scene.ray(DVec3::new(x, y, z), way) {
            Some(h) => {
                let (p, n) = (h.point, h.normal);
                (h.share * reach, p.x, p.y, p.z, n.x, n.y, n.z, h.material.0).into_lua_multi(lua)
            }
            None => ().into_lua_multi(lua),
        }
    });
    function!(
        "plugin.scene.add_shape",
        |lua, s, owner: u32, at: f64, count: f64, material: Option<LuaString>| {
            // SAFETY: called by `prelude.lua`.
            let values = unsafe { list(at, count) };
            if let Some(i) = no_number(values) {
                return no(lua, not_finite("corners", i));
            }
            let material = material.map(|name| texts::text(&name, "material", LONGEST_NAME));
            let material = match material.transpose() {
                Ok(name) => name.unwrap_or_else(|| "stone".to_owned()),
                Err(why) => return no(lua, why),
            };
            s.world.add_shape(Owner(owner), &corners(values), &material).0.into_lua_multi(lua)
        }
    );
    function!("plugin.scene.entry", |lua, s, _owner: u32, number: f64| {
        match s.world.entries.get(&(number as u32)).filter(|_| number.fract() == 0.0) {
            Some((place, yaw)) => (place.x, place.y, place.z, *yaw).into_lua_multi(lua),
            None => ().into_lua_multi(lua),
        }
    });
    function!("shape:remove", |_lua, s, _owner: u32, id: u32| {
        s.world.remove_shape(ShapeId(id));
        Ok(())
    });

    // Bodies.
    function!("figure", |lua, s, owner: u32, names: Table, at: f64, count: f64| {
        // SAFETY: called by `prelude.lua`.
        let values = unsafe { list(at, count) };
        if let Some(i) = no_number(values) {
            return no(lua, not_finite("model.bones", i));
        }
        let most = usize::from(u16::MAX);
        let names = match texts::list(&names, "model.bones", most, LONGEST_NAME) {
            Ok(names) => names,
            Err(why) => return no(lua, why),
        };
        let figure = Figure { names, rest: corners(values), parts: vec![], file: None };
        s.world.add_figure(Owner(owner), figure).into_lua_multi(lua)
    });
    function!("figure_part", |lua,
                              s,
                              figure: u32,
                              what: String,
                              at: f64,
                              count: f64,
                              bone: u16,
                              weights_at: f64,
                              weights_count: f64,
                              red: f32,
                              green: f32,
                              blue: f32,
                              roughness: f32,
                              reflectance: f32,
                              glows: bool,
                              two_sided: bool,
                              material: LuaString| {
        // SAFETY: called by `prelude.lua`.
        let (values, weights) = unsafe { (list(at, count), list(weights_at, weights_count)) };
        if let Some(i) = no_number(values) {
            return no(lua, not_finite(&format!("{what}.corners"), i));
        }
        if let Some(i) = no_number(weights) {
            return no(lua, not_finite(&format!("{what}.weights"), i));
        }
        let places = values.as_chunks::<9>().0;
        let weights = weights.as_chunks::<8>().0;
        if !weights.is_empty() && weights.len() != places.len() {
            let (w, c) = (weights.len(), places.len());
            let why = say!(
                "{what} has weights for {w} corners, but {c} corners",
                "{what} 有 {w} 个角的权重，却有 {c} 个角"
            );
            return no(lua, why);
        }
        let Some(figure) = s.world.figure_mut(figure) else {
            return no(lua, say!("the model is in use", "这个模型正在使用"));
        };
        let bones = figure.names.len();
        let mut corners = Vec::with_capacity(places.len());
        for (i, v) in places.iter().enumerate() {
            let (mut held, mut shares) = ([bone - 1, 0, 0, 0], [1.0f32, 0.0, 0.0, 0.0]);
            if let Some(w) = weights.get(i) {
                for k in 0..4 {
                    let (bone, share) = (w[k], w[k + 4]);
                    if share != 0.0 && !(bone >= 1.0 && bone <= bones as f64) {
                        let which = i * 8 + k + 1;
                        let why = say!(
                            "number {which} of {what}.weights is bone {bone}, but there are bones 1 to {bones}",
                            "{what}.weights 的第 {which} 个数是骨头 {bone}，但骨头只有 1 到 {bones}"
                        );
                        return no(lua, why);
                    }
                    held[k] = if share != 0.0 { bone as u16 - 1 } else { 0 };
                    shares[k] = share as f32;
                }
                let sum: f32 = shares.iter().sum();
                if sum <= 0.0 {
                    let which = i + 1;
                    let why = say!(
                        "{what}: the weights of corner {which} add up to 0",
                        "{what}：第 {which} 个角的权重加起来是 0"
                    );
                    return no(lua, why);
                }
                shares = shares.map(|share| share / sum);
            }
            corners.push(Corner {
                position: [v[0], v[1], v[2]].map(|v| v as f32),
                normal: DVec3::new(v[3], v[4], v[5]).normalize_or(DVec3::Z).as_vec3().into(),
                color: [v[6], v[7], v[8]].map(color),
                bones: held,
                weights: shares,
            });
        }
        let color = [red, green, blue];
        let material = texts::start(&material, LONGEST_NAME);
        let part = Part { material, corners, color, roughness, reflectance, glows, two_sided };
        figure.parts.push(part);
        true.into_lua_multi(lua)
    });
    function!("model", |lua, s, owner: u32, path: LuaString| {
        let Some(source) = s.sources.get_mut(&Owner(owner)) else {
            return no(lua, gone());
        };
        let place = match source.find(&path) {
            Ok(place) => place,
            Err(why) => return no(lua, why),
        };
        source.watch(place.clone());
        let shown = texts::start(&path, LONGEST_NAME);
        match s.figure_of(Owner(owner), place, &shown, None) {
            Ok(id) => s.bones_of(id).into_lua_multi(lua),
            Err(why) => no(lua, why),
        }
    });
    function!("body", |lua, s, owner: u32, figure: u32| {
        match s.world.add_body(Owner(owner), figure) {
            Some(id) => id.0.into_lua_multi(lua),
            None => no(lua, say!("the model is gone", "这个模型已经不在了")),
        }
    });
    function!("body:pose", |lua,
                            s,
                            _owner: u32,
                            id: u32,
                            at: f64,
                            count: f64,
                            cut: Option<bool>| {
        // SAFETY: called by `prelude.lua`.
        let values = unsafe { list(at, count) };
        let s = &mut *s;
        let Some(body) = s.world.body(BodyId(id)) else {
            return no(lua, say!("this body has been removed", "这个身体已经移除"));
        };
        let bones = body.figure.names.len();
        if values.len() != bones * NUMBERS {
            let (got, whole) = (values.len(), bones * NUMBERS);
            let name = body.figure.names.get(got / NUMBERS);
            let missing = match name {
                Some(name) if got < whole => {
                    let bone = got / NUMBERS + 1;
                    say!(
                        "; bone {bone} \"{name}\" is the first without",
                        "；从第 {bone} 根骨头 \"{name}\" 起没有数字"
                    )
                }
                _ => Words::default(),
            };
            let why = say!(
                "values has {got} numbers, but {bones} bones take {whole}{missing}",
                "values 有 {got} 个数，但 {bones} 根骨头要 {whole} 个{missing}",
                missing = missing
            );
            return no(lua, why);
        }
        if let Err(at) = read_bones(values, &mut s.bones) {
            return no(lua, bad_pose(&body.figure, values, at));
        }
        s.world.pose(BodyId(id), values, &s.bones, cut.unwrap_or(false));
        true.into_lua_multi(lua)
    });
    function!("body:remove", |_lua, s, _owner: u32, id: u32| {
        s.world.remove_body(BodyId(id));
        Ok(())
    });

    // People who follow graphs.
    function!("person", |lua,
                         s,
                         owner: u32,
                         graph: LuaString,
                         x: f64,
                         y: f64,
                         z: f64,
                         yaw: f64,
                         model: Option<LuaString>| {
        let s = &mut *s;
        let owner = Owner(owner);
        let Some(source) = s.sources.get_mut(&owner) else {
            return no(lua, gone());
        };
        let graph = match texts::path(&graph) {
            Ok(graph) => graph,
            Err(why) => return no(lua, why),
        };
        let model = match model.as_ref().map(texts::path).transpose() {
            Ok(model) => model,
            Err(why) => return no(lua, why),
        };
        let folder = source.folder.clone();
        let from = Origin { owner, folder: &folder, graph: &graph, model: model.as_deref() };
        let made = match s.world.people.read(&from) {
            Ok(made) => made,
            Err((why, places)) => {
                // The plugin loads again when one of them has been put right.
                places.into_iter().for_each(|place| source.watch(place));
                return no(lua, why);
            }
        };
        source.watch(made.model.clone());
        let shown = made.model.strip_prefix(&folder).unwrap_or(&made.model).display().to_string();
        let known = people::skeleton(&made.figure);
        let figure = match s.figure_of(owner, made.model.clone(), &shown, Some(known)) {
            Ok(figure) => figure,
            Err(why) => return no(lua, why),
        };
        let (_, names, rest) = s.bones_of(figure);
        let body = s.world.add_body(owner, figure).expect("the figure is there");
        match s.world.people.add(&from, made, body, &names, (DVec3::new(x, y, z), yaw)) {
            Ok(()) => (body.0, names, rest).into_lua_multi(lua),
            Err(why) => {
                s.world.remove_body(body);
                no(lua, why)
            }
        }
    });
    // Everything about somebody whose number comes from elsewhere.
    function!("known_person", |lua, s, id: u32| {
        let Some(graph) = s.world.people.graph_of(BodyId(id)) else {
            return ().into_lua_multi(lua);
        };
        let body = s.world.body(BodyId(id)).expect("everybody has a body");
        let rest: Vec<[f32; 3]> = body.figure.rest.iter().map(Vec3::to_array).collect();
        (graph, body.figure.names.clone(), rest).into_lua_multi(lua)
    });
    function!("set", |lua, s, id: u32, name: LuaString, value: Value| {
        let Some(person) = s.world.people.person_mut(BodyId(id)) else { return nobody(lua) };
        let name = texts::start(&name, LONGEST_NAME);
        let number = match value {
            Value::Boolean(alive) if name == "alive" => {
                person.alive = alive;
                return true.into_lua_multi(lua);
            }
            _ if name == "alive" => {
                return no(lua, say!("alive is true or false", "alive 只能是 true 或 false"));
            }
            Value::Number(number) => Some(number),
            Value::Integer(number) => Some(number as f64),
            _ => None,
        };
        let in_graph = number.is_some_and(|number| person.set(&name, number as f32));
        let missing = no_value(person, &name);
        // The same value may move him and change the looks of his skin.
        let wearer = Wearer::Body(BodyId(id));
        if s.world.surfaces.takes(wearer, &name) {
            let set = numbers(&name, &value).and_then(|v| s.world.set_worn(wearer, &name, &v));
            return set.map_or_else(|why| no(lua, why), |()| true.into_lua_multi(lua));
        }
        match (in_graph, number) {
            (true, _) => true.into_lua_multi(lua),
            (_, None) => no(lua, say!("{name} takes a number", "{name} 要数字")),
            _ => no(lua, missing),
        }
    });
    // Surfaces that plugins have written.
    function!("set_surface", |lua,
                              s,
                              owner: u32,
                              model: bool,
                              id: u32,
                              path: LuaString,
                              material: Option<LuaString>| {
        let s = &mut *s;
        let Some(source) = s.sources.get_mut(&Owner(owner)) else {
            return no(lua, gone());
        };
        let path = match texts::path(&path) {
            Ok(path) => path,
            Err(why) => return no(lua, why),
        };
        let read = s.world.surfaces.read(Owner(owner), &source.folder, &path, &source.tuned);
        if let Err((why, place)) = read {
            // The plugin loads again when it has been put right.
            place.into_iter().for_each(|place| source.watch(place));
            return no(lua, why);
        }
        let wearer = wearer(model, id);
        if !s.world.has(wearer) {
            return no(lua, say!("this has been removed", "这个已经移除"));
        }
        let material = material.map(|name| texts::start(&name, LONGEST_NAME));
        if let Some(Err(why)) = material.as_ref().map(|name| s.knows_material(wearer, name)) {
            return no(lua, why);
        }
        match s.world.surfaces.wear(Owner(owner), wearer, &path, material) {
            Ok(()) => true.into_lua_multi(lua),
            Err(why) => no(lua, why),
        }
    });
    function!("set_value", |lua, s, model: bool, id: u32, name: LuaString, value: Value| {
        let (wearer, name) = (wearer(model, id), texts::start(&name, LONGEST_NAME));
        if !s.world.has(wearer) {
            return no(lua, say!("this has been removed", "这个已经移除"));
        }
        if !s.world.surfaces.takes(wearer, &name) {
            return no(lua, no_such_value(&name, &s.world.surfaces.names(wearer)));
        }
        match numbers(&name, &value).and_then(|v| s.world.set_worn(wearer, &name, &v)) {
            Ok(()) => true.into_lua_multi(lua),
            Err(why) => no(lua, why),
        }
    });
    function!("person:get", |lua, s, _owner: u32, id: u32, name: LuaString| {
        let Some(person) = s.world.people.person(BodyId(id)) else { return nobody(lua) };
        let name = texts::start(&name, LONGEST_NAME);
        match person.get(&name) {
            Some(value) => value.into_lua_multi(lua),
            None => no(lua, no_value(person, &name)),
        }
    });
    function!("person:face", |lua, s, _owner: u32, id: u32, yaw: f64| {
        let Some(person) = s.world.people.person_mut(BodyId(id)) else { return nobody(lua) };
        person.facing = Some(openwarband_motion::wrap(yaw as f32));
        ().into_lua_multi(lua)
    });
    function!("send", |lua,
                       s,
                       id: u32,
                       event: LuaString,
                       z: Option<f64>,
                       dx: f64,
                       dy: f64,
                       push: f64,
                       lift: f64,
                       hold: f64,
                       blow: Option<f64>,
                       by_person: Option<bool>,
                       by: Option<u32>| {
        let by = by.zip(by_person).and_then(|(id, person)| {
            let who = if person { Who::Person(BodyId(id)) } else { Who::Target(id) };
            s.world.people.whom(who)
        });
        let Some(person) = s.world.people.person_mut(BodyId(id)) else { return nobody(lua) };
        let event = texts::start(&event, LONGEST_NAME);
        if let Some(why) = no_event(person, &event) {
            return no(lua, why);
        }
        let told = Told {
            dx: dx as f32,
            dy: dy as f32,
            push: push as f32,
            lift: lift as f32,
            height: z.map_or(0.0, |z| z as f32 - person.root.at.z),
            blow: blow.map(f64::to_bits),
            cause: Cause { by, ..Cause::default() },
        };
        let felt = person.send(&event, told);
        if felt && hold > 0.0 {
            person.hold(hold as f32);
        }
        felt.into_lua_multi(lua)
    });
    function!("person:hold", |lua, s, _owner: u32, id: u32, seconds: f64| {
        let Some(person) = s.world.people.person_mut(BodyId(id)) else { return nobody(lua) };
        person.hold(seconds as f32);
        ().into_lua_multi(lua)
    });
    function!("person:can", |lua, s, _owner: u32, id: u32, event: LuaString| {
        let Some(person) = s.world.people.person(BodyId(id)) else { return nobody(lua) };
        let event = texts::start(&event, LONGEST_NAME);
        match no_event(person, &event) {
            Some(why) => no(lua, why),
            None => person.can(&event).into_lua_multi(lua),
        }
    });
    function!("state", |lua, s, id: u32, layer: Option<LuaString>| {
        let Some(person) = s.world.people.person(BodyId(id)) else { return nobody(lua) };
        let name = layer.map(|name| texts::start(&name, LONGEST_NAME));
        let layer = name.as_ref().map(|name| (person.graph().layer(name), name));
        if let Some((None, name)) = layer {
            let layers = &person.graph().layers;
            let known: Vec<&str> = layers.iter().map(|layer| layer.name.as_str()).collect();
            return no(lua, not_in_graph(say!("layer", "层"), name, &known));
        }
        match person.doing(layer.and_then(|(layer, _)| layer)) {
            Some(now) => {
                (now.state, now.time, now.done, now.strikes, now.loose).into_lua_multi(lua)
            }
            None => ().into_lua_multi(lua),
        }
    });
    function!("person:place", |lua, s, _owner: u32, id: u32| {
        let Some(person) = s.world.people.person(BodyId(id)) else { return nobody(lua) };
        let at = person.root.at;
        (at.x, at.y, at.z, person.root.yaw()).into_lua_multi(lua)
    });
    function!("person_bones", |lua, s, id: u32, at: f64, first: usize, count: usize| {
        let s = &mut *s;
        if !s.world.people.has(BodyId(id)) {
            return nobody(lua);
        }
        s.bones.clear();
        s.world.people.bones(BodyId(id), &mut s.bones);
        let address = at as usize as *mut f64;
        // SAFETY: `prelude.lua` passes the address of ten doubles for each of these bones, in a buffer
        // that it keeps.
        let out = unsafe { std::slice::from_raw_parts_mut(address, count * NUMBERS) };
        let out = out.as_chunks_mut::<NUMBERS>().0;
        for (out, bone) in out.iter_mut().zip(s.bones.iter().skip(first)) {
            let (at, turn) = (bone.place.to_array(), bone.turn.to_array());
            let values = at.into_iter().chain(turn).chain(bone.size.to_array());
            out.iter_mut().zip(values).for_each(|(out, value)| *out = value.into());
        }
        true.into_lua_multi(lua)
    });
    function!("move", |lua, s, id: u32, x: f64, y: f64, z: f64, yaw: Option<f64>| {
        let Some(person) = s.world.people.person_mut(BodyId(id)) else { return nobody(lua) };
        let yaw = yaw.map_or(person.root.yaw(), |yaw| yaw as f32);
        person.begin_anew(DVec3::new(x, y, z).as_vec3(), yaw);
        true.into_lua_multi(lua)
    });
    function!("person:remove", |_lua, s, _owner: u32, id: u32| {
        s.world.remove_body(BodyId(id));
        Ok(())
    });
    function!("plugin.target", |lua,
                                s,
                                owner: u32,
                                x: f64,
                                y: f64,
                                z: f64,
                                radius: f64,
                                height: f64| {
        let number = s.world.number();
        let at = DVec3::new(x, y, z).as_vec3();
        let target = Target { at, radius: radius as f32, height: height as f32 };
        match s.world.people.add_target(Owner(owner), number, target) {
            Ok(()) => number.into_lua_multi(lua),
            Err(why) => no(lua, why),
        }
    });
    function!("target:move", |lua,
                              s,
                              _owner: u32,
                              id: u32,
                              x: f64,
                              y: f64,
                              z: f64,
                              height: Option<f64>| {
        let Some(target) = s.world.people.target_mut(id) else {
            return no(lua, say!("this target has been removed", "这个 target 已经移除"));
        };
        target.at = DVec3::new(x, y, z).as_vec3();
        target.height = height.map_or(target.height, |height| height as f32);
        ().into_lua_multi(lua)
    });
    function!("target:remove", |_lua, s, _owner: u32, id: u32| {
        s.world.people.remove_target(id);
        Ok(())
    });
    function!("touched", |lua,
                          s,
                          x: f64,
                          y: f64,
                          z: f64,
                          radius: f64,
                          dx: f64,
                          dy: f64,
                          dz: f64| {
        let (start, way) = (DVec3::new(x, y, z), DVec3::new(dx, dy, dz));
        let touched = s.world.people.touched(start, radius, way);
        let list = lua.create_table_with_capacity(touched.len(), 0)?;
        for met in touched {
            let (person, id) = met.who.number();
            let at = met.at;
            let one = (person, id, met.bone, at.x, at.y, at.z, met.share).into_lua_multi(lua)?;
            list.raw_push(lua.create_sequence_from(one)?)?;
        }
        list.into_lua_multi(lua)
    });

    function!("plugin.parameters", |lua, s, _owner: u32| {
        let list = lua.create_table()?;
        for one in s.world.parameters.iter() {
            let known = one.parameter;
            let table = lua.create_table()?;
            let shown = |value: f64| match known.given(value) {
                Given::Flag(on) => Value::Boolean(on),
                Given::Number(number) => Value::Number(number),
            };
            table.raw_set("name", one.name())?;
            table.raw_set("value", shown(one.value))?;
            table.raw_set("start", shown(known.start))?;
            if known.form != Form::Switch {
                table.raw_set("from", known.limits[0])?;
                table.raw_set("to", known.limits[1])?;
            }
            table.raw_set("text", known.text().to_string())?;
            table.raw_set("origin", known.origin.text().to_string())?;
            table.raw_set("by", one.by.map(|by| by.text().to_string()))?;
            list.raw_push(table)?;
        }
        list.into_lua_multi(lua)
    });
    function!("plugin.set_parameter", |lua, s, owner: u32, name: LuaString, value: Value| {
        let name = texts::start(&name, LONGEST_NAME);
        let given: Given = match value {
            Value::Boolean(on) => on.into(),
            Value::Number(number) => number.into(),
            Value::Integer(number) => (number as f64).into(),
            _ => {
                return no(
                    lua,
                    say!("the value is a number, true or false", "值是数字、true 或 false"),
                );
            }
        };
        let id = s.sources.get(&Owner(owner)).map(|source| source.id.clone());
        let by = By::Plugin(id.unwrap_or_default(), owner);
        match s.world.parameters.set(by, &name, given) {
            Ok(_) => ().into_lua_multi(lua),
            Err(why) => no(lua, why),
        }
    });

    // Triangles that are only drawn, and the camera.
    function!("plugin.shapes", |_lua, s, owner: u32| Ok(s.world.add_drawing(Owner(owner)).0));
    function!("triangles", |lua,
                            s,
                            _owner: u32,
                            id: u32,
                            at: f64,
                            count: f64,
                            blend: LuaString,
                            soft: Value,
                            reach: Value| {
        // SAFETY: called by `prelude.lua`.
        let values = unsafe { list(at, count) };
        if let Some(i) = no_number(values) {
            let (corner, part) = ((i - 1) / Drawing::NUMBERS + 1, (i - 1) % Drawing::NUMBERS);
            let name = ["x", "y", "z", "r", "g", "b", "a"][part];
            let why = say!(
                "{why} ({name} of corner {corner})",
                "{why}（第 {corner} 个角的 {name}）",
                why = not_finite("vertices", i)
            );
            return no(lua, why);
        }
        let known = Blend::NAMES.into_iter().find(|(name, _)| blend.as_bytes() == name.as_bytes());
        let Some((_, blend)) = known else {
            let names = Blend::NAMES.map(|(name, _)| format!("{name:?}")).join(", ");
            let blend = texts::start(&blend, LONGEST_NAME);
            let why = say!(
                "blend is {blend:?}, but has to be one of {names}",
                "blend 是 {blend:?}，只能是 {names} 里的一个"
            );
            return no(lua, why);
        };
        let (option, mut metres) = blend.option();
        for (name, value) in [("soft", soft), ("reach", reach)] {
            if value.is_nil() {
                continue;
            }
            if name != option {
                let why = say!(
                    "{name} means nothing here: this blend has {option}",
                    "{name} 在这里没有用：这种 blend 用的是 {option}"
                );
                return no(lua, why);
            }
            let number = match value {
                Value::Integer(value) => value as f64,
                Value::Number(value) => value,
                _ => f64::NAN,
            };
            match Some(number).filter(|v| (0.0..=100.0).contains(v)) {
                Some(value) => metres = value,
                None => {
                    let why = say!(
                        "{name} has to be a number from 0 to 100",
                        "{name} 只能是 0 到 100 的数字"
                    );
                    return no(lua, why);
                }
            }
        }
        let call = s.world.call;
        match s.world.drawing_mut(DrawingId(id)).map(|d| d.add(call, values, blend, metres)) {
            Some(Ok(())) => true.into_lua_multi(lua),
            Some(Err(why)) => no(lua, why),
            None => no(lua, say!("these shapes have been removed", "这些形状已经移除")),
        }
    });
    function!("shapes:remove", |_lua, s, _owner: u32, id: u32| {
        s.world.remove_drawing(DrawingId(id));
        Ok(())
    });
    let start = std::time::Instant::now();
    function!("plugin.stopwatch", |_lua, _s, _owner: u32| Ok(start.elapsed().as_secs_f64()));
    function!("plugin.view", |lua, s, _owner: u32| {
        let v = s.world.view();
        (v.place.x, v.place.y, v.place.z, v.yaw, v.pitch, v.fov).into_lua_multi(lua)
    });
    function!("set_view", |_lua,
                           s,
                           owner: u32,
                           x: f64,
                           y: f64,
                           z: f64,
                           yaw: f64,
                           pitch: f64,
                           fov: f64| {
        let place = DVec3::new(x, y, z);
        s.world.set_view(Owner(owner), Some(View { place, yaw, pitch, fov }));
        Ok(true)
    });
    function!("release_view", |_lua, s, owner: u32| {
        s.world.set_view(Owner(owner), None);
        Ok(true)
    });
    function!("plugin.scene.add_model", |lua,
                                         s,
                                         owner: u32,
                                         path: LuaString,
                                         x: f64,
                                         y: f64,
                                         z: f64,
                                         yaw: f64| {
        let s = &mut *s;
        let Some(source) = s.sources.get_mut(&Owner(owner)) else {
            return no(lua, gone());
        };
        let file = match source.find(&path) {
            Ok(file) => file,
            Err(why) => return no(lua, why),
        };
        source.watch(file.clone());
        if let Some(Err(why)) = s.models.as_ref().map(|models| models(&file)) {
            return no(lua, format!("{}: {why}", texts::start(&path, LONGEST_NAME)));
        }
        let place = Affine3A::from_rotation_translation(
            Quat::from_rotation_z(yaw as f32),
            DVec3::new(x, y, z).as_vec3(),
        );
        s.world.add_model(Owner(owner), Model { file, place }).0.into_lua_multi(lua)
    });
    function!("model:remove", |_lua, s, _owner: u32, id: u32| {
        s.world.remove_model(ModelId(id));
        Ok(())
    });

    // Sounds.
    function!("sound", |lua, s, owner: u32, paths: Table| {
        let count = paths.raw_len();
        if !(1..=MOST_FILES).contains(&count) {
            let why = say!(
                "files has {count} paths; there have to be 1 to {MOST_FILES}",
                "files 有 {count} 个路径，只能是 1 到 {MOST_FILES} 个"
            );
            return no(lua, why);
        }
        let s = &mut *s;
        let Some(source) = s.sources.get_mut(&Owner(owner)) else {
            return no(lua, gone());
        };
        let mut files = vec![];
        for i in 1..=count {
            let path: LuaString = paths.raw_get(i)?;
            let file = match source.find(&path) {
                Ok(file) => file,
                Err(why) => return no(lua, why),
            };
            if let Some(Err(why)) = s.sounds.as_ref().map(|sounds| sounds(&file)) {
                // The plugin loads again when it has been put right.
                source.watch(file);
                return no(lua, format!("{}: {why}", texts::start(&path, LONGEST_NAME)));
            }
            files.push(file);
        }
        s.world.add_sound(Owner(owner), files).0.into_lua_multi(lua)
    });
    function!("play", |lua,
                       s,
                       owner: u32,
                       id: u32,
                       x: Option<f64>,
                       y: Option<f64>,
                       z: Option<f64>,
                       body: Option<u32>,
                       bone: Option<usize>,
                       volume: f32,
                       low: f32,
                       high: f32,
                       looped: bool,
                       near: f32,
                       far: f32,
                       seed: Option<f64>| {
        let place = x.zip(y).zip(z).map(|((x, y), z)| DVec3::new(x, y, z));
        let whence = match (place, body, bone) {
            (Some(place), None, None) => Whence::At(place),
            // Counted from 1, but the plugin can change the table that it comes from.
            (None, Some(body), Some(bone @ 1..)) => Whence::Bone(BodyId(body), bone - 1),
            _ => Whence::Everywhere,
        };
        let seed = seed.map(f64::to_bits);
        let playing = Playing { whence, volume, pitch: [low, high], looped, near, far, seed };
        let s = &mut *s;
        let seconds = |file: &Path| s.sounds.as_ref().map_or(Ok(0.0), |sounds| sounds(file));
        match s.world.play_sound(Owner(owner), SoundId(id), &playing, seconds) {
            Ok(voice) => voice.0.into_lua_multi(lua),
            Err(why) => no(lua, why),
        }
    });
    function!("sound:remove", |_lua, s, _owner: u32, id: u32| {
        s.world.remove_sound(SoundId(id));
        Ok(())
    });
    function!("change", |_lua, s, id: u32, volume: Option<f32>, pitch: Option<f32>| {
        s.world.change_sound(VoiceId(id), None, volume, pitch);
        Ok(true)
    });
    function!("voice:move", |_lua, s, _owner: u32, id: u32, x: f64, y: f64, z: f64| {
        let whence = Whence::At(DVec3::new(x, y, z));
        s.world.change_sound(VoiceId(id), Some(whence), None, None);
        Ok(())
    });
    function!("voice:stop", |_lua, s, _owner: u32, id: u32, seconds: Option<f64>| {
        let seconds = seconds.unwrap_or(0.05).clamp(0.0, 3600.0);
        s.world.stop_sound(VoiceId(id), seconds as f32);
        Ok(())
    });

    // Effects.
    function!("read_effect", |lua, s, owner: u32, path: LuaString| {
        let s = &mut *s;
        let Some(source) = s.sources.get_mut(&Owner(owner)) else {
            return no(lua, gone());
        };
        let path = match texts::path(&path) {
            Ok(path) => path,
            Err(why) => return no(lua, why),
        };
        let readers = Readers { sounds: s.sounds.as_deref(), images: s.images.as_deref() };
        match s.world.effects.read(Owner(owner), &source.folder, &path, readers, &source.tuned) {
            Ok(_) => true.into_lua_multi(lua),
            Err((why, places)) => {
                // The plugin loads again when one of them has been put right.
                places.into_iter().for_each(|place| source.watch(place));
                no(lua, why)
            }
        }
    });
    function!("start_effect", |lua,
                               s,
                               owner: u32,
                               path: LuaString,
                               at: [f64; 3],
                               up: Option<[f64; 3]>,
                               way: Option<[f64; 3]>,
                               seed: Option<f64>,
                               values: Table| {
        let path = path.to_string_lossy();
        let mut given = vec![];
        for pair in values.pairs::<LuaString, f64>() {
            let (name, value) = pair?;
            given.push((texts::start(&name, LONGEST_NAME), value as f32));
            // The effect takes fewer, so one of them is a mistake.
            if given.len() > 64 {
                break;
            }
        }
        let up = up.map_or(Vec3::Z, |up| DVec3::from(up).as_vec3());
        let way = way.map_or(up, |way| DVec3::from(way).as_vec3());
        match s.world.start_effect(Owner(owner), &path, at.into(), [up, way], &given, seed) {
            Ok(id) => (id.0 as f64).into_lua_multi(lua),
            Err(why) => no(lua, why),
        }
    });
    function!("set_effect", |lua, s, id: f64, name: LuaString, value: f64| {
        let name = texts::start(&name, LONGEST_NAME);
        match s.world.set_effect(EffectId(id as u64), &name, value as f32) {
            Ok(()) => true.into_lua_multi(lua),
            Err(why) => no(lua, why),
        }
    });
    function!("effect:move", |_lua, s, _owner: u32, id: f64, x: f64, y: f64, z: f64| {
        s.world.effects.show.move_to(EffectId(id as u64), DVec3::new(x, y, z));
        Ok(())
    });
    function!("effect:stop", |_lua, s, _owner: u32, id: f64| {
        s.world.effects.show.stop(EffectId(id as u64));
        Ok(())
    });
    Ok(raw)
}
