//! Items as a window shows them by themselves. A merchant has a hundred of them, so each is drawn once and kept, and
//! that is done here without the graphics card: looking at what it has drawn takes it longer than drawing so little.

use crate::{resources::surface_of, tableau::Layer};
use anyhow::{Context, Result};
use glam::{Mat3, Vec2, Vec3};
use openwarband_assets::Library;
use openwarband_render::{Alpha, Image};

/// The share of the picture that it fills.
const FILLS: f32 = 0.96;

/// Light from all sides, and from above behind the shoulder of whoever looks: to the right, up and towards him.
const AMBIENT: f32 = 0.5;
const SUN: f32 = 0.65;
const SHINES_FROM: Vec3 = Vec3::new(-0.35, 0.6, 0.72);

/// Each point is the mean of so many across and down.
const FINER: u32 = 2;

/// Kinds of items that people and horses wear, by `itp_type_`.
const WORN: [u64; 6] = [1, 12, 13, 14, 15, 19];

/// What is drawn: an item with its modifier, and what scripts have done to it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shown<'a> {
    pub item: &'a str,
    pub modifier: i64,
    pub more: &'a [(String, Option<String>)],
    pub materials: &'a [(Option<usize>, String)],
}

/// The way that something is looked at: what lies to the right of its picture, upwards, and towards whoever looks. `kind`
/// is `itp_type_`. The original does not say these anywhere; they follow how the things lie in its windows.
fn looked_at(kind: u64) -> Mat3 {
    let [x, y, z] = [Vec3::X, Vec3::Y, Vec3::Z];
    // Turned in the picture, counter-clockwise.
    let turned = |[right, up]: [Vec3; 2], degrees: f32| {
        let (sin, cos) = degrees.to_radians().sin_cos();
        [right * cos - up * sin, right * sin + up * cos]
    };
    // Things for the hands lie along +Y: blades, bows and what is thrown point to the upper right, and poles, arrows
    // and bolts to the upper left. A crossbow lies on its side, with its bow at the lower left.
    let [right, up] = match kind {
        4..=6 => turned([x, y], 45.0),
        // The string of a bow is on the side of the upper left corner.
        8 => turned([-x, -y], -45.0),
        2 | 3 | 10 => turned([x, y], -45.0),
        9 => turned([z, y], 135.0),
        16 | 17 => turned([z, y], -45.0),
        7 => turned([x, y], 90.0),
        // From its left side, with the head at the left.
        1 | 19 => [-y, z],
        // Helmets and gloves are made for a bone, which has Y upwards. A helmet is seen from its front, and a little
        // from its left.
        12 => [Mat3::from_rotation_y(0.5) * x, y],
        15 => [-x, y],
        // From the front, and shoes from their left.
        13 => [-x, z],
        14 => [Mat3::from_rotation_z(0.9) * -x, z],
        // Goods are looked at from a corner, and from a little above.
        _ => {
            let (right, back) = (Mat3::from_rotation_z(0.6) * x, Mat3::from_rotation_z(0.6) * y);
            let from_above = 25f32.to_radians();
            [right, z * from_above.cos() + back * from_above.sin()]
        }
    };
    Mat3::from_cols(right, up, right.cross(up))
}

/// A picture to take colours from. Without one, all is white.
struct Cloth {
    size: [u32; 2],
    points: Vec<[u8; 4]>,
}

impl Cloth {
    fn white() -> Self {
        Self { size: [1; 2], points: vec![[255; 4]] }
    }

    /// The file of a texture, at the first size that is no larger than `edge`.
    fn read(library: &Library, name: &str, edge: u32) -> Result<Self> {
        let file = library.texture(name)?;
        let bytes = std::fs::read(file).with_context(|| file.display().to_string())?;
        let image = Image::dds(&bytes)?.smaller_than(edge);
        let points = image.plain(0).as_chunks().0.to_vec();
        Ok(Self { size: image.level_size(0), points })
    }

    fn of(layer: &Layer) -> Self {
        Self { size: layer.size, points: layer.bytes().as_chunks().0.to_vec() }
    }

    /// The colour at a place, mixed from the four points around it. Beyond its edges it begins again.
    fn at(&self, uv: Vec2) -> [f32; 4] {
        let [wide, high] = self.size;
        let place = uv * Vec2::new(wide as f32, high as f32) - 0.5;
        if !place.is_finite() || self.points.is_empty() {
            return [1.0; 4];
        }
        let (low, share) = (place.floor(), place - place.floor());
        let point = |x: f32, y: f32| {
            let (x, y) = (x.rem_euclid(wide as f32) as u32, y.rem_euclid(high as f32) as u32);
            let at = y.min(high - 1) * wide + x.min(wide - 1);
            self.points.get(at as usize).map_or([1.0; 4], |own| own.map(|n| f32::from(n) / 255.0))
        };
        let [a, b] = [point(low.x, low.y), point(low.x + 1.0, low.y)];
        let [c, d] = [point(low.x, low.y + 1.0), point(low.x + 1.0, low.y + 1.0)];
        std::array::from_fn(|n| {
            let upper = a[n] + (b[n] - a[n]) * share.x;
            let lower = c[n] + (d[n] - c[n]) * share.x;
            upper + (lower - upper) * share.y
        })
    }
}

/// A corner: where it is in the picture, in points from the upper left one, and how near.
#[derive(Clone, Copy)]
struct Corner {
    at: Vec3,
    uv: Vec2,
    /// What its texture is multiplied with.
    color: [f32; 4],
}

struct Patch {
    corners: Vec<[Corner; 3]>,
    /// Its place among the pictures.
    cloth: usize,
    /// What is behind is seen through it. Otherwise what has less than this of itself is not there.
    is_mixed: bool,
    least: f32,
}

/// Draws an item as large as the picture is. `worn` is what it has all over in place of its own textures.
pub(crate) fn draw(
    library: &Library,
    shown: Shown,
    worn: Option<&Layer>,
    edge: u32,
) -> Result<Layer> {
    let item = library.item(shown.item)?;
    let (edge, axes) = (edge * FINER, looked_at(item.flags & 0xff).transpose());
    let own = library.meshes(item.in_window(shown.modifier))?;
    let own = own.into_iter().enumerate().map(|(at, part)| (part, Some(at), None));
    // What a script adds and nobody has is left out.
    let more = shown.more.iter().flat_map(|(mesh, material)| {
        let parts = library.meshes(mesh).unwrap_or_default().into_iter();
        parts.map(move |part| (part, None, material.as_deref()))
    });
    let mut cloths = vec![];
    let mut names: Vec<String> = vec![];
    let mut patches = vec![];
    let (mut low, mut high) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for (part, number, other) in own.chain(more) {
        let painted = shown.materials.iter().rev();
        let mut painted =
            painted.filter(|(of, _)| number.is_some() && (of.is_none() || *of == number));
        let name = other.or_else(|| painted.next().map(|(_, name)| name.as_str()));
        let material = library.material(part, name.unwrap_or(&part.mesh.material)).ok();
        let texture = match worn {
            Some(_) => String::new(),
            None => material.and_then(|own| own.diffuse.clone()).unwrap_or_default(),
        };
        let cloth = names.iter().position(|known| *known == texture).unwrap_or_else(|| {
            let read = || Cloth::read(library, &texture, edge).unwrap_or_else(|_| Cloth::white());
            cloths.push(worn.map_or_else(read, Cloth::of));
            names.push(texture.clone());
            cloths.len() - 1
        });
        let geometry = part.archive.geometry(part.mesh, None)?;
        let corner = |at: u32| {
            let vertex = &geometry.vertices[at as usize];
            let place = axes * Vec3::from(vertex.position);
            (low, high) = (low.min(place), high.max(place));
            let color = vertex.color.map(|n| f32::from(n) / 255.0);
            // It shines on both sides of cloth and leaves, and on the one behind only half as much.
            let faces = (axes * Vec3::from(vertex.normal)).dot(SHINES_FROM.normalize());
            let light = (AMBIENT + SUN * faces.max(faces * -0.5)).min(1.0);
            let color = [color[0] * light, color[1] * light, color[2] * light, color[3]];
            Corner { at: place, uv: Vec2::from(vertex.uv), color }
        };
        let corners: Vec<Corner> = geometry.indices.iter().copied().map(corner).collect();
        let is_worn = WORN.contains(&(item.flags & 0xff));
        let alpha = material.map_or(Alpha::Opaque, |own| surface_of(own, is_worn).alpha);
        let (is_mixed, least) = match alpha {
            Alpha::Opaque => (false, 0.0),
            Alpha::Mask(least) => (false, least),
            Alpha::Blend | Alpha::Add | Alpha::Multiply => (true, 0.0),
        };
        patches.push(Patch { corners: corners.as_chunks().0.to_vec(), cloth, is_mixed, least });
    }
    let middle = (low + high) / 2.0;
    let scale = edge as f32 * FILLS / (high - low).truncate().max_element().max(1e-6);
    for corner in patches.iter_mut().flat_map(|patch| patch.corners.as_flattened_mut()) {
        let place = (corner.at - middle) * scale;
        let half = edge as f32 / 2.0;
        corner.at = Vec3::new(half + place.x, half - place.y, place.z);
    }
    let mut canvas = Canvas::new(edge);
    for patch in patches.iter().filter(|patch| !patch.is_mixed) {
        patch.corners.iter().for_each(|corners| canvas.fill(corners, &cloths[patch.cloth], patch));
    }
    // What is seen through goes over the rest, and the farthest of it first.
    let mut mixed: Vec<_> = patches.iter().filter(|patch| patch.is_mixed).collect();
    let far = |corners: &[Corner; 3]| corners.iter().map(|corner| corner.at.z).sum::<f32>();
    let farthest = |patch: &&Patch| patch.corners.iter().map(far).fold(f32::INFINITY, f32::min);
    mixed.sort_by(|a, b| farthest(a).total_cmp(&farthest(b)));
    for patch in mixed {
        let mut corners: Vec<_> = patch.corners.iter().collect();
        corners.sort_by(|a, b| far(a).total_cmp(&far(b)));
        corners.into_iter().for_each(|own| canvas.fill(own, &cloths[patch.cloth], patch));
    }
    Ok(canvas.layer.half())
}

/// A picture in the making, and how near what is there already is.
struct Canvas {
    layer: Layer,
    near: Vec<f32>,
}

impl Canvas {
    fn new(edge: u32) -> Self {
        let near = vec![f32::NEG_INFINITY; (edge * edge) as usize];
        Self { layer: Layer::filled([edge; 2], [0.0; 4]), near }
    }

    /// Draws a triangle where nothing nearer is. Both of its sides are seen.
    fn fill(&mut self, corners: &[Corner; 3], cloth: &Cloth, patch: &Patch) {
        let [a, b, c] = corners.map(|corner| corner.at);
        let area = (b - a).truncate().perp_dot((c - a).truncate());
        if area == 0.0 || !area.is_finite() {
            return;
        }
        let edge = self.layer.size[0];
        let within = |v: f32| v.clamp(0.0, edge as f32) as u32;
        let (low, high) = (a.min(b).min(c), a.max(b).max(c));
        for y in within(low.y.floor())..within(high.y.ceil()) {
            for x in within(low.x.floor())..within(high.x.ceil()) {
                let point = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let share = |from: Vec3, to: Vec3| {
                    (to - from).truncate().perp_dot(point - from.truncate()) / area
                };
                let shares = [share(b, c), share(c, a), share(a, b)];
                if shares.iter().any(|share| *share < 0.0) {
                    continue;
                }
                let at = (y * edge + x) as usize;
                let mix = |of: &dyn Fn(&Corner) -> f32| {
                    shares
                        .iter()
                        .zip(corners)
                        .map(|(share, corner)| share * of(corner))
                        .sum::<f32>()
                };
                let near = mix(&|corner| corner.at.z);
                if near <= self.near[at] {
                    continue;
                }
                let uv = Vec2::new(mix(&|corner| corner.uv.x), mix(&|corner| corner.uv.y));
                let texture = cloth.at(uv);
                let color: [f32; 4] =
                    std::array::from_fn(|n| texture[n] * mix(&|corner| corner.color[n]));
                if color[3] < patch.least {
                    continue;
                }
                let under = &mut self.layer.points[at];
                if patch.is_mixed {
                    let rest = under[3] * (1.0 - color[3]);
                    let alpha = color[3] + rest;
                    if alpha > 0.0 {
                        (0..3).for_each(|n| {
                            under[n] = (color[n] * color[3] + under[n] * rest) / alpha;
                        });
                    }
                    under[3] = alpha;
                } else {
                    *under = [color[0], color[1], color[2], 1.0];
                    self.near[at] = near;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where the end of something lies in the picture: to the right, and up.
    fn end(kind: u64, place: Vec3) -> [bool; 2] {
        let seen = looked_at(kind).transpose() * place;
        [seen.x > 0.01, seen.y > 0.01]
    }

    #[test]
    fn each_kind_points_to_its_corner() {
        const SWORD: u64 = 2;
        const SPEAR: u64 = 4;
        const ARROWS: u64 = 5;
        const CROSSBOW: u64 = 9;
        assert_eq!(end(SWORD, Vec3::Y), [true, true]);
        assert_eq!(end(SPEAR, Vec3::Y), [false, true]);
        assert_eq!(end(ARROWS, Vec3::Y), [false, true]);
        assert_eq!(end(CROSSBOW, Vec3::Y), [false, false]);
        // A horse stands upright and looks to the left.
        assert_eq!([Vec3::Z, Vec3::Y].map(|v| end(1, v)), [[false, true], [false, false]]);
    }

    /// A triangle over the upper left half of eight points, as near as this.
    fn half(near: f32, color: [f32; 4]) -> [Corner; 3] {
        let corner = |x: f32, y: f32| Corner { at: Vec3::new(x, y, near), uv: Vec2::ZERO, color };
        [corner(0.0, 0.0), corner(8.0, 0.0), corner(0.0, 8.0)]
    }

    #[test]
    fn what_is_nearer_covers_the_rest_whatever_comes_first() {
        let solid = Patch { corners: vec![], cloth: 0, is_mixed: false, least: 0.0 };
        let glass = Patch { corners: vec![], cloth: 0, is_mixed: true, least: 0.0 };
        let white = Cloth::white();
        let mut canvas = Canvas::new(8);
        canvas.fill(&half(2.0, [1.0, 0.0, 0.0, 1.0]), &white, &solid);
        canvas.fill(&half(1.0, [0.0, 1.0, 0.0, 1.0]), &white, &solid);
        assert_eq!(canvas.layer.points[0], [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(canvas.layer.points[63], [0.0; 4]);
        // Something behind it is not seen through it, and something before it is.
        canvas.fill(&half(1.5, [0.0, 0.0, 1.0, 0.5]), &white, &glass);
        assert_eq!(canvas.layer.points[0], [1.0, 0.0, 0.0, 1.0]);
        canvas.fill(&half(3.0, [0.0, 0.0, 1.0, 0.5]), &white, &glass);
        assert_eq!(canvas.layer.points[0], [0.5, 0.0, 0.5, 1.0]);
        // Whatever a file has for numbers, nothing is drawn beyond the picture.
        canvas.fill(&half(f32::NAN, [1.0; 4]), &white, &solid);
        let far = half(4.0, [1.0; 4]).map(|own| Corner { at: own.at * 1e9, ..own });
        canvas.fill(&far, &white, &solid);
        assert_eq!(canvas.layer.points.len(), 64);
    }

    #[test]
    fn a_picture_goes_on_beyond_its_edges() {
        let cloth = Cloth { size: [2, 1], points: vec![[255, 0, 0, 255], [0, 0, 255, 255]] };
        assert_eq!(cloth.at(Vec2::new(0.25, 0.5)), [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(cloth.at(Vec2::new(-0.25, 7.5)), [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(cloth.at(Vec2::new(0.5, 0.5)), [0.5, 0.0, 0.5, 1.0]);
        assert_eq!(cloth.at(Vec2::NAN), [1.0; 4]);
    }

    /// `OPENWARBAND_MODULES` names the modules, with commas between them, and `OPENWARBAND_OUT` a folder for one
    /// picture with all items of each.
    #[test]
    #[ignore = "needs OPENWARBAND_GAME"]
    fn every_item_of_the_game_has_a_picture_in_time() {
        let game = std::env::var_os("OPENWARBAND_GAME").expect("names the folder of the game");
        let modules = std::env::var("OPENWARBAND_MODULES").unwrap_or_else(|_| "Native".into());
        for module in modules.split(',') {
            let library = Library::open(std::path::Path::new(&game), module).unwrap();
            let (mut all, mut empty) = (vec![], vec![]);
            let begun = std::time::Instant::now();
            for item in &library.items {
                let shown = Shown { item: &item.id, modifier: 0, more: &[], materials: &[] };
                match draw(&library, shown, None, 192) {
                    Ok(layer) if layer.points.iter().any(|point| point[3] > 0.5) => all.push(layer),
                    Ok(_) => empty.push(item.id.clone()),
                    Err(why) => println!("{module}: {}: {why:#}", item.id),
                }
            }
            let each = begun.elapsed().as_secs_f64() * 1000.0 / library.items.len() as f64;
            println!("{module}: {} items, {each:.1} ms each, nothing of {empty:?}", all.len());
            assert!(all.len() > library.items.len() * 9 / 10);
            if let Some(out) = std::env::var_os("OPENWARBAND_OUT") {
                const ACROSS: usize = 30;
                let high = all.len().div_ceil(ACROSS) * 64;
                let mut sheet = vec![0u8; ACROSS * 64 * high * 3];
                for (n, layer) in all.iter().enumerate() {
                    for (at, point) in layer.half().points.iter().enumerate() {
                        let (x, y) = (at % 96 * 2 / 3, at / 96 * 2 / 3);
                        let place = ((n / ACROSS * 64 + y) * ACROSS * 64 + n % ACROSS * 64 + x) * 3;
                        for c in 0..3 {
                            sheet[place + c] = (point[c] * point[3] * 255.0) as u8;
                        }
                    }
                }
                let head = format!("P6 {} {high} 255\n", ACROSS * 64);
                let bytes = [head.as_bytes(), &sheet].concat();
                std::fs::write(std::path::Path::new(&out).join(format!("{module}.ppm")), bytes)
                    .unwrap();
            }
        }
    }
}
