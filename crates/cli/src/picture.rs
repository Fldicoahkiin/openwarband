//! RGBA images: PNG files and pixel by pixel comparison.

use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::{
    fs::File,
    io::{BufReader, BufWriter},
    path::Path,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub size: [u32; 2],
    pub pixels: Vec<[u8; 4]>,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Difference {
    /// Share of pixels that something was drawn on, in both pictures.
    pub covered: f64,
    /// Largest difference of any channel, of 255.
    pub largest: u8,
    /// Mean absolute difference per channel, of 255.
    pub mean: f64,
    /// Share of pixels where some channel differs by more than 8 of 255.
    pub outliers: f64,
}

impl Picture {
    pub fn new(size: [u32; 2], bytes: &[u8]) -> Result<Self> {
        let (pixels, rest) = bytes.as_chunks::<4>();
        let count = size[0] as usize * size[1] as usize;
        ensure!(rest.is_empty() && pixels.len() == count, "not a {size:?} RGBA image");
        Ok(Self { size, pixels: pixels.to_vec() })
    }

    pub fn load(path: &Path) -> Result<Self> {
        let file = File::open(path).with_context(|| path.display().to_string())?;
        let mut reader = png::Decoder::new(BufReader::new(file)).read_info()?;
        let mut bytes = vec![0; reader.output_buffer_size().context("PNG is too large")?];
        let info = reader.next_frame(&mut bytes)?;
        ensure!(
            info.color_type == png::ColorType::Rgba && info.bit_depth == png::BitDepth::Eight,
            "{} is not 8-bit RGBA",
            path.display()
        );
        Self::new([info.width, info.height], &bytes[..info.buffer_size()])
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let file = File::create(path).with_context(|| path.display().to_string())?;
        let mut encoder = png::Encoder::new(BufWriter::new(file), self.size[0], self.size[1]);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(self.pixels.as_flattened())?;
        Ok(writer.finish()?)
    }

    /// Compares with a picture of the same size. `background` is the colour of pixels that
    /// nothing was drawn on. The second result shows the differences, 16 times as strong.
    pub fn compare(&self, other: &Self, background: [u8; 4]) -> Result<(Difference, Self)> {
        ensure!(self.size == other.size, "{:?} against {:?}", self.size, other.size);
        let mut covered = 0u64;
        let mut largest = 0;
        let mut sum = 0u64;
        let mut outliers = 0u64;
        let mut pixels = vec![];
        for (a, b) in self.pixels.iter().zip(&other.pixels) {
            covered += u64::from(*a != background && *b != background);
            let channels: [u8; 4] = std::array::from_fn(|i| a[i].abs_diff(b[i]));
            let worst = channels.into_iter().max().unwrap_or(0);
            largest = largest.max(worst);
            sum += channels.iter().map(|&c| u64::from(c)).sum::<u64>();
            outliers += u64::from(worst > 8);
            let [r, g, b, _] = channels.map(|c| c.saturating_mul(16));
            pixels.push([r, g, b, 255]);
        }
        let count = self.pixels.len() as f64;
        let difference = Difference {
            covered: covered as f64 / count,
            largest,
            mean: sum as f64 / (count * 4.0),
            outliers: outliers as f64 / count,
        };
        Ok((difference, Self { size: self.size, pixels }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SKY: [u8; 4] = [1, 2, 3, 255];

    #[test]
    fn counts_what_differs() {
        let a = Picture { size: [2, 1], pixels: vec![[10, 20, 30, 255], SKY] };
        let b = Picture { size: [2, 1], pixels: vec![[10, 20, 50, 255], SKY] };
        let (difference, picture) = a.compare(&b, SKY).unwrap();
        assert_eq!((difference.largest, difference.covered), (20, 0.5));
        assert_eq!((difference.mean, difference.outliers), (2.5, 0.5));
        assert_eq!(picture.pixels, [[0, 0, 255, 255], [0, 0, 0, 255]]);
    }

    #[test]
    fn two_empty_pictures_cover_nothing() {
        let empty = Picture { size: [2, 1], pixels: vec![SKY; 2] };
        assert_eq!(empty.compare(&empty, SKY).unwrap().0.covered, 0.0);
    }
}
