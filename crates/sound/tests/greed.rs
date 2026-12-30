//! Small files that ask for as much as each format lets them. What reading them takes is counted.

use openwarband_sound::{Clip, Error, Limits};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    time::{Duration, Instant},
};

thread_local! {
    /// Bytes that this thread has now, and the most that it had.
    static HELD: Cell<(isize, isize)> = const { Cell::new((0, 0)) };
}

/// Counts what each thread sets aside. While a list moves to a larger place, it has both.
struct Counting;

fn count(bytes: isize) {
    // A thread that is ending has nothing to count any more.
    let _ = HELD.try_with(|held| {
        let (now, most) = held.get();
        held.set((now + bytes, most.max(now + bytes)));
    });
}

// SAFETY: everything is left to the system's allocator.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size() as isize);
        // SAFETY: as the caller promises.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, place: *mut u8, layout: Layout) {
        count(-(layout.size() as isize));
        // SAFETY: as the caller promises.
        unsafe { System.dealloc(place, layout) }
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

/// What a reader may have besides what is counted: a part of the file, tables of constants, messages.
const BESIDES: isize = 2 << 20;

/// Reads a file, and checks that it takes no more memory than the limits say, and little time.
fn read(what: &str, bytes: &[u8]) -> Result<Clip, Error> {
    let limits = Limits::default();
    let allowed = (bytes.len() as u64 * limits.ratio).clamp(limits.base, limits.most) as isize;
    let before = HELD.get().0;
    HELD.set((before, before));
    let start = Instant::now();
    let answer = Clip::read(what, bytes, &limits);
    let took = start.elapsed();
    let most = HELD.get().1 - before;
    println!(
        "{what}: {} KB take {:.1} of {} MB and {took:.2?}: {}",
        bytes.len() >> 10,
        most as f64 / f64::from(1 << 20),
        allowed >> 20,
        answer.as_ref().map_or_else(ToString::to_string, |clip| format!("{clip:?}")),
    );
    assert!(most <= allowed + BESIDES, "{what} took {most} bytes, {allowed} are allowed");
    assert!(took < Duration::from_secs(60), "{what} took {took:?}");
    answer
}

fn refused(what: &str, bytes: &[u8]) {
    let error = read(what, bytes).unwrap_err();
    assert!(matches!(error, Error::TooLarge { .. }), "{error}");
}

const MEGABYTE: usize = 1 << 20;

/// The remainder of a division by a polynomial, `bits` wide, as checks in files are made.
fn check(bytes: &[u8], bits: u32, by: u32) -> u32 {
    let table: Vec<u32> = (0..256u32)
        .map(|n| {
            (0..8).fold(n << (bits - 8), |sum, _| {
                let next = sum << 1;
                (if sum >> (bits - 1) & 1 == 1 { next ^ by } else { next })
                    & (u32::MAX >> (32 - bits))
            })
        })
        .collect();
    bytes.iter().fold(0, |sum, b| {
        let index = (sum >> (bits - 8) ^ u32::from(*b)) & 0xff;
        (sum << 8 ^ table[index as usize]) & (u32::MAX >> (32 - bits))
    })
}

/// Writes numbers with the lowest bit first, as Vorbis has them.
#[derive(Default)]
struct Bits(Vec<u8>, usize);

impl Bits {
    fn put(&mut self, numbers: &[(u32, u32)]) -> &mut Self {
        for &(value, count) in numbers {
            for n in 0..count {
                if self.1.is_multiple_of(8) {
                    self.0.push(0);
                }
                let last = self.0.len() - 1;
                self.0[last] |= ((value >> n & 1) as u8) << (self.1 % 8);
                self.1 += 1;
            }
        }
        self
    }
}

/// An OGG stream: each packet on pages of its own, or, for those of one byte, 255 on a page.
fn ogg(headers: [Vec<u8>; 3], sounds: usize, moment: u64) -> Vec<u8> {
    let mut pages: Vec<(Vec<u8>, Vec<u8>, bool)> = vec![];
    for packet in headers {
        let mut sizes = vec![255u8; packet.len() / 255];
        sizes.push((packet.len() % 255) as u8);
        let mut from = 0;
        for (n, part) in sizes.chunks(255).enumerate() {
            let size: usize = part.iter().map(|s| usize::from(*s)).sum();
            pages.push((part.to_vec(), packet[from..from + size].to_vec(), n > 0));
            from += size;
        }
    }
    for from in (0..sounds).step_by(255) {
        let count = (sounds - from).min(255);
        // Kind 0, a long window before and after, and nothing to hear in any channel.
        pages.push((vec![1; count], vec![0b110; count], false));
    }
    let last = pages.len() - 1;
    let mut out = vec![];
    for (n, (sizes, body, goes_on)) in pages.into_iter().enumerate() {
        let kind = u8::from(goes_on) | u8::from(n == 0) << 1 | u8::from(n == last) << 2;
        let mut page = b"OggS\0".to_vec();
        page.push(kind);
        page.extend(if n == last { moment } else { 0 }.to_le_bytes());
        page.extend(1u32.to_le_bytes());
        page.extend((n as u32).to_le_bytes());
        page.extend([0; 4]);
        page.push(sizes.len() as u8);
        page.extend(sizes);
        page.extend(body);
        let sum = check(&page, 32, 0x04c1_1db7);
        page[22..26].copy_from_slice(&sum.to_le_bytes());
        out.extend(page);
    }
    out
}

/// The headers of a Vorbis stream with blocks of 8,192 moments and one codebook, `count` times.
fn vorbis(channels: u8, count: u32, codebook: &[(u32, u32)]) -> [Vec<u8>; 3] {
    let mut first = b"\x01vorbis\0\0\0\0".to_vec();
    first.push(channels);
    first.extend(48_000u32.to_le_bytes());
    first.extend([0; 12]);
    first.extend([0xdd, 1]);
    let second = b"\x03vorbis\0\0\0\0\0\0\0\0\x01".to_vec();
    let mut third = Bits::default();
    third.put(&[(count - 1, 8)]);
    (0..count).for_each(|_| _ = third.put(codebook));
    // No times. One floor of the second kind without any parts.
    third.put(&[(0, 6), (0, 16), (0, 6), (1, 16), (0, 5), (0, 2), (0, 4)]);
    // One residue of nothing, with the first codebook. One mapping of all channels to these.
    third.put(&[(0, 6), (0, 16), (0, 24), (0, 24), (0, 24), (0, 6), (0, 8), (0, 3), (0, 1)]);
    third.put(&[(0, 6), (0, 16), (0, 1), (0, 1), (0, 2), (0, 8), (0, 8), (0, 8)]);
    // One mode with long blocks, and the end.
    third.put(&[(0, 6), (1, 1), (0, 16), (0, 16), (0, 8), (1, 1)]);
    [first, second, [b"\x05vorbis".to_vec(), third.0].concat()]
}

/// Two codes of one bit.
const SMALL: [(u32, u32); 7] = [(0x56_4342, 24), (1, 16), (2, 24), (1, 1), (0, 5), (2, 2), (0, 4)];

#[test]
fn a_plain_stream_of_vorbis_is_read() {
    // The other tests would mean nothing if their files were refused for another reason.
    let file = ogg(vorbis(8, 1, &SMALL), 20, 19 * 4096);
    let clip = read("20 packets of nothing", &file).unwrap();
    assert_eq!((clip.frames(), clip.channels()), (19 * 4096, 2));
}

#[test]
fn codebooks_that_unpack_to_gigabytes_are_refused() {
    let entries = 128 * 1024;
    let start = |dimensions| [(0x56_4342, 24), (dimensions, 16), (entries, 24)];
    // All codes have 17 bits, which the file says in 24.
    let ordered = [&start(1)[..], &[(1, 1), (16, 5), (entries, 18), (0, 4)]].concat();
    refused("one codebook of long codes", &ogg(vorbis(1, 1, &ordered), 1, 0));
    refused("256 codebooks of long codes", &ogg(vorbis(1, 256, &ordered), 1, 0));
    // Vectors of 16 numbers for each entry, made of two numbers of one bit.
    let numbers = [(1, 4), (0, 32), (0, 32), (0, 4), (0, 1), (0, 2)];
    let ordered = [&start(16)[..], &[(1, 1), (16, 5), (entries, 18)], &numbers].concat();
    refused("256 codebooks with vectors", &ogg(vorbis(1, 256, &ordered), 1, 0));
    // No codes of 1 to 272 bits, and then all of them. The decoder would take that for 17.
    let mut round = [&start(1)[..], &[(1, 1), (0, 5)]].concat();
    round.extend([(0, 18)].repeat(272));
    round.extend([(entries, 18), (0, 4)]);
    let answer = read("lengths that go round", &ogg(vorbis(1, 256, &round), 1, 0));
    assert!(matches!(answer, Err(Error::Damaged { .. })), "{answer:?}");
    // The first one is wrong in another way, and the large ones come after it.
    let mut wrong = vorbis(1, 200, &ordered);
    wrong[2][8] ^= 1;
    let answer = read("large codebooks behind a wrong one", &ogg(wrong, 1, 0));
    assert!(matches!(answer, Err(Error::Damaged { .. })), "{answer:?}");
    // Codes of eight bits need no more than one table, so more of these fit.
    let short = [(0x56_4342, 24), (8, 16), (256, 24), (1, 1), (7, 5), (256, 9)];
    let short = [&short[..], &numbers].concat();
    let answer = read("256 small codebooks", &ogg(vorbis(1, 256, &short), 3, 8192));
    assert!(!matches!(answer, Err(Error::TooLarge { .. })), "{answer:?}");
}

#[test]
fn many_tiny_packets_are_paid_for_whether_they_are_heard_or_not() {
    // Each byte is 4,096 moments of eight channels.
    refused("a megabyte of packets", &ogg(vorbis(8, 1, &SMALL), MEGABYTE, u64::MAX >> 8));
    // The last page says that nothing of all this is to be heard.
    refused("a megabyte that is cut away", &ogg(vorbis(8, 1, &SMALL), MEGABYTE, 1));
    // More channels than anybody has ears for, each with buffers of its own.
    assert!(read("255 channels", &ogg(vorbis(255, 1, &SMALL), 1000, 1 << 20)).is_err());
}

/// FLAC frames of 65,535 moments and eight channels in which nothing happens, 35 bytes each. The
/// start of the file says that frames have `longest` moments at most.
fn flac(count: u32, longest: u16) -> Vec<u8> {
    let mut out = b"fLaC\x80\0\0\x22".to_vec();
    out.extend([longest.to_be_bytes(), longest.to_be_bytes()].concat());
    out.extend([0; 6]);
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
        frame.extend([0; 24]);
        frame.extend((check(&frame, 16, 0x8005) as u16).to_be_bytes());
        out.extend(frame);
    }
    out
}

#[test]
fn silence_in_flac_that_unpacks_to_gigabytes_is_refused() {
    // One second and a third of it is a sound like any other.
    assert_eq!(read("one frame", &flac(1, 65_535)).unwrap().frames(), 65_535);
    refused("30 GB of silence", &flac(30_000, 65_535));
    // The start of the file is wrong about how long frames are.
    assert!(read("frames that are longer than they say", &flac(30_000, 16)).is_err());
}

#[test]
fn frames_of_mp3_with_nothing_in_them_stay_within_the_limits() {
    // The smallest frames there are: 8,000 bits and 24,000 moments a second, one or two channels.
    for (what, channels) in [("two channels", 0x00), ("one channel", 0xc0)] {
        let mut frame = vec![0xff, 0xf3, 0x14, channels];
        frame.resize(24, 0);
        let file: Vec<u8> = frame.iter().copied().cycle().take(MEGABYTE).collect();
        let answer = read(what, &file);
        assert!(matches!(answer, Ok(_) | Err(Error::TooLarge { .. })), "{answer:?}");
    }
}

#[test]
fn waves_that_unpack_stay_within_the_limits() {
    // How the samples are kept, bits for each, and bytes and moments of a block.
    let wave = |kind: u16, channels: u16, bits: u16, block: u16, moments: u16| {
        // What stands behind the bits: nothing, the moments of a block, or these and seven pairs.
        let mut more = vec![];
        if kind != 1 {
            more.extend([if kind == 2 { 32 } else { 2 }, moments]);
        }
        if kind == 2 {
            more.extend([7, 256, 0, 512, 0xff00, 0, 0, 192, 64, 240, 0, 460, 0xff30, 392, 0xff18]);
        }
        let mut out = b"RIFF\0\0\x20\0WAVEfmt ".to_vec();
        out.extend((16 + more.len() as u32 * 2).to_le_bytes());
        out.extend([kind, channels].map(u16::to_le_bytes).concat());
        out.extend(48_000u32.to_le_bytes());
        out.extend((48_000 * u32::from(block)).to_le_bytes());
        out.extend([block, bits].into_iter().chain(more).flat_map(u16::to_le_bytes));
        out.extend(b"fact\x04\0\0\0\xff\xff\xff\xffdata\0\0\x10\0");
        out.resize(out.len() + MEGABYTE, 0);
        out
    };
    for (what, file) in [
        ("8 bits", wave(1, 2, 8, 2, 0)),
        ("8 bits in one channel", wave(1, 1, 8, 1, 0)),
        ("ADPCM", wave(0x11, 1, 4, 512, 1017)),
        ("ADPCM in blocks of 64 KB", wave(0x11, 1, 4, 65_532, u16::MAX)),
        ("ADPCM in blocks that are too small", wave(0x11, 2, 4, 8, u16::MAX)),
        ("ADPCM of the other kind", wave(2, 1, 4, 1024, 2036)),
        ("the same in blocks of nothing", wave(2, 1, 4, 7, 2)),
    ] {
        let answer = read(what, &file);
        assert!(!matches!(answer, Err(Error::Unknown { .. })), "{answer:?}");
    }
}
