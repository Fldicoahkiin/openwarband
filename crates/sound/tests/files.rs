//! Real sound files against another decoder, and files that want to do harm.
//!
//! `WSE3_SOUNDS` names a folder that `tests/reference/sounds.py` has made.

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use wse3_sound::{Clip, Error, Limits};

struct Expected {
    name: String,
    rate: u32,
    channels: usize,
    frames: usize,
    file: Vec<u8>,
    samples: Vec<f32>,
}

fn references() -> impl Iterator<Item = Expected> {
    let folder =
        PathBuf::from(std::env::var_os("WSE3_SOUNDS").expect("WSE3_SOUNDS names a folder"));
    let index = std::fs::read_to_string(folder.join("index.txt")).unwrap();
    let lines: Vec<String> = index.lines().map(str::to_owned).collect();
    assert!(lines.len() > 100, "{} files", lines.len());
    lines.into_iter().map(move |line| {
        let parts: Vec<&str> = line.split(' ').collect();
        let [name, rate, channels, frames] = parts[..] else { panic!("{line}") };
        let samples = std::fs::read(folder.join(format!("{name}.f32"))).unwrap();
        let samples = samples.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
        Expected {
            name: name.into(),
            rate: rate.parse().unwrap(),
            channels: channels.parse().unwrap(),
            frames: frames.parse().unwrap(),
            file: std::fs::read(folder.join(name)).unwrap(),
            samples,
        }
    })
}

/// How far a sample is from the reference, in steps of 16 bits: the most, and the mean square.
fn apart(clip: &Clip, expected: &[f32]) -> (f32, f32) {
    let pairs = clip.samples().iter().zip(expected);
    let steps =
        pairs.map(|(a, b)| (f32::from(*a) - b.clamp(-1.0, 32767.0 / 32768.0) * 32768.0).abs());
    let (most, sum) = steps.fold((0.0f32, 0.0), |(m, s), step| (m.max(step), s + step * step));
    (most, (sum / expected.len() as f32).sqrt())
}

#[test]
#[ignore = "needs WSE3_SOUNDS"]
fn real_files_hold_what_ffmpeg_finds_in_them() {
    let mut wrong = vec![];
    let (mut count, mut worst) = (0, (0.0, String::new()));
    for expected in references() {
        let Expected { name, rate, channels, frames, file, samples } = expected;
        count += 1;
        let clip = match Clip::read(&name, &file, &Limits::default()) {
            Ok(clip) => clip,
            Err(error) => {
                wrong.push(error.to_string());
                continue;
            }
        };
        let (most, mean) = apart(&clip, &samples);
        let same = (clip.rate(), clip.channels(), clip.frames()) == (rate, channels, frames);
        if !same || clip.damage.is_some() || most > 2.0 || mean > 0.6 {
            wrong.push(format!("{name}: {clip:?}, {frames} frames wanted, {most} {mean}"));
        }
        if most > worst.0 {
            worst = (most, name);
        }
    }
    println!("{count} files, the largest difference is {} of 32768 in {}", worst.0, worst.1);
    assert!(wrong.is_empty(), "{} of them:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
#[ignore = "needs WSE3_SOUNDS"]
fn a_file_that_is_cut_off_gives_what_is_there_and_says_so() {
    let names = ["Glass.16.wav", "Glass.constant.mp3", "Glass.16.flac", "music_siege_attempt.ogg"];
    let mut seen = 0;
    for expected in references().filter(|e| names.contains(&&*e.name)) {
        seen += 1;
        let half = &expected.file[..expected.file.len() / 2];
        let clip = Clip::read(&expected.name, half, &Limits::default()).unwrap();
        let share = clip.frames() as f64 / expected.frames as f64;
        println!("{} {share:.2} {:?}", expected.name, clip.damage);
        assert!((0.2..0.8).contains(&share), "{} {share}", expected.name);
        // MP3 has no mark for its end, so nobody can tell.
        assert_eq!(clip.damage.is_some(), !expected.name.ends_with(".mp3"), "{}", expected.name);
    }
    assert_eq!(seen, 4);
}

/// Reads something that nobody should have to wait for.
fn quickly(what: &str, bytes: &[u8]) -> Result<Clip, Error> {
    let start = Instant::now();
    let answer = Clip::read(what, bytes, &Limits::default());
    let took = start.elapsed();
    println!(
        "{what}: {} bytes, {took:.2?}, {:?}",
        bytes.len(),
        answer.as_ref().map(|c| c.frames())
    );
    assert!(took < Duration::from_secs(5), "{what} took {took:?}");
    answer
}

const MEGABYTE: usize = 1 << 20;

fn repeated(start: &[u8], part: &[u8]) -> Vec<u8> {
    start.iter().chain(part.iter().cycle()).copied().take(MEGABYTE).collect()
}

#[test]
fn a_megabyte_of_the_same_mark_is_refused_at_once() {
    let marks: [(&str, &[u8]); 11] = [
        ("OggS", b"OggS"),
        ("OggS and zeros", b"OggS\0\x02\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0"),
        ("OggS and a line", b"OggS\0\x02\0\0\0\0\0\0\0\0\x01\0\0\0\0\0\0\0\0\0\0\0\x01\x1ea"),
        ("fLaC", b"fLaC"),
        ("fLaC with empty blocks", b"fLaC\x01\0\0\0"),
        ("ID3", b"ID3\x04\0\0\0\0\0\0"),
        ("MP3 marks", &[0xff, 0xfb]),
        ("MP3 heads", &[0xff, 0xfb, 0x90, 0x00]),
        ("MP3 heads of short frames", &[0xff, 0xf3, 0x10, 0xc0, 0, 0, 0]),
        ("WAV with lists", b"LIST\x04\0\0\0INFO"),
        ("WAV with empty parts", b"abcd\0\0\0\0"),
    ];
    for (name, mark) in marks {
        let start: &[u8] = if name.starts_with("WAV") { b"RIFF\xff\xff\xff\x7fWAVE" } else { b"" };
        assert!(quickly(name, &repeated(start, mark)).is_err(), "{name}");
    }
}

/// The check of a FLAC frame: the remainder of a division, `bits` wide.
fn check(bytes: &[u8], bits: u32, by: u32) -> u32 {
    let top = 1 << (bits - 1);
    bytes.iter().fold(0, |sum, b| {
        (0..8).fold(sum ^ u32::from(*b) << (bits - 8), |sum, _| {
            let next = sum << 1;
            (if sum & top != 0 { next ^ by } else { next }) & ((1u64 << bits) - 1) as u32
        })
    })
}

/// FLAC frames of 65,535 moments and eight channels in which nothing happens, 35 bytes each.
fn silence(count: u32) -> Vec<u8> {
    let mut out = b"fLaC\x80\0\0\x22".to_vec();
    out.extend([0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0]);
    // 48,000 Hz, eight channels, 16 bits, an unknown length, no checksum.
    out.extend((48_000u64 << 44 | 7 << 41 | 15 << 36).to_be_bytes());
    out.extend([0; 16]);
    for number in 0..count {
        let mut frame = vec![0xff, 0xf8, 0x7a, 0x78];
        match number {
            0..0x80 => frame.push(number as u8),
            0x80..0x800 => frame.extend([0xc0 | number >> 6, 0x80 | number & 63].map(|b| b as u8)),
            _ => frame.extend(
                [0xe0 | number >> 12, 0x80 | number >> 6 & 63, 0x80 | number & 63].map(|b| b as u8),
            ),
        }
        frame.extend(65_534u16.to_be_bytes());
        frame.push(check(&frame, 8, 0x07) as u8);
        (0..8).for_each(|_| frame.extend([0, 0, 0]));
        frame.extend((check(&frame, 16, 0x8005) as u16).to_be_bytes());
        out.extend(frame);
    }
    out
}

#[test]
fn silence_that_unpacks_to_gigabytes_is_refused() {
    // One second and a third of it is a sound like any other.
    assert_eq!(quickly("short silence", &silence(1)).unwrap().frames(), 65_535);
    let bytes = silence(30_000);
    assert!(bytes.len() < MEGABYTE * 11 / 10);
    let error = quickly("30 GB of silence", &bytes).unwrap_err();
    assert!(matches!(error, Error::TooLarge { .. }), "{error}");
}

#[test]
fn a_wave_that_says_too_much_about_itself_is_an_error() {
    let head = |channels: u16, rate: u32, bits: u16, size: u32| {
        let block = channels.wrapping_mul(bits / 8);
        let mut out = b"RIFF\xff\xff\xff\x7fWAVEfmt \x10\0\0\0\x01\0".to_vec();
        out.extend(channels.to_le_bytes());
        out.extend(rate.to_le_bytes());
        out.extend(rate.wrapping_mul(u32::from(block)).to_le_bytes());
        out.extend(block.to_le_bytes());
        out.extend(bits.to_le_bytes());
        out.extend(b"data");
        out.extend(size.to_le_bytes());
        out.extend([0; 4000]);
        out
    };
    assert_eq!(quickly("as it should be", &head(2, 44_100, 16, 4000)).unwrap().frames(), 1000);
    // What is there is taken, whatever the number says.
    let clip = quickly("too long", &head(2, 44_100, 16, 0x7000_0000)).unwrap();
    assert!((900..=1000).contains(&clip.frames()) && clip.damage.is_some(), "{clip:?}");
    for (channels, rate, bits) in [
        (65_535, 44_100, 16),
        (0, 44_100, 16),
        (2, 0, 16),
        (2, u32::MAX, 16),
        (2, 44_100, 0),
        (2, 44_100, 65_535),
        (9, 44_100, 8),
    ] {
        let what = format!("{channels} channels {rate} Hz {bits} bits");
        assert!(quickly(&what, &head(channels, rate, bits, 4000)).is_err(), "{what}");
    }
}
