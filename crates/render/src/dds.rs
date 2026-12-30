//! DDS files: BC1 to BC3 blocks as they are, other pixel formats as RGBA.
//!
//! The channel mask decoding is adapted from OpenBRF Studio (MIT), see THIRD_PARTY.md.

use crate::{Error, Result};

const HEADER: usize = 128;
const PITCH: u32 = 0x8;
const ALPHA: u32 = 0x1;
const FOURCC: u32 = 0x4;
const RGB: u32 = 0x40;
const LUMINANCE: u32 = 0x20000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelFormat {
    Rgba8,
    /// DXT1
    Bc1,
    /// DXT3
    Bc2,
    /// DXT5
    Bc3,
    /// Red and green alone, for slopes. A [`Technique`](crate::Technique) has to read it, since the usual rules take
    /// normal maps with three numbers, or with the slope in alpha and green.
    Bc5,
    Bc7,
    /// Four half floats, linear.
    Rgba16Float,
}

/// Decoded texture contents, largest mip level first.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub size: [u32; 2],
    pub format: PixelFormat,
    pub levels: Vec<Vec<u8>>,
}

impl PixelFormat {
    /// Bytes in a tightly packed image.
    pub fn bytes(self, [width, height]: [u32; 2]) -> usize {
        let (width, height) = (width as usize, height as usize);
        let blocks = width.div_ceil(4) * height.div_ceil(4);
        match self {
            Self::Rgba8 => width * height * 4,
            Self::Rgba16Float => width * height * 8,
            Self::Bc1 => blocks * 8,
            Self::Bc2 | Self::Bc3 | Self::Bc5 | Self::Bc7 => blocks * 16,
        }
    }
}

/// Size of a mip level.
pub(crate) fn level([width, height]: [u32; 2], level: usize) -> [u32; 2] {
    [width, height].map(|edge| edge.checked_shr(level as u32).unwrap_or(0).max(1))
}

struct Masks {
    stride: usize,
    channels: [u32; 4],
}

impl Masks {
    fn parse(header: &[u8], flags: u32) -> Result<Self> {
        let bits = word(header, 88);
        if flags & (RGB | LUMINANCE) == 0 || !matches!(bits, 8 | 16 | 24 | 32) {
            return Err(Error::Unsupported("this DDS pixel format".into()));
        }
        let mut channels = [92, 96, 100, 104].map(|at| word(header, at));
        if flags & ALPHA == 0 {
            channels[3] = 0;
        }
        if flags & LUMINANCE != 0 {
            channels[1] = channels[0];
            channels[2] = channels[0];
        }
        let contiguous = |mask: u32| {
            let ones = mask >> mask.trailing_zeros().min(31);
            ones & ones.wrapping_add(1) == 0
        };
        if channels[..3].contains(&0) || !channels.into_iter().all(contiguous) {
            return Err(Error::Invalid("DDS channel masks".into()));
        }
        Ok(Self { stride: bits as usize / 8, channels })
    }

    fn decode(&self, rows: &[u8], row: usize, [width, height]: [u32; 2]) -> Vec<u8> {
        let mut out = Vec::with_capacity(width as usize * height as usize * 4);
        for line in rows.chunks_exact(row).take(height as usize) {
            for pixel in line.chunks_exact(self.stride).take(width as usize) {
                let mut bytes = [0; 4];
                bytes[..self.stride].copy_from_slice(pixel);
                let value = u32::from_le_bytes(bytes);
                out.extend(self.channels.map(|mask| channel(value, mask)));
            }
        }
        out
    }
}

/// One channel scaled to 8 bits. An absent alpha channel is opaque.
fn channel(value: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 255;
    }
    let shift = mask.trailing_zeros();
    let max = u64::from(mask >> shift);
    let value = u64::from((value & mask) >> shift);
    ((255 * value + max / 2) / max) as u8
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

impl Image {
    /// Reads a two-dimensional DDS file. Mip levels cut off at the end of the file are left out.
    pub fn dds(bytes: &[u8]) -> Result<Self> {
        if bytes.len() < HEADER || &bytes[..4] != b"DDS " || word(bytes, 4) != 124 {
            return Err(Error::Invalid("not a DDS file".into()));
        }
        let size = [word(bytes, 16), word(bytes, 12)];
        if size.iter().any(|edge| !(1..=16384).contains(edge)) {
            return Err(Error::Invalid(format!("DDS size {size:?}")));
        }
        let flags = word(bytes, 80);
        let blocks = match &bytes[84..88] {
            _ if flags & FOURCC == 0 => None,
            b"DXT1" => Some(PixelFormat::Bc1),
            b"DXT3" => Some(PixelFormat::Bc2),
            b"DXT5" => Some(PixelFormat::Bc3),
            code => {
                let code = String::from_utf8_lossy(code).into_owned();
                return Err(Error::Unsupported(format!("DDS format {code:?}")));
            }
        };
        let masks = match blocks {
            Some(_) => None,
            None => Some(Masks::parse(bytes, flags)?),
        };
        let chain = size[0].max(size[1]).ilog2() + 1;
        let mut levels = vec![];
        let mut rest = &bytes[HEADER..];
        for index in 0..word(bytes, 28).clamp(1, chain) as usize {
            let size = level(size, index);
            let (length, row) = match (blocks, &masks) {
                (Some(format), _) => (format.bytes(size), 0),
                (None, Some(masks)) => {
                    let packed = size[0] as usize * masks.stride;
                    let pitch = word(bytes, 20) as usize;
                    let padded = index == 0
                        && word(bytes, 8) & PITCH != 0
                        && (packed..=packed + 16).contains(&pitch);
                    let row = if padded { pitch } else { packed };
                    (row * size[1] as usize, row)
                }
                (None, None) => unreachable!("one of the two is set above"),
            };
            let Some((data, tail)) = rest.split_at_checked(length) else { break };
            levels.push(match &masks {
                Some(masks) => masks.decode(data, row, size),
                None => data.to_vec(),
            });
            rest = tail;
        }
        if levels.is_empty() {
            return Err(Error::Invalid("DDS file is cut off".into()));
        }
        Ok(Self { size, format: blocks.unwrap_or(PixelFormat::Rgba8), levels })
    }

    /// From the first level that is no larger than this on. If all are larger, the last one.
    pub fn smaller_than(&self, edge: u32) -> Self {
        let fits = |&n: &usize| level(self.size, n).iter().all(|length| *length <= edge);
        let last = self.levels.len() - 1;
        let first = (0..last).find(fits).unwrap_or(last);
        let levels = self.levels[first..].to_vec();
        Self { size: level(self.size, first), format: self.format, levels }
    }

    /// Width and height of a level.
    pub fn level_size(&self, index: usize) -> [u32; 2] {
        level(self.size, index)
    }

    /// Red, green, blue and alpha of a pixel as they are stored, from 0 to 1. Nothing beyond the edges.
    pub fn pixel(&self, index: usize, x: u32, y: u32) -> [f32; 4] {
        let [width, height] = self.level_size(index);
        let level = self.levels.get(index).filter(|_| x < width && y < height);
        let Some(bytes) = level else { return [0.0; 4] };
        let (x, y, width) = (x as usize, y as usize, width as usize);
        let read = |at: usize, count: usize| bytes.get(at * count..(at + 1) * count);
        let found = match self.format {
            PixelFormat::Rgba8 => read(y * width + x, 4)
                .map(|bytes| std::array::from_fn(|n| f32::from(bytes[n]) / 255.0)),
            PixelFormat::Rgba16Float => read(y * width + x, 8).map(|bytes| {
                std::array::from_fn(|n| half(u16::from_le_bytes([bytes[2 * n], bytes[2 * n + 1]])))
            }),
            format => read(y / 4 * width.div_ceil(4) + x / 4, format.bytes([4, 4]))
                .map(|block| block_pixel(format, block, y % 4 * 4 + x % 4)),
        };
        found.unwrap_or_default()
    }
}

impl Image {
    /// Bytes of all levels together.
    pub fn bytes(&self) -> u64 {
        self.levels.iter().map(|level| level.len() as u64).sum()
    }

    /// The pixels of a level, with four bytes each. Colours brighter than white become white.
    pub fn plain(&self, index: usize) -> Vec<u8> {
        let Some(bytes) = self.levels.get(index) else { return vec![] };
        let [width, height] = self.level_size(index).map(|edge| edge as usize);
        if self.format == PixelFormat::Rgba8 {
            return bytes.clone();
        }
        let mut out = vec![0; width * height * 4];
        if matches!(self.format, PixelFormat::Bc5 | PixelFormat::Bc7) {
            for (n, block) in bytes.as_chunks::<16>().0.iter().enumerate() {
                let mut pixels = [0; 64];
                block_pixels(self.format, block, &mut pixels);
                let (left, top) = (n % width.div_ceil(4) * 4, n / width.div_ceil(4) * 4);
                let across = (width - left).min(4) * 4;
                for (y, row) in pixels.as_chunks::<16>().0.iter().enumerate().take(height - top) {
                    let at = ((top + y) * width + left) * 4;
                    out[at..at + across].copy_from_slice(&row[..across]);
                }
            }
            return out;
        }
        for (n, pixel) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let color = self.pixel(index, (n % width) as u32, (n / width) as u32);
            *pixel = color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
        out
    }
}

/// The sixteen pixels of a block of BC5 or BC7, as RGBA.
fn block_pixels(format: PixelFormat, block: &[u8], pixels: &mut [u8; 64]) {
    if format == PixelFormat::Bc7 {
        return bcdec_rs::bc7(block, pixels, 16);
    }
    let mut slopes = [0; 32];
    bcdec_rs::bc5(block, &mut slopes, 8, false);
    for (pixel, slope) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(slopes.as_chunks::<2>().0) {
        *pixel = [slope[0], slope[1], 0, 255];
    }
}

fn half(bits: u16) -> f32 {
    let size = match bits >> 10 & 31 {
        0 => f32::from(bits & 1023) * 2f32.powi(-24),
        31 => f32::INFINITY,
        power => f32::from(1024 + (bits & 1023)) * 2f32.powi(i32::from(power) - 25),
    };
    if bits >> 15 == 0 { size } else { -size }
}

/// One of the sixteen pixels of a compressed block, counted row by row.
fn block_pixel(format: PixelFormat, block: &[u8], i: usize) -> [f32; 4] {
    if matches!(format, PixelFormat::Bc5 | PixelFormat::Bc7) {
        let mut pixels = [0; 64];
        block_pixels(format, block, &mut pixels);
        return std::array::from_fn(|c| f32::from(pixels[i * 4 + c]) / 255.0);
    }
    let (alpha, color) = block.split_at(block.len() - 8);
    let ends = [0, 2].map(|at| u16::from_le_bytes([color[at], color[at + 1]]));
    let [a, b] = ends.map(|end| {
        let part = |shift: u32, most: u16| f32::from(end >> shift & most) / f32::from(most);
        [part(11, 31), part(5, 63), part(0, 31)]
    });
    let between = |share: f32| [0, 1, 2].map(|c| a[c] + (b[c] - a[c]) * share);
    // With the ends the other way round, the last of the four is a hole.
    let holes = format == PixelFormat::Bc1 && ends[0] <= ends[1];
    let pick = word(color, 4) >> (2 * i) & 3;
    let [red, green, blue] = match (pick, holes) {
        (0, _) => a,
        (1, _) => b,
        (2, false) => between(1.0 / 3.0),
        (2, true) => between(0.5),
        (_, false) => between(2.0 / 3.0),
        (_, true) => [0.0; 3],
    };
    let alpha = match format {
        PixelFormat::Bc2 => f32::from(alpha[i / 2] >> (4 * (i % 2)) & 15) / 15.0,
        PixelFormat::Bc3 => {
            let [first, last] = [alpha[0], alpha[1]].map(f32::from);
            let picks = alpha[2..8].iter().rev().fold(0, |all, b| all << 8 | u64::from(*b));
            let steps = if alpha[0] > alpha[1] { 7.0 } else { 5.0 };
            let value = match picks >> (3 * i) & 7 {
                0 => first,
                1 => last,
                6 if steps == 5.0 => 0.0,
                7 if steps == 5.0 => 255.0,
                n => first + (last - first) * (n - 1) as f32 / steps,
            };
            value / 255.0
        }
        _ => f32::from(u8::from(!holes || pick != 3)),
    };
    [red, green, blue, alpha]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(size: [u32; 2], levels: u32, format: [u32; 8], data: &[u8]) -> Vec<u8> {
        let mut words = [0u32; 32];
        words[0] = u32::from_le_bytes(*b"DDS ");
        words[1] = 124;
        (words[3], words[4], words[7]) = (size[1], size[0], levels);
        words[19..27].copy_from_slice(&format);
        words.iter().flat_map(|w| w.to_le_bytes()).chain(data.iter().copied()).collect()
    }

    const DXT1: [u32; 8] = [32, FOURCC, u32::from_le_bytes(*b"DXT1"), 0, 0, 0, 0, 0];

    #[test]
    fn keeps_blocks_and_drops_levels_that_are_cut_off() {
        // 8x8 has 32 bytes, 4x4 has 8, and the 2x2 level is missing half of its 8.
        let image = Image::dds(&file([8, 8], 4, DXT1, &[7; 44])).unwrap();
        assert_eq!(image.format, PixelFormat::Bc1);
        assert_eq!(image.levels.iter().map(Vec::len).collect::<Vec<_>>(), [32, 8]);
    }

    #[test]
    fn reads_channels_by_mask() {
        let format = [32, RGB | ALPHA, 0, 32, 0xff0000, 0xff00, 0xff, 0xff00_0000];
        let image = Image::dds(&file([1, 1], 1, format, &[1, 2, 3, 4])).unwrap();
        assert_eq!(image.levels, [[3, 2, 1, 4]]);
        let format = [32, RGB, 0, 16, 0xf800, 0x07e0, 0x001f, 0];
        let image = Image::dds(&file([1, 1], 1, format, &[0xff, 0xff])).unwrap();
        assert_eq!(image.levels, [[255; 4]]);
    }

    /// The first four pixels of a block.
    fn four(format: PixelFormat, block: &[u8]) -> [[f32; 4]; 4] {
        let image = Image { size: [4, 4], format, levels: vec![block.to_vec()] };
        [0, 1, 2, 3].map(|x| image.pixel(0, x, 0))
    }

    #[test]
    fn blocks_have_pixels() {
        let close = |a: [f32; 4], b: [f32; 4]| (0..4).all(|c| (a[c] - b[c]).abs() < 1e-6);
        // Red, blue, and a third and two thirds of the way between them, one after the other.
        let color = [0x00, 0xf8, 0x1f, 0x00, 0b1110_0100, 0, 0, 0];
        let pixels = four(PixelFormat::Bc1, &color);
        assert_eq!(pixels[..2], [[1.0, 0.0, 0.0, 1.0], [0.0, 0.0, 1.0, 1.0]]);
        assert!(close(pixels[2], [2.0 / 3.0, 0.0, 1.0 / 3.0, 1.0]), "{:?}", pixels[2]);
        assert!(close(pixels[3], [1.0 / 3.0, 0.0, 2.0 / 3.0, 1.0]), "{:?}", pixels[3]);
        // With the ends the other way round, half of the way, and nothing at all.
        let color = [0x1f, 0x00, 0x00, 0xf8, 0b1110_0100, 0, 0, 0];
        assert_eq!(four(PixelFormat::Bc1, &color)[2..], [[0.5, 0.0, 0.5, 1.0], [0.0; 4]]);
        // Alpha from 255 to 0 in eight steps, of which the first pixels take the first three.
        let block = [&[255, 0, 0b1000_1000, 0, 0, 0, 0, 0], &color[..]].concat();
        let pixels = four(PixelFormat::Bc3, &block);
        assert_eq!([pixels[0][3], pixels[1][3]], [1.0, 0.0]);
        assert!((pixels[2][3] - 6.0 / 7.0).abs() < 1e-6, "{}", pixels[2][3]);
    }

    #[test]
    fn newer_blocks_have_pixels_too() {
        // Mode 6, whose ends are both the same: seven bits for each end of each channel, and one more for all.
        let ends = [100u128, 60, 20, 127];
        let both = ends.iter().enumerate().map(|(c, end)| (end | end << 7) << (7 + 14 * c));
        let block = (1 << 6 | both.sum::<u128>() | 0b11 << 63).to_le_bytes();
        let color = [201.0, 121.0, 41.0, 255.0].map(|c: f32| c / 255.0);
        assert_eq!(four(PixelFormat::Bc7, &block), [color; 4]);
        // Red is 255 but for the second pixel, where it is 0, and green 128 everywhere.
        let block = [[255, 0, 0b1000, 0, 0, 0, 0, 0], [128, 128, 0, 0, 0, 0, 0, 0]].concat();
        let green = 128.0 / 255.0;
        let pixels = four(PixelFormat::Bc5, &block);
        assert_eq!(pixels[..2], [[1.0, green, 0.0, 1.0], [0.0, green, 0.0, 1.0]]);
        // An edge of 6 pixels takes two blocks, and the second one has two columns.
        let image = Image { size: [6, 1], format: PixelFormat::Bc5, levels: vec![block.repeat(2)] };
        let red: Vec<u8> = image.plain(0).iter().step_by(4).copied().collect();
        assert_eq!(red, [255, 0, 255, 255, 255, 0]);
    }

    #[test]
    fn every_block_has_its_place() {
        // 8 by 8 pixels in four blocks of one colour each, and a last level of one.
        let block =
            |color: u16| [color.to_le_bytes(), color.to_le_bytes(), [0; 2], [0; 2]].concat();
        let blocks = [0xf800, 0x07e0, 0x001f, 0xffff].map(block).concat();
        let levels = vec![blocks, block(0x07e0), block(0), block(0xf800)];
        let image = Image { size: [8, 8], format: PixelFormat::Bc1, levels };
        let corners = [(1, 1), (5, 2), (3, 7), (4, 4)].map(|(x, y)| image.pixel(0, x, y));
        let [red, green, blue] =
            [0, 1, 2].map(|c| std::array::from_fn(|n| f32::from(n == c || n == 3)));
        assert_eq!(corners, [red, green, blue, [1.0; 4]]);
        assert_eq!([image.pixel(1, 3, 3), image.pixel(3, 0, 0)], [green, red]);
        assert_eq!([image.pixel(0, 8, 0), image.pixel(4, 0, 0)], [[0.0; 4]; 2]);
    }

    #[test]
    fn small_levels_are_found() {
        // 16x16, 8x8, 4x4, 2x2 and 1x1.
        let image = Image::dds(&file([16, 16], 5, DXT1, &[0; 184])).unwrap();
        let small = image.smaller_than(8);
        assert_eq!((small.size, small.levels.len()), ([8, 8], 4));
        let single = Image::dds(&file([16, 16], 1, DXT1, &[0; 128])).unwrap();
        assert_eq!(single.smaller_than(8), single);
    }

    #[test]
    fn rejects_damaged_files() {
        assert!(Image::dds(b"DDS ").is_err());
        assert!(Image::dds(&file([8, 8], 1, DXT1, &[0; 31])).is_err());
        assert!(Image::dds(&file([0, 8], 1, DXT1, &[0; 32])).is_err());
    }
}
