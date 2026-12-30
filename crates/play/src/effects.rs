//! Effects of plugins: their files, and those that run in the world.
//!
//! A file is read once for each loading of a plugin. If it is saved again, the next effect is made
//! from the new one. If there is a mistake in it, it is told once, and the file from before counts.

use crate::{
    Playing, VoiceId, Whence,
    plugin::files,
    scene::Scene,
    tuned::{Tuned, of_file},
    world::Owner,
};
use glam::{DVec3, Vec3};
use openwarband_effects::{
    Around, Effect, EffectId, Heard, Needs, Number, Problem, Show, Start, changed,
};
use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

/// Files of effects that one loading of a plugin may use.
const MOST_FILES: usize = 200;

/// Reads a sound, and answers how many seconds it takes.
type Sounds<'a> = &'a dyn Fn(&Path) -> Result<f64, String>;
/// Reads a picture.
type Images<'a> = &'a dyn Fn(&Path) -> Result<(), String>;

/// Whoever can read what effects need. Without them nothing looks into those files.
#[derive(Clone, Copy, Default)]
pub struct Readers<'a> {
    pub sounds: Option<Sounds<'a>>,
    pub images: Option<Images<'a>>,
}

/// An effect as its file says, and the files that were looked at for it.
struct Read {
    effect: Arc<Effect>,
    /// The numbers that stand in the file, whatever somebody tries instead of them.
    written: Vec<Number>,
    looked: Vec<(PathBuf, Option<SystemTime>)>,
}

#[derive(Default)]
pub struct Effects {
    pub show: Show,
    files: BTreeMap<(Owner, String), Read>,
    /// Seconds of the sounds in them.
    lengths: HashMap<Arc<Path>, f64>,
    voices: HashMap<openwarband_effects::VoiceId, VoiceId>,
    /// Effects without a seed so far, in steps and in frames.
    dealt: [u64; 2],
}

impl std::fmt::Debug for Effects {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_struct("Effects").field("files", &self.files.keys()).finish_non_exhaustive()
    }
}

/// What the particles of effects bump into.
pub struct Ground<'a>(pub &'a Scene);

impl Around for Ground<'_> {
    fn ray(&self, from: DVec3, way: DVec3) -> Option<(f64, Vec3)> {
        self.0.ray(from, way).map(|hit| (hit.share, hit.normal.as_vec3()))
    }
}

/// How a script names a file: the ending may be left out.
fn whole(path: &str) -> String {
    if path.ends_with(".lua") { path.to_owned() } else { format!("{path}.lua") }
}

/// Reads an effect and everything that it needs. `looked` gets the files that decide on the outcome. If
/// the numbers in `tuned` do not fit together, the ones of the file count, or it is a mistake if they
/// `must` be used.
fn read(
    folder: &Path,
    path: &str,
    (tuned, must): (&Tuned, bool),
    readers: Readers,
    looked: &mut Vec<(PathBuf, Option<SystemTime>)>,
    lengths: &mut HashMap<Arc<Path>, f64>,
) -> Result<(Effect, Vec<Number>), Problem> {
    let mut find = |path: &str, line: u32| {
        let found = files::within(folder, path);
        let place = match &found {
            Ok(place) => Some(place.clone()),
            Err(refusal) => refusal.place.clone(),
        };
        looked.extend(place.map(|place| {
            let time = files::changed(&place);
            (place, time)
        }));
        found.map_err(|refusal| Problem::new(line, refusal.why))
    };
    let place = find(path, 0)?;
    let wrong = |why: String| Problem::new(0, format!("{path}: {why}"));
    let size = std::fs::metadata(&place).map_err(|error| wrong(error.to_string()))?.len();
    if size > openwarband_effects::MOST_BYTES as u64 {
        return Err(wrong(format!(
            "it has {size} bytes; {} are the most",
            openwarband_effects::MOST_BYTES
        )));
    }
    let text = std::fs::read(&place).map_err(|error| wrong(error.to_string()))?;
    let text = String::from_utf8(text).map_err(|_| wrong("it is no text in UTF-8".into()))?;
    let mut effect = Effect::parse(path, &text)?;
    let written = std::mem::take(&mut effect.numbers);
    let place = |(name, value): (&str, f64)| {
        written.iter().find(|number| number.name == name).map(|number| (number.at.clone(), value))
    };
    let changes: Vec<_> = of_file(tuned, path).filter_map(place).collect();
    if !changes.is_empty() {
        match Effect::parse(path, &changed(&text, &changes)) {
            Ok(other) => effect = other,
            Err(problem) if must => return Err(problem),
            Err(_) => {}
        }
    }
    for (line, needs, file) in effect.files() {
        let name = file.to_string_lossy().into_owned();
        let place: Arc<Path> = find(&name, line).map_err(|problem| problem.in_file(path))?.into();
        let done = match needs {
            Needs::Sound => readers.sounds.map_or(Ok(0.0), |sounds| sounds(&place)).map(|length| {
                lengths.insert(place.clone(), length);
            }),
            Needs::Image => readers.images.map_or(Ok(()), |images| images(&place)),
        };
        done.map_err(|why| Problem::new(line, format!("{name}: {why}")).in_file(path))?;
        *file = place;
    }
    Ok((effect, written))
}

/// A problem in one line.
fn told(problem: &Problem) -> String {
    let Problem { file, line, what, hint } = problem;
    let place = if file.is_empty() { String::new() } else { format!("{file}:{line}: ") };
    let hint = if hint.is_empty() { String::new() } else { format!(". {hint}") };
    format!("{place}{what}{hint}")
}

impl Effects {
    /// Gets a file ready, unless it is. The error is a sentence, and the files that a mended version
    /// would change.
    pub fn read(
        &mut self,
        owner: Owner,
        folder: &Path,
        path: &str,
        readers: Readers,
        tuned: &Tuned,
    ) -> Result<Arc<Effect>, (String, Vec<PathBuf>)> {
        if let Some(effect) = self.known(owner, path) {
            return Ok(effect);
        }
        let path = whole(path);
        let own = self.files.range((owner, String::new())..).take_while(|(k, _)| k.0 == owner);
        if own.count() >= MOST_FILES {
            let why = format!("{path}: a plugin has at most {MOST_FILES} files of effects");
            return Err((why, vec![]));
        }
        let mut looked = vec![];
        match read(folder, &path, (tuned, false), readers, &mut looked, &mut self.lengths) {
            Ok((effect, written)) => {
                let effect = Arc::new(effect);
                let read = Read { effect: effect.clone(), written, looked };
                self.files.insert((owner, path), read);
                Ok(effect)
            }
            Err(problem) => Err((told(&problem), looked.into_iter().map(|(p, _)| p).collect())),
        }
    }

    /// The effect of a file that has been read.
    pub fn known(&self, owner: Owner, path: &str) -> Option<Arc<Effect>> {
        self.files.get(&(owner, whole(path))).map(|read| read.effect.clone())
    }

    /// The files of a plugin that have been read, with the numbers in them.
    pub fn numbers(&self, owner: Owner) -> impl Iterator<Item = (&str, &[Number])> {
        let own = self.files.iter().filter(move |((o, _), _)| *o == owner);
        own.map(|((_, path), read)| (path.as_str(), &read.written[..]))
    }

    /// Uses other numbers in a file from the next effect on. The error is a sentence, and then nothing
    /// has changed.
    pub fn retune(
        &mut self,
        owner: Owner,
        folder: &Path,
        path: &str,
        readers: Readers,
        tuned: &Tuned,
    ) -> Result<(), String> {
        let Some(known) = self.files.get_mut(&(owner, whole(path))) else { return Ok(()) };
        let mut looked = vec![];
        let read = read(folder, path, (tuned, true), readers, &mut looked, &mut self.lengths);
        let (effect, written) = read.map_err(|problem| told(&problem))?;
        *known = Read { effect: Arc::new(effect), written, looked };
        Ok(())
    }

    /// Reads files again that have changed. `source` finds the folder of a plugin, and the numbers that
    /// are tried in it. The answers are the mistakes in them, with whose they are.
    pub fn refresh<'a>(
        &mut self,
        source: impl Fn(Owner) -> Option<(&'a Path, &'a Tuned)>,
        readers: Readers,
    ) -> Vec<(Owner, Problem)> {
        let mut problems = vec![];
        for ((owner, path), known) in &mut self.files {
            if known.looked.iter().all(|(place, time)| files::changed(place) == *time) {
                continue;
            }
            let Some((folder, tuned)) = source(*owner) else { continue };
            let mut looked = vec![];
            match read(folder, path, (tuned, false), readers, &mut looked, &mut self.lengths) {
                Ok((effect, written)) => {
                    (known.effect, known.written) = (Arc::new(effect), written)
                }
                Err(problem) => problems.push((*owner, problem)),
            }
            // What was looked at before may have been the cause, and may be put right.
            for (place, _) in std::mem::take(&mut known.looked) {
                if !looked.iter().any(|(known, _)| *known == place) {
                    let time = files::changed(&place);
                    looked.push((place, time));
                }
            }
            known.looked = looked;
        }
        problems
    }

    pub fn start(
        &mut self,
        scene: &Scene,
        effect: &Arc<Effect>,
        start: Start,
        seed: Option<u64>,
        in_frame: bool,
    ) -> EffectId {
        let seed = seed.unwrap_or_else(|| {
            let dealt = &mut self.dealt[usize::from(in_frame)];
            *dealt += 1;
            *dealt << 1 | u64::from(in_frame)
        });
        self.show.start(effect, Start { seed, ..start }, &Ground(scene))
    }

    /// What the voices of effects do, for whoever numbers and plays them.
    pub fn heard(&mut self) -> Vec<Voice> {
        let heard = self.show.heard();
        let mut out = Vec::with_capacity(heard.len());
        for heard in heard {
            match heard {
                Heard::Start { voice, owner, file, place, volume, pitch, looped, near, far } => {
                    let seconds = self.lengths.get(&file).copied().unwrap_or(0.0);
                    let playing = Playing {
                        whence: Whence::At(place),
                        volume,
                        pitch: [pitch; 2],
                        looped,
                        near,
                        far,
                        seed: None,
                    };
                    let known = looped.then_some(voice);
                    out.push(Voice::Start(known, Owner(owner as u32), file, seconds, playing));
                }
                Heard::Change { voice, place, volume, pitch } => {
                    if let Some(voice) = self.voices.get(&voice) {
                        out.push(Voice::Change(*voice, place, volume, pitch));
                    }
                }
                Heard::Stop { voice, seconds } => {
                    if let Some(voice) = self.voices.remove(&voice) {
                        out.push(Voice::Stop(voice, seconds));
                    }
                }
            }
        }
        out
    }

    /// Remembers the number that a voice got which goes on until it is stopped.
    pub fn name(&mut self, voice: openwarband_effects::VoiceId, number: VoiceId) {
        self.voices.insert(voice, number);
    }

    pub fn drop_owner(&mut self, owner: Owner) {
        self.show.clear(u64::from(owner.0));
        self.files.retain(|(o, _), _| *o != owner);
        if self.files.is_empty() {
            self.lengths.clear();
        }
    }
}

/// What happens to a voice.
pub enum Voice {
    Start(Option<openwarband_effects::VoiceId>, Owner, Arc<Path>, f64, Playing),
    Change(VoiceId, DVec3, f32, f32),
    Stop(VoiceId, f32),
}
