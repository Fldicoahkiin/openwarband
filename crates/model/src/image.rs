//! Images as models carry them.

use crate::{Error, Image, ImageData, Result, reader::guarded};
use ::image::ImageDecoder as _;
use basisu::{DecodeFlags, TargetFormat, Transcoder};
use std::io::{Cursor, Read};

/// The longest side of an image.
const SIDE: u32 = 16_384;
/// Bytes that the texels of any image may take: enough for 4096 x 4096.
const BASE: u64 = 64 << 20;
/// Larger images may take this many times the size of the file, and never more than a gigabyte.
const RATIO: u64 = 256;
const MOST: u64 = 1 << 30;

/// Texels, with every smaller level that the image brings along.
#[derive(Clone, Debug, PartialEq)]
pub struct Pixels {
    pub size: [u32; 2],
    pub format: PixelsFormat,
    pub levels: Vec<Vec<u8>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelsFormat {
    Rgba8,
    Bc1,
    Bc3,
    Bc4,
    Bc5,
    Bc7,
}

impl PixelsFormat {
    fn bytes(self, width: u32, height: u32) -> u64 {
        let blocks = u64::from(width.div_ceil(4)) * u64::from(height.div_ceil(4));
        match self {
            Self::Rgba8 => u64::from(width) * u64::from(height) * 4,
            Self::Bc1 | Self::Bc4 => blocks * 8,
            Self::Bc3 | Self::Bc5 | Self::Bc7 => blocks * 16,
        }
    }
}

impl Image {
    fn bytes(&self) -> Result<&[u8]> {
        match &self.data {
            ImageData::Encoded(bytes) => Ok(bytes),
            ImageData::Missing(path) => Err(self.wrong(format!("the file `{path}` is not there"))),
        }
    }

    fn wrong(&self, what: impl std::fmt::Display) -> Error {
        Error::Damaged { format: "image", what: format!("`{}`: {what}", self.name), at: None }
    }

    /// A DDS file, which the renderer takes as it is.
    pub fn dds(&self) -> Option<&[u8]> {
        self.bytes().ok().filter(|bytes| bytes.starts_with(b"DDS "))
    }

    /// Unpacks PNG, JPEG, WebP, TGA, BMP and KTX2. With `blocks`, a KTX2 image stays compressed in
    /// a form that graphics cards read, if its sides are multiples of four.
    pub fn decode(&self, blocks: bool) -> Result<Pixels> {
        guarded(&self.name, || self.pixels(blocks))
    }

    fn pixels(&self, blocks: bool) -> Result<Pixels> {
        let bytes = self.bytes()?;
        if bytes.starts_with(b"\xabKTX 20\xbb\r\n\x1a\n") {
            return self.ktx2(bytes, blocks);
        }
        if bytes.starts_with(b"DDS ") {
            return Err(self.wrong("a DDS file goes to the renderer as it is"));
        }
        let mut reader = image::ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .map_err(|error| self.wrong(error))?;
        if reader.format().is_none() {
            // TGA has no mark of its own.
            reader.set_format(image::ImageFormat::Tga);
        }
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(MOST);
        reader.limits(limits);
        let decoder = reader.into_decoder().map_err(|error| self.wrong(error))?;
        let size = self.checked(decoder.dimensions().into(), bytes)?;
        let pixels = image::DynamicImage::from_decoder(decoder);
        let pixels = pixels.map_err(|error| self.wrong(error))?.into_rgba8();
        Ok(Pixels { size, format: PixelsFormat::Rgba8, levels: vec![pixels.into_raw()] })
    }

    /// The size, if an image of so many bytes may have it.
    fn checked(&self, size: [u32; 2], bytes: &[u8]) -> Result<[u32; 2]> {
        let [width, height] = size.map(u64::from);
        let allowed = (bytes.len() as u64 * RATIO).clamp(BASE, MOST);
        let sides = size.iter().all(|side| (1..=SIDE).contains(side));
        if sides && width * height * 4 <= allowed {
            return Ok(size);
        }
        Err(self.wrong(format!("a size of {width} x {height} texels in {} bytes", bytes.len())))
    }

    fn ktx2(&self, bytes: &[u8], blocks: bool) -> Result<Pixels> {
        let word = |at: usize| {
            bytes.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        };
        let size = self.checked([word(20), word(24)], bytes)?;
        let even = size.iter().all(|side| side % 4 == 0);
        if word(12) != 0 {
            return self.plain_ktx2(bytes, size);
        }
        let image = Transcoder::new(bytes).map_err(|error| self.wrong(format!("{error:?}")))?;
        let (target, format) = if blocks && even && image.supports(TargetFormat::Bc7Rgba) {
            (TargetFormat::Bc7Rgba, PixelsFormat::Bc7)
        } else {
            (TargetFormat::Rgba32, PixelsFormat::Rgba8)
        };
        let levels = (0..image.level_count().max(1))
            .map(|level| image.transcode(level, target, DecodeFlags::NONE))
            .collect::<Result<_, _>>()
            .map_err(|error| self.wrong(format!("{error:?}")))?;
        Ok(Pixels { size, format, levels })
    }

    /// A KTX2 file whose texels a graphics card can read as they are.
    fn plain_ktx2(&self, bytes: &[u8], size: [u32; 2]) -> Result<Pixels> {
        let number = |at: usize, length: usize| {
            let mut out = [0; 8];
            let field = bytes.get(at..at + length)?;
            out[..length].copy_from_slice(field);
            Some(u64::from_le_bytes(out))
        };
        let short = || self.wrong("the file ends too early");
        let kind = number(12, 4).ok_or_else(short)?;
        // Numbers of `VkFormat`, each as plain numbers and as sRGB.
        let format = match kind {
            37 | 43 => PixelsFormat::Rgba8,
            131..=134 => PixelsFormat::Bc1,
            137 | 138 => PixelsFormat::Bc3,
            139 => PixelsFormat::Bc4,
            141 => PixelsFormat::Bc5,
            145 | 146 => PixelsFormat::Bc7,
            _ => return Err(self.wrong(format!("a KTX2 file with the Vulkan format {kind}"))),
        };
        let packed = number(44, 4).ok_or_else(short)?;
        let count = number(40, 4).ok_or_else(short)?.clamp(1, 15);
        let mut levels = Vec::new();
        for level in 0..count as usize {
            let field = |n: usize| number(80 + level * 24 + n * 8, 8).ok_or_else(short);
            let (start, length) = (field(0)? as usize, field(1)? as usize);
            let data = start
                .checked_add(length)
                .and_then(|end| bytes.get(start..end))
                .ok_or_else(short)?;
            let [width, height] = size.map(|side| (side >> level).max(1));
            let wanted = format.bytes(width, height);
            let data = match packed {
                0 => data.to_vec(),
                2 => {
                    let mut out = Vec::new();
                    ruzstd::decoding::StreamingDecoder::new(data)
                        .map_err(|error| self.wrong(error))?
                        .take(wanted + 1)
                        .read_to_end(&mut out)
                        .map_err(|error| self.wrong(error))?;
                    out
                }
                _ => return Err(self.wrong(format!("a KTX2 file with the compression {packed}"))),
            };
            if data.len() as u64 != wanted {
                return Err(self
                    .wrong(format!("level {level} has {} bytes instead of {wanted}", data.len())));
            }
            levels.push(data);
        }
        Ok(Pixels { size, format, levels })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A TGA file is mostly what its header says.
    fn tga(width: u16, height: u16) -> Image {
        let mut bytes = vec![0, 0, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        bytes.extend([width.to_le_bytes(), height.to_le_bytes()].concat());
        bytes.extend([32, 8]);
        // Runs of 128 texels in five bytes.
        let runs = usize::from(width) * usize::from(height) / 128;
        bytes.extend([0xff, 1, 2, 3, 4].repeat(runs.min(1 << 17)));
        Image { name: "a.tga".into(), data: ImageData::Encoded(bytes.into()) }
    }

    #[test]
    fn an_image_may_not_be_much_larger_than_its_file() {
        assert_eq!(tga(4096, 4096).decode(false).unwrap().size, [4096, 4096]);
        for size in [16_000, 16_385] {
            let error = tga(size, size).decode(false).unwrap_err().to_string();
            assert!(error.contains(&format!("a size of {size} x {size} texels")), "{error}");
        }
    }
}
