//! What a remaster has in place of meshes, materials and textures of the game, on its way into a [`Catalog`].
//!
//! Whatever cannot be read stays as the game has it, and [`FromPacks`] says why.

use crate::{
    place::Levels,
    resources::{Catalog, MeshEntry, MeshSource, TextureEntry},
    techniques,
};
use openwarband_remaster::{
    Made, Packs,
    picture::{self, About, Reads},
    shape::{self, Shape},
};
use openwarband_render::{
    Alpha, Finish, Image, Material, MaterialId, MeshId, Technique, TextureId, TextureUse,
};
use openwarband_table::{Words, say, short};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

/// Things that are said about the packs of one scene.
const MOST_TOLD: usize = 100;
/// Alpha below which a pixel counts as a hole, and where the edge of a hole is.
const SEEN_THROUGH: u8 = 250;
const EDGE: f32 = 0.5;
/// How rough a surface is that does not say it.
const ROUGH: f32 = 0.8;

/// What a scene has from packs.
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct FromPacks {
    /// Names of the game, and the pack that has something for them.
    pub meshes: BTreeMap<String, String>,
    pub materials: BTreeMap<String, String>,
    pub textures: BTreeMap<String, String>,
    /// On the graphics card, and how many of the textures were made smaller so that they fit.
    pub megabytes: f64,
    pub smaller: usize,
    /// What is wrong, in both languages.
    pub problems: Vec<[String; 2]>,
    /// Every file that was read, or should have been.
    #[serde(skip)]
    pub files: BTreeSet<PathBuf>,
}

impl FromPacks {
    pub fn is_empty(&self) -> bool {
        let used = [&self.meshes, &self.materials, &self.textures];
        self.problems.is_empty() && used.iter().all(|names| names.is_empty())
    }

    pub(crate) fn tell(&mut self, what: Words) {
        let what = [what.en, what.zh];
        if self.problems.len() < MOST_TOLD && !self.problems.contains(&what) {
            self.problems.push(what);
        }
    }
}

/// The packs, and what has been read of them for one scene.
#[derive(Default)]
pub(crate) struct Remade {
    pub packs: Packs,
    pub report: FromPacks,
    /// Bytes that textures have been promised on the graphics card.
    pub taken: u64,
    shapes: HashMap<PathBuf, Option<Arc<Shape>>>,
    pictures: HashMap<(PathBuf, Reads), Option<Arc<Image>>>,
    meshes: HashMap<(PathBuf, usize, usize, bool), MeshId>,
    /// By their first picture, the rule for their light, whether both sides are seen, and the name that they have
    /// in the game.
    materials: HashMap<(PathBuf, usize, bool, String), MaterialId>,
    textures: HashMap<(PathBuf, Reads), TextureId>,
}

/// Does something with each of them on as many threads as there are, and gives the results in the same order.
fn on_threads<T: Sync, R: Send>(all: &[T], each: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = Mutex::new(all.iter().enumerate());
    let done = Mutex::new(vec![]);
    std::thread::scope(|scope| {
        let threads = std::thread::available_parallelism().map_or(4, usize::from).min(all.len());
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some((n, one)) = next.lock().ok().and_then(|mut next| next.next()) {
                    let result = each(one);
                    if let Ok(mut done) = done.lock() {
                        done.push((n, result));
                    }
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap_or_default();
    done.sort_by_key(|(n, _)| *n);
    done.into_iter().map(|(_, result)| result).collect()
}

fn pictures_of(made: &Made) -> impl Iterator<Item = (PathBuf, Reads)> {
    let one = |path: &Option<PathBuf>, reads| path.clone().map(|path| (path, reads));
    [
        Some((made.color.clone(), Reads::Color)),
        one(&made.normal, Reads::Slopes),
        one(&made.orm, Reads::Numbers),
        one(&made.emission, Reads::Color),
    ]
    .into_iter()
    .flatten()
}

fn shown(path: &Path) -> String {
    // The folder of a material is what tells two files called `color.webp` apart.
    let names: Vec<_> = path.iter().rev().take(2).map(|name| name.to_string_lossy()).collect();
    names.iter().rev().map(|name| &**name).collect::<Vec<_>>().join("/")
}

/// Whether something can be seen through a picture.
fn has_holes(image: &Image) -> bool {
    let small = image.smaller_than(256);
    small.plain(0).as_chunks::<4>().0.iter().any(|pixel| pixel[3] < SEEN_THROUGH)
}

impl Remade {
    pub fn new(packs: Packs) -> Self {
        Self { packs, ..Self::default() }
    }

    /// Lets go of everything that was read.
    pub fn forget(&mut self) {
        self.shapes.clear();
        self.pictures.clear();
    }

    fn told_of(&mut self, path: &Path, why: &Words) {
        let path = shown(path);
        self.report.tell(say!(
            "{path} cannot be used, and the original stays: {why}",
            "{path} 用不了，保持原版：{why}",
            why = why.clone()
        ));
    }

    fn shape(&mut self, path: &Path, mesh: &str) -> Option<Arc<Shape>> {
        if !self.shapes.contains_key(path) {
            let read = shape::read(path, mesh);
            self.take_shape(path, read);
        }
        self.shapes.get(path)?.clone()
    }

    fn take_shape(&mut self, path: &Path, read: Result<Shape, Words>) {
        self.report.files.insert(path.to_owned());
        if let Err(why) = &read {
            self.told_of(path, why);
        }
        if let Ok(Shape { unused, .. }) = &read
            && let [first, ..] = &unused[..]
        {
            let (path, count) = (shown(path), unused.len());
            self.report.tell(say!(
                "{path}: {count} of its objects are not used, such as `{first}`. The names are those of the mesh, and of the mesh with .lod1 to .lod4 behind it",
                "{path}：有 {count} 个物体没有用上，比如 `{first}`。名字要和网格一样，或者在后面加 .lod1 到 .lod4"
            ));
        }
        self.shapes.insert(path.to_owned(), read.ok().map(Arc::new));
    }

    fn picture(&mut self, path: &Path, reads: Reads) -> Option<Arc<Image>> {
        let key = (path.to_owned(), reads);
        if !self.pictures.contains_key(&key) {
            // What is there already leaves so much room.
            let taken: u64 = self.pictures.values().flatten().map(|image| image.bytes()).sum();
            let room = self.packs.room.saturating_sub(self.taken + taken);
            let read = picture::about(path, reads).and_then(|about| {
                let side = picture::fit(&[about], self.packs.side, room)[0];
                picture::read(path, reads, side)
            });
            self.take_picture(key.clone(), read);
        }
        self.pictures.get(&key)?.clone()
    }

    fn take_picture(&mut self, key: (PathBuf, Reads), read: Result<Image, Words>) {
        self.report.files.insert(key.0.clone());
        if let Err(why) = &read {
            self.told_of(&key.0, why);
        }
        self.pictures.insert(key, read.ok().map(Arc::new));
    }
}

impl Catalog<'_> {
    /// Reads what packs have for these meshes, on all threads. Everything can also be read when its turn comes, one
    /// after the other.
    pub(crate) fn look_ahead(&mut self, meshes: &BTreeSet<&str>) {
        let packs = &self.remade.packs;
        if packs.is_empty() {
            return;
        }
        let mut wanted: BTreeMap<PathBuf, &str> = BTreeMap::new();
        let mut materials: BTreeSet<&str> = BTreeSet::new();
        for name in meshes {
            if let Some(used) = packs.mesh(name) {
                wanted.insert(used.what.clone(), name);
            } else if let Ok(levels) = self.library.levels(name) {
                let used = levels.iter().flat_map(|(_, parts)| parts);
                let used = used.filter_map(|part| packs.instead(&part.mesh.material));
                materials.extend(used.map(|used| used.what.material.as_str()));
            }
        }
        let wanted: Vec<_> = wanted.into_iter().collect();
        let shapes = on_threads(&wanted, |(path, mesh)| shape::read(path, mesh));
        let parts =
            shapes.iter().flatten().flat_map(|shape| &shape.levels).flat_map(|level| &level.1);
        materials.extend(parts.map(|part| part.material.as_str()));
        let made = materials.iter().filter_map(|name| packs.material(name));
        let pictures: BTreeMap<PathBuf, Reads> =
            made.flat_map(|used| pictures_of(used.what)).collect();
        // They are made as small as they have to be right away, so that they never take more memory than that.
        let known: Vec<(PathBuf, Reads, About)> = pictures
            .into_iter()
            .filter_map(|(path, reads)| {
                picture::about(&path, reads).ok().map(|about| (path, reads, about))
            })
            .collect();
        let abouts: Vec<_> = known.iter().map(|(.., about)| *about).collect();
        let sides = picture::fit(&abouts, packs.side, packs.room);
        let jobs: Vec<_> = known.into_iter().zip(sides).collect();
        let read = on_threads(&jobs, |((path, reads, _), side)| picture::read(path, *reads, *side));
        for ((path, _), shape) in wanted.iter().zip(shapes) {
            self.remade.take_shape(path, shape);
        }
        for (((path, reads, _), _), image) in jobs.into_iter().zip(read) {
            self.remade.take_picture((path, reads), image);
        }
    }

    /// The model that a pack has in place of a mesh, with its levels of detail. Nothing if there is none, or if
    /// something is missing that it needs.
    pub(crate) fn remade_levels(&mut self, name: &str, turned: bool) -> Option<Levels> {
        let used = self.remade.packs.mesh(name)?;
        let (path, pack) = (used.what.clone(), used.pack.name.clone());
        let shape = self.remade.shape(&path, name)?;
        // It is as bright as the original, and sounds the same underfoot.
        let near = self.library.meshes(name).ok().and_then(|parts| parts.first().copied());
        let looks = near.map(|near| near.mesh.material.clone()).unwrap_or_default();
        let source = near.and_then(|near| self.library.material(near, &looks).ok());
        let technique = source.and_then(|source| self.library.technique(&source.shader));
        let (rule, one_lamp) = techniques::remade(technique.unwrap_or_default());
        let mut levels = vec![];
        for (at, (level, parts)) in shape.levels.iter().enumerate() {
            let mut drawn = vec![];
            for (n, part) in parts.iter().enumerate() {
                let Some(material) =
                    self.made_material(&part.material, rule, part.two_sided, &looks)
                else {
                    let (path, material) = (shown(&path), short(&part.material));
                    self.remade.report.tell(say!(
                        "{path} needs the material `{material}`, which no pack has. The original stays",
                        "{path} 要用材质 `{material}`，没有哪个包里有。保持原版"
                    ));
                    return None;
                };
                if one_lamp {
                    self.one_lamp.insert(material);
                }
                let mesh = match self.remade.meshes.get(&(path.clone(), at, n, turned)) {
                    Some(mesh) => *mesh,
                    None => {
                        let source =
                            MeshSource::Remade { model: shape.clone(), at, part: n, turned };
                        let mesh = self.add_mesh(MeshEntry { name: name.to_owned(), source });
                        self.remade.meshes.insert((path.clone(), at, n, turned), mesh);
                        mesh
                    }
                };
                drawn.push((mesh, material));
            }
            levels.push((*level, drawn));
        }
        self.remade.report.meshes.insert(name.to_ascii_lowercase(), pack);
        Some(levels)
    }

    /// The material that a pack has in place of one of the game, for something that nobody has remade. What can be
    /// seen through stays as in the original.
    pub(crate) fn made_instead(
        &mut self,
        source: &openwarband_assets::Material,
        original: &Material,
    ) -> Option<MaterialId> {
        let used = self.remade.packs.instead(&source.name)?;
        let (new, pack) = (used.what.material.clone(), used.pack.name.clone());
        let technique = self.library.technique(&source.shader).unwrap_or_default();
        let (rule, one_lamp) = techniques::remade(technique);
        let id = self.made_material(&new, rule, original.two_sided, &source.name)?;
        let (name, made) = self.materials[id.0 as usize].clone();
        let Material { alpha, margin, writes_depth, .. } = *original;
        let id = self.add_material(&name, Material { alpha, margin, writes_depth, ..made });
        if one_lamp {
            self.one_lamp.insert(id);
        }
        self.remade.report.materials.insert(source.name.to_ascii_lowercase(), pack);
        Some(id)
    }

    /// A material of a pack. `looks` is the name that it has for whoever asks what a surface is.
    fn made_material(
        &mut self,
        name: &str,
        rule: usize,
        two_sided: bool,
        looks: &str,
    ) -> Option<MaterialId> {
        let made = self.remade.packs.material(name)?.what.clone();
        let key = (made.color.clone(), rule, two_sided, looks.to_owned());
        if let Some(id) = self.remade.materials.get(&key) {
            return Some(*id);
        }
        // All of them, before any gets into the list.
        for (path, reads) in pictures_of(&made) {
            self.remade.picture(&path, reads)?;
        }
        let holes = has_holes(&*self.remade.picture(&made.color, Reads::Color)?);
        let base_color = Some(self.remade_picture(&made.color, Reads::Color)?);
        let mut other = |path: &Option<PathBuf>, reads| {
            path.as_ref().and_then(|path| self.remade_picture(path, reads))
        };
        let normal = other(&made.normal, Reads::Slopes);
        let numbers = other(&made.orm, Reads::Numbers);
        let emission_map = other(&made.emission, Reads::Color);
        let says = numbers.is_some();
        let material = Material {
            base_color,
            normal,
            normal_scale: [1.0, -1.0],
            specular: numbers,
            finish: Finish::Metallic(if says { 1.0 } else { 0.0 }),
            roughness: if says { 1.0 } else { ROUGH },
            emission: [if emission_map.is_some() { 1.0 } else { 0.0 }; 3],
            emission_map,
            alpha: if holes { Alpha::Mask(EDGE) } else { Alpha::Opaque },
            margin: if holes { EDGE } else { 0.0 },
            two_sided: two_sided || holes,
            technique: Some(Technique {
                id: self.rule(rule),
                second: None,
                around: None,
                gloss: [0.0; 3],
                power: 0.0,
                after: false,
            }),
            ..Material::default()
        };
        let id = self.add_material(looks, material);
        self.remade.materials.insert(key, id);
        Some(id)
    }

    fn remade_picture(&mut self, path: &Path, reads: Reads) -> Option<TextureId> {
        let key = (path.to_owned(), reads);
        if let Some(id) = self.remade.textures.get(&key) {
            return Some(*id);
        }
        let image = self.remade.picture(path, reads)?;
        let usage = if reads == Reads::Color { TextureUse::Color } else { TextureUse::Data };
        self.textures.push((TextureEntry::Remade { image, reads, side: u32::MAX }, usage));
        let id = TextureId(self.textures.len() as u32 - 1);
        self.remade.textures.insert(key, id);
        Some(id)
    }

    /// The picture that a pack has in place of a texture of the game.
    pub(crate) fn picture_instead(
        &mut self,
        name: &str,
        original: &Path,
        slopes: bool,
    ) -> TextureEntry {
        let Some(used) = self.remade.packs.texture(name) else {
            return TextureEntry::File(original.to_owned());
        };
        let name = name.to_ascii_lowercase();
        self.remade.report.textures.insert(name, used.pack.name.clone());
        self.remade.report.files.insert(used.what.clone());
        TextureEntry::Instead {
            path: used.what.clone(),
            reads: if slopes { Reads::OldSlopes } else { Reads::Numbers },
            original: original.to_owned(),
            side: u32::MAX,
        }
    }
}
