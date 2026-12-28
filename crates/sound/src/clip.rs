//! A sound in memory.

use crate::{Error, Result, decode};

/// Samples of one sound, for one channel or for two.
#[derive(Clone, PartialEq)]
pub struct Clip {
    rate: u32,
    channels: usize,
    /// One after the other for each moment. 16 bits hold 96 dB, which is more than any room has.
    samples: Vec<i16>,
    /// What is wrong with the file, if only the part before could be read.
    pub damage: Option<String>,
}

/// Bounds for files that nobody has checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Bytes that a sound may unpack to: at least `base`, and at most `most`. Between them, `ratio`
    /// times the size of the file.
    pub base: u64,
    pub ratio: u64,
    pub most: u64,
}

impl Default for Limits {
    /// Three minutes for a small file, 25 for a large one, in stereo at 44,100 Hz.
    fn default() -> Self {
        Self { base: 32 << 20, ratio: 64, most: 256 << 20 }
    }
}

impl std::fmt::Debug for Clip {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let Self { rate, channels, damage, .. } = self;
        write!(f, "Clip {{ {} frames, {rate} Hz, {channels} channels, {damage:?} }}", self.frames())
    }
}

impl Clip {
    /// The slowest and the fastest rate that a clip may have.
    pub const RATES: std::ops::RangeInclusive<u32> = 1_000..=384_000;

    /// Samples of all channels for the first moment, then for the next.
    pub fn new(rate: u32, channels: usize, samples: Vec<i16>) -> Result<Self> {
        if !Self::RATES.contains(&rate) {
            return Err(Error::Invalid(format!("a sound with {rate} samples a second")));
        }
        if !matches!(channels, 1 | 2) || !samples.len().is_multiple_of(channels) {
            let count = samples.len();
            return Err(Error::Invalid(format!("{count} samples for {channels} channels")));
        }
        Ok(Self { rate, channels, samples, damage: None })
    }

    /// Reads a WAV, OGG Vorbis, MP3 or FLAC file. Which one it is, the first bytes tell and not the
    /// name, which is only for messages. More than two channels are mixed down to two.
    pub fn read(name: &str, bytes: &[u8], limits: &Limits) -> Result<Self> {
        decode::read(name, bytes, limits)
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    pub fn samples(&self) -> &[i16] {
        &self.samples
    }

    /// Moments with a sample for each channel.
    pub fn frames(&self) -> usize {
        self.samples.len() / self.channels
    }

    pub fn seconds(&self) -> f64 {
        self.frames() as f64 / f64::from(self.rate)
    }
}
