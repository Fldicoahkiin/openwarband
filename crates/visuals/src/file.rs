//! `visuals.lua`: the images that steps share, and what happens in which order.

use crate::{
    Preset,
    preset::PRESETS,
    source::{Author, ENGINES, Shape, Source, WRITABLE, Written},
};
use openwarband_surface::{LONGEST, Parameter};
use openwarband_table::{Kind, Problem, Table, Value, Words, meant, parse, say, short};
use std::{io::Read, path::Path};

const FILE: &str = "visuals.lua";
/// Effects of a pack, their steps, and the images that they share.
const MOST_EFFECTS: usize = 32;
const MOST_STEPS: usize = 48;
const MOST_IMAGES: usize = 32;
/// Kinds of props without light.
const MOST_UNLIT: usize = 256;
/// Images that a step can write.
const MOST_WRITTEN: usize = 4;
/// Bytes that all images of a pack may have together, with a picture as large as `LARGE`.
const MOST_BYTES: u64 = 1 << 30;
const LARGE: [u32; 2] = [3840, 2160];
const MOST_EDGE: f64 = 2048.0;
const MOST_LEVELS: f64 = 8.0;
/// Presets of a pack.
const MOST_PRESETS: usize = 32;

pub(crate) type Answer<T> = Result<T, Problem>;

/// What the engine does for a picture, in this order. Steps stand before, after or instead of one of these.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Place {
    /// Draws what the sun sees.
    SunMaps,
    /// Draws what the lamps see.
    LampMaps,
    /// Draws how far away every surface is, where it faces and how it moves.
    Surfaces,
    /// Works out where the sun gets to, from its maps.
    SunLight,
    /// The same for lamps.
    LampLight,
    /// Draws what covers what is behind it, in the light.
    Scene,
    Water,
    /// Leaves, grass and everything else that is not solid.
    Glass,
    /// Flames, smoke and sparks.
    Flames,
    /// Takes the steps from edges, over several pictures.
    Smoothing,
    /// Makes the finished picture.
    Picture,
}

/// The effect of the engine that shows a part of the picture alone.
pub const VIEWS: &str = "views";

impl Place {
    pub const ALL: [(Self, &'static str); 11] = [
        (Self::SunMaps, "sun_maps"),
        (Self::LampMaps, "lamp_maps"),
        (Self::Surfaces, "surfaces"),
        (Self::SunLight, "sun_light"),
        (Self::LampLight, "lamp_light"),
        (Self::Scene, "scene"),
        (Self::Water, "water"),
        (Self::Glass, "glass"),
        (Self::Flames, "flames"),
        (Self::Smoothing, "smoothing"),
        (Self::Picture, "picture"),
    ];
    /// Those that something else can take the place of.
    const REPLACED: [Self; 4] = [Self::SunLight, Self::LampLight, Self::Smoothing, Self::Picture];

    pub fn name(self) -> &'static str {
        Self::ALL[self as usize].1
    }
}

/// When a step runs. Of two at the same time, the one that stands first in the file does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum When {
    Before(Place),
    Instead(Place),
    After(Place),
}

impl When {
    fn place(self) -> Place {
        match self {
            Self::Before(place) | Self::Instead(place) | Self::After(place) => place,
        }
    }

    /// Whether it comes before the engine does what belongs to a place, or right before that.
    pub fn precedes(self, place: Place) -> bool {
        self.order() < (place, 1)
    }

    /// The order in a picture.
    fn order(self) -> (Place, u8) {
        let side = match self {
            Self::Before(_) => 0,
            Self::Instead(_) => 1,
            Self::After(_) => 2,
        };
        (self.place(), side)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFormat {
    R8,
    Rg8,
    Rgba8,
    R16Float,
    Rg16Float,
    Rgba16Float,
    R32Float,
    Rg11b10Float,
}

impl ImageFormat {
    /// The names that WGSL has for them, and bytes of a pixel.
    const ALL: [(Self, &'static str, u64); 8] = [
        (Self::R8, "r8unorm", 1),
        (Self::Rg8, "rg8unorm", 2),
        (Self::Rgba8, "rgba8unorm", 4),
        (Self::R16Float, "r16float", 2),
        (Self::Rg16Float, "rg16float", 4),
        (Self::Rgba16Float, "rgba16float", 8),
        (Self::R32Float, "r32float", 4),
        (Self::Rg11b10Float, "rg11b10ufloat", 4),
    ];

    pub fn wgsl(self) -> &'static str {
        Self::ALL[self as usize].1
    }
}

/// An image that steps of a pack write and read.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub name: String,
    pub format: ImageFormat,
    /// How many times smaller than the picture each edge is, or the edges themselves if it is `fixed`.
    pub size: [u32; 2],
    pub fixed: bool,
    pub levels: u32,
    /// What it held in the picture before can be read as well.
    pub keeps: bool,
    /// What steps read from it in a picture that has not written it, from 0 to 1.
    pub empty: f32,
}

impl Image {
    /// What it takes of the memory, with a picture of this size.
    fn bytes(&self, picture: [u32; 2]) -> u64 {
        let edge = |n: usize| match self.fixed {
            true => self.size[n],
            false => picture[n].div_ceil(self.size[n]),
        };
        let one =
            u64::from(edge(0)) * u64::from(edge(1)) * ImageFormat::ALL[self.format as usize].2;
        // All levels together have a third more than the first one.
        let one = if self.levels > 1 { one * 4 / 3 } else { one };
        // One that keeps what it held takes turns with another.
        if self.keeps { one * 2 } else { one }
    }

    /// Whether an author means this image by a name.
    pub(crate) fn named(&self, name: &str) -> bool {
        let Some(rest) = name.strip_prefix(&*self.name) else { return false };
        let level = || {
            rest.strip_prefix('_')
                .and_then(|n| n.parse().ok())
                .is_some_and(|n: u32| n < self.levels)
        };
        rest.is_empty() || rest == "_before" && self.keeps || self.levels > 1 && level()
    }
}

/// One thing that is done to the picture.
#[derive(Clone, Debug)]
pub struct Step {
    /// The effect and the function, for whoever wants to know how long it takes.
    pub name: String,
    /// The effect that it belongs to.
    pub effect: usize,
    pub when: When,
    /// Images that it fills, of the engine or of the pack.
    pub writes: Vec<String>,
    pub source: Source,
}

/// A file of WGSL with its values.
#[derive(Clone, Debug)]
pub struct Effect {
    /// That of its file.
    pub name: String,
    pub title: Words,
    /// Its file within the folder.
    pub file: String,
    /// It is on until somebody switches it off.
    pub on: bool,
    pub values: Vec<Parameter>,
}

/// A folder, read and checked.
#[derive(Clone, Debug, Default)]
pub struct Pack {
    pub name: Words,
    pub about: Words,
    pub images: Vec<Image>,
    pub effects: Vec<Effect>,
    /// In the order in which they run.
    pub steps: Vec<Step>,
    /// What the engine leaves out.
    pub off: Vec<Place>,
    /// Props whose fires do not light what is around them.
    pub unlit: Vec<String>,
    /// The first is the one to start with.
    pub presets: Vec<Preset>,
}

/// Reads the entries of a table, and refuses those that nobody knows.
pub(crate) struct Fields<'t> {
    pub table: &'t Table,
    line: u32,
    what: Words,
}

impl<'t> Fields<'t> {
    pub fn of(value: &'t Value, what: Words, known: &[&'static str]) -> Answer<Self> {
        let Kind::Table(table) = &value.kind else {
            let found = value.what();
            return Err(Problem::new(
                value.line,
                say!(
                    "{what} is a table, and here is {found}",
                    "{what}要写成表，这里是{found}",
                    what = what
                ),
            ));
        };
        Self::whole(table, value.line, what, known)
    }

    pub fn whole(table: &'t Table, line: u32, what: Words, known: &[&'static str]) -> Answer<Self> {
        if let Some((name, value)) = table.named.iter().find(|(name, _)| !known.contains(&&**name))
        {
            let name = short(name);
            let text = say!("{what} has no `{name}`", "{what}没有 `{name}`", what = what);
            return Err(Problem::new(value.line, text).hint(meant(&name, known.iter().copied())));
        }
        Ok(Self { table, line, what })
    }

    pub fn get(&self, name: &str) -> Option<&'t Value> {
        self.table.get(name).filter(|value| value.kind != Kind::Nothing)
    }

    fn need(&self, name: &str) -> Answer<&'t Value> {
        self.get(name).ok_or_else(|| {
            let what = &self.what;
            Problem::new(
                self.line,
                say!("{what} needs `{name}`", "{what}要写 `{name}`", what = *what),
            )
        })
    }

    /// A text, or one for each language.
    pub fn words(&self, name: &str) -> Answer<Option<Words>> {
        let Some(value) = self.get(name) else { return Ok(None) };
        let text = |value: &Value| match &value.kind {
            Kind::Text(text) => Some(text.chars().take(400).collect::<String>()),
            _ => None,
        };
        let words = match &value.kind {
            Kind::Table(table) => {
                let get = |name| table.get(name).and_then(text);
                let (en, zh) = (get("en"), get("zh"));
                let any = en.clone().or_else(|| zh.clone());
                any.map(|any| Words {
                    en: en.unwrap_or_else(|| any.clone()),
                    zh: zh.unwrap_or(any),
                })
            }
            _ => text(value).map(Words::same),
        };
        words.map(Some).ok_or_else(|| {
            let found = value.what();
            Problem::new(
                value.line,
                say!("`{name}` is a text, and here is {found}", "`{name}` 要写文字，这里是{found}"),
            )
            .hint(say!(
                "Write `{name} = \"…\"`, or `{name} = {{ en = \"…\", zh = \"…\" }}`.",
                "写成 `{name} = \"…\"`，或 `{name} = {{ en = \"…\", zh = \"…\" }}`。"
            ))
        })
    }

    fn number(&self, name: &str, other: f64, limits: [f64; 2]) -> Answer<f64> {
        let Some(value) = self.get(name) else { return Ok(other) };
        let [least, most] = limits;
        match value.kind {
            Kind::Number(number) if (least..=most).contains(&number) => Ok(number),
            _ => {
                let found = value.what();
                Err(Problem::new(
                    value.line,
                    say!(
                        "`{name}` is a number from {least} to {most}, and here is {found}",
                        "`{name}` 要写 {least} 到 {most} 的数字，这里是{found}"
                    ),
                ))
            }
        }
    }

    fn flag(&self, name: &str, other: bool) -> Answer<bool> {
        let Some(value) = self.get(name) else { return Ok(other) };
        match value.kind {
            Kind::Truth(truth) => Ok(truth),
            _ => {
                let found = value.what();
                let what = say!(
                    "`{name}` is true or false, and here is {found}",
                    "`{name}` 只能是 true 或 false，这里是{found}"
                );
                Err(Problem::new(value.line, what))
            }
        }
    }

    pub fn list(&self, name: &str, most: usize) -> Answer<&'t [Value]> {
        let Some(value) = self.get(name) else { return Ok(&[]) };
        let (line, found) = (value.line, value.what());
        match &value.kind {
            Kind::Table(Table { named, listed }) if named.is_empty() && listed.len() <= most => {
                Ok(listed)
            }
            Kind::Table(table) if table.named.is_empty() => {
                let count = table.listed.len();
                Err(Problem::new(
                    line,
                    say!(
                        "`{name}` has {count} entries, and {most} are the most",
                        "`{name}` 有 {count} 项，最多 {most} 项"
                    ),
                ))
            }
            _ => Err(Problem::new(
                line,
                say!(
                    "`{name}` is a list, and here is {found}",
                    "`{name}` 要写成列表，这里是{found}"
                ),
            )
            .hint(say!("Write `{name} = {{ … , … }}`.", "写成 `{name} = {{ … , … }}`。"))),
        }
    }
}

fn text(value: &Value) -> Answer<&str> {
    match &value.kind {
        Kind::Text(text) => Ok(text),
        _ => {
            let found = value.what();
            Err(Problem::new(
                value.line,
                say!(
                    "expected a text in quotation marks, and here is {found}",
                    "这里要写引号里的文字，读到的是{found}"
                ),
            ))
        }
    }
}

/// One of a few names.
fn one_of<T: Copy>(value: &Value, known: &[(T, &'static str)]) -> Answer<T> {
    let name = text(value)?;
    let found = known.iter().find(|(_, known)| *known == name);
    found.map(|(one, _)| *one).ok_or_else(|| {
        let name = short(name);
        Problem::new(value.line, say!("there is no `{name}` here", "这里没有 `{name}`"))
            .hint(meant(&name, known.iter().map(|(_, name)| *name)))
    })
}

/// Names that Windows takes for devices, whatever ending they have.
fn is_device(name: &str) -> bool {
    let numbered = |start| {
        name.strip_prefix(start).is_some_and(|rest| matches!(rest.as_bytes(), [b'0'..=b'9']))
    };
    matches!(name, "con" | "prn" | "aux" | "nul") || numbered("com") || numbered("lpt")
}

/// A name that can stand in WGSL and in file names.
pub(crate) fn is_name(name: &str) -> bool {
    let mut letters = name.bytes();
    letters.next().is_some_and(|b| b.is_ascii_lowercase())
        && name.len() <= LONGEST
        && letters.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// Reads a file of the folder. `path` has names with letters, digits and `_` between slashes, and an ending.
pub(crate) fn read(folder: &Path, path: &str, line: u32, ending: &str) -> Answer<String> {
    let bad = |what: Words| Problem::new(line, what);
    let stem = path.strip_suffix(ending);
    let fits = |part: &str| is_name(part) && !is_device(part);
    if !stem.is_some_and(|stem| stem.split('/').all(fits)) {
        let path = short(path);
        return Err(bad(say!("`{path}` cannot be the name of a file here", "这里不能用 `{path}` 这样的文件名")).hint(say!(
            "A name has small letters, digits and `_`, and ends with `{ending}`, such as `steps/fog{ending}`.",
            "用小写字母、数字和 `_`，以 `{ending}` 结尾，例如 `steps/fog{ending}`。"
        )));
    }
    let mut place = folder.to_owned();
    for part in path.split('/') {
        place.push(part);
        let link =
            std::fs::symlink_metadata(&place).is_ok_and(|about| about.file_type().is_symlink());
        if link {
            return Err(bad(say!(
                "{path} is a link, and only files of the folder itself are read",
                "{path} 是链接，只读文件夹里真正的文件"
            )));
        }
    }
    let failed = |error: std::io::Error| match error.kind() {
        std::io::ErrorKind::NotFound => {
            bad(say!("the folder has no file {path}", "文件夹里没有 {path}"))
        }
        _ => bad(say!("{path}: {error}", "{path}：{error}")),
    };
    // Somebody may put another thing there at any time, so what counts is what has been opened.
    let is_file = |about: std::fs::Metadata| match about.is_file() {
        true => Ok(()),
        false => Err(bad(say!("{path} is no file", "{path} 不是文件"))),
    };
    is_file(std::fs::metadata(&place).map_err(failed)?)?;
    let file = std::fs::File::open(&place).map_err(failed)?;
    is_file(file.metadata().map_err(failed)?)?;
    let most = openwarband_table::MOST_BYTES;
    let mut bytes = vec![];
    file.take(most as u64 + 1).read_to_end(&mut bytes).map_err(failed)?;
    if bytes.len() > most {
        return Err(bad(say!("{path} has more than {most} bytes", "{path} 超过 {most} 字节")));
    }
    String::from_utf8(bytes).map_err(|_| {
        Problem::new(0, say!("the file is not UTF-8", "文件不是 UTF-8 编码"))
            .hint(say!("Save it as UTF-8 in the editor.", "在编辑器里另存为 UTF-8。"))
            .in_file(path)
    })
}

impl Pack {
    /// The pack with one more effect, [`VIEWS`], which shows a part of the picture alone in place of the picture. Its
    /// only value says which.
    pub fn with_views(mut self) -> Answer<Self> {
        let told = |problem: openwarband_surface::SurfaceProblem| {
            Problem::new(problem.line, problem.what).hint(problem.hint).in_file("views.wgsl")
        };
        let author = Author::read(include_str!("views.wgsl"), &[]).map_err(told)?;
        let color = Written {
            name: "color".into(),
            format: ImageFormat::Rgba16Float,
            levels: 1,
            size: [1; 2],
            fixed: false,
            engine: true,
        };
        let source = author.step("shown", &[&color], &[]).map_err(told)?;
        self.steps.push(Step {
            name: format!("{VIEWS}.shown"),
            effect: self.effects.len(),
            when: When::Instead(Place::Picture),
            writes: vec![color.name],
            source,
        });
        self.effects.push(Effect {
            name: VIEWS.into(),
            title: say!("What is seen alone", "单独看"),
            file: String::new(),
            on: false,
            values: author.parameters,
        });
        Ok(self)
    }

    /// Reads a folder with everything in it. The problem names the file and the line.
    pub fn read(folder: &Path) -> Answer<Self> {
        let source = read(folder, FILE, 0, ".lua")?;
        let here = |problem: Problem| match problem.file.is_empty() {
            true => problem.in_file(FILE),
            false => problem,
        };
        let table = parse(&source).map_err(here)?;
        Self::from(folder, &table).map_err(here)
    }

    fn from(folder: &Path, table: &Table) -> Answer<Self> {
        let known = ["name", "about", "images", "effects", "off", "unlit", "presets"];
        let fields = Fields::whole(table, 1, say!("a pack", "画面包"), &known)?;
        let images = images(&fields)?;
        let mut pack = Self {
            name: fields.words("name")?.unwrap_or_default(),
            about: fields.words("about")?.unwrap_or_default(),
            images,
            effects: vec![],
            steps: vec![],
            off: vec![],
            unlit: vec![],
            presets: vec![],
        };
        if pack.name == Words::default() {
            fields.need("name")?;
        }
        for value in fields.list("off", Place::ALL.len())? {
            let place = one_of(value, &Place::ALL)?;
            if matches!(place, Place::Surfaces | Place::Scene | Place::Picture) {
                let name = place.name();
                return Err(Problem::new(
                    value.line,
                    say!("`{name}` cannot be left out", "`{name}` 不能关掉"),
                ));
            }
            pack.off.push(place);
        }
        for value in fields.list("unlit", MOST_UNLIT)? {
            pack.unlit.push(text(value)?.to_owned());
        }
        for value in fields.list("effects", MOST_EFFECTS)? {
            pack.effect(folder, value)?;
        }
        // Those of the same time stay in the order of the file.
        pack.steps.sort_by_key(|step| step.when.order());
        for value in fields.list("presets", MOST_PRESETS)? {
            let name = text(value)?;
            let preset = Preset::read(folder, &format!("{PRESETS}/{name}.lua"), value.line)?;
            preset.check(&pack)?;
            pack.presets.push(preset);
        }
        Ok(pack)
    }

    fn effect(&mut self, folder: &Path, value: &Value) -> Answer<()> {
        let fields =
            Fields::of(value, say!("an effect", "效果"), &["file", "title", "on", "steps"])?;
        let file = fields.need("file")?;
        let path = text(file)?;
        let source = read(folder, path, file.line, ".wgsl")?;
        let name = path.rsplit('/').next().unwrap_or(path).trim_end_matches(".wgsl").to_owned();
        if name == VIEWS || self.effects.iter().any(|effect| effect.name == name) {
            let what = say!("there is an effect `{name}` already", "已经有叫 `{name}` 的效果");
            return Err(Problem::new(file.line, what));
        }
        let told = |problem: openwarband_surface::SurfaceProblem| {
            Problem::new(problem.line, problem.what).hint(problem.hint).in_file(path)
        };
        let author = Author::read(&source, &self.images).map_err(told)?;
        let effect = self.effects.len();
        self.effects.push(Effect {
            title: fields.words("title")?.unwrap_or_else(|| Words::same(&name)),
            file: path.to_owned(),
            on: fields.flag("on", true)?,
            values: author.parameters.clone(),
            name: name.clone(),
        });
        for value in fields.list("steps", MOST_STEPS)? {
            if self.steps.len() == MOST_STEPS {
                let what =
                    say!("a pack has at most {MOST_STEPS} steps", "一个画面包最多 {MOST_STEPS} 步");
                return Err(Problem::new(value.line, what));
            }
            let known = ["run", "before", "after", "instead", "writes"];
            let fields = Fields::of(value, say!("a step", "步骤"), &known)?;
            let run = text(fields.need("run")?)?;
            let when = when(&fields)?;
            let writes = self.writes(&fields, when)?;
            let source = author.step(run, &writes.iter().collect::<Vec<_>>(), &self.images);
            let source = source.map_err(told)?;
            check_reads(value.line, run, when, &writes, &source)?;
            self.steps.push(Step {
                name: format!("{name}.{run}"),
                effect,
                when,
                writes: writes.into_iter().map(|written| written.name).collect(),
                source,
            });
        }
        Ok(())
    }

    /// What a step says that it writes.
    fn writes(&self, fields: &Fields, when: When) -> Answer<Vec<Written>> {
        let list = fields.list("writes", MOST_WRITTEN)?;
        if list.is_empty() {
            return Err(Problem::new(
                fields.line,
                say!("a step has to write an image", "步骤要写明画进哪张图"),
            )
            .hint(say!(
                "Add `writes = {{ \"color\" }}`, or one of `images`.",
                "加上 `writes = {{ \"color\" }}`，或 `images` 里的一张图。"
            )));
        }
        let mut out: Vec<Written> = vec![];
        for value in list {
            let name = text(value)?;
            let engine = |format| Written {
                name: name.into(),
                format,
                levels: 1,
                size: [1; 2],
                fixed: false,
                engine: true,
            };
            let new = match self.images.iter().find(|image| image.name == name) {
                Some(image) => Written {
                    name: name.into(),
                    format: image.format,
                    levels: image.levels,
                    size: image.size,
                    fixed: image.fixed,
                    engine: false,
                },
                None if name == "color" => engine(ImageFormat::Rgba16Float),
                None if WRITABLE.contains(&name) => engine(ImageFormat::Rgba8),
                None => {
                    let known = self.images.iter().map(|image| &*image.name).chain(WRITABLE);
                    let hint = meant(name, known);
                    let name = short(name);
                    return Err(Problem::new(
                        value.line,
                        say!("there is no image `{name}` to write", "没有叫 `{name}` 的图可以写"),
                    )
                    .hint(hint));
                }
            };
            let lit = when.order() < (Place::Scene, 1);
            if new.engine && (name == "color") == lit {
                let what = match lit {
                    true => {
                        say!("`color` is only there after `scene`", "`color` 在 `scene` 之后才有")
                    }
                    false => say!(
                        "`{name}` has to be written before `scene`, which reads it",
                        "`{name}` 要在 `scene` 之前写，`scene` 会读它"
                    ),
                };
                return Err(Problem::new(value.line, what));
            }
            if out.iter().any(|old| old.name == new.name) {
                return Err(Problem::new(
                    value.line,
                    say!("`{name}` stands here twice", "`{name}` 写了两次"),
                ));
            }
            if out.first().is_some_and(|old| (old.size, old.fixed) != (new.size, new.fixed)) {
                return Err(Problem::new(
                    value.line,
                    say!(
                        "images that one step writes have the same size",
                        "同一步写的几张图大小要一样"
                    ),
                ));
            }
            out.push(new);
        }
        Ok(out)
    }

    /// The image of the pack with a name.
    pub fn image(&self, name: &str) -> Option<usize> {
        self.images.iter().position(|image| image.name == name)
    }
}

fn when(fields: &Fields) -> Answer<When> {
    type Make = fn(Place) -> When;
    let kinds: [(&str, Make); 3] =
        [("before", When::Before), ("instead", When::Instead), ("after", When::After)];
    let mut found = kinds.iter().filter_map(|(name, make)| Some((fields.get(name)?, *make, *name)));
    let (Some((value, make, name)), None) = (found.next(), found.next()) else {
        return Err(Problem::new(
            fields.line,
            say!(
                "a step needs one of `before`, `after` and `instead`",
                "步骤要写 `before`、`after`、`instead` 其中一个"
            ),
        )
        .hint(say!("For example `before = \"scene\"`.", "例如 `before = \"scene\"`。")));
    };
    let place = one_of(value, &Place::ALL)?;
    let when = make(place);
    if when.order() < (Place::Surfaces, 2) {
        return Err(Problem::new(
            value.line,
            say!(
                "there is nothing to work with before the end of `surfaces`",
                "`surfaces` 画完之前还没有东西可以用"
            ),
        )
        .hint(say!(
            "Write `after = \"surfaces\"`, or name a place that comes later.",
            "写 `after = \"surfaces\"`，或者写更靠后的位置。"
        )));
    }
    if when.order() > (Place::Picture, 1) {
        return Err(Problem::new(
            value.line,
            say!("nothing can come after the end of the light", "`picture` 开始以后不能再加步骤"),
        )
        .hint(say!(
            "Write `before = \"picture\"`, or `instead = \"picture\"` to make the picture yourself.",
            "写 `before = \"picture\"`，要自己做成最后的画面就写 `instead = \"picture\"`。"
        )));
    }
    if name == "instead" && !Place::REPLACED.contains(&place) {
        let known: Vec<_> = Place::REPLACED.iter().map(|place| place.name()).collect();
        let (known, place) = (known.join(", "), place.name());
        return Err(Problem::new(
            value.line,
            say!("nothing can take the place of `{place}`", "`{place}` 不能换掉"),
        )
        .hint(say!("There are: {known}.", "可以换：{known}。")));
    }
    Ok(when)
}

/// Whether what a step reads is there when it runs.
fn check_reads(
    line: u32,
    run: &str,
    when: When,
    writes: &[Written],
    source: &Source,
) -> Answer<()> {
    for name in source.reads() {
        let color = name == "color";
        if color && when.order() < (Place::Scene, 1) {
            return Err(Problem::new(
                line,
                say!(
                    "`{run}` reads `color`, which is only there after `scene`",
                    "`{run}` 读了 `color`，`scene` 之后才有它"
                ),
            ));
        }
        // The engine takes turns with two images for the picture so far.
        let itself = writes.iter().any(|written| written.name == name);
        if itself && !color {
            return Err(Problem::new(
                line,
                say!(
                    "`{run}` reads `{name}` while it writes it",
                    "`{run}` 写 `{name}` 的同时又读它"
                ),
            )
            .hint(say!("Write into another image first.", "先写进另一张图。")));
        }
    }
    if source.shape == Shape::Compute && writes.iter().any(|written| written.name == "color") {
        return Err(Problem::new(
            line,
            say!(
                "`{run}` writes `color`, so it has to return a colour",
                "`{run}` 写的是 `color`，函数要返回颜色"
            ),
        )
        .hint(say!(
            "Write `fn {run}(p: Pixel) -> vec4f`.",
            "写成 `fn {run}(p: Pixel) -> vec4f`。"
        )));
    }
    if source.shape == Shape::Picture && writes.iter().any(|written| written.levels > 1) {
        return Err(Problem::new(
            line,
            say!(
                "only a function that returns nothing can write an image with levels",
                "有多级的图，只有不返回值的函数能写"
            ),
        )
        .hint(say!(
            "Write every level with textureStore: `image_0`, `image_1` and so on.",
            "用 textureStore 写每一级：`image_0`、`image_1`……"
        )));
    }
    Ok(())
}

fn images(fields: &Fields) -> Answer<Vec<Image>> {
    let Some(value) = fields.get("images") else { return Ok(vec![]) };
    let Kind::Table(table) = &value.kind else {
        let found = value.what();
        return Err(Problem::new(
            value.line,
            say!("`images` is a table, and here is {found}", "`images` 要写成表，这里是{found}"),
        ));
    };
    if table.named.len() > MOST_IMAGES || !table.listed.is_empty() {
        return Err(Problem::new(
            value.line,
            say!(
                "`images` has at most {MOST_IMAGES} entries, each with a name",
                "`images` 最多 {MOST_IMAGES} 项，每项都要有名称"
            ),
        )
        .hint(say!(
            "Write `name = {{ format = \"rgba8unorm\" }}`.",
            "写成 `名称 = {{ format = \"rgba8unorm\" }}`。"
        )));
    }
    let mut out: Vec<Image> = vec![];
    let mut bytes = 0;
    for (name, value) in &table.named {
        if !is_name(name) || ENGINES.contains(&&**name) {
            let name = short(name);
            return Err(Problem::new(
                value.line,
                say!("`{name}` cannot be the name of an image", "图不能叫 `{name}`"),
            )
            .hint(say!(
                "Use small letters, digits and `_`, and no name that the engine has.",
                "用小写字母、数字和 `_`，也不能和引擎的图重名。"
            )));
        }
        let fields = Fields::of(
            value,
            say!("an image", "图"),
            &["format", "size", "levels", "keeps", "empty"],
        )?;
        let formats = ImageFormat::ALL.map(|(format, name, _)| (format, name));
        let format = one_of(fields.need("format")?, &formats)?;
        let (size, fixed) = size(&fields)?;
        let levels = fields.number("levels", 1.0, [1.0, MOST_LEVELS])?.round() as u32;
        let keeps = fields.flag("keeps", false)?;
        let empty = fields.number("empty", 0.0, [0.0, 1.0])? as f32;
        let image = Image { name: name.clone(), format, size, fixed, levels, keeps, empty };
        bytes += image.bytes(LARGE);
        if bytes > MOST_BYTES {
            let ([width, height], mb) = (LARGE, MOST_BYTES >> 20);
            return Err(Problem::new(value.line, say!(
                "all images together take more than {mb} MB with a picture of {width} x {height}",
                "画面是 {width} × {height} 时，全部的图加起来超过 {mb} MB"
            )).hint(say!("Make some of them smaller with `size = 1 / 2`.", "把其中一些用 `size = 1 / 2` 改小。")));
        }
        out.push(image);
    }
    Ok(out)
}

/// `1`, `1 / 2`, `1 / 4` or `1 / 8` of the picture, or a list with width and height.
fn size(fields: &Fields) -> Answer<([u32; 2], bool)> {
    let Some(value) = fields.get("size") else { return Ok(([1; 2], false)) };
    let edge = |value: &Value| match value.kind {
        Kind::Number(edge) if (1.0..=MOST_EDGE).contains(&edge) => Some(edge.round() as u32),
        _ => None,
    };
    let found = match &value.kind {
        Kind::Number(share) => [1u32, 2, 4, 8]
            .into_iter()
            .find(|n| 1.0 / f64::from(*n) == *share)
            .map(|n| ([n; 2], false)),
        Kind::Table(Table { listed, named }) if named.is_empty() => match &listed[..] {
            [across, down] => edge(across).zip(edge(down)).map(|(x, y)| ([x, y], true)),
            _ => None,
        },
        _ => None,
    };
    found.ok_or_else(|| {
        Problem::new(value.line, say!("this is no size of an image", "图的大小不能这样写")).hint(say!(
            "Write 1, 1 / 2, 1 / 4 or 1 / 8 of the picture, or width and height in pixels such as {{ 64, 64 }}.",
            "写画面的 1、1 / 2、1 / 4 或 1 / 8，或者写宽和高的像素数，例如 {{ 64, 64 }}。"
        ))
    })
}
