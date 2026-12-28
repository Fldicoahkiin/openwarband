//! The ground of scenes under the open sky.
//!
//! The game generates it from a code, by rules that its files do not contain. A folder that a player
//! makes with their own game can take their place: `index.json` lists the scenes, and two files for
//! each of them hold the height of every corner and the way every square is folded. Without it the
//! ground is flat.

use crate::resources::{Catalog, MeshContent, vertex};
use anyhow::{Context, Result, ensure};
use glam::{Vec2, Vec3};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};
use wse3_assets::{Climate, GroundKind, Paint, Scene};
use wse3_render::{Cover, CoverSurface, Material, MaterialId, MeshId, TextureId, TextureUse};

/// What every ground is multiplied with. The game's shaders have a colour for the terrain, and its
/// value is measured on pictures of three scenes.
const TINT: [f32; 3] = [0.95, 0.98, 0.76];
/// Squares along the edge of a piece of ground, which is seen or not seen as a whole.
const PIECE: usize = 24;

#[derive(Deserialize)]
struct Entry {
    scene: String,
    cell: Option<f32>,
    columns: Option<usize>,
    rows: Option<usize>,
    flat: Option<f32>,
}

/// Heights on a grid, from (0, 0) towards +X and +Y.
#[derive(Clone, Debug, PartialEq)]
pub struct Heights {
    /// Side of a square in metres.
    pub cell: f32,
    pub columns: usize,
    pub rows: usize,
    /// Along X first.
    heights: Vec<f32>,
    /// 1 for squares that are folded from their first corner to the opposite one, 0 for the others.
    folds: Vec<u8>,
}

impl Heights {
    /// `None` if the folder does not have the scene.
    pub fn read(folder: &Path, scene: &str) -> Result<Option<Self>> {
        let read = |path: PathBuf| {
            std::fs::read(&path).with_context(|| format!("ground {}", path.display()))
        };
        let index = read(folder.join("index.json"))?;
        let index: Vec<Entry> = serde_json::from_slice(&index).context("index of the grounds")?;
        let Some(entry) = index.into_iter().find(|e| e.scene.eq_ignore_ascii_case(scene)) else {
            return Ok(None);
        };
        if let Some(height) = entry.flat {
            return Ok(Some(Self::flat(2.0, 101, 101, height)));
        }
        let (Some(cell), Some(columns), Some(rows)) = (entry.cell, entry.columns, entry.rows)
        else {
            anyhow::bail!("the index of the grounds says nothing about the size of {scene}");
        };
        let range = 2..=4096;
        ensure!(
            range.contains(&columns) && range.contains(&rows) && cell > 0.0 && cell.is_finite(),
            "ground of {columns} by {rows} corners, {cell} m apart"
        );
        let heights = read(folder.join(format!("{}.f32", entry.scene)))?;
        let folds = read(folder.join(format!("{}.u8", entry.scene)))?;
        ensure!(
            heights.len() == columns * rows * 4 && folds.len() == (columns - 1) * (rows - 1),
            "the files of {scene} do not have {columns} by {rows} corners"
        );
        let heights: Vec<_> =
            heights.as_chunks().0.iter().map(|bytes| f32::from_le_bytes(*bytes)).collect();
        ensure!(heights.iter().all(|h| h.is_finite()), "{scene} has corners at no height");
        Ok(Some(Self { cell, columns, rows, heights, folds }))
    }

    pub fn flat(cell: f32, columns: usize, rows: usize, height: f32) -> Self {
        let folds = vec![0; (columns - 1) * (rows - 1)];
        Self { cell, columns, rows, heights: vec![height; columns * rows], folds }
    }

    /// The same ground with every corner higher by so many metres.
    pub fn raised(&self, by: impl IntoIterator<Item = f32>) -> Self {
        let heights = self.heights.iter().zip(by).map(|(height, by)| height + by).collect();
        Self { heights, folds: self.folds.clone(), ..*self }
    }

    /// Whether a place lies on it.
    pub fn has(&self, place: Vec2) -> bool {
        place.cmpge(Vec2::ZERO).all() && place.cmple(self.size()).all()
    }

    /// Metres along X and Y.
    pub fn size(&self) -> Vec2 {
        Vec2::new((self.columns - 1) as f32, (self.rows - 1) as f32) * self.cell
    }

    pub fn lowest(&self) -> f32 {
        self.heights.iter().copied().fold(f32::INFINITY, f32::min)
    }

    fn corner(&self, x: usize, y: usize) -> f32 {
        self.heights[y.min(self.rows - 1) * self.columns + x.min(self.columns - 1)]
    }

    /// The two triangles of a square, folded as it is.
    pub fn square(&self, x: usize, y: usize) -> [[Vec3; 3]; 2] {
        let corner = |x: usize, y: usize| {
            Vec3::new(x as f32 * self.cell, y as f32 * self.cell, self.corner(x, y))
        };
        let (a, b) = (corner(x, y), corner(x + 1, y));
        let (c, d) = (corner(x + 1, y + 1), corner(x, y + 1));
        match self.folds[y * (self.columns - 1) + x] {
            0 => [[a, b, d], [b, c, d]],
            _ => [[a, b, c], [a, c, d]],
        }
    }

    /// Height at a place. Beyond the edge it is that of the edge.
    pub fn at(&self, place: Vec2) -> f32 {
        let at = (place / self.cell).max(Vec2::ZERO);
        let (x, y) = ((at.x as usize).min(self.columns - 2), (at.y as usize).min(self.rows - 2));
        let u = (at.x - x as f32).min(1.0);
        let v = (at.y - y as f32).min(1.0);
        let [a, b] = [self.corner(x, y), self.corner(x + 1, y)];
        let [c, d] = [self.corner(x, y + 1), self.corner(x + 1, y + 1)];
        match (self.folds[y * (self.columns - 1) + x] != 0, u + v < 1.0, u > v) {
            (false, true, _) => a + (b - a) * u + (c - a) * v,
            (false, false, _) => d + (c - d) * (1.0 - u) + (b - d) * (1.0 - v),
            (true, _, true) => a + (b - a) * u + (d - b) * v,
            (true, _, false) => a + (c - a) * v + (d - c) * u,
        }
    }

    /// Up from the ground, smoothed over the neighbouring squares.
    pub fn normal(&self, place: Vec2) -> Vec3 {
        let step = self.cell;
        let slope = |d: Vec2| (self.at(place + d) - self.at(place - d)) / (2.0 * step);
        Vec3::new(-slope(Vec2::new(step, 0.0)), -slope(Vec2::new(0.0, step)), 1.0).normalize()
    }
}

/// How a scene's ground looks, corner by corner.
pub struct Surface {
    /// Kinds of ground by position in the table, each lying over those before it, with the share
    /// that it covers at every corner.
    layers: Vec<(usize, Vec<u8>)>,
    /// Kind whose bare ground lies under everything.
    base: usize,
    /// sRGB, multiplied with everything.
    colors: Option<Vec<u32>>,
    columns: usize,
}

/// The kind of ground of each square.
#[derive(Clone, Debug, Default)]
pub struct Soils {
    columns: usize,
    cell: f32,
    /// Names of the kinds.
    pub names: Vec<String>,
    /// A position in `names`, and whether it was painted there. Along X first.
    pub squares: Vec<(u16, bool)>,
}

impl Soils {
    /// A position in `names`. `None` beside the ground, and in rooms, which have none.
    pub fn at(&self, place: Vec2) -> Option<usize> {
        let rows = self.squares.len().checked_div(self.columns)?;
        let at = place / self.cell;
        let within = at.cmpge(Vec2::ZERO).all()
            && at.cmple(Vec2::new(self.columns as f32, rows as f32)).all();
        // The last corner belongs to the last square.
        let (x, y) = ((at.x as usize).min(self.columns - 1), (at.y as usize).min(rows - 1));
        within.then(|| usize::from(self.squares[y * self.columns + x].0))
    }
}

/// The kind of ground that a climate has where nothing was painted.
///
/// This is a guess from pictures of the game. The scene files do not say it.
fn usual(climate: Climate) -> &'static str {
    match climate {
        Climate::Plain => "turf",
        Climate::Steppe => "steppe",
        Climate::Snow => "snow",
        Climate::Desert => "desert",
    }
}

/// From 0 to 1, the same for the same corner every time.
pub fn chance(x: i32, y: i32, seed: u32) -> f32 {
    // The finaliser of MurmurHash3 over a mix of the numbers.
    let mut h = seed ^ x.cast_unsigned().wrapping_mul(0x9e37_79b1);
    h ^= y.cast_unsigned().wrapping_mul(0x85eb_ca77).rotate_left(13);
    h = (h ^ h >> 16).wrapping_mul(0x85eb_ca6b);
    h = (h ^ h >> 13).wrapping_mul(0xc2b2_ae35);
    ((h ^ h >> 16) >> 8) as f32 / (1 << 24) as f32
}

/// Chances at points a length apart, with smooth values between them.
pub fn waves(place: Vec2, length: f32, seed: u32) -> f32 {
    let at = place / length;
    let low = at.floor();
    let t = at - low;
    let t = t * t * (Vec2::splat(3.0) - t * 2.0);
    let corner = |dx, dy| chance(low.x as i32 + dx, low.y as i32 + dy, seed);
    let along = |dy| corner(0, dy) + (corner(1, dy) - corner(0, dy)) * t.x;
    along(0) + (along(1) - along(0)) * t.y
}

/// Share of the bare ground that grass covers.
///
/// Where nothing was painted, pictures of the game show grass over earth that gets thicker and
/// thinner within some ten metres, on slopes as on level ground. Its mean and spread are theirs. The
/// pattern itself is not.
fn growth(place: Vec2) -> f32 {
    let waves = waves(place, 13.0, 1) * 0.65 + waves(place, 5.0, 2) * 0.35;
    (0.58 + (waves - 0.5) * 2.5).clamp(0.05, 1.0)
}

impl Surface {
    pub fn new(
        scene: &Scene,
        paint: Option<&Paint>,
        kinds: &[GroundKind],
        heights: &Heights,
    ) -> Result<Self> {
        let position = |name: &str| kinds.iter().position(|kind| kind.name == name);
        let climate = scene.region().map_or(Climate::Plain, |region| region.0);
        let base = position(usual(climate)).context("the table has no such ground")?;
        let mut layers = vec![];
        if kinds[base].under.is_some() {
            let corners = (0..heights.rows).flat_map(|y| (0..heights.columns).map(move |x| (x, y)));
            let share = |(x, y): (usize, usize)| {
                (growth(Vec2::new(x as f32, y as f32) * heights.cell) * 255.0) as u8
            };
            layers.push((base, corners.map(share).collect()));
        }
        for layer in paint.iter().flat_map(|paint| &paint.grounds) {
            let kind = position(&layer.name);
            let kind = kind.with_context(|| format!("no kind of ground named {}", layer.name))?;
            layers.push((kind, layer.values.clone()));
        }
        let colors = paint.and_then(|paint| paint.colors.clone());
        Ok(Self { layers, base, colors, columns: heights.columns })
    }

    /// Shares of each layer that can be seen at a corner, below those that lie over it.
    fn seen(&self, x: usize, y: usize) -> impl Iterator<Item = (usize, f32)> {
        let mut left = 1.0;
        self.layers.iter().enumerate().rev().map(move |(i, (_, values))| {
            let share = values.get(y * self.columns + x).map_or(0.0, |&v| f32::from(v) / 255.0);
            let seen = left * share;
            left -= seen;
            (i, seen)
        })
    }

    /// What covers most of each square: the last kind that was painted over more than half of it, or
    /// else what is there where nothing was painted, which is grass or the bare ground under it.
    pub fn soils(&self, kinds: &[GroundKind], heights: &Heights) -> Soils {
        let (columns, rows) = (heights.columns - 1, heights.rows - 1);
        let grown = usize::from(kinds[self.base].under.is_some());
        let bare = kinds[self.base].under.as_ref();
        let bare = bare.and_then(|under| kinds.iter().position(|kind| kind.material == *under));
        let square = |x: usize, y: usize| {
            let covers = |values: &[u8]| {
                let corners = [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)];
                let sum = |(x, y)| u32::from(values[y * self.columns + x]);
                corners.map(sum).iter().sum::<u32>() > 510
            };
            let painted = self.layers[grown..].iter().rev().find(|layer| covers(&layer.1));
            match (painted, self.layers[..grown].first()) {
                (Some((kind, _)), _) => (*kind as u16, true),
                (None, Some((_, grass))) if !covers(grass) => {
                    (bare.unwrap_or(self.base) as u16, false)
                }
                _ => (self.base as u16, false),
            }
        };
        let places = (0..rows).flat_map(|y| (0..columns).map(move |x| (x, y)));
        Soils {
            columns,
            cell: heights.cell,
            names: kinds.iter().map(|kind| kind.name.clone()).collect(),
            squares: places.map(|(x, y)| square(x, y)).collect(),
        }
    }

    /// How much of a corner is covered by a kind of ground that is as green as grass.
    pub fn green(&self, x: usize, y: usize, kinds: &[GroundKind]) -> f32 {
        let green =
            |kind: usize| matches!(kinds[self.layers[kind].0].name.as_str(), "turf" | "steppe");
        self.seen(x, y).filter(|&(i, _)| green(i)).map(|(_, seen)| seen).sum()
    }
}

/// Colour and normal map of a material of the table.
fn textures(
    catalog: &mut Catalog,
    material: &str,
) -> Result<(Option<TextureId>, Option<TextureId>)> {
    let library = catalog.library;
    let found = library.materials().find(|m| m.name.eq_ignore_ascii_case(material));
    let Some(found) = found else {
        *catalog.missing.entry(format!("material {material}")).or_default() += 1;
        return Ok((None, None));
    };
    let color = found.diffuse.as_ref().map(|name| catalog.texture(name, TextureUse::Color));
    let normal = found.normal.as_ref().map(|name| catalog.texture(name, TextureUse::Data));
    Ok((color.transpose()?.flatten(), normal.transpose()?.flatten()))
}

/// Meshes of the ground with their materials.
///
/// A material has room for three kinds of ground over the lowest. Squares go to the material that
/// has the kinds they need. Where there are more, those that are seen least are left out.
pub fn build(
    catalog: &mut Catalog,
    heights: &Heights,
    surface: &Surface,
) -> Result<Vec<(MeshId, MaterialId)>> {
    let kinds = &catalog.library.grounds;
    let (columns, rows) = (heights.columns, heights.rows);
    let lowest = &kinds[surface.base];
    let base = textures(catalog, lowest.under.as_ref().unwrap_or(&lowest.material))?;
    let size = lowest.size;
    let mut sets: BTreeMap<Vec<usize>, Vec<[usize; 2]>> = BTreeMap::new();
    for y in 0..rows - 1 {
        for x in 0..columns - 1 {
            let corners = [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)];
            let mut there = vec![0.0; surface.layers.len()];
            for (x, y) in corners {
                for (i, seen) in surface.seen(x, y) {
                    there[i] += seen;
                }
            }
            let mut there: Vec<(usize, f32)> =
                there.into_iter().enumerate().filter(|&(_, seen)| seen > 0.02).collect();
            there.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
            let mut set: Vec<_> = there.into_iter().take(3).map(|(i, _)| i).collect();
            set.sort_unstable();
            sets.entry(set).or_default().push([x, y]);
        }
    }
    // Squares whose kinds are part of a larger set join it. Fewer materials are fewer draws.
    let larger = |set: &Vec<usize>, sets: &BTreeMap<Vec<usize>, Vec<[usize; 2]>>| {
        let holds = |other: &&Vec<usize>| {
            other.len() > set.len() && set.iter().all(|kind| other.contains(kind))
        };
        sets.keys().filter(holds).max_by_key(|other| (other.len(), sets[*other].len())).cloned()
    };
    let mut order: Vec<_> = sets.keys().cloned().collect();
    order.sort_by_key(Vec::len);
    for set in order {
        if let Some(home) = larger(&set, &sets)
            && let Some(squares) = sets.remove(&set)
        {
            sets.entry(home).or_default().extend(squares);
        }
    }

    let mut out = vec![];
    for (set, squares) in sets {
        let cover = if set.is_empty() {
            None
        } else {
            let mut mask = vec![255; columns * rows * 4];
            for (corner, pixel) in mask.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let share = |i: &usize| surface.layers[*i].1.get(corner).copied().unwrap_or(0);
                let mut shares = set.iter().map(share);
                pixel[..3].fill_with(|| shares.next().unwrap_or(0));
            }
            let mut surfaces = [None; 3];
            for (slot, &i) in surfaces.iter_mut().zip(&set) {
                let kind = &kinds[surface.layers[i].0];
                let (base_color, normal) = textures(catalog, &kind.material)?;
                *slot = base_color.map(|base_color| CoverSurface {
                    base_color,
                    normal,
                    color: TINT,
                    repeat: size / kind.size,
                });
            }
            // Corners of the ground are the middles of the mask's pixels.
            let to_mask = |corners: usize| size / heights.cell / corners as f32;
            Some(Cover {
                mask: catalog.pixels([columns as u32, rows as u32], mask, TextureUse::Data),
                mask_scale: [to_mask(columns), to_mask(rows)],
                mask_offset: [0.5 / columns as f32, 0.5 / rows as f32],
                surfaces,
            })
        };
        let material = Material {
            base_color: base.0,
            normal: base.1,
            color: [TINT[0], TINT[1], TINT[2], 1.0],
            roughness: 0.95,
            cover,
            ..Default::default()
        };
        let material = catalog.add_material("", material);
        let mut pieces: BTreeMap<[usize; 2], Vec<[usize; 2]>> = BTreeMap::new();
        for [x, y] in squares {
            pieces.entry([x / PIECE, y / PIECE]).or_default().push([x, y]);
        }
        for squares in pieces.into_values() {
            let mesh = piece(heights, surface.colors.as_deref(), size, &squares);
            out.push((catalog.made("ground", mesh), material));
        }
    }
    Ok(out)
}

fn piece(
    heights: &Heights,
    colors: Option<&[u32]>,
    size: f32,
    squares: &[[usize; 2]],
) -> MeshContent {
    let mut content = MeshContent::default();
    let mut known = BTreeMap::new();
    for &[x, y] in squares {
        let [a, b, c, d] = [[x, y], [x + 1, y], [x, y + 1], [x + 1, y + 1]].map(|[x, y]| {
            *known.entry([x, y]).or_insert_with(|| {
                let place = Vec2::new(x as f32, y as f32) * heights.cell;
                let normal = heights.normal(place);
                let position = place.extend(heights.corner(x, y));
                let mut corner = vertex(position, normal, (place / size).into());
                // The texture's v runs along +Y.
                let along = (Vec3::X - normal * normal.x).normalize();
                corner.tangent = along.extend(1.0).into();
                let color = colors.and_then(|c| c.get(y * heights.columns + x)).copied();
                // Corners that nobody coloured are 0.
                if let Some(color) = color.filter(|&c| c & 0xff_ffff != 0) {
                    let [blue, green, red, _] = color.to_le_bytes();
                    corner.color = [red, green, blue, 255];
                }
                content.vertices.push(corner);
                content.vertices.len() as u32 - 1
            })
        });
        content.indices.extend(match heights.folds[y * (heights.columns - 1) + x] {
            0 => [a, b, c, b, d, c],
            _ => [a, b, d, a, d, c],
        });
    }
    content
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One square of a metre whose far corner is a metre high.
    fn square(fold: u8) -> Heights {
        Heights {
            cell: 1.0,
            columns: 2,
            rows: 2,
            heights: vec![0.0, 0.0, 0.0, 1.0],
            folds: vec![fold],
        }
    }

    #[test]
    fn heights_follow_the_fold_of_a_square() {
        let middle = Vec2::splat(0.5);
        // Folded between the two low corners, or from the low corner to the high one.
        assert_eq!(square(0).at(middle), 0.0);
        assert_eq!(square(1).at(middle), 0.5);
    }

    #[test]
    fn the_last_kind_that_covers_most_of_a_square_is_there() {
        let kind = |name: &str, material: &str, under: Option<&str>| GroundKind {
            name: name.into(),
            material: material.into(),
            under: under.map(str::to_owned),
            size: 4.0,
            color: None,
        };
        let kinds = [
            kind("turf", "grass", Some("bare")),
            kind("earth", "bare", None),
            kind("path", "gravel", None),
        ];
        // Three squares in a row: grass, earth because grass is thin, and earth with a path over it.
        let grass = vec![200, 200, 50, 0, 200, 200, 50, 0];
        let path = vec![0, 0, 100, 255, 0, 0, 100, 255];
        let surface =
            Surface { layers: vec![(0, grass), (2, path)], base: 0, colors: None, columns: 4 };
        let soils = surface.soils(&kinds, &Heights::flat(2.0, 4, 2, 0.0));
        let at = |x: f32| soils.at(Vec2::new(x, 1.0)).map(|kind| soils.names[kind].as_str());
        assert_eq!(
            [at(1.0), at(3.0), at(5.0), at(6.0)],
            [Some("turf"), Some("earth"), Some("path"), Some("path")]
        );
        assert_eq!([at(-0.1), at(6.1)], [None, None]);
        assert_eq!(
            soils.squares.iter().map(|square| square.1).collect::<Vec<_>>(),
            [false, false, true]
        );
    }

    #[test]
    fn corners_have_their_own_height() {
        let ground = square(0);
        assert_eq!([ground.at(Vec2::ZERO), ground.at(Vec2::ONE)], [0.0, 1.0]);
    }

    #[test]
    fn the_edge_goes_on_beyond_the_ground() {
        assert_eq!(square(1).at(Vec2::splat(9.0)), 1.0);
    }
}
