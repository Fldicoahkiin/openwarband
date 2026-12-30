//! What plugins want to be heard. Whoever has speakers plays it.
//!
//! Nothing comes back from there: which file of a group is taken, when a voice ends and what number it
//! has are worked out here, from steps. So a step is the same with speakers, without them, and with
//! headphones that are pulled out.

use crate::{BodyId, Ticks, world::Owner};
use glam::DVec3;
use openwarband_words::say;
use std::{
    collections::{BTreeMap, VecDeque},
    path::PathBuf,
};

/// Sounds of which one is picked each time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SoundId(pub u32);

/// One sound that plays. A number is used once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VoiceId(pub u32);

/// Files of one group.
pub const MOST_FILES: usize = 64;
/// Voices at the same time.
pub const MOST_VOICES: usize = 1000;
/// Events that wait for whoever plays them. If nobody does, the oldest go.
const MOST_EVENTS: usize = 10_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Whence {
    Everywhere,
    At(DVec3),
    /// A bone, by its place in the figure. The voice goes where it goes.
    Bone(BodyId, usize),
}

/// How a voice starts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Playing {
    pub whence: Whence,
    pub volume: f32,
    /// 1 as in the file. A step picks one between the two.
    pub pitch: [f32; 2],
    pub looped: bool,
    /// Metres up to which it has its full volume, and from which on it cannot be heard.
    pub near: f32,
    pub far: f32,
    /// The same seed picks the same file and pitch.
    pub seed: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SoundEvent {
    Start {
        voice: VoiceId,
        file: PathBuf,
        whence: Whence,
        volume: f32,
        pitch: f32,
        looped: bool,
        near: f32,
        far: f32,
    },
    Change {
        voice: VoiceId,
        whence: Option<Whence>,
        volume: Option<f32>,
        pitch: Option<f32>,
    },
    /// Fades out over this many seconds.
    Stop {
        voice: VoiceId,
        seconds: f32,
    },
}

#[derive(Debug)]
struct Voice {
    owner: Owner,
    whence: Whence,
    /// Seconds of the file that are left. A loop has no end.
    left: Option<f64>,
    pitch: f32,
}

#[derive(Debug, Default)]
pub struct Sounds {
    groups: BTreeMap<SoundId, (Owner, Vec<PathBuf>)>,
    voices: BTreeMap<VoiceId, Voice>,
    /// What nobody has taken yet, in order.
    events: VecDeque<SoundEvent>,
    /// Voices without a seed so far, in steps and in frames. How many frames there are is not the
    /// same every time.
    dealt: [u64; 2],
}

/// A number from 0 to 1 that looks like chance (SplitMix64 by Steele, Lea and Flood, 2014).
fn chance(state: &mut u64) -> f64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ z >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ z >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((z ^ z >> 31) >> 11) as f64 / (1u64 << 53) as f64
}

impl Sounds {
    pub fn add(&mut self, id: SoundId, owner: Owner, files: Vec<PathBuf>) {
        self.groups.insert(id, (owner, files));
    }

    pub fn remove(&mut self, id: SoundId) {
        self.groups.remove(&id);
    }

    /// Picks a file of a group and a pitch.
    pub fn pick(
        &mut self,
        id: SoundId,
        playing: &Playing,
        in_frame: bool,
    ) -> Option<(PathBuf, f32)> {
        let (_, files) = self.groups.get(&id)?;
        let mut state = playing.seed.unwrap_or_else(|| {
            let dealt = &mut self.dealt[usize::from(in_frame)];
            *dealt += 1;
            *dealt << 1 | u64::from(in_frame)
        });
        let which = (chance(&mut state) * files.len() as f64) as usize;
        let [low, high] = playing.pitch.map(f64::from);
        let pitch = low + (high - low) * chance(&mut state);
        Some((files.get(which)?.clone(), pitch as f32))
    }

    /// Starts a voice with a file that takes so many seconds. The error is a sentence.
    pub fn start(
        &mut self,
        voice: VoiceId,
        owner: Owner,
        (file, pitch): (PathBuf, f32),
        seconds: f64,
        playing: &Playing,
    ) -> Result<(), String> {
        if self.voices.len() >= MOST_VOICES {
            let why = say!(
                "{MOST_VOICES} sounds play already; stop those with loop = true",
                "已经有 {MOST_VOICES} 个声音在响，请停掉 loop = true 的那些"
            );
            return Err(why.to_string());
        }
        let Playing { whence, volume, looped, near, far, .. } = *playing;
        let left = (!looped).then_some(seconds);
        self.voices.insert(voice, Voice { owner, whence, left, pitch });
        let start = SoundEvent::Start { voice, file, whence, volume, pitch, looped, near, far };
        self.tell(start);
        Ok(())
    }

    /// Voices that have ended take no orders. That is no mistake: nobody can tell when they do.
    pub fn change(
        &mut self,
        voice: VoiceId,
        whence: Option<Whence>,
        volume: Option<f32>,
        pitch: Option<f32>,
    ) {
        let Some(known) = self.voices.get_mut(&voice) else { return };
        known.whence = whence.unwrap_or(known.whence);
        known.pitch = pitch.unwrap_or(known.pitch);
        self.tell(SoundEvent::Change { voice, whence, volume, pitch });
    }

    pub fn stop(&mut self, voice: VoiceId, seconds: f32) {
        if self.voices.remove(&voice).is_some() {
            self.tell(SoundEvent::Stop { voice, seconds });
        }
    }

    fn tell(&mut self, event: SoundEvent) {
        if self.events.len() == MOST_EVENTS {
            self.events.pop_front();
        }
        self.events.push_back(event);
    }

    /// Takes voices forward by a step, and lets go of those that have ended.
    pub fn step(&mut self) {
        self.voices.retain(|_, voice| {
            let Some(left) = &mut voice.left else { return true };
            *left -= Ticks::STEP.seconds() * f64::from(voice.pitch);
            *left > 0.0
        });
    }

    pub fn take(&mut self) -> Vec<SoundEvent> {
        self.events.drain(..).collect()
    }

    /// Voices that hang on a bone.
    pub fn carried(&self) -> impl Iterator<Item = (VoiceId, Whence)> {
        let on_bone = |(id, voice): (&VoiceId, &Voice)| {
            matches!(voice.whence, Whence::Bone(..)).then_some((*id, voice.whence))
        };
        self.voices.iter().filter_map(on_bone)
    }

    pub fn drop_owner(&mut self, owner: Owner) {
        self.groups.retain(|_, (o, _)| *o != owner);
        let voices = self.voices.iter().filter(|(_, voice)| voice.owner == owner);
        for voice in voices.map(|(id, _)| *id).collect::<Vec<_>>() {
            self.stop(voice, 0.05);
        }
    }
}
