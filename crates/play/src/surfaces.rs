//! Surfaces that plugins have written: their files, what wears them, and the values that each has.
//!
//! A file is read once for each loading of a plugin. If it is saved again, whatever wears it gets the
//! new one. If there is a mistake in it, it is told once, and the one from before counts.

use crate::{
    BodyId, ModelId,
    plugin::files,
    tuned::{Tuned, of_file},
    world::{Owner, Phase},
};
use openwarband_surface::{Parameter, SurfaceFile, SurfaceProblem};
use openwarband_words::{Words, say};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

/// Files of surfaces that one loading of a plugin may use, and surfaces on one model.
const MOST_FILES: usize = 200;
const MOST_WORN: usize = 64;

/// What can have a surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Wearer {
    Body(BodyId),
    Model(ModelId),
}

/// A value that a script has set.
#[derive(Clone, Debug)]
struct Value {
    name: String,
    before: Vec<f32>,
    now: Vec<f32>,
    /// The step that `now` belongs to.
    step: u64,
}

/// Numbers that values start with instead of those in the file: the value, which of its numbers, and what
/// it is.
type Starts = Arc<Vec<(String, usize, f32)>>;

/// A surface on a model.
#[derive(Clone, Debug)]
pub struct Worn {
    /// The material that it takes the place of. Nothing for all that have none of their own.
    pub material: Option<String>,
    pub file: Arc<SurfaceFile>,
    path: (Owner, String),
    starts: Starts,
    values: Vec<Value>,
}

impl Worn {
    /// All numbers of its values in a picture that lies `part` of the way from the step before `step`
    /// to `step`, four to a group.
    pub fn numbers(&self, step: u64, part: f64) -> Vec<[f32; 4]> {
        self.numbers_for(&self.file, step, part)
    }

    /// The same as another version of its file orders them, such as one that was there before.
    pub fn numbers_for(&self, file: &SurfaceFile, step: u64, part: f64) -> Vec<[f32; 4]> {
        let mut out = file.start();
        let flat = out.as_flattened_mut();
        for (name, which, value) in &*self.starts {
            if let Some(place) = file.place(name).and_then(|place| place.into_iter().nth(*which)) {
                flat[place] = *value;
            }
        }
        for value in &self.values {
            // The file may have another idea of it since.
            let Some(place) = file.place(&value.name) else { continue };
            if place.len() != value.now.len() {
                continue;
            }
            for ((to, now), before) in flat[place].iter_mut().zip(&value.now).zip(&value.before) {
                let still = value.step != step;
                *to = if still { *now } else { before + (now - before) * part as f32 };
            }
        }
        out
    }
}

#[derive(Debug)]
struct Read {
    file: Arc<SurfaceFile>,
    place: PathBuf,
    time: Option<SystemTime>,
    starts: Starts,
}

/// The names of the numbers that a value starts with: its own, or `ember[2]` for one of several.
pub fn names(parameter: &Parameter) -> impl Iterator<Item = String> {
    let (name, count) = (&parameter.name, parameter.start.len());
    (1..=count).map(move |n| if count == 1 { name.clone() } else { format!("{name}[{n}]") })
}

/// The numbers that are tried for a file, within its limits.
fn starts(file: &SurfaceFile, path: &str, tuned: &Tuned) -> Starts {
    let found = of_file(tuned, path).filter_map(|(wanted, value)| {
        file.parameters.iter().find_map(|parameter| {
            let which = names(parameter).position(|name| name == wanted)?;
            let [least, most] = parameter.range;
            Some((parameter.name.clone(), which, (value as f32).clamp(least, most)))
        })
    });
    Arc::new(found.collect())
}

#[derive(Debug, Default)]
pub struct Surfaces {
    files: BTreeMap<(Owner, String), Read>,
    worn: BTreeMap<Wearer, Vec<Worn>>,
}

/// How a script names a file: the ending may be left out.
fn whole(path: &str) -> String {
    if path.ends_with(".wgsl") { path.to_owned() } else { format!("{path}.wgsl") }
}

/// Why a file cannot be used.
struct Refused {
    problem: SurfaceProblem,
    /// Where it is, for whoever waits until it is mended.
    place: Option<PathBuf>,
}

fn read(folder: &Path, path: &str, tuned: &Tuned) -> Result<Read, Box<Refused>> {
    let refused = |problem, place| Box::new(Refused { problem, place });
    let whole =
        |why: String| SurfaceProblem { line: 0, what: Words::same(why), hint: Words::default() };
    let (place, text) =
        files::read(folder, path).map_err(|refusal| refused(whole(refusal.why), refusal.place))?;
    let time = files::changed(&place);
    let file = match String::from_utf8(text) {
        Ok(text) => SurfaceFile::parse(path, &text),
        Err(_) => Err(whole(say!("it is no text in UTF-8", "不是 UTF-8 文字").to_string())),
    };
    match file {
        Ok(file) => {
            let starts = starts(&file, path, tuned);
            Ok(Read { file: Arc::new(file), place, time, starts })
        }
        Err(problem) => Err(refused(problem, Some(place))),
    }
}

/// A sentence for a problem.
pub fn sentence(problem: &SurfaceProblem) -> String {
    let SurfaceProblem { what, hint, .. } = problem;
    if *hint == Words::default() { what.to_string() } else { format!("{what}. {hint}") }
}

impl Surfaces {
    /// Gets a file ready, unless it is. The error is a sentence, and the file that a mended version
    /// would change.
    pub fn read(
        &mut self,
        owner: Owner,
        folder: &Path,
        path: &str,
        tuned: &Tuned,
    ) -> Result<(), (String, Option<PathBuf>)> {
        let path = whole(path);
        let key = (owner, path.clone());
        if self.files.contains_key(&key) {
            return Ok(());
        }
        let own = self.files.range((owner, String::new())..).take_while(|(k, _)| k.0 == owner);
        if own.count() >= MOST_FILES {
            let why = say!(
                "{path}: a plugin has at most {MOST_FILES} files of surfaces",
                "{path}：一个插件最多用 {MOST_FILES} 个表面文件"
            );
            return Err((why.to_string(), None));
        }
        match read(folder, &path, tuned) {
            Ok(read) => {
                self.files.insert(key, read);
                Ok(())
            }
            Err(refused) => {
                let Refused { problem, place } = *refused;
                let line = if problem.line > 0 { format!(":{}", problem.line) } else { "".into() };
                Err((format!("{path}{line}: {}", sentence(&problem)), place))
            }
        }
    }

    /// The files of a plugin that have been read.
    pub fn files(&self, owner: Owner) -> impl Iterator<Item = (&str, &SurfaceFile)> {
        let own = self.files.iter().filter(move |((o, _), _)| *o == owner);
        own.map(|((_, path), read)| (path.as_str(), &*read.file))
    }

    /// Lets the values of a file start with other numbers, on everything that wears it.
    pub fn retune(&mut self, owner: Owner, path: &str, tuned: &Tuned) {
        let key = (owner, whole(path));
        let Some(known) = self.files.get_mut(&key) else { return };
        known.starts = starts(&known.file, &key.1, tuned);
        for worn in self.worn.values_mut().flatten().filter(|worn| worn.path == key) {
            worn.starts = known.starts.clone();
        }
    }

    /// Reads files again that have changed, and gives them to whatever wears them. `source` finds the
    /// folder of a plugin, and the numbers that are tried in it. The answers are the mistakes in them, with
    /// whose they are and the path.
    pub fn refresh<'a>(
        &mut self,
        source: impl Fn(Owner) -> Option<(&'a Path, &'a Tuned)>,
    ) -> Vec<(Owner, String, SurfaceProblem)> {
        let mut problems = vec![];
        for ((owner, path), known) in &mut self.files {
            let time = files::changed(&known.place);
            if time == known.time {
                continue;
            }
            known.time = time;
            let Some((folder, tuned)) = source(*owner) else { continue };
            match read(folder, path, tuned) {
                Ok(new) => {
                    let worn = self.worn.values_mut().flatten();
                    for worn in worn.filter(|worn| (worn.path.0, &worn.path.1) == (*owner, path)) {
                        (worn.file, worn.starts) = (new.file.clone(), new.starts.clone());
                    }
                    *known = new;
                }
                Err(refused) => problems.push((*owner, path.clone(), refused.problem)),
            }
        }
        problems
    }

    /// Puts a surface on a model, whose file has been read. One that the same material has already is
    /// replaced, with its values.
    pub fn wear(
        &mut self,
        owner: Owner,
        wearer: Wearer,
        path: &str,
        material: Option<String>,
    ) -> Result<(), Words> {
        let path = (owner, whole(path));
        let Some(read) = self.files.get(&path) else {
            return Err(say!("the file of this surface is gone", "这个表面的文件已经不在了"));
        };
        let worn = self.worn.entry(wearer).or_default();
        worn.retain(|old| old.material != material);
        if worn.len() >= MOST_WORN {
            return Err(say!(
                "a model has at most {MOST_WORN} surfaces",
                "一个模型最多有 {MOST_WORN} 个表面"
            ));
        }
        let (file, starts) = (read.file.clone(), read.starts.clone());
        worn.push(Worn { material, file, path, starts, values: vec![] });
        Ok(())
    }

    /// Whether anything on it has a value of this name, or had it before its file was saved again. A script
    /// goes on setting such a value, and it counts again once the file has it back.
    pub fn takes(&self, wearer: Wearer, name: &str) -> bool {
        self.worn(wearer).iter().any(|worn| {
            worn.file.place(name).is_some() || worn.values.iter().any(|value| value.name == name)
        })
    }

    /// The names of all values that it has.
    pub fn names(&self, wearer: Wearer) -> Vec<&str> {
        let files = self.worn(wearer).iter().map(|worn| &worn.file);
        let mut names: Vec<&str> =
            files.flat_map(|file| file.parameters.iter().map(|p| p.name.as_str())).collect();
        names.sort_unstable();
        names.dedup();
        names
    }

    /// Changes a value of every surface on a model that has it. A number beyond its limits counts as the
    /// nearest that is allowed.
    pub fn set(
        &mut self,
        wearer: Wearer,
        name: &str,
        numbers: &[f32],
        (step, phase): (u64, Phase),
    ) -> Result<(), Words> {
        for worn in self.worn.get_mut(&wearer).into_iter().flatten() {
            let Some(parameter) = worn.file.parameters.iter().find(|p| p.name == name) else {
                continue;
            };
            let (count, given) = (parameter.start.len(), numbers.len());
            if count != given {
                return Err(say!(
                    "{name} takes {count} numbers, not {given}",
                    "{name} 要 {count} 个数字，给了 {given} 个"
                ));
            }
            let [least, most] = parameter.range;
            let new: Vec<f32> = numbers.iter().map(|v| v.clamp(least, most)).collect();
            let value = match worn.values.iter().position(|value| value.name == name) {
                Some(known) => &mut worn.values[known],
                None => {
                    let start = parameter.start.clone();
                    let (before, now) = (start.clone(), start);
                    worn.values.push(Value { name: name.to_owned(), before, now, step: u64::MAX });
                    worn.values.last_mut().expect("it was just added")
                }
            };
            if value.now.len() != count {
                value.now = parameter.start.clone();
            }
            if phase == Phase::Step {
                // The last one within a step counts.
                if value.step != step {
                    value.before = std::mem::take(&mut value.now);
                    value.step = step;
                }
            } else {
                // For the picture that is made now.
                value.before.clone_from(&new);
            }
            value.now = new;
        }
        Ok(())
    }

    /// What it wears.
    pub fn worn(&self, wearer: Wearer) -> &[Worn] {
        self.worn.get(&wearer).map_or(&[], Vec::as_slice)
    }

    pub fn remove(&mut self, wearer: Wearer) {
        self.worn.remove(&wearer);
    }

    /// Forgets the files of a loading, and what is on models that are gone.
    pub fn drop_owner(&mut self, owner: Owner, there: impl Fn(Wearer) -> bool) {
        self.files.retain(|(o, _), _| *o != owner);
        self.worn.retain(|wearer, worn| {
            worn.retain(|worn| worn.path.0 != owner);
            !worn.is_empty() && there(*wearer)
        });
    }
}
