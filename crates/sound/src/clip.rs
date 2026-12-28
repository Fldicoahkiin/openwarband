//! A sound in memory.

use crate::{Error, Result, decode};

/// Moments in a block.
const BLOCK: usize = 1 << 15;

/// Samples of one sound, for one channel or for two.
///
/// They lie in blocks. One long list would have to move whenever it grows, and need its place twice.
#[derive(Clone, PartialEq)]
pub struct Clip {
    rate: u32,
    channels: usize,
    /// Samples of all channels for each moment, and then for the next. All blocks but the last are
    /// full. 16 bits hold 96 dB, which is more than any room has.
    blocks: Vec<Vec<i16>>,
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
    /// In stereo at 44,100 Hz, three minutes for a small file and 25 for a large one. Half of that for
    /// Vorbis, where every packet counts as if it were a long one.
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
    pub fn new(rate: u32, channels: usize, samples: &[i16]) -> Result<Self> {
        let mut clip = Self::empty(rate, channels)?;
        if !samples.len().is_multiple_of(channels) {
            let count = samples.len();
            return Err(Error::Invalid(format!("{count} samples for {channels} channels")));
        }
        samples.chunks_exact(channels).for_each(|moment| clip.push(moment));
        clip.finish();
        Ok(clip)
    }

    pub(crate) fn empty(rate: u32, channels: usize) -> Result<Self> {
        if !Self::RATES.contains(&rate) {
            return Err(Error::Invalid(format!("it has {rate} samples a second")));
        }
        if !matches!(channels, 1 | 2) {
            return Err(Error::Invalid(format!("a sound with {channels} channels")));
        }
        Ok(Self { rate, channels, blocks: vec![], damage: None })
    }

    /// Adds a moment, with a sample for each channel.
    pub(crate) fn push(&mut self, moment: &[i16]) {
        let full = BLOCK * self.channels;
        match self.blocks.last_mut() {
            Some(block) if block.len() < full => block.extend_from_slice(moment),
            _ => {
                let mut block = Vec::with_capacity(full);
                block.extend_from_slice(moment);
                self.blocks.push(block);
            }
        }
    }

    /// Lets go of the place that the last block did not need.
    pub(crate) fn finish(&mut self) {
        if let Some(block) = self.blocks.last_mut() {
            block.shrink_to_fit();
        }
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

    /// Samples of all channels for the first moment, then for the next.
    pub fn samples(&self) -> impl Iterator<Item = i16> + '_ {
        self.blocks.iter().flatten().copied()
    }

    /// Moments with a sample for each channel.
    pub fn frames(&self) -> usize {
        let last = self.blocks.last().map_or(0, |block| block.len() / self.channels);
        self.blocks.len().saturating_sub(1) * BLOCK + last
    }

    /// The samples of some moments in a row. Before the start and after the end there is silence, or
    /// the other end if it goes round. `room` is for those that do not lie in one piece.
    pub(crate) fn window<'a>(
        &'a self,
        first: i64,
        count: usize,
        round: bool,
        room: &'a mut [i16],
    ) -> &'a [i16] {
        let channels = self.channels;
        if let Ok(first) = usize::try_from(first)
            && let Some(block) = self.blocks.get(first / BLOCK)
            && let Some(rest) = block.get(first % BLOCK * channels..)
            && let Some(all) = rest.get(..count * channels)
        {
            return all;
        }
        let frames = self.frames() as i64;
        let room = &mut room[..count * channels];
        for (n, moment) in room.chunks_exact_mut(channels).enumerate() {
            let at = first + n as i64;
            let at = if round && frames > 0 { at.rem_euclid(frames) } else { at };
            if (0..frames).contains(&at) {
                let at = at as usize;
                let block = &self.blocks[at / BLOCK];
                moment.copy_from_slice(&block[at % BLOCK * channels..][..channels]);
            } else {
                moment.fill(0);
            }
        }
        room
    }

    pub fn seconds(&self) -> f64 {
        self.frames() as f64 / f64::from(self.rate)
    }
}
