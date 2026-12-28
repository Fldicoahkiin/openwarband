//! What stands in the way in a scene of the game, from the game's own files.
//!
//! `wse3-assets` does not read collision bodies yet, so the meshes that are seen are taken instead:
//! of the room, of the props and of barriers, which only the scene editor shows. Plants are left
//! out, because their leaves would stop people.

use anyhow::{Context, Result, ensure};
use glam::{Affine3A, Mat3, Vec3};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};
use wse3_assets::{Library, Object, ObjectKind, Paint, SceneFile};

/// Which scene, and where its files are.
#[derive(Clone, Debug)]
pub struct Wanted {
    pub game: PathBuf,
    pub module: String,
    pub scene: String,
    /// A folder with the heights of the ground, which the game generates. `docs/places.md` says what
    /// is in it. Flat if left out.
    pub grounds: Option<PathBuf>,
}

/// Where the scene says that people start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry {
    pub number: u32,
    pub position: Vec3,
    /// Radians. 0 is towards +Y, and it grows to the left.
    pub yaw: f32,
}

#[derive(Debug, Default)]
pub struct Shapes {
    /// Three corners make a triangle.
    pub corners: Vec<Vec3>,
    /// For each triangle, one of `names`.
    pub materials: Vec<usize>,
    pub names: Vec<String>,
    pub entries: Vec<Entry>,
    /// What was put up and what was not, with how often.
    pub counts: BTreeMap<&'static str, u32>,
    /// Names that the module does not have.
    pub missing: BTreeMap<String, u32>,
}

/// The kind of a prop is the last byte of its flags, as `header_scene_props.py` of the module system
/// has it: barriers for everybody, for those who want to leave, in three dimensions, for the player.
const BARRIERS: [u64; 4] = [9, 10, 12, 13];

#[derive(Deserialize)]
struct Line {
    scene: String,
    cell: Option<f32>,
    columns: Option<usize>,
    rows: Option<usize>,
    /// The height of a ground that is nothing but level.
    flat: Option<f32>,
}

/// Heights of the corners of a grid, along X first, and how its squares are folded.
struct Grid {
    cell: f32,
    columns: usize,
    rows: usize,
    heights: Vec<f32>,
    folds: Vec<u8>,
}

impl Grid {
    fn flat(columns: usize, rows: usize, height: f32) -> Self {
        let folds = vec![0; (columns - 1) * (rows - 1)];
        Self { cell: 2.0, columns, rows, heights: vec![height; columns * rows], folds }
    }

    fn read(folder: &Path, scene: &str) -> Result<Option<Self>> {
        let read = |name: &str| {
            let path = folder.join(name);
            std::fs::read(&path).with_context(|| path.display().to_string())
        };
        let lines: Vec<Line> = serde_json::from_slice(&read("index.json")?)?;
        let Some(line) = lines.into_iter().find(|line| line.scene.eq_ignore_ascii_case(scene))
        else {
            return Ok(None);
        };
        let (Some(cell), Some(columns), Some(rows)) = (line.cell, line.columns, line.rows) else {
            return Ok(line.flat.map(|height| Self::flat(101, 101, height)));
        };
        let range = 2..=4096;
        ensure!(range.contains(&columns) && range.contains(&rows), "{columns} by {rows} corners");
        let heights = read(&format!("{}.f32", line.scene))?;
        let folds = read(&format!("{}.u8", line.scene))?;
        ensure!(
            heights.len() == columns * rows * 4 && folds.len() == (columns - 1) * (rows - 1),
            "the files of {scene} do not have {columns} by {rows} corners"
        );
        let heights: Vec<f32> =
            heights.as_chunks().0.iter().map(|bytes| f32::from_le_bytes(*bytes)).collect();
        ensure!(heights.iter().all(|h| h.is_finite()), "{scene} has corners at no height");
        Ok(Some(Self { cell, columns, rows, heights, folds }))
    }
}

impl Shapes {
    fn name(&mut self, name: &str) -> usize {
        self.names.iter().position(|n| n == name).unwrap_or_else(|| {
            self.names.push(name.to_owned());
            self.names.len() - 1
        })
    }

    fn count(&mut self, what: &'static str) {
        *self.counts.entry(what).or_default() += 1;
    }

    /// The finest level of a mesh. `false` if the module does not have it.
    fn mesh(&mut self, library: &Library, name: &str, place: Affine3A) -> Result<bool> {
        let Ok(parts) = library.meshes(name) else {
            *self.missing.entry(name.to_owned()).or_default() += 1;
            return Ok(false);
        };
        let mirrored = place.matrix3.determinant() < 0.0;
        for part in parts {
            let geometry = part.archive.geometry(part.mesh, None)?;
            let material = self.name(&part.mesh.material);
            for &[a, b, c] in geometry.indices.as_chunks::<3>().0 {
                // A mirrored prop would show its inside.
                let order = if mirrored { [a, c, b] } else { [a, b, c] };
                self.corners.extend(order.map(|index| {
                    let position = geometry.vertices[index as usize].position;
                    place.transform_point3(position.into())
                }));
            }
            self.materials.resize(self.corners.len() / 3, material);
        }
        Ok(true)
    }

    fn ground(&mut self, grid: &Grid, paint: Option<&Paint>) {
        let paint = paint.filter(|p| [p.columns, p.rows] == [grid.columns, grid.rows]);
        for y in 0..grid.rows - 1 {
            for x in 0..grid.columns - 1 {
                let corner = |dx: usize, dy: usize| {
                    let height = grid.heights[(y + dy) * grid.columns + x + dx];
                    Vec3::new((x + dx) as f32 * grid.cell, (y + dy) as f32 * grid.cell, height)
                };
                let (a, b, c, d) = (corner(0, 0), corner(1, 0), corner(1, 1), corner(0, 1));
                let folded = grid.folds[y * (grid.columns - 1) + x] != 0;
                self.corners.extend(if folded { [a, b, c, a, c, d] } else { [a, b, d, b, c, d] });
                // The kind that covers most of the square. Later ones lie over earlier ones.
                let covers = |values: &[u8]| {
                    let at = |dx: usize, dy: usize| values[(y + dy) * grid.columns + x + dx];
                    [at(0, 0), at(1, 0), at(1, 1), at(0, 1)].map(u32::from).iter().sum::<u32>()
                        > 510
                };
                let kinds = paint.iter().flat_map(|paint| paint.grounds.iter().rev());
                let kind = kinds.into_iter().find(|layer| covers(&layer.values));
                let name = self.name(kind.map_or("ground", |layer| &layer.name));
                self.materials.extend([name; 2]);
            }
        }
    }

    fn object(&mut self, library: &Library, object: &Object) -> Result<()> {
        match object.kind {
            ObjectKind::Prop => {
                let Ok(prop) = library.prop(&object.name) else {
                    *self.missing.entry(object.name.clone()).or_default() += 1;
                    return Ok(());
                };
                let barrier = BARRIERS.contains(&(prop.flags & 0xff));
                if prop.invisible() && !barrier {
                    self.count("props that nobody sees");
                } else if let Some(mesh) = &prop.mesh
                    && self.mesh(library, mesh, placement(object))?
                {
                    self.count(if barrier { "barriers" } else { "props" });
                }
            }
            ObjectKind::Plant => self.count("plants left out"),
            ObjectKind::Item => self.count("items left out"),
            ObjectKind::Entry => {
                let [x, y, _] = object.axes[1];
                let (position, yaw) = (object.position.into(), (-x).atan2(y));
                self.entries.push(Entry { number: object.entry, position, yaw });
            }
            ObjectKind::Passage | ObjectKind::Unused => {}
        }
        Ok(())
    }

    pub fn read(library: &Library, wanted: &Wanted) -> Result<Self> {
        let scene = library.scene(&wanted.scene)?;
        let mut shapes = Self::default();
        if let Some(room) = &scene.mesh {
            shapes.mesh(library, room, Affine3A::IDENTITY)?;
        }
        // Some scenes have no file: nothing was put into them.
        let file = library.scene_file(&scene.name).unwrap_or_else(|_| SceneFile::default());
        if scene.generated() {
            let given = wanted.grounds.as_deref().map(|folder| Grid::read(folder, &scene.name));
            let grid = match given.transpose()?.flatten() {
                Some(grid) => grid,
                None => {
                    shapes.count("grounds that are flat for want of heights");
                    let size = file.paint.as_ref().map_or([101; 2], |p| [p.columns, p.rows]);
                    Grid::flat(size[0].max(2), size[1].max(2), 0.0)
                }
            };
            shapes.ground(&grid, file.paint.as_ref());
        }
        for (i, object) in file.objects.iter().enumerate() {
            let done = shapes.object(library, object);
            done.with_context(|| format!("object {i} of {}", scene.name))?;
        }
        shapes.entries.sort_by_key(|entry| entry.number);
        Ok(shapes)
    }
}

fn placement(object: &Object) -> Affine3A {
    let [right, front, up] = object.axes.map(Vec3::from);
    let [x, y, z] = object.scale;
    let axes = Mat3::from_cols(right * x, front * y, up * z);
    Affine3A::from_mat3_translation(axes, object.position.into())
}
