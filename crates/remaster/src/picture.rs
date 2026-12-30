//! Pictures from WebP, PNG and KTX2 files, in the size and the form that the renderer takes.

use crate::folder::{MOST_PICTURE, bytes, start};
use openwarband_model::{Error, Image as Encoded, ImageData, PixelsFormat, Room, guarded};
use openwarband_render::{Image, PixelFormat};
use openwarband_table::{Words, say};
use std::path::Path;

/// The longest side of a picture in a file.
pub const LONGEST: u32 = 4096;
/// The least that pictures are made to, so that all of them fit: a single block.
const SMALLEST: u32 = 4;
/// Bytes at the start of a file that say how large its picture is.
const HEADER: u64 = 64;
const KTX2: &[u8] = b"\xabKTX 20\xbb\r\n\x1a\n";

/// What the numbers of a picture are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Reads {
    /// Colour as on a screen.
    Color,
    /// Shares and other numbers.
    Numbers,
    /// Slopes, with green pointing up. They stay as they are.
    Slopes,
    /// Slopes, with green pointing up, in place of a normal map of the game. Its rules want green to point down, and
    /// take x from red or from alpha.
    OldSlopes,
}

/// What is known of a picture before it is unpacked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct About {
    pub size: [u32; 2],
    /// It is compressed in blocks that a graphics card reads.
    pub packed: bool,
    /// How many sizes of it are there already.
    pub levels: usize,
}

/// How often a side is halved until it is no longer than another.
fn halvings(longest: u32, side: u32) -> usize {
    (0..32).find(|n| (longest >> n).max(1) <= side.max(1)).unwrap_or(31)
}

fn at_level(size: [u32; 2], level: usize) -> [u32; 2] {
    size.map(|edge| edge.checked_shr(level as u32).unwrap_or(0).max(1))
}

/// Bytes of a picture with all its smaller levels.
fn chain(size: [u32; 2], format: PixelFormat) -> u64 {
    let levels = halvings(size[0].max(size[1]), 1);
    (0..=levels).map(|level| format.bytes(at_level(size, level)) as u64).sum()
}

impl About {
    pub fn of(image: &Image) -> Self {
        let packed = image.format != PixelFormat::Rgba8;
        Self { size: image.size, packed, levels: image.levels.len() }
    }

    pub fn longest(self) -> u32 {
        self.size[0].max(self.size[1])
    }

    /// Whether it can stay in its blocks when it starts with this level. It has to be there, and to have whole blocks,
    /// or else the picture is unpacked to make that size of it.
    fn stays_packed(self, level: usize) -> bool {
        let whole = at_level(self.size, level).iter().all(|edge| edge % 4 == 0);
        self.packed && level < self.levels && whole
    }

    /// The most bytes that it takes on the graphics card if its longest side is no longer than this. Packed, a pixel is
    /// one byte, and otherwise four.
    pub fn bytes(self, side: u32) -> u64 {
        let level = halvings(self.longest(), side);
        let packed = self.stays_packed(level);
        chain(
            at_level(self.size, level),
            if packed { PixelFormat::Bc7 } else { PixelFormat::Rgba8 },
        )
    }
}

/// Reads the start of a file, and nothing else.
pub fn about(path: &Path, reads: Reads) -> Result<About, Words> {
    let shown = path.file_name().unwrap_or_default().to_string_lossy();
    let start = start(path, HEADER)?;
    let mut about = size(&start).ok_or_else(|| {
        say!("{shown} is no WebP, PNG or KTX2 file", "{shown} 不是 WebP、PNG 或 KTX2 文件")
    })?;
    let [width, height] = about.size;
    if about.size.contains(&0) || about.longest() > LONGEST {
        return Err(say!(
            "{shown} has {width} × {height} pixels, and {LONGEST} are the most along a side",
            "{shown} 有 {width} × {height} 像素，每边最多 {LONGEST}"
        ));
    }
    // These are turned into what the rules of the game read, pixel by pixel.
    about.packed &= reads != Reads::OldSlopes;
    Ok(about)
}

fn size(start: &[u8]) -> Option<About> {
    let little = |at: usize, count: usize| {
        let bytes = start.get(at..at + count)?;
        Some(bytes.iter().rev().fold(0u32, |all, byte| all << 8 | u32::from(*byte)))
    };
    if start.starts_with(KTX2) {
        let packed = !matches!(little(12, 4)?, 37 | 43);
        let levels = little(40, 4)?.max(1) as usize;
        return Some(About { size: [little(20, 4)?, little(24, 4)?], packed, levels });
    }
    let size = if start.starts_with(b"\x89PNG\r\n\x1a\n") {
        let edge = |at: usize| Some(u32::from_be_bytes(*start.get(at..)?.first_chunk()?));
        [edge(16)?, edge(20)?]
    } else if start.starts_with(b"RIFF") {
        match start.get(12..16)? {
            b"VP8X" => [little(24, 3)? + 1, little(27, 3)? + 1],
            b"VP8L" => {
                let bits = little(21, 4)?;
                [(bits & 0x3fff) + 1, (bits >> 14 & 0x3fff) + 1]
            }
            b"VP8 " => [little(26, 2)? & 0x3fff, little(28, 2)? & 0x3fff],
            _ => return None,
        }
    } else {
        return None;
    };
    Some(About { size, packed: false, levels: 1 })
}

/// The longest side that each picture may have, so that all of them together take no more than `room` bytes. The one
/// that takes the most is halved first.
pub fn fit(pictures: &[About], side: u32, room: u64) -> Vec<u32> {
    let mut sides: Vec<_> = pictures.iter().map(|about| about.longest().min(side)).collect();
    let mut all: u64 = pictures.iter().zip(&sides).map(|(about, side)| about.bytes(*side)).sum();
    let mut order: std::collections::BinaryHeap<_> =
        (0..pictures.len()).map(|n| (pictures[n].bytes(sides[n]), std::cmp::Reverse(n))).collect();
    while all > room
        && let Some((bytes, std::cmp::Reverse(n))) = order.pop()
    {
        if sides[n] <= SMALLEST {
            continue;
        }
        sides[n] = (sides[n] / 2).max(SMALLEST);
        let less = pictures[n].bytes(sides[n]);
        all = all - bytes + less;
        order.push((less, std::cmp::Reverse(n)));
    }
    sides
}

/// Reads a picture with all its smaller levels. Its longest side is at most `side`, and it takes no more than
/// [`About::bytes`] says for that.
pub fn read(path: &Path, reads: Reads, side: u32) -> Result<Image, Words> {
    let about = about(path, reads)?;
    let shown = path.file_name().unwrap_or_default().to_string_lossy();
    let data = ImageData::Encoded(bytes(path, MOST_PICTURE)?.into());
    let encoded = Encoded { name: shown.to_string(), data };
    let room = Room { side: LONGEST, bytes: chain([LONGEST; 2], PixelFormat::Rgba8) };
    let image = encoded.decode(true, &room).and_then(|pixels| {
        guarded(&shown, || {
            let format = match pixels.format {
                PixelsFormat::Rgba8 => PixelFormat::Rgba8,
                PixelsFormat::Bc1 => PixelFormat::Bc1,
                PixelsFormat::Bc3 => PixelFormat::Bc3,
                PixelsFormat::Bc5 => PixelFormat::Bc5,
                PixelsFormat::Bc7 => PixelFormat::Bc7,
                PixelsFormat::Bc4 => return Ok(None),
            };
            let mut image = Image { size: pixels.size, format, levels: pixels.levels };
            let whole = |(level, bytes): (usize, &Vec<u8>)| {
                bytes.len() == format.bytes(at_level(image.size, level))
            };
            let most = halvings(image.size[0].max(image.size[1]), 1) + 1;
            let count = image.levels.len();
            if !(1..=most).contains(&count) || !image.levels.iter().enumerate().all(whole) {
                let what = format!("{shown}: its {count} levels do not fit its size");
                return Err(Error::Damaged { format: "image", what, at: None });
            }
            if reads == Reads::OldSlopes {
                let mut plain = image.plain(0);
                for [x, y, _, w] in plain.as_chunks_mut::<4>().0 {
                    (*y, *w) = (255 - *y, *x);
                }
                image = Image { size: image.size, format: PixelFormat::Rgba8, levels: vec![plain] };
            }
            let most = about.bytes(side);
            let mut side = side;
            image = smaller(&image, reads, side);
            // Some kinds of blocks only turn out not to be for this card when they are unpacked.
            while image.bytes() > most && side > SMALLEST {
                side = (side.min(about.longest()) / 2).max(SMALLEST);
                image = smaller(&image, reads, side);
            }
            Ok(Some(image))
        })
    });
    image.map_err(|error| say!("{error}", "{error}"))?.ok_or_else(|| {
        say!(
            "{shown} has one channel, and pictures need the ones that docs/remaster.md names",
            "{shown} 只有一个通道，图要有 docs/zh-CN/remaster.md 里写的那些"
        )
    })
}

/// The same picture with a longest side of no more than `side`, and with everything that a graphics card wants: whole
/// blocks in its largest level, or else plain pixels with all smaller levels. A file may have none of the size that is
/// needed. Then the picture is unpacked, and made smaller from its largest level.
pub fn smaller(image: &Image, reads: Reads, side: u32) -> Image {
    let about = About::of(image);
    let level = halvings(about.longest(), side);
    let all = image.levels.len() > halvings(about.longest(), 1);
    if about.stays_packed(level) || !about.packed && all {
        return image.smaller_than(side);
    }
    let levels = levels(image.size, image.plain(0), reads);
    Image { size: image.size, format: PixelFormat::Rgba8, levels }.smaller_than(side)
}

/// How bright a number of a screen is.
fn linear(c: u8) -> f32 {
    let c = f32::from(c) / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// The number of a screen for this much light.
fn stored(light: f32) -> f32 {
    let c =
        if light <= 0.003_130_8 { light * 12.92 } else { 1.055 * light.powf(1.0 / 2.4) - 0.055 };
    c * 255.0
}

/// A picture and all its smaller levels, each with the mean of four pixels for one. Light is added up and not the
/// numbers for it, what cannot be seen does not count for a colour, and slopes keep their length.
pub fn levels(size: [u32; 2], pixels: Vec<u8>, reads: Reads) -> Vec<Vec<u8>> {
    let light: Vec<f32> = (0..=255).map(linear).collect();
    // As fine as a byte needs even in the dark, where the curve is steepest.
    let numbers: Vec<u8> = (0..=8192).map(|n| stored(n as f32 / 8192.0).round() as u8).collect();
    let mut size = size.map(|edge| edge as usize);
    let mut out = vec![pixels];
    while size != [1, 1] {
        let half = size.map(|edge| (edge / 2).max(1));
        let above = &out[out.len() - 1];
        let mut below = Vec::with_capacity(half[0] * half[1] * 4);
        for y in 0..half[1] {
            for x in 0..half[0] {
                let four = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| {
                    let (x, y) = ((2 * x + dx).min(size[0] - 1), (2 * y + dy).min(size[1] - 1));
                    let at = (y * size[0] + x) * 4;
                    [above[at], above[at + 1], above[at + 2], above[at + 3]]
                });
                below.extend(match reads {
                    Reads::Color => mean_color(&four, &light, &numbers),
                    Reads::Numbers => mean(&four),
                    Reads::Slopes => mean_slope(&four, false),
                    Reads::OldSlopes => mean_slope(&four, true),
                });
            }
        }
        out.push(below);
        size = half;
    }
    out
}

fn mean(four: &[[u8; 4]; 4]) -> [u8; 4] {
    std::array::from_fn(|c| {
        let sum: u32 = four.iter().map(|pixel| u32::from(pixel[c])).sum();
        ((sum + 2) / 4) as u8
    })
}

fn mean_color(four: &[[u8; 4]; 4], light: &[f32], numbers: &[u8]) -> [u8; 4] {
    let covered: u32 = four.iter().map(|pixel| u32::from(pixel[3])).sum();
    if covered == 0 {
        return mean(four);
    }
    let color = |c: usize| {
        let sum: f32 = four.iter().map(|p| light[usize::from(p[c])] * f32::from(p[3])).sum();
        numbers[((sum / covered as f32 * 8192.0).round() as usize).min(8192)]
    };
    [color(0), color(1), color(2), ((covered + 2) / 4) as u8]
}

/// With `x_in_alpha`, alpha is red once more.
fn mean_slope(four: &[[u8; 4]; 4], x_in_alpha: bool) -> [u8; 4] {
    let sum = [0, 1, 2].map(|c| four.iter().map(|p| f32::from(p[c]) - 127.5).sum::<f32>());
    let long = sum.iter().map(|n| n * n).sum::<f32>().sqrt().max(1e-3);
    let [x, y, z] = sum.map(|n| (n / long * 127.5 + 127.5).round() as u8);
    [x, y, z, if x_in_alpha { x } else { 255 }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_start_of_a_file_says_how_large_it_is() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend([0, 0, 8, 0, 0, 0, 4, 0]);
        assert_eq!(size(&png).unwrap().size, [2048, 1024]);
        let webp =
            |kind: &[u8], rest: &[u8]| [b"RIFF\0\0\0\0WEBP", kind, b"\0\0\0\0", rest].concat();
        let extended = webp(b"VP8X", &[0x10, 0, 0, 0, 0xff, 0x07, 0, 0xff, 0x03, 0]);
        assert_eq!(size(&extended).unwrap().size, [2048, 1024]);
        let bits = (2047u32 | 1023 << 14).to_le_bytes();
        let lossless = webp(b"VP8L", &[&[0x2f][..], &bits].concat());
        assert_eq!(size(&lossless).unwrap().size, [2048, 1024]);
        let lossy = webp(b"VP8 ", &[0, 0, 0, 0x9d, 0x01, 0x2a, 0, 8, 0, 4]);
        assert_eq!(size(&lossy).unwrap().size, [2048, 1024]);
        let ktx2 = |format: u32| {
            let words = [format, 1, 2048, 1024, 0, 0, 1, 12].map(u32::to_le_bytes).concat();
            size(&[KTX2, &words].concat()).unwrap()
        };
        assert_eq!(ktx2(145), About { size: [2048, 1024], packed: true, levels: 12 });
        assert!(!ktx2(37).packed);
        assert_eq!(size(b"RIFF"), None);
        assert_eq!(size(b"GIF89a"), None);
    }

    #[test]
    fn the_largest_pictures_make_room() {
        let packed = About { size: [2048, 2048], packed: true, levels: 12 };
        let plain = About { size: [2048, 1024], packed: false, levels: 1 };
        let mb = 1 << 20;
        // 5.3 and 10.7 MB.
        assert_eq!(fit(&[packed, plain], 4096, 17 * mb), [2048, 2048]);
        assert_eq!(fit(&[packed, plain], 4096, 15 * mb), [2048, 1024]);
        assert_eq!(fit(&[packed, plain], 1024, 17 * mb), [1024, 1024]);
        assert_eq!(fit(&[packed, plain], 4096, 0), [4, 4]);
        // Without smaller levels in the file it has to be unpacked, and takes four bytes for a pixel then.
        let single = About { levels: 1, ..packed };
        assert_eq!(single.bytes(1024), About { packed: false, ..single }.bytes(1024));
        assert_eq!(fit(&[single], 4096, 4 * mb), [512]);
    }

    #[test]
    fn smaller_levels_are_means_of_light_and_of_slopes() {
        let black_and_white = [[0, 0, 0, 255], [255; 4], [255; 4], [0, 0, 0, 255]].concat();
        let small = levels([2, 2], black_and_white, Reads::Color);
        // Half of the light is far more than half of the number.
        assert_eq!(small[1], [188, 188, 188, 255]);
        // What is not seen has a colour too, and it does not get into the others.
        let leaf = [[0, 200, 0, 255], [255, 0, 0, 0], [255, 0, 0, 0], [0, 200, 0, 255]].concat();
        assert_eq!(levels([2, 2], leaf, Reads::Color)[1], [0, 200, 0, 128]);
        let ridge = [[37, 128, 218, 255], [218, 128, 218, 255]].concat();
        let up = &levels([2, 1], ridge, Reads::Slopes)[1];
        assert!(up[2] >= 254 && up[0].abs_diff(128) <= 1, "{up:?}");
    }

    #[test]
    fn a_picture_without_smaller_levels_is_unpacked_to_make_it_smaller() {
        // One colour in blocks of BC7: mode 6, with the same number for both ends of all channels.
        let block = (1u128 << 6 | ((1 << 56) - 1) << 7 | 0b11 << 63).to_le_bytes();
        let image =
            Image { size: [64, 32], format: PixelFormat::Bc7, levels: vec![block.repeat(128)] };
        assert_eq!(smaller(&image, Reads::Color, 64), image);
        let small = smaller(&image, Reads::Color, 16);
        assert_eq!(
            (small.size, small.format, small.levels.len()),
            ([16, 8], PixelFormat::Rgba8, 5)
        );
        assert_eq!(small.levels[0], [255; 16 * 8 * 4]);
        assert_eq!(small.bytes(), About::of(&image).bytes(16));
        // Neither can a graphics card take a level whose edge ends within a block.
        let odd = Image { size: [6, 6], format: PixelFormat::Bc7, levels: vec![block.repeat(4)] };
        assert_eq!(smaller(&odd, Reads::Color, 64).format, PixelFormat::Rgba8);
        assert_eq!(smaller(&odd, Reads::Color, 64).bytes(), About::of(&odd).bytes(64));
    }
}
