//! From what plugins want to be heard to the speakers, or into a file.

use anyhow::{Context, Result};
use glam::DVec3;
use openwarband_play::{SoundEvent, World};
use openwarband_sound::{
    Change, Clip, Command, Limits, Listener, Mixer, Place, Speaker, Start, VoiceId,
};
use std::{
    cell::RefCell,
    collections::HashMap,
    fs::File,
    io::{BufWriter, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::SystemTime,
};

/// Bytes that all sounds of all plugins may take together.
const ALL: u64 = 1 << 30;
/// Bytes of one file.
const LARGEST: u64 = 64 << 20;
/// Samples a second in a file that is written.
const RATE: u32 = 48_000;

/// Who listens.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Listening {
    #[default]
    Nobody,
    Speakers,
    /// A WAV file gets what the speakers would.
    File(PathBuf),
}

struct Kept {
    changed: Option<SystemTime>,
    clip: Arc<Clip>,
}

#[derive(Default)]
struct Shelf {
    clips: HashMap<PathBuf, Kept>,
    /// Bytes of them all.
    held: u64,
    /// What went wrong with files that had been read before.
    complaints: Vec<String>,
}

/// Sound files that have been read. A file that was saved again is read again. If that fails, the
/// one from before goes on.
#[derive(Clone, Default)]
pub struct Clips(Rc<RefCell<Shelf>>);

fn size(clip: &Clip) -> u64 {
    (clip.frames() * clip.channels() * 2) as u64
}

fn read(path: &Path, name: &str, left: u64) -> Result<Clip, String> {
    let bytes = (|| {
        let file = File::open(path)?;
        let mut bytes = vec![];
        file.take(LARGEST + 1).read_to_end(&mut bytes)?;
        std::io::Result::Ok(bytes)
    })();
    let bytes = bytes.map_err(|error| format!("{name}: {error}"))?;
    if bytes.len() as u64 > LARGEST {
        return Err(format!("{name} has more than {} MB", LARGEST >> 20));
    }
    let limits = Limits::default();
    let most = limits.most.min(left);
    let limits = Limits { most, base: limits.base.min(most), ..limits };
    Clip::read(name, &bytes, &limits).map_err(|error| error.to_string())
}

impl Clips {
    pub fn load(&self, path: &Path) -> Result<Arc<Clip>, String> {
        let shelf = &mut *self.0.borrow_mut();
        let changed = std::fs::metadata(path).and_then(|about| about.modified()).ok();
        let old = shelf.clips.get_mut(path);
        if let Some(kept) = old.as_ref().filter(|kept| kept.changed == changed) {
            return Ok(kept.clip.clone());
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        match (read(path, &name, ALL.saturating_sub(shelf.held)), old) {
            (Ok(clip), old) => {
                let clip = Arc::new(clip);
                shelf.held += size(&clip);
                shelf.held -= old.map_or(0, |kept| size(&kept.clip));
                if let Some(damage) = &clip.damage {
                    shelf.complaints.push(format!("{name}: only a part can be read: {damage}"));
                }
                shelf.clips.insert(path.to_owned(), Kept { changed, clip: clip.clone() });
                Ok(clip)
            }
            (Err(why), Some(kept)) => {
                kept.changed = changed;
                shelf.complaints.push(format!("{why}. The sound from before goes on."));
                Ok(kept.clip.clone())
            }
            (Err(why), None) => Err(why),
        }
    }

    /// Bytes of all that have been read.
    pub fn bytes(&self) -> u64 {
        self.0.borrow().held
    }

    pub fn complaints(&self) -> Vec<String> {
        std::mem::take(&mut self.0.borrow_mut().complaints)
    }
}

/// Writes down what the speakers would play.
struct Tape {
    mixer: Mixer,
    file: BufWriter<File>,
    /// Moments that have been written.
    frames: u64,
    /// Seconds that have gone by.
    time: f64,
}

impl Tape {
    fn new(path: &Path) -> Result<Self> {
        let file = File::create(path).with_context(|| path.display().to_string())?;
        let mut file = BufWriter::new(file);
        file.write_all(&head(0))?;
        Ok(Self { mixer: Mixer::new(RATE), file, frames: 0, time: 0.0 })
    }

    /// The samples up to the next picture.
    fn go_on(&mut self, seconds: f64) -> Result<()> {
        self.time += seconds;
        let due = (self.time * f64::from(RATE)).round() as u64;
        let mut room = [[0.0; 2]; 256];
        while self.frames < due {
            let count = (due - self.frames).min(room.len() as u64) as usize;
            self.mixer.render(&mut room[..count]);
            for sample in room[..count].as_flattened() {
                self.file.write_all(&((sample * 32767.0).round() as i16).to_le_bytes())?;
            }
            self.frames += count as u64;
        }
        self.mixer.spent().for_each(drop);
        Ok(())
    }

    fn finish(&mut self) -> Result<()> {
        self.file.seek(SeekFrom::Start(0))?;
        self.file.write_all(&head(self.frames))?;
        Ok(self.file.flush()?)
    }
}

/// The start of a WAV file with two channels of 16 bits.
fn head(frames: u64) -> Vec<u8> {
    let size = (frames * 4).min(u64::from(u32::MAX) - 36) as u32;
    let mut out = b"RIFF".to_vec();
    out.extend((size + 36).to_le_bytes());
    out.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    out.extend(RATE.to_le_bytes());
    out.extend((RATE * 4).to_le_bytes());
    out.extend(b"\x04\0\x10\0data");
    out.extend(size.to_le_bytes());
    out
}

enum Output {
    Nobody,
    Speakers(Speaker),
    Tape(Box<Tape>),
}

pub struct Ears {
    clips: Clips,
    output: Output,
    /// Kept for its memory.
    commands: Vec<Command>,
}

impl Ears {
    pub fn new(listening: &Listening, clips: Clips) -> Result<Self> {
        let output = match listening {
            Listening::Nobody => Output::Nobody,
            Listening::Speakers => Output::Speakers(Speaker::new()),
            Listening::File(path) => Output::Tape(Tape::new(path)?.into()),
        };
        Ok(Self { clips, output, commands: vec![] })
    }

    /// Plays what has happened since the last picture. `seconds` go by until the next one.
    pub fn hear(&mut self, world: &mut World, seconds: f64) -> Result<()> {
        let events = world.take_sounds();
        if matches!(self.output, Output::Nobody) {
            return Ok(());
        }
        let view = world.view();
        let (sin, cos) = view.yaw.sin_cos();
        let right = DVec3::new(cos, sin, 0.0).as_vec3();
        self.commands.push(Command::Listen(Listener { place: view.place.as_vec3(), right }));
        let at = |place: Option<DVec3>| {
            place.map_or(Place::Everywhere, |place| Place::At(place.as_vec3()))
        };
        let id = |voice: openwarband_play::VoiceId| VoiceId(u64::from(voice.0));
        for event in events {
            self.commands.push(match event {
                SoundEvent::Start { voice, file, whence, volume, pitch, looped, near, far } => {
                    // It has been read before, so this only looks whether it has changed. If it is
                    // gone, there is nothing to hear.
                    let Ok(clip) = self.clips.load(&file) else { continue };
                    let (voice, place) = (id(voice), at(world.heard_from(whence)));
                    Command::Start(Start { voice, clip, place, volume, pitch, looped, near, far })
                }
                SoundEvent::Change { voice, whence, volume, pitch } => {
                    let place = whence.map(|whence| at(world.heard_from(whence)));
                    Command::Change(id(voice), Change { place, volume, pitch })
                }
                SoundEvent::Stop { voice, seconds } => Command::Stop(id(voice), seconds),
            });
        }
        let carried = world.carried_sounds().map(|(voice, place)| {
            let place = Some(at(Some(place)));
            Command::Change(id(voice), Change { place, ..Change::default() })
        });
        self.commands.extend(carried);
        match &mut self.output {
            Output::Nobody => {}
            Output::Speakers(speaker) => self.commands.drain(..).for_each(|c| speaker.send(c)),
            Output::Tape(tape) => {
                self.commands.drain(..).for_each(|command| tape.mixer.apply(command));
                tape.go_on(seconds)?;
            }
        }
        Ok(())
    }

    /// Ends the file, or tells how it went with the speakers.
    pub fn finish(&mut self) -> Result<()> {
        match &mut self.output {
            Output::Nobody => {}
            Output::Tape(tape) => tape.finish()?,
            Output::Speakers(speaker) => {
                let report = speaker.report();
                match (&report.device, &report.trouble) {
                    (Some(device), _) => println!("sound by {device}, {} Hz", report.rate),
                    (None, Some(trouble)) => println!("{trouble}"),
                    (None, None) => {}
                }
                let mut delays = report.delays;
                delays.sort_by(f32::total_cmp);
                if let (Some(middle), Some(most)) = (delays.get(delays.len() / 2), delays.last()) {
                    let [middle, most] = [middle, most].map(|seconds| seconds * 1e3);
                    println!("a sound is heard after {middle:.0} ms, {most:.0} at most");
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn a_tape_is_a_file_that_can_be_read_again() {
        let path =
            std::env::temp_dir().join(format!("openwarband-tape-{}.wav", std::process::id()));
        let mut tape = Tape::new(&path).unwrap();
        let clip = Arc::new(Clip::new(RATE, 1, &[8000; 4800]).unwrap());
        let place = Place::At(Vec3::ZERO);
        tape.mixer.apply(Command::Start(Start { place, ..Start::new(VoiceId(1), clip) }));
        // Pictures do not fall on whole samples.
        (0..7).for_each(|_| tape.go_on(1.0 / 144.0).unwrap());
        tape.finish().unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let read = Clip::read("tape", &bytes, &Limits::default()).unwrap();
        assert_eq!((read.rate(), read.channels(), read.frames()), (RATE, 2, 2333));
        assert_eq!((read.damage.clone(), read.samples().nth(2000)), (None, Some(8000)));
    }

    #[test]
    fn a_file_that_breaks_leaves_the_sound_from_before() {
        let path =
            std::env::temp_dir().join(format!("openwarband-clip-{}.wav", std::process::id()));
        let write = |bytes: &[u8], seconds: u64| {
            std::fs::write(&path, bytes).unwrap();
            let time = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
            File::options().write(true).open(&path).unwrap().set_modified(time).unwrap();
        };
        let clips = Clips::default();
        assert!(clips.load(&path.with_extension("none")).is_err());
        write(&[head(100), vec![0; 400]].concat(), 1000);
        let first = clips.load(&path).unwrap();
        write(b"RIFF nonsense", 2000);
        assert!(Arc::ptr_eq(&first, &clips.load(&path).unwrap()));
        assert_eq!(clips.complaints().len(), 1);
        // Once is enough.
        assert!(Arc::ptr_eq(&first, &clips.load(&path).unwrap()));
        assert_eq!(clips.complaints().len(), 0);
        write(&[head(200), vec![0; 800]].concat(), 3000);
        assert_eq!(clips.load(&path).unwrap().frames(), 200);
    }
}
