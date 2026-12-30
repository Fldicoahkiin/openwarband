//! Pictures on particles, from their files to the renderer.

use anyhow::{Result, bail, ensure};
use openwarband_effects::Sprite;
use openwarband_model::{Image, ImageData, Pixels, PixelsFormat, Room};
use openwarband_play::Saved;
use openwarband_render::{PixelFormat, Renderer, TextureId, TextureSource, TextureUse};
use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
};

/// Bytes of a file, points along an edge, and bytes of all pictures together.
const LARGEST: u64 = 32 << 20;
const LONGEST: u32 = 4096;
const ALL: usize = 512 << 20;

/// A picture with all its smaller versions, each half as large as the one before.
pub struct Levels {
    size: [u32; 2],
    format: PixelFormat,
    levels: Vec<Vec<u8>>,
}

impl Levels {
    /// Smaller versions that the file brings along stay as they are, and so do blocks.
    pub fn of(pixels: Pixels, usage: TextureUse) -> Result<Self> {
        let Pixels { size, format, mut levels } = pixels;
        let format = match format {
            PixelsFormat::Rgba8 => PixelFormat::Rgba8,
            PixelsFormat::Bc1 => PixelFormat::Bc1,
            PixelsFormat::Bc3 => PixelFormat::Bc3,
            other => bail!("{other:?} is not drawn"),
        };
        if format == PixelFormat::Rgba8 && levels.len() == 1 {
            return Self::new(size, levels.remove(0), usage);
        }
        Ok(Self { size, format, levels })
    }

    /// From plain points, four bytes each.
    fn new(size: [u32; 2], pixels: Vec<u8>, usage: TextureUse) -> Result<Self> {
        let bytes = PixelFormat::Rgba8.bytes(size);
        ensure!(bytes > 0 && pixels.len() == bytes, "{} bytes for {size:?} points", pixels.len());
        let (mut edges, mut levels) = (size.map(|edge| edge as usize), vec![pixels]);
        while edges != [1, 1] {
            let (small, half) = smaller(edges, &levels[levels.len() - 1], usage);
            levels.push(half);
            edges = small;
        }
        Ok(Self { size, format: PixelFormat::Rgba8, levels })
    }

    fn bytes(&self) -> usize {
        self.levels.iter().map(Vec::len).sum()
    }

    pub fn upload(&self, renderer: &mut Renderer, usage: TextureUse) -> Result<TextureId> {
        let levels: Vec<&[u8]> = self.levels.iter().map(Vec::as_slice).collect();
        let (size, format) = (self.size, self.format);
        let source = TextureSource::Pixels { size, format, levels: &levels };
        Ok(renderer.create_texture(source, usage)?)
    }
}

/// Each point is the mean of four. Points that cannot be seen do not count for a colour.
fn smaller([width, height]: [usize; 2], pixels: &[u8], usage: TextureUse) -> ([usize; 2], Vec<u8>) {
    let small = [width, height].map(|edge| (edge / 2).max(1));
    let mut out = Vec::with_capacity(small[0] * small[1] * 4);
    for y in 0..small[1] {
        for x in 0..small[0] {
            let mut sums = [0u32; 4];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let (x, y) = ((x * 2 + dx).min(width - 1), (y * 2 + dy).min(height - 1));
                let at = (y * width + x) * 4;
                let alpha = u32::from(pixels[at + 3]);
                let counts = if usage == TextureUse::Color { alpha } else { 1 };
                for n in 0..3 {
                    sums[n] += u32::from(pixels[at + n]) * counts;
                }
                sums[3] += alpha;
            }
            let whole = if usage == TextureUse::Color { sums[3].max(1) } else { 4 };
            out.extend([0, 1, 2].map(|n: usize| ((sums[n] + whole / 2) / whole) as u8));
            out.push(((sums[3] + 2) / 4) as u8);
        }
    }
    (small, out)
}

#[derive(Default)]
struct Shelf {
    files: HashMap<PathBuf, (Saved, Rc<Levels>)>,
    held: usize,
}

/// Files that have been read. One that was saved again is read again when a plugin asks for it.
#[derive(Clone, Default)]
pub struct Pictures(Rc<RefCell<Shelf>>);

impl Pictures {
    pub fn load(&self, path: &Path) -> Result<(), String> {
        let shelf = &mut *self.0.borrow_mut();
        let about = std::fs::metadata(path).map_err(|error| error.to_string())?;
        let known = shelf.files.get_mut(path);
        let mut saved = known.as_ref().map_or_else(Saved::default, |(saved, _)| *saved);
        let changed = saved.changed(path);
        if let Some((known, _)) = known.filter(|_| !changed) {
            *known = saved;
            return Ok(());
        }
        if about.len() > LARGEST {
            return Err(format!("the file has more than {} MB", LARGEST >> 20));
        }
        let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let image = Image { name, data: ImageData::Encoded(bytes.into()) };
        let old = shelf.files.get(path).map_or(0, |(_, levels)| levels.bytes());
        // Its smaller versions take a third more.
        let left = (ALL - (shelf.held - old)) as u64 / 4 * 3;
        let room = Room { side: LONGEST, bytes: left };
        let pixels = image.decode(false, &room).map_err(|error| error.to_string())?;
        let (PixelsFormat::Rgba8, Some(first)) = (pixels.format, pixels.levels.into_iter().next())
        else {
            return Err("it is no picture of plain points".into());
        };
        let levels = Levels::new(pixels.size, first, TextureUse::Color)
            .map_err(|error| error.to_string())?;
        let held = shelf.held - old + levels.bytes();
        if held > ALL {
            return Err(format!("all pictures together take more than {} MB", ALL >> 20));
        }
        shelf.held = held;
        shelf.files.insert(path.to_owned(), (saved, Rc::new(levels)));
        Ok(())
    }

    /// Bytes of all that have been read.
    pub fn bytes(&self) -> usize {
        self.0.borrow().held
    }

    fn get(&self, path: &Path) -> Option<Rc<Levels>> {
        self.0.borrow().files.get(path).map(|(_, levels)| levels.clone())
    }
}

/// Pictures on the graphics card.
#[derive(Default)]
pub struct Hung {
    files: HashMap<PathBuf, (Rc<Levels>, TextureId)>,
    /// What the engine brings along.
    own: Option<TextureId>,
}

impl Hung {
    /// The texture for a sprite. Plain triangles have none.
    pub fn texture(
        &mut self,
        renderer: &mut Renderer,
        pictures: &Pictures,
        sprite: &Sprite,
    ) -> Result<Option<TextureId>> {
        Ok(match sprite {
            Sprite::None => None,
            Sprite::Puff | Sprite::Glow => match self.own {
                Some(id) => Some(id),
                None => {
                    let picture = openwarband_effects::puffs();
                    let levels = Levels::new(picture.size, picture.pixels, TextureUse::Color)?;
                    let id = levels.upload(renderer, TextureUse::Color)?;
                    self.own = Some(id);
                    Some(id)
                }
            },
            Sprite::Named(path) => {
                let Some(levels) = pictures.get(path) else { return Ok(None) };
                if let Some((known, id)) = self.files.get(&**path)
                    && Rc::ptr_eq(known, &levels)
                {
                    return Ok(Some(*id));
                }
                let id = levels.upload(renderer, TextureUse::Color)?;
                if let Some((_, old)) = self.files.insert(path.to_path_buf(), (levels, id)) {
                    renderer.destroy_texture(old)?;
                }
                Some(id)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_points_get_smaller_versions() {
        let blocks = |format| Pixels { size: [8, 8], format, levels: vec![vec![0; 32]] };
        let made = Levels::of(blocks(PixelsFormat::Bc1), TextureUse::Color).unwrap();
        assert_eq!((made.format, made.levels.len()), (PixelFormat::Bc1, 1));
        // The renderer knows nothing of this one.
        assert!(Levels::of(blocks(PixelsFormat::Bc7), TextureUse::Color).is_err());
        // Too short for its size.
        assert!(Levels::of(blocks(PixelsFormat::Rgba8), TextureUse::Color).is_err());
    }

    #[test]
    fn smaller_versions_keep_their_colour_next_to_what_is_clear() {
        // Red next to clear green, three points wide.
        let row = [[200, 0, 0, 255], [0, 255, 0, 0], [200, 0, 0, 255]].concat();
        let levels =
            Levels::new([3, 2], [&row[..], &row].concat(), TextureUse::Color).unwrap().levels;
        assert_eq!(levels.len(), 2);
        assert_eq!(levels[1], [200, 0, 0, 128]);
    }

    #[test]
    fn broken_and_huge_pictures_are_refused() {
        let folder =
            std::env::temp_dir().join(format!("openwarband-pictures-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let pictures = Pictures::default();
        // A header that promises 60,000 by 60,000 points, and nothing behind it.
        let mut huge =
            b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\xea\x60\0\0\xea\x60\x08\x06\0\0\0".to_vec();
        huge.resize(1 << 20, 0);
        for (name, bytes) in
            [("huge.png", huge), ("noise.png", vec![7; 1 << 20]), ("empty.png", vec![])]
        {
            let path = folder.join(name);
            std::fs::write(&path, bytes).unwrap();
            assert!(pictures.load(&path).is_err(), "{name}");
        }
        assert_eq!(pictures.0.borrow().held, 0);
        assert!(pictures.load(&folder.join("none.png")).is_err());
    }
}
