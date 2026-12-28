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
            Self::Bc2 | Self::Bc3 => blocks * 16,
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

    #[test]
    fn rejects_damaged_files() {
        assert!(Image::dds(b"DDS ").is_err());
        assert!(Image::dds(&file([8, 8], 1, DXT1, &[0; 31])).is_err());
        assert!(Image::dds(&file([0, 8], 1, DXT1, &[0; 32])).is_err());
    }
}
