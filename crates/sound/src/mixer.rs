//! Voices around a listener, turned into samples for two ears.
//!
//! Nothing here sets memory aside, waits or looks at a clock once a mixer is made, so it can run on
//! the thread that feeds the sound card. What it no longer needs it hands back instead of freeing it.

mod kernel;

use crate::Clip;
use glam::Vec3;
use kernel::{Kernels, TAPS};
use std::sync::Arc;

/// Voices that sound at the same time. The next one takes the place of the quietest.
pub const MOST_VOICES: usize = 96;
/// Moments between two looks at volume, pitch and place. They change evenly in between.
const BLOCK: usize = 32;
/// Seconds in which a change is mostly done.
const PACE: f32 = 0.008;
/// The shortest end of a voice that is stopped. A cut would click.
const SHORTEST_FADE: f32 = 0.004;
/// Seconds after which half of the limiter's grip is gone.
const LET_GO: f32 = 0.15;
const PITCHES: (f32, f32) = (0.02, 16.0);

/// Whoever makes a voice picks its number. A number is used once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VoiceId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// Nowhere in particular, such as music and menus.
    Everywhere,
    /// In the world, in metres.
    At(Vec3),
}

/// The ears.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Listener {
    pub place: Vec3,
    /// Towards the right ear, one metre long.
    pub right: Vec3,
}

impl Default for Listener {
    fn default() -> Self {
        Self { place: Vec3::ZERO, right: Vec3::X }
    }
}

#[derive(Clone, Debug)]
pub struct Start {
    pub voice: VoiceId,
    pub clip: Arc<Clip>,
    pub place: Place,
    /// 1 as in the file.
    pub volume: f32,
    /// 1 as in the file, 2 twice as fast and an octave higher.
    pub pitch: f32,
    /// Starts again at the end until it is stopped.
    pub looped: bool,
    /// Up to this many metres it is as loud as `volume` says. Twice as far away it is half as loud.
    pub near: f32,
    /// From here on it cannot be heard.
    pub far: f32,
}

impl Start {
    pub fn new(voice: VoiceId, clip: Arc<Clip>) -> Self {
        let place = Place::Everywhere;
        Self { voice, clip, place, volume: 1.0, pitch: 1.0, looped: false, near: 2.0, far: 80.0 }
    }
}

/// What is not given stays as it is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Change {
    pub place: Option<Place>,
    pub volume: Option<f32>,
    pub pitch: Option<f32>,
}

/// Orders about voices that have ended or never were do nothing.
#[derive(Clone, Debug)]
pub enum Command {
    Listen(Listener),
    Start(Start),
    Change(VoiceId, Change),
    /// Fades out over this many seconds.
    Stop(VoiceId, f32),
    StopAll(f32),
    /// Of everything together.
    Volume(f32),
}

struct Voice {
    start: Start,
    /// Where in the clip the next sample lies, in its frames.
    at: f64,
    /// Frames of the clip for each frame that comes out.
    step: f32,
    /// Shares of the ears.
    gains: [f32; 2],
    /// What is left of a voice that was stopped, from 1 to 0, and how much goes in each block.
    left: f32,
    fade: f32,
}

pub struct Mixer {
    rate: u32,
    listener: Listener,
    volume: f32,
    voices: Vec<Voice>,
    /// Clips that nobody plays any more, see [`Self::spent`].
    spent: Vec<Arc<Clip>>,
    kernels: Kernels,
    /// Two samples for each moment of a block, and how many moments have been taken.
    block: [[f32; 2]; BLOCK],
    taken: usize,
    /// The loudest sample, as far as it is still felt.
    peak: f32,
}

fn sound(value: f32, fallback: f32) -> f32 {
    if value.is_finite() { value } else { fallback }
}

impl Mixer {
    /// `rate` is that of the samples which come out, for a second.
    pub fn new(rate: u32) -> Self {
        Self {
            rate: rate.clamp(*Clip::RATES.start(), *Clip::RATES.end()),
            listener: Listener::default(),
            volume: 1.0,
            voices: Vec::with_capacity(MOST_VOICES),
            spent: Vec::with_capacity(MOST_VOICES * 2),
            kernels: Kernels::new(),
            block: [[0.0; 2]; BLOCK],
            taken: BLOCK,
            peak: 1.0,
        }
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// For another device. Voices go on where they are.
    pub fn set_rate(&mut self, rate: u32) {
        self.rate = rate.clamp(*Clip::RATES.start(), *Clip::RATES.end());
        for i in 0..self.voices.len() {
            self.voices[i].step = self.step(&self.voices[i].start);
        }
    }

    /// Voices that sound.
    pub fn voices(&self) -> usize {
        self.voices.len()
    }

    /// Clips that are not played any more. Whoever takes them out frees them, perhaps.
    pub fn spent(&mut self) -> impl Iterator<Item = Arc<Clip>> + '_ {
        self.spent.drain(..)
    }

    fn step(&self, start: &Start) -> f32 {
        let pitch = sound(start.pitch, 1.0).clamp(PITCHES.0, PITCHES.1);
        (f64::from(start.clip.rate()) / f64::from(self.rate) * f64::from(pitch)) as f32
    }

    /// How loud each ear hears a voice.
    fn gains(&self, start: &Start) -> [f32; 2] {
        let volume = sound(start.volume, 0.0).max(0.0) * self.volume;
        let Place::At(place) = start.place else { return [volume; 2] };
        let way = place - self.listener.place;
        let distance = sound(way.length(), f32::MAX);
        let near = sound(start.near, 1.0).max(0.01);
        let far = sound(start.far, near).max(near);
        if distance >= far {
            return [0.0; 2];
        }
        // Falls with the distance, and to nothing at the end.
        let edge = 1.0 - (distance / far).powi(4);
        let loud = volume * near / distance.max(near) * edge * edge;
        // Things right at the head are in the middle.
        let side = way.dot(self.listener.right) / distance.max(near.min(0.5));
        // The same power wherever it comes from. The far ear hears a little even from the side.
        let angle = (1.0 + 0.8 * sound(side, 0.0).clamp(-1.0, 1.0)) * std::f32::consts::FRAC_PI_4;
        [angle.cos(), angle.sin()].map(|share| share * std::f32::consts::SQRT_2 * loud)
    }

    pub fn apply(&mut self, command: Command) {
        match command {
            Command::Listen(listener) => {
                if listener.place.is_finite() && listener.right.is_finite() {
                    self.listener = listener;
                }
            }
            Command::Start(start) => self.start(start),
            Command::Change(id, change) => {
                let Some(voice) = self.voices.iter_mut().find(|v| v.start.voice == id) else {
                    return;
                };
                let Change { place, volume, pitch } = change;
                let start = &mut voice.start;
                start.place = place.unwrap_or(start.place);
                start.volume = volume.unwrap_or(start.volume);
                start.pitch = pitch.unwrap_or(start.pitch);
            }
            Command::Stop(id, seconds) => {
                let fade = self.fade(seconds);
                self.voices.iter_mut().filter(|v| v.start.voice == id).for_each(|v| v.stop(fade));
            }
            Command::StopAll(seconds) => {
                let fade = self.fade(seconds);
                self.voices.iter_mut().for_each(|v| v.stop(fade));
            }
            Command::Volume(volume) => self.volume = sound(volume, 1.0).max(0.0),
        }
    }

    fn fade(&self, seconds: f32) -> f32 {
        BLOCK as f32 / (sound(seconds, 0.0).max(SHORTEST_FADE) * self.rate as f32)
    }

    fn start(&mut self, start: Start) {
        if start.clip.frames() == 0 || self.spent.len() == self.spent.capacity() {
            return self.retire(start.clip);
        }
        let voice = Voice {
            at: 0.0,
            step: self.step(&start),
            gains: self.gains(&start),
            left: 1.0,
            fade: 0.0,
            start,
        };
        if self.voices.len() < MOST_VOICES {
            return self.voices.push(voice);
        }
        let quietest = (0..self.voices.len())
            .min_by(|&a, &b| self.voices[a].loudness().total_cmp(&self.voices[b].loudness()));
        let Some(quietest) = quietest else { return };
        if self.voices[quietest].loudness() < voice.loudness() {
            let old = std::mem::replace(&mut self.voices[quietest], voice);
            self.retire(old.start.clip);
        } else {
            self.retire(voice.start.clip);
        }
    }

    /// Keeps a clip for [`Self::spent`]. If nobody has asked for long, it is freed here after all.
    fn retire(&mut self, clip: Arc<Clip>) {
        if self.spent.len() < self.spent.capacity() {
            self.spent.push(clip);
        }
    }

    /// The next samples, left and right for each moment.
    pub fn render(&mut self, out: &mut [[f32; 2]]) {
        for frame in out {
            if self.taken == BLOCK {
                self.next_block();
                self.taken = 0;
            }
            *frame = self.block[self.taken];
            self.taken += 1;
        }
    }

    fn next_block(&mut self) {
        self.block = [[0.0; 2]; BLOCK];
        let pace = 1.0 - (-(BLOCK as f32) / (PACE * self.rate as f32)).exp();
        let mut i = 0;
        while i < self.voices.len() {
            let goal = self.gains(&self.voices[i].start);
            let step = self.step(&self.voices[i].start);
            let voice = &mut self.voices[i];
            let left = (voice.left - voice.fade).max(0.0);
            let ease = |from: f32, to: f32| {
                let next = from + (to - from) * pace;
                if (to - next).abs() < 1e-5 { to } else { next }
            };
            let gains = [0, 1].map(|ear| ease(voice.gains[ear], goal[ear]));
            let from = voice.gains.map(|gain| gain * voice.left);
            let to = gains.map(|gain| gain * left);
            let goes_on =
                voice.add(&self.kernels, ease(voice.step, step), from, to, &mut self.block);
            (voice.gains, voice.left) = (gains, left);
            if goes_on && left > 0.0 {
                i += 1;
            } else {
                let voice = self.voices.swap_remove(i);
                self.retire(voice.start.clip);
            }
        }
        // Nothing may be louder than 1. What is too loud pulls everything down, and it comes back
        // slowly enough not to be heard as a wobble.
        let let_go = 0.5f32.powf(1.0 / (LET_GO * self.rate as f32));
        for frame in &mut self.block {
            let loud = frame[0].abs().max(frame[1].abs());
            self.peak = (self.peak * let_go).max(loud).max(1.0);
            *frame = frame.map(|sample| sample / self.peak);
        }
    }
}

impl Voice {
    fn loudness(&self) -> f32 {
        self.gains[0].max(self.gains[1]) * self.left
    }

    fn stop(&mut self, fade: f32) {
        self.fade = self.fade.max(fade);
    }

    /// Adds a block, with shares of the ears and a step that change evenly. The answer is whether
    /// there is more to come.
    fn add(
        &mut self,
        kernels: &Kernels,
        step: f32,
        from: [f32; 2],
        to: [f32; 2],
        out: &mut [[f32; 2]; BLOCK],
    ) -> bool {
        let clip = &*self.start.clip;
        let (frames, wide) = (clip.frames(), clip.channels() == 2);
        let slope = |a: f32, b: f32| (b - a) / BLOCK as f32;
        let climb = [slope(from[0], to[0]), slope(from[1], to[1])];
        let quicker = slope(self.step, step);
        let silent = from == [0.0; 2] && to == [0.0; 2];
        // From a place in the world both channels come as one.
        let apart = wide && self.start.place == Place::Everywhere;
        let table = kernels.for_step(self.step.max(step));
        for (n, frame) in out.iter_mut().enumerate() {
            let whole = self.at.floor();
            if !silent {
                let shares = table.at((self.at - whole) as f32);
                let first = whole as i64 - (TAPS as i64 / 2 - 1);
                let heard = heard(clip.samples(), frames, wide, first, self.start.looped, &shares);
                let sides = if apart {
                    heard
                } else if wide {
                    [(heard[0] + heard[1]) * 0.5; 2]
                } else {
                    [heard[0]; 2]
                };
                for ear in 0..2 {
                    frame[ear] += sides[ear] * (from[ear] + climb[ear] * n as f32);
                }
            }
            self.at += f64::from(self.step + quicker * n as f32);
            if self.start.looped {
                if self.at >= frames as f64 {
                    self.at %= frames as f64;
                }
            } else if self.at >= (frames + TAPS / 2) as f64 {
                return false;
            }
        }
        self.step = step;
        true
    }
}

/// What the samples around a place add up to, for each channel.
fn heard(
    samples: &[i16],
    frames: usize,
    wide: bool,
    first: i64,
    looped: bool,
    shares: &[f32; TAPS],
) -> [f32; 2] {
    const SCALE: f32 = 1.0 / 32768.0;
    let channels = if wide { 2 } else { 1 };
    let mut window = [0i16; TAPS * 2];
    let inside = first >= 0 && first as usize + TAPS <= frames;
    let window = if inside {
        &samples[first as usize * channels..][..TAPS * channels]
    } else {
        for tap in 0..TAPS {
            let at = first + tap as i64;
            let at = if looped { at.rem_euclid(frames as i64) } else { at };
            if (0..frames as i64).contains(&at) {
                for channel in 0..channels {
                    window[tap * channels + channel] = samples[at as usize * channels + channel];
                }
            }
        }
        &window[..TAPS * channels]
    };
    let mut sum = [0.0f32; 2];
    if wide {
        for (pair, share) in window.as_chunks::<2>().0.iter().zip(shares) {
            sum[0] += f32::from(pair[0]) * share;
            sum[1] += f32::from(pair[1]) * share;
        }
    } else {
        for (sample, share) in window.iter().zip(shares) {
            sum[0] += f32::from(*sample) * share;
        }
    }
    sum.map(|v| v * SCALE)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn mono(samples: impl IntoIterator<Item = f32>) -> Arc<Clip> {
        let samples = samples.into_iter().map(|v| (v * 32767.0).round() as i16).collect();
        Arc::new(Clip::new(RATE, 1, samples).unwrap())
    }

    fn tone(hertz: f32, seconds: f32, loud: f32) -> Arc<Clip> {
        let turn = std::f32::consts::TAU * hertz / RATE as f32;
        mono((0..(seconds * RATE as f32) as usize).map(|n| (n as f32 * turn).sin() * loud))
    }

    fn start(voice: u64, clip: &Arc<Clip>) -> Start {
        Start::new(VoiceId(voice), clip.clone())
    }

    fn at(x: f32, y: f32) -> Place {
        Place::At(Vec3::new(x, y, 0.0))
    }

    fn hear(mixer: &mut Mixer, seconds: f32) -> Vec<[f32; 2]> {
        let mut out = vec![[0.0; 2]; (seconds * mixer.rate() as f32) as usize];
        mixer.render(&mut out);
        out
    }

    /// How strong a tone is in one ear: 1 for a sine from -1 to 1.
    fn strength(heard: &[[f32; 2]], ear: usize, hertz: f32) -> f32 {
        let turn = std::f64::consts::TAU * f64::from(hertz) / f64::from(RATE);
        let (mut a, mut b, mut whole) = (0.0, 0.0, 0.0);
        for (n, frame) in heard.iter().enumerate() {
            // A window without edges, so that other tones do not leak in.
            let window = (std::f64::consts::PI * n as f64 / heard.len() as f64).sin().powi(2);
            let value = f64::from(frame[ear]) * window;
            a += value * (turn * n as f64).cos();
            b += value * (turn * n as f64).sin();
            whole += window;
        }
        (2.0 * a.hypot(b) / whole) as f32
    }

    #[test]
    fn a_clip_of_the_same_rate_comes_out_as_it_is() {
        let samples: Vec<i16> = (0..2000).map(|n| (n * 7919 % 60_000 - 30_000) as i16).collect();
        let clip = Arc::new(Clip::new(RATE, 2, samples.clone()).unwrap());
        let mut mixer = Mixer::new(RATE);
        mixer.apply(Command::Start(start(1, &clip)));
        let heard: Vec<i16> =
            hear(&mut mixer, 0.02).iter().flatten().map(|v| (v * 32768.0) as i16).collect();
        assert_eq!(heard, samples[..heard.len()]);
    }

    #[test]
    fn it_does_not_matter_how_many_samples_are_asked_for_at_a_time() {
        let clip = tone(440.0, 1.0, 0.5);
        let play = |sizes: &[usize]| {
            let mut mixer = Mixer::new(44_100);
            mixer.apply(Command::Start(Start {
                pitch: 1.1,
                place: at(3.0, 1.0),
                ..start(1, &clip)
            }));
            let mut out = vec![[0.0; 2]; 4000];
            let mut rest = &mut out[..];
            for size in sizes.iter().cycle() {
                let (now, later) = rest.split_at_mut((*size).min(rest.len()));
                mixer.render(now);
                rest = later;
                if rest.is_empty() {
                    break;
                }
            }
            out
        };
        assert_eq!(play(&[4000]), play(&[1, 31, 480, 7]));
    }

    #[test]
    fn pitch_moves_tones_and_brings_no_others() {
        let clip = tone(9_000.0, 1.0, 0.5);
        let mut mixer = Mixer::new(RATE);
        mixer.apply(Command::Start(Start { pitch: 1.5, ..start(1, &clip) }));
        let heard = hear(&mut mixer, 0.4);
        assert!((strength(&heard, 0, 13_500.0) - 0.5).abs() < 0.02);
        // Three times as fast this one would have 36,000 Hz, which come back as 12,000 if nobody takes
        // care.
        let clip = tone(12_000.0, 1.0, 0.5);
        let mut mixer = Mixer::new(RATE);
        mixer.apply(Command::Start(Start { pitch: 3.0, ..start(1, &clip) }));
        let heard = hear(&mut mixer, 0.2);
        assert!(strength(&heard, 0, 12_000.0) < 0.001);
    }

    #[test]
    fn what_is_to_the_right_is_louder_in_the_right_ear() {
        let clip = tone(500.0, 1.0, 0.25);
        let mut mixer = Mixer::new(RATE);
        // Facing -Y, so that the right is towards -X.
        mixer
            .apply(Command::Listen(Listener { place: Vec3::new(10.0, 0.0, 0.0), right: -Vec3::X }));
        mixer.apply(Command::Start(Start { place: at(8.0, 0.0), ..start(1, &clip) }));
        let heard = hear(&mut mixer, 0.3);
        let [left, right] = [0, 1].map(|ear| strength(&heard, ear, 500.0));
        assert!(right > 5.0 * left && left > 0.02, "{left} {right}");
        // As much power as in the middle.
        assert!((left.hypot(right) - 0.25 * std::f32::consts::SQRT_2).abs() < 0.01);
    }

    #[test]
    fn twice_as_far_away_is_half_as_loud_and_beyond_the_end_is_nothing() {
        let clip = tone(500.0, 1.0, 0.5);
        let loud = |distance: f32| {
            let mut mixer = Mixer::new(RATE);
            let place = at(0.0, distance);
            mixer.apply(Command::Start(Start { place, near: 2.0, far: 1000.0, ..start(1, &clip) }));
            strength(&hear(&mut mixer, 0.3), 0, 500.0)
        };
        assert!((loud(1.0) - 0.5).abs() < 0.01);
        assert!((loud(4.0) - 0.25).abs() < 0.01);
        assert!((loud(8.0) - 0.125).abs() < 0.01);
        assert_eq!(loud(1000.0), 0.0);
    }

    #[test]
    fn a_voice_ends_by_itself_and_hands_its_clip_back() {
        let clip = tone(500.0, 0.05, 0.5);
        let mut mixer = Mixer::new(RATE);
        mixer.apply(Command::Start(start(1, &clip)));
        hear(&mut mixer, 0.04);
        assert_eq!((mixer.voices(), mixer.spent().count()), (1, 0));
        hear(&mut mixer, 0.02);
        assert_eq!((mixer.voices(), mixer.spent().count()), (0, 1));
        assert_eq!(Arc::strong_count(&clip), 1);
    }

    #[test]
    fn a_loop_goes_on_without_a_seam_until_it_is_stopped() {
        // Ten whole waves.
        let clip = tone(1_000.0, 0.01, 0.5);
        let mut mixer = Mixer::new(RATE);
        mixer.apply(Command::Start(Start { looped: true, ..start(1, &clip) }));
        let heard = hear(&mut mixer, 0.5);
        let steepest = heard.windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold(0.0, f32::max);
        let of_the_tone = 0.5 * std::f32::consts::TAU * 1_000.0 / RATE as f32;
        assert!(steepest < of_the_tone * 1.01, "{steepest}");
        mixer.apply(Command::Stop(VoiceId(1), 0.05));
        hear(&mut mixer, 0.06);
        assert_eq!(mixer.voices(), 0);
    }

    #[test]
    fn stopping_and_changing_do_not_click() {
        let clip = tone(100.0, 1.0, 0.5);
        let mut mixer = Mixer::new(RATE);
        mixer.apply(Command::Start(start(1, &clip)));
        let mut heard = hear(&mut mixer, 0.1025);
        let quieter = Change { volume: Some(0.1), ..Change::default() };
        mixer.apply(Command::Change(VoiceId(1), quieter));
        heard.extend(hear(&mut mixer, 0.1));
        mixer.apply(Command::Stop(VoiceId(1), 0.0));
        heard.extend(hear(&mut mixer, 0.1));
        let steepest = heard.windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold(0.0, f32::max);
        assert!(steepest < 0.01, "{steepest}");
        assert_eq!(heard.last(), Some(&[0.0; 2]));
    }

    #[test]
    fn many_loud_voices_stay_within_what_can_be_played() {
        let clip = tone(300.0, 1.0, 1.0);
        let mut mixer = Mixer::new(RATE);
        (0..32).for_each(|n| mixer.apply(Command::Start(start(n, &clip))));
        let heard = hear(&mut mixer, 0.5);
        let loudest = heard.iter().flatten().fold(0.0f32, |most, v| most.max(v.abs()));
        assert!((0.99..=1.0).contains(&loudest), "{loudest}");
    }

    #[test]
    fn one_voice_too_many_replaces_the_quietest() {
        let clip = tone(300.0, 1.0, 0.1);
        let mut mixer = Mixer::new(RATE);
        for n in 0..MOST_VOICES as u64 {
            let volume = if n == 40 { 0.1 } else { 0.5 };
            mixer.apply(Command::Start(Start { volume, ..start(n, &clip) }));
        }
        mixer.apply(Command::Start(Start { volume: 0.05, ..start(500, &clip) }));
        mixer.apply(Command::Start(Start { volume: 0.4, ..start(501, &clip) }));
        let left: Vec<u64> = mixer.voices.iter().map(|v| v.start.voice.0).collect();
        assert_eq!(left.len(), MOST_VOICES);
        assert!(!left.contains(&40) && !left.contains(&500) && left.contains(&501));
    }

    #[test]
    fn numbers_that_are_none_make_no_noise() {
        let clip = tone(300.0, 1.0, 0.5);
        let mut mixer = Mixer::new(RATE);
        let bad = Start { volume: f32::NAN, place: Place::At(Vec3::NAN), ..start(1, &clip) };
        mixer.apply(Command::Start(bad));
        mixer.apply(Command::Start(Start {
            pitch: f32::INFINITY,
            near: f32::NAN,
            ..start(2, &clip)
        }));
        mixer.apply(Command::Listen(Listener { place: Vec3::NAN, right: Vec3::X }));
        assert!(hear(&mut mixer, 0.1).iter().flatten().all(|v| v.is_finite() && v.abs() <= 1.0));
    }
}
