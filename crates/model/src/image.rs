//! Images as models carry them.

mod ktx2;
mod webp;

use crate::{Error, Image, ImageData, Result, reader::guarded};
use ::image::ImageDecoder as _;
use basisu::{DecodeFlags, TargetFormat, Transcoder};
use std::{
    io::{Cursor, Read},
    sync::Arc,
};

/// The longest side of an image.
const SIDE: u32 = 16_384;
/// Texels that any image may have: 4096 x 4096, the size of the finest textures of most models.
const ANY: u64 = 1 << 24;
/// A larger one needs a byte in its file for so many texels. Photographs and paintings have twice
/// that or more, and only surfaces of one colour pack better.
const PER_BYTE: u64 = 16;
/// And no more than 8192 x 8192.
const MOST: u64 = 1 << 26;
/// Bytes that unpacking may take for each texel, with everything that is there at the same time. The
/// most that `tests/images.rs` finds is 19, for a JPEG with four parts in scans of their own.
const EACH: u64 = 32;
/// On top of that, for tables, colour profiles and rows.
const TABLES: u64 = 8 << 20;

/// What whoever asks for an image has room for. It is compared with the header, before anything is
/// unpacked. The limits of this module count in any case.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room {
    /// The longest side.
    pub side: u32,
    /// Bytes of all levels together, once they are unpacked.
    pub bytes: u64,
}

impl Default for Room {
    fn default() -> Self {
        Self { side: SIDE, bytes: u64::MAX }
    }
}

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
    /// From the numbers of `VkFormat`, each as plain numbers and as sRGB.
    fn vulkan(number: u32) -> Option<Self> {
        Some(match number {
            37 | 43 => Self::Rgba8,
            131..=134 => Self::Bc1,
            137 | 138 => Self::Bc3,
            139 => Self::Bc4,
            141 => Self::Bc5,
            145 | 146 => Self::Bc7,
            _ => return None,
        })
    }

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
            ImageData::Joined(_) => Err(self.wrong("it is made of two others")),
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
    pub fn decode(&self, blocks: bool, room: &Room) -> Result<Pixels> {
        if let ImageData::Joined(parts) = &self.data {
            return self.joined(parts, room);
        }
        guarded(&self.name, || self.pixels(blocks, room))
    }

    /// As large as the one with more texels. The widest side of one and the highest of the other would make
    /// a large image of two thin strips.
    fn joined(&self, parts: &[Option<Arc<Self>>; 2], room: &Room) -> Result<Pixels> {
        let read = |part: &Option<Arc<Self>>| part.as_ref().map(|image| image.decode(false, room));
        let parts = [read(&parts[0]), read(&parts[1])];
        // One that cannot be read does not take the other with it.
        let read = parts.each_ref().map(|part| part.as_ref().and_then(|part| part.as_ref().ok()));
        let read = read.map(|part| part.filter(|p| p.format == PixelsFormat::Rgba8));
        let sizes = read.iter().flatten().map(|part| part.size);
        let Some(size) = sizes.max_by_key(|size| u64::from(size[0]) * u64::from(size[1])) else {
            let first = parts.into_iter().flatten().find_map(Result::err);
            return Err(first.unwrap_or_else(|| self.wrong("neither of its two images is there")));
        };
        self.fits(size, u64::from(size[0]) * u64::from(size[1]) * 4, room)?;
        let grey = |part: Option<&Pixels>, x: u32, y: u32| {
            part.map_or(255, |part| {
                let near = |at, axis: usize| {
                    u64::from(at) * u64::from(part.size[axis]) / u64::from(size[axis])
                };
                let texel = near(y, 1) * u64::from(part.size[0]) + near(x, 0);
                part.levels[0][texel as usize * 4]
            })
        };
        let places = (0..size[1]).flat_map(|y| (0..size[0]).map(move |x| (x, y)));
        let texels = places.flat_map(|(x, y)| [255, grey(read[0], x, y), grey(read[1], x, y), 255]);
        Ok(Pixels { size, format: PixelsFormat::Rgba8, levels: vec![texels.collect()] })
    }

    fn pixels(&self, blocks: bool, room: &Room) -> Result<Pixels> {
        let bytes = self.bytes()?;
        if bytes.starts_with(ktx2::MAGIC) {
            return self.ktx2(bytes, blocks, room);
        }
        if bytes.starts_with(b"DDS ") {
            return Err(self.wrong("a DDS file goes to the renderer as it is"));
        }
        let bytes = if bytes.starts_with(b"RIFF") {
            webp::checked(bytes).map_err(|error| self.wrong(error))?
        } else {
            bytes
        };
        let mut reader = image::ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .map_err(|error| self.wrong(error))?;
        use image::ImageFormat::{Bmp, Jpeg, Png, Tga, WebP};
        let format = match reader.format() {
            Some(format @ (Bmp | Jpeg | Png | Tga | WebP)) => format,
            None if is_tga(bytes) => Tga,
            Some(other) => return Err(self.wrong(format!("{other:?} images are not read"))),
            None => return Err(self.wrong("the content is in none of the known formats")),
        };
        reader.set_format(format);
        let mut limits = image::Limits::default();
        // The header comes first, with profiles and tables. What grows while it is unpacked is there
        // twice for a moment.
        limits.max_alloc = Some(TABLES / 2);
        reader.limits(limits.clone());
        let mut decoder = reader.into_decoder().map_err(|error| self.wrong(error))?;
        let size: [u32; 2] = decoder.dimensions().into();
        let texels = self.check(size, bytes)?;
        self.fits(size, texels * 4, room)?;
        let converted = if decoder.color_type() == image::ColorType::Rgba8 { 0 } else { 4 };
        limits.max_alloc = Some(texels * EACH);
        limits
            .reserve(decoder.total_bytes().saturating_add(texels * converted))
            .map_err(|error| self.wrong(error))?;
        decoder.set_limits(limits).map_err(|error| self.wrong(error))?;
        let pixels = image::DynamicImage::from_decoder(decoder);
        let pixels = pixels.map_err(|error| self.wrong(error))?.into_rgba8();
        if pixels.dimensions() != size.into() {
            return Err(self.wrong("the image has another size than its header"));
        }
        Ok(Pixels { size, format: PixelsFormat::Rgba8, levels: vec![pixels.into_raw()] })
    }

    /// The number of texels, if a file of so many bytes may have them.
    fn check(&self, [width, height]: [u32; 2], bytes: &[u8]) -> Result<u64> {
        let texels = u64::from(width) * u64::from(height);
        let allowed = (bytes.len() as u64).saturating_mul(PER_BYTE).clamp(ANY, MOST);
        if texels > 0 && width.max(height) <= SIDE && texels <= allowed {
            return Ok(texels);
        }
        Err(self.wrong(format!(
            "{width} x {height} texels, too many or too few for a file of {} bytes",
            bytes.len()
        )))
    }

    fn fits(&self, [width, height]: [u32; 2], bytes: u64, room: &Room) -> Result<()> {
        if width.max(height) > room.side {
            let most = room.side;
            return Err(self.wrong(format!(
                "{width} x {height} texels, and {most} are the most along a side"
            )));
        }
        if bytes > room.bytes {
            let left = room.bytes;
            return Err(
                self.wrong(format!("its texels take {bytes} bytes, and there is room for {left}"))
            );
        }
        Ok(())
    }

    fn ktx2(&self, bytes: &[u8], blocks: bool, room: &Room) -> Result<Pixels> {
        let header = ktx2::Header::read(bytes).map_err(|error| self.wrong(error))?;
        self.check(header.size, bytes)?;
        let bytes = header.checked(bytes).map_err(|error| self.wrong(error))?;
        let whole = |format: PixelsFormat| {
            let level = |n| {
                let [width, height] = header.size(n);
                format.bytes(width, height)
            };
            (0..header.levels.len().max(1)).map(level).sum()
        };
        if let ktx2::Content::Plain(format) = header.content {
            self.fits(header.size, whole(format), room)?;
            return self.plain_ktx2(bytes, &header, format);
        }
        let image = Transcoder::new(bytes).map_err(|error| self.wrong(format!("{error:?}")))?;
        let even = header.size.iter().all(|side| side % 4 == 0);
        let (target, format) = if blocks && even && image.supports(TargetFormat::Bc7Rgba) {
            (TargetFormat::Bc7Rgba, PixelsFormat::Bc7)
        } else {
            (TargetFormat::Rgba32, PixelsFormat::Rgba8)
        };
        self.fits(header.size, whole(format), room)?;
        let levels = (0..image.level_count().max(1))
            .map(|level| image.transcode(level, target, DecodeFlags::NONE))
            .collect::<Result<_, _>>()
            .map_err(|error| self.wrong(format!("{error:?}")))?;
        Ok(Pixels { size: header.size, format, levels })
    }

    /// A KTX2 file whose texels a graphics card can read as they are.
    fn plain_ktx2(
        &self,
        bytes: &[u8],
        header: &ktx2::Header,
        format: PixelsFormat,
    ) -> Result<Pixels> {
        let mut levels = Vec::new();
        for (n, level) in header.levels.iter().enumerate() {
            let [width, height] = header.size(n);
            let wanted = format.bytes(width, height);
            // The header has been compared with the file.
            let data = &bytes[level.start..level.start + level.length];
            let data = if header.packed {
                let mut out = Vec::new();
                ruzstd::decoding::StreamingDecoder::new(data)
                    .map_err(|error| self.wrong(error))?
                    .take(wanted + 1)
                    .read_to_end(&mut out)
                    .map_err(|error| self.wrong(error))?;
                out
            } else {
                data.to_vec()
            };
            if data.len() as u64 != wanted {
                return Err(self.wrong(format!("level {n} does not have {wanted} bytes")));
            }
            levels.push(data);
        }
        Ok(Pixels { size: header.size, format, levels })
    }
}

/// TGA has no mark of its own, but few values that its header may have.
fn is_tga(bytes: &[u8]) -> bool {
    let Some(header) = bytes.first_chunk::<18>() else { return false };
    let (palette, kind, depth) = (header[1], header[2], header[16]);
    matches!(
        (palette, kind, depth),
        (1, 1 | 9, 8 | 16) | (0, 2 | 10, 15 | 16 | 24 | 32) | (0, 3 | 11, 8 | 16)
    )
}
