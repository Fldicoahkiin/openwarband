//! Reads sound files.
//!
//! [Symphonia](https://github.com/pdeljanov/Symphonia) does the decoding. What it does not do is to
//! keep a small file from asking for much: a megabyte of silence in FLAC unpacks to gigabytes, and a
//! codebook of Vorbis that takes 20 bytes in the file takes 16 MB in memory. So everything is counted
//! here before it is kept, and a panic in the decoder is an error like any other.

mod vorbis;

use crate::{Clip, Error, Limits, Result};
use std::panic::{AssertUnwindSafe, catch_unwind};
use symphonia::{
    core::{
        audio::{Channels, GenericAudioBufferRef, Position},
        codecs::audio::AudioDecoderOptions,
        errors::Error as Trouble,
        formats::{FormatReader, TrackType},
        io::{MediaSourceStream, ReadOnlySource},
    },
    default::formats::{FlacReader, MpaReader, OggReader, WavReader},
};

/// Channels of a file at most. More would be a wrong number.
const MOST_CHANNELS: usize = 8;
/// What a packet costs at least, whatever comes out of it.
const PACKET: u64 = 1024;
/// Bytes that a decoder works with for each moment of its longest packet and each channel. Vorbis has
/// five arrays of numbers.
const WORK: u64 = 32;
/// Moments in a packet of MP3.
const MP3: u64 = 1152;
/// Moments in a packet, if the file does not say how many there may be. FLAC cannot have more.
const LONGEST: u64 = 65_536;
/// Packets in a file that may be broken before it is given up.
const MOST_BROKEN: u32 = 64;

/// What a file may still use.
pub struct Budget<'a> {
    name: &'a str,
    left: u64,
}

impl Budget<'_> {
    /// Has to be called before memory is set aside, or much time spent, for a number from the file.
    pub fn spend(&mut self, bytes: u64, what: &str) -> Result<()> {
        match self.left.checked_sub(bytes) {
            Some(left) => self.left = left,
            None => {
                let what = format!("{what} would take {bytes} bytes, and {} are left", self.left);
                return Err(Error::TooLarge { name: self.name.into(), what });
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    Wav,
    Ogg,
    Mp3,
    Flac,
}

/// The format, and where in the file it begins.
fn format(bytes: &[u8]) -> Option<(Format, usize)> {
    let mut at = 0;
    // Titles and pictures that some programs put in front. Nothing in them is needed.
    while let Some([b'I', b'D', b'3', _, _, flags, size @ ..]) = bytes.get(at..at + 10) {
        // Seven bits in each byte.
        let size = size.iter().fold(0, |sum, b| sum << 7 | usize::from(b & 0x7f));
        at += 10 + size + if flags & 0x10 != 0 { 10 } else { 0 };
    }
    let rest = bytes.get(at..)?;
    let format = match rest {
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'A', b'V', b'E', ..] => Format::Wav,
        [b'O', b'g', b'g', b'S', ..] => Format::Ogg,
        [b'f', b'L', b'a', b'C', ..] => Format::Flac,
        // Eleven bits for the start of a frame, then a version that exists and the third layer.
        [0xff, second, ..] if second & 0xe0 == 0xe0 && second & 0x18 != 8 && second & 6 == 2 => {
            Format::Mp3
        }
        _ => return None,
    };
    Some((format, at))
}

pub fn read(name: &str, bytes: &[u8], limits: &Limits) -> Result<Clip> {
    let Some((format, start)) = format(bytes) else {
        let what = "WAV, OGG Vorbis, MP3 and FLAC files are read".into();
        return Err(Error::Unknown { name: name.into(), what });
    };
    let Limits { base, ratio, most } = *limits;
    let left = (bytes.len() as u64).saturating_mul(ratio).max(base).min(most);
    let budget = Budget { name, left };
    let done = catch_unwind(AssertUnwindSafe(|| unpack(format, &bytes[start..], budget)));
    // Checks within the decoder that a file can fail.
    done.unwrap_or_else(|_| {
        Err(Error::Damaged { name: name.into(), what: "the decoder gave up".into() })
    })
}

fn unpack(format: Format, bytes: &[u8], mut budget: Budget) -> Result<Clip> {
    let name = budget.name;
    let damaged = |what: String| Error::Damaged { name: name.into(), what };
    let why = |error: &Trouble| match error {
        Trouble::IoError(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => {
            "it ends too early".to_owned()
        }
        error => error.to_string(),
    };
    let trouble = |error: Trouble| match error {
        Trouble::Unsupported(what) => Error::Unknown { name: name.into(), what: what.into() },
        error => damaged(why(&error)),
    };
    let file = std::io::Cursor::new(bytes);
    let stream = MediaSourceStream::new(Box::new(file.clone()), Default::default());
    let options = Default::default();
    let mut damage = None;
    let mut reader: Box<dyn FormatReader> = match format {
        Format::Wav => Box::new(WavReader::try_new(stream, options).map_err(trouble)?),
        Format::Mp3 => Box::new(MpaReader::try_new(stream, options).map_err(trouble)?),
        Format::Flac => Box::new(FlacReader::try_new(stream, options).map_err(trouble)?),
        Format::Ogg => match OggReader::try_new(stream, options) {
            Ok(reader) => Box::new(reader),
            // It looks at the end first. A file that is cut off can still be read from the front.
            Err(error) => {
                damage = Some(why(&error));
                let front = Box::new(ReadOnlySource::new(file));
                let stream = MediaSourceStream::new(front, Default::default());
                Box::new(OggReader::try_new(stream, Default::default()).map_err(trouble)?)
            }
        },
    };
    let known = reader.first_track_known_codec(TrackType::Audio);
    let track = known.ok_or_else(|| Error::Unknown {
        name: name.into(),
        what: "it holds a kind of sound that is not read, such as Opus".into(),
    })?;
    let parameters = track.codec_params.as_ref().and_then(|p| p.audio());
    let parameters = parameters.ok_or_else(|| damaged("it has no sound".into()))?;
    let channels = parameters.channels.as_ref().map_or(0, Channels::count);
    if !(1..=MOST_CHANNELS).contains(&channels) {
        return Err(damaged(format!("it has {channels} channels, or an unknown number")));
    }
    // Everything is taken from the budget before the decoder gets to work, and rather too much than
    // too little.
    let headers = parameters.extra_data.as_deref().unwrap_or_default();
    let longest = match format {
        Format::Ogg => vorbis::longest(headers),
        Format::Mp3 => MP3,
        _ => parameters.max_frames_per_packet.unwrap_or(LONGEST),
    };
    let channels = channels as u64;
    budget.spend(longest.saturating_mul(channels * WORK), "its buffers")?;
    if format == Format::Ogg {
        vorbis::check(headers, &mut budget)?;
    }
    let codecs = symphonia::default::get_codecs();
    let decoder = codecs.make_audio_decoder(parameters, &AudioDecoderOptions::default());
    let mut decoder = decoder.map_err(trouble)?;
    let track = track.id;

    let mut out: Option<(Clip, Mix)> = None;
    let mut broken = 0;
    loop {
        let packet = match reader.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            // What was read up to here is still good.
            Err(error) => {
                damage = Some(why(&error));
                break;
            }
        };
        budget.spend(PACKET, "its sound")?;
        if packet.track_id != track {
            continue;
        }
        // Also what the file says to leave out has to be decoded. Packets of WAV and FLAC know how
        // long they are, and the others are never longer than this.
        let whole = [packet.trim_start, packet.dur, packet.trim_end];
        let whole = whole.iter().fold(0u64, |sum, part| sum.saturating_add(part.get()));
        let paid = match format {
            Format::Ogg | Format::Mp3 => longest.max(whole),
            Format::Wav | Format::Flac => whole,
        };
        budget.spend(paid.saturating_mul(channels * 2), "its sound")?;
        let audio = match decoder.decode(&packet) {
            Ok(audio) => audio,
            Err(error) => {
                broken += 1;
                damage.get_or_insert_with(|| why(&error));
                if broken > MOST_BROKEN {
                    return Err(damaged(damage.unwrap_or_default()));
                }
                continue;
            }
        };
        let spec = audio.spec();
        if audio.frames() as u64 > paid {
            return Err(damaged("a part of it is longer than it says".into()));
        }
        let (clip, mix) = match &mut out {
            Some(out) => out,
            None => {
                let mix = Mix::new(spec.channels());
                let clip = Clip::empty(spec.rate(), mix.wide());
                out.insert((clip.map_err(|error| damaged(error.to_string()))?, mix))
            }
        };
        if (clip.rate(), mix.channels()) != (spec.rate(), spec.channels().count()) {
            damage.get_or_insert_with(|| "its rate or its channels change on the way".into());
            break;
        }
        mix.add(&audio, clip);
    }
    let Some((mut clip, _)) = out.filter(|(clip, _)| clip.frames() > 0) else {
        return Err(damaged(damage.unwrap_or_else(|| "it has no sound".into())));
    };
    clip.finish();
    clip.damage = damage;
    Ok(clip)
}

/// How the channels of a file go into one or two.
struct Mix {
    /// Shares of each channel in left and right. Empty if they stay as they are.
    shares: Vec<[f32; 2]>,
    count: usize,
    /// Kept for its memory.
    whole: Vec<f32>,
}

impl Mix {
    fn new(channels: &Channels) -> Self {
        let count = channels.count();
        let mut shares = vec![];
        if count > 2 {
            const HALF: f32 = std::f32::consts::FRAC_1_SQRT_2;
            let positions = match channels {
                Channels::Positioned(positions) => positions.iter().collect(),
                _ => vec![],
            };
            shares = (0..count)
                .map(|n| match positions.get(n).copied() {
                    Some(p) if p == Position::FRONT_LEFT => [1.0, 0.0],
                    Some(p) if p == Position::FRONT_RIGHT => [0.0, 1.0],
                    Some(p) if p == Position::LFE1 || p == Position::LFE2 => [0.0, 0.0],
                    Some(p) if LEFT.contains(p) => [HALF, 0.0],
                    Some(p) if RIGHT.contains(p) => [0.0, HALF],
                    // In the middle, or nobody says where.
                    _ => [HALF * HALF; 2],
                })
                .collect();
            // The loudest moment stays below the most that a sample can hold.
            let sum = |side: usize| shares.iter().map(|s: &[f32; 2]| s[side]).sum::<f32>();
            let most = sum(0).max(sum(1)).max(1.0);
            shares.iter_mut().flatten().for_each(|share| *share /= most);
        }
        Self { shares, count, whole: vec![] }
    }

    /// Channels of the file.
    fn channels(&self) -> usize {
        self.count
    }

    /// Channels that come out.
    fn wide(&self) -> usize {
        self.count.min(2)
    }

    fn add(&mut self, audio: &GenericAudioBufferRef, out: &mut Clip) {
        self.whole.resize(audio.samples_interleaved(), 0.0);
        audio.copy_to_slice_interleaved(&mut self.whole[..]);
        let sample = |v: f32| (v * 32768.0).round().clamp(-32768.0, 32767.0) as i16;
        for frame in self.whole.chunks_exact(self.count) {
            let mut sides = [0.0; 2];
            if self.shares.is_empty() {
                sides[..frame.len()].copy_from_slice(frame);
            }
            for (value, share) in frame.iter().zip(&self.shares) {
                sides[0] += value * share[0];
                sides[1] += value * share[1];
            }
            out.push(&sides.map(sample)[..self.wide()]);
        }
    }
}

const LEFT: Position = Position::FRONT_LEFT_CENTER
    .union(Position::REAR_LEFT)
    .union(Position::SIDE_LEFT)
    .union(Position::TOP_FRONT_LEFT)
    .union(Position::TOP_REAR_LEFT);
const RIGHT: Position = Position::FRONT_RIGHT_CENTER
    .union(Position::REAR_RIGHT)
    .union(Position::SIDE_RIGHT)
    .union(Position::TOP_FRONT_RIGHT)
    .union(Position::TOP_REAR_RIGHT);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_bytes_tell_the_format() {
        assert_eq!(format(b"RIFF\0\0\0\0WAVEfmt "), Some((Format::Wav, 0)));
        assert_eq!(format(&[0xff, 0xfb, 0x90, 0]), Some((Format::Mp3, 0)));
        // A title of three bytes in front.
        assert_eq!(format(b"ID3\x04\0\0\0\0\0\x03abcfLaC"), Some((Format::Flac, 13)));
        for other in [
            &b"RIFF\0\0\0\0AVI "[..],
            b"\xff\xff",
            b"\xff\xfd",
            b"ID3\x04\0\0\x7f\x7f\x7f\x7f",
            b"",
            b"MZ",
        ] {
            assert_eq!(format(other), None, "{other:?}");
        }
    }
}
