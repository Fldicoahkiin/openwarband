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
    sound::MOST_FILES,
    world::Owner,
};
use glam::{Affine3A, DVec2, DVec3, Quat, Vec3};
use mlua::{IntoLuaMulti, Lua, LuaString, MultiValue, Result, Table, Value};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    fmt::Display,
    path::{Path, PathBuf},
    rc::Rc,
    time::SystemTime,
};
use wse3_effects::EffectId;
use wse3_words::{Words, say};

/// The bones in a model file: their names, and where they start at rest.
pub type Skeleton = Vec<(String, Vec3)>;

/// Reads the bones of a model file. The error is a sentence.
pub type Models = Box<dyn Fn(&Path) -> std::result::Result<Skeleton, String>>;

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
    pub world: World,
    pub log: Vec<Line>,
    /// Errors in functions that one plugin passed to another.
    pub problems: Vec<(Owner, Table)>,
    pub sources: BTreeMap<Owner, Source>,
    pub models: Option<Models>,
    pub sounds: Option<SoundFiles>,
    pub images: Option<ImageFiles>,
    bones: Vec<Bone>,
}

impl Shared {
    /// Reads the files of effects again that have changed. The answers are the mistakes in them, with
    /// whose they are.
    pub fn refresh_effects(&mut self) -> Vec<(Owner, wse3_effects::Problem)> {
        let readers = Readers { sounds: self.sounds.as_deref(), images: self.images.as_deref() };
        let folder = |owner| self.sources.get(&owner).map(|source| source.folder.clone());
        self.world.effects.refresh(folder, readers)
    }
}

/// Where the files of one loading come from, and which of them it has read.
pub struct Source {
    pub id: String,
    pub folder: PathBuf,
    pub read: BTreeMap<PathBuf, Option<SystemTime>>,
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
        if self.read.len() < MOST_WATCHED || self.read.contains_key(&place) {
            let time = files::changed(&place);
            self.read.insert(place, time);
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
        if s.log.len() < MOST_LINES {
            s.log.push(Line { plugin, text: texts::start(&text, LONGEST_LINE) });
        }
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
        let looks = s.world.looks.as_ref();
        let look = looks.and_then(|looks| looks.look(DVec3::new(x, y, g.height), g.normal));
        let soil = looks.and_then(|looks| looks.soil(DVec2::new(x, y)));
        let [red, green, blue] = [0, 1, 2].map(|c| look.map(|look| look.color[c]));
        let DVec3 { x: nx, y: ny, z: nz } = g.normal;
        let seen = (look.map(|look| look.material.0), red, green, blue);
        (g.height, nx, ny, nz, g.material.0, soil.map(|soil| soil.0), seen).into_lua_multi(lua)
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
                              two_sided: bool| {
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
        let part = Part { corners, color, roughness, reflectance, glows, two_sided };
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
        // Bodies of one model share it.
        let known = s
            .world
            .figures()
            .find(|(_, o, f)| *o == Owner(owner) && f.file.as_ref() == Some(&place));
        if let Some((id, _, figure)) = known {
            let places: Vec<_> = figure.rest.iter().map(Vec3::to_array).collect();
            return (id, figure.names.clone(), places).into_lua_multi(lua);
        }
        let Some(models) = &s.models else {
            let why = say!(
                "this program cannot read model files; pass a table with bones and parts",
                "这个程序不能读模型文件，请传一张写明骨头和部件的表"
            );
            return no(lua, why);
        };
        match models(&place) {
            Ok(bones) => {
                let (names, rest): (Vec<_>, Vec<_>) = bones.into_iter().unzip();
                let places: Vec<_> = rest.iter().map(Vec3::to_array).collect();
                let file = Some(place);
                let figure = Figure { names: names.clone(), rest, parts: vec![], file };
                (s.world.add_figure(Owner(owner), figure), names, places).into_lua_multi(lua)
            }
            Err(why) => no(lua, format!("{}: {why}", texts::start(&path, LONGEST_NAME))),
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
        match s.world.effects.read(Owner(owner), &source.folder, &path, readers) {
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
