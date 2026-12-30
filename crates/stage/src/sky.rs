//! The game's skies as panoramas.
//!
//! The game paints a sky on a sphere. The image covers the upper half, and the sphere's texture
//! coordinates decide how high each row stands: rows near the horizon take less of the sky than
//! rows near the zenith. A panorama has rows of equal height and the lower half too.

use anyhow::{Context, Result, ensure};
use glam::Vec3;
use openwarband_assets::Library;
use openwarband_render::{Image, PixelFormat};
use std::f32::consts::{PI, TAU};

pub const SIZE: [u32; 2] = [2048, 1024];

/// Row of the image, 0 to 1 from the top, for elevations in radians, lowest first.
struct Rows(Vec<(f32, f32)>);

impl Rows {
    fn at(&self, elevation: f32) -> f32 {
        let above = self.0.partition_point(|row| row.0 < elevation);
        let (Some(low), Some(high)) = (self.0.get(above.saturating_sub(1)), self.0.get(above))
        else {
            return self.0.last().map_or(0.0, |row| row.1);
        };
        let share = (elevation - low.0) / (high.0 - low.0).max(1e-6);
        low.1 + (high.1 - low.1) * share.clamp(0.0, 1.0)
    }
}

/// Which column of the image of a sky stands towards +Y, as a share of its width.
///
/// Columns run clockwise seen from above. Most images begin towards +Y. That of the night is turned a little.
fn turned(corners: impl Iterator<Item = (Vec3, f32)>) -> Option<f32> {
    let mut first = None;
    for (d, u) in corners {
        // Straight up every column is right.
        if d.z < 0.01 || d.z > 0.99 {
            continue;
        }
        let column = u + d.x.atan2(d.y) / TAU;
        // The files have four digits.
        let first = *first.get_or_insert((column * 1e4).round() / 1e4);
        let off = (column - first).rem_euclid(1.0);
        if off.min(1.0 - off) >= 0.01 {
            return None;
        }
    }
    first.map(|first| first.rem_euclid(1.0))
}

/// How far the horizon reaches down, so that ground which ends early does not leave a gap.
const BELOW: f32 = 8.0 * PI / 180.0;

/// Pixels of the panorama of a sky mesh, as four half floats each. Below the horizon it soon turns
/// black: what light comes from there is up to the scene.
///
/// With `high_range` it comes from the second colour texture of the sky's material and from its
/// environment texture. The latter holds exponents of two, which the first two numbers of the
/// material's highlight bring into their range: `module_skyboxes.py` of the public module system
/// calls them scale and bias.
pub fn panorama(library: &Library, mesh: &str, high_range: bool) -> Result<Vec<u8>> {
    let located = library.meshes(mesh)?[0];
    let geometry = located.archive.geometry(located.mesh, None)?;
    let points = geometry.vertices.iter().map(|v| (Vec3::from(v.position), v.uv));
    let (low, high) = points
        .clone()
        .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |b, (p, _)| (b.0.min(p), b.1.max(p)));
    let center = (low + high) * 0.5;
    let around = points.clone().map(|(point, [u, _])| ((point - center).normalize(), u));
    let first = turned(around);
    let first =
        first.with_context(|| format!("the columns of {mesh} do not run around the horizon"))?;
    let mut rows = vec![(0.0, 1.0)];
    for (point, [_, v]) in points {
        let d = (point - center).normalize();
        if d.z < 0.01 {
            continue;
        }
        rows.push((d.z.asin(), v));
    }
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    let rows = Rows(rows);

    let material = library.material(located, &located.mesh.material)?;
    let read = |name: &String| {
        let path = library.texture(name)?;
        let bytes = std::fs::read(path).with_context(|| path.display().to_string())?;
        let image = Image::dds(&bytes).with_context(|| path.display().to_string())?;
        Ok::<_, anyhow::Error>((image, path))
    };
    let pair = material.second.as_ref().zip(material.environment.as_ref()).filter(|_| high_range);
    let texture = pair.map(|pair| pair.0).or(material.diffuse.as_ref());
    let (image, path) = read(texture.context("the sky has no texture")?)?;
    ensure!(image.format == PixelFormat::Bc1, "{} is not DXT1", path.display());
    let [width, height] = image.size;
    let pixels = decode_bc1(&image.levels[0], width as usize, height as usize);
    let exponents = match pair {
        Some((_, name)) => {
            let (image, path) = read(name)?;
            ensure!(image.format == PixelFormat::Rgba8, "{} is packed", path.display());
            Some(image)
        }
        None => None,
    };
    let [scale, bias, _] = material.specular_color;
    let bright = |x: u32, y: u32| {
        let Some(image) = &exponents else { return 1.0 };
        let [w, h] = image.size;
        let at = (y * h / height).min(h - 1) * w + (x * w / width).min(w - 1);
        let exponent = f32::from(image.levels[0][at as usize * 4]) / 255.0;
        (exponent * scale + bias).exp2()
    };
    // Linear, so that half of two colours is half of their light. With exponents, colours are light as
    // they are stored, by the technique `skybox_new_HDR`.
    let table: Vec<f32> = (0..=255u8)
        .map(|c| f32::from(c) / 255.0)
        .map(|c| if exponents.is_some() { c } else { c.powf(2.2) })
        .collect();
    let texel = |x: u32, y: u32| {
        let bright = bright(x, y);
        pixels[(y * width + x) as usize].map(|c| table[usize::from(c)] * bright)
    };

    let mut out = vec![];
    for y in 0..SIZE[1] {
        let elevation = PI * (0.5 - (y as f32 + 0.5) / SIZE[1] as f32);
        let faded = (2.0 + 2.0 * elevation / BELOW).clamp(0.0, 1.0);
        for x in 0..SIZE[0] {
            let heading = TAU * ((x as f32 + 0.5) / SIZE[0] as f32 - 0.5);
            let u = (first - heading / TAU).rem_euclid(1.0) * width as f32 - 0.5;
            let v = (rows.at(elevation.max(0.0)) * height as f32 - 0.5)
                .min(height as f32 - 1.001)
                .max(0.0);
            let (left, top) = (u.floor(), v.floor());
            let (fx, fy) = (u - left, v - top);
            let columns = [left, left + 1.0].map(|x| x.rem_euclid(width as f32) as u32 % width);
            let row = |y: u32| {
                let [a, b] = columns.map(|x| texel(x, y));
                [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * fx)
            };
            let (a, b) = (row(top as u32), row((top as u32 + 1).min(height - 1)));
            let color = [0, 1, 2].map(|i| (a[i] + (b[i] - a[i]) * fy) * faded);
            for value in [color[0], color[1], color[2], 1.0] {
                out.extend(half(value).to_le_bytes());
            }
        }
    }
    Ok(out)
}

/// A half float. Numbers below 0.00006 come out as others that small.
fn half(value: f32) -> u16 {
    let bits = value.clamp(0.0, 65504.0).to_bits();
    // The exponent of a half float counts from 15 instead of 127. Its fraction has 13 bits less.
    (bits >> 13).saturating_sub(112 << 10) as u16
}

/// Colours of a DXT1 image, by the layout of BC1 in the Direct3D documentation.
fn decode_bc1(blocks: &[u8], width: usize, height: usize) -> Vec<[u8; 3]> {
    let mut out = vec![[0; 3]; width * height];
    let across = width.div_ceil(4);
    for (i, block) in blocks.as_chunks::<8>().0.iter().enumerate() {
        let [a, b] = [0, 2].map(|at| u16::from_le_bytes([block[at], block[at + 1]]));
        let expand = |c: u16| {
            let channel = |shift: u16, bits: u32| {
                let most = (1u32 << bits) - 1;
                (u32::from(c >> shift) & most) * 255 / most
            };
            [channel(11, 5), channel(5, 6), channel(0, 5)]
        };
        let (first, second) = (expand(a), expand(b));
        let mix = |x: u32, y: u32| [0, 1, 2].map(|i| (first[i] * x + second[i] * y) / (x + y));
        let colors = match a > b {
            true => [first, second, mix(2, 1), mix(1, 2)],
            false => [first, second, mix(1, 1), [0; 3]],
        };
        let picks = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
        for texel in 0..16 {
            let (x, y) = (i % across * 4 + texel % 4, i / across * 4 + texel / 4);
            if x < width && y < height {
                out[y * width + x] = colors[(picks >> (2 * texel) & 3) as usize].map(|c| c as u8);
            }
        }
    }
    out
}

#[test]
fn a_block_holds_two_colours_and_two_between() {
    // Red and blue, with the first row picking each of the four colours in turn.
    let block = [0x00, 0xf8, 0x1f, 0x00, 0b11_10_01_00, 0, 0, 0];
    let pixels = decode_bc1(&block, 4, 4);
    assert_eq!(pixels[..5], [[255, 0, 0], [0, 0, 255], [170, 0, 85], [85, 0, 170], [255, 0, 0]]);
}

#[test]
fn an_image_may_begin_anywhere_around_the_horizon() {
    let corner =
        |heading: f32, u: f32| (Vec3::new(heading.sin(), heading.cos(), 0.5).normalize(), u);
    // Clockwise from +Y, as the skies of the day and of the night have them.
    let sky = |begins: f32| {
        (0..32)
            .map(move |n| n as f32 / 32.0)
            .map(move |at| corner(-at * TAU, (begins + at).rem_euclid(1.0)))
    };
    assert_eq!(turned(sky(0.0)), Some(0.0));
    assert_eq!(turned(sky(0.9837)), Some(0.9837));
    // The other way round, and with one corner out of place.
    assert_eq!(turned((0..32).map(|n| corner(n as f32 / 32.0 * TAU, n as f32 / 32.0))), None);
    assert_eq!(turned(sky(0.0).chain([corner(1.0, 0.5)])), None);
}

#[test]
#[ignore = "needs the game"]
fn every_sky_of_the_game_becomes_a_panorama() {
    let game = std::env::var_os("OPENWARBAND_GAME").expect("OPENWARBAND_GAME");
    let library = Library::open(std::path::Path::new(&game), "Native").unwrap();
    let skies: std::collections::BTreeSet<_> = library.skies.iter().map(|sky| &sky.mesh).collect();
    assert!(skies.len() > 4, "{skies:?}");
    for sky in skies {
        panorama(&library, sky, true).unwrap();
    }
}

#[test]
fn elevations_between_the_rows_are_interpolated() {
    let rows = Rows(vec![(0.0, 1.0), (1.0, 0.5), (1.5, 0.0)]);
    assert_eq!([0.0, 0.5, 1.25, 2.0].map(|e| rows.at(e)), [1.0, 0.75, 0.25, 0.0]);
}

#[test]
fn half_floats_have_the_values_of_the_standard() {
    assert_eq!([1.0, 0.5, 2.0, 65504.0, 0.0].map(half), [0x3c00, 0x3800, 0x4000, 0x7bff, 0]);
}
