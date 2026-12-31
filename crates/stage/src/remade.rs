//! What a remaster has in place of meshes, materials and textures of the game, on its way into a [`Catalog`].
//!
//! Whatever cannot be read stays as the game has it, and [`FromPacks`] says why.

use crate::{
    account::{Account, Held},
    garment::Garment,
    place::Levels,
    resources::{Catalog, MeshEntry, MeshSource, Remake, TextureEntry},
    techniques,
};
use openwarband_assets::Located;
use openwarband_remaster::{
    Made, Packs,
    picture::{self, Reads},
    shape::{self, Shape},
};
use openwarband_render::{
    Alpha, Finish, Image, Material, MaterialId, Technique, TextureId, TextureUse,
};
use openwarband_table::{Words, say, short};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
};

/// Things that are said about the packs of one scene.
const MOST_TOLD: usize = 100;
/// Alpha below which a pixel counts as a hole, and where the edge of a hole is.
const SEEN_THROUGH: u8 = 250;
const EDGE: f32 = 0.5;
/// Threads that read what comes into a scene later.
const FETCHERS: usize = 2;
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

/// A mesh of the game as it is wanted.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Wanted {
    /// In small letters.
    name: String,
    /// For places that mirror.
    turned: bool,
    /// Somebody wears or holds it, in this frame of its vertex animation.
    worn: Option<Option<i32>>,
}

/// By its file, and what its numbers mean.
type Key = (PathBuf, Reads);

/// Something that a mesh needs which is not there yet.
struct Request {
    /// The mesh of the game, in small letters.
    name: String,
    /// The model that a pack has in its place, or else materials that a pack has for the original.
    shape: Option<PathBuf>,
    materials: BTreeSet<String>,
    /// Pictures that are there.
    known: HashSet<Key>,
    packs: Packs,
    account: Account,
}

/// What a [`Request`] has got.
struct Fetched {
    name: String,
    shape: Option<(PathBuf, Result<Shape, Words>)>,
    pictures: Vec<(Key, Result<Held, Words>)>,
}

/// Threads that read files of packs while pictures go on.
struct Fetchers {
    asked: mpsc::Sender<Request>,
    done: mpsc::Receiver<Fetched>,
}

impl Request {
    fn fetch(self) -> Fetched {
        let Self { name, shape, mut materials, known, packs, account } = self;
        let shape = shape.map(|path| {
            let shape = shape::read(&path, &name);
            (path, shape)
        });
        let parts = shape.iter().flat_map(|(_, shape)| shape).flat_map(|shape| &shape.levels);
        materials.extend(parts.flat_map(|(_, parts)| parts).map(|part| part.material.clone()));
        let made = materials.iter().filter_map(|name| packs.material(name));
        let wanted: BTreeMap<PathBuf, Reads> =
            made.flat_map(|used| pictures_of(used.what)).collect();
        let wanted = wanted.into_iter().filter(|key| !known.contains(key)).collect();
        let pictures = read_pictures(&packs, &account, wanted, false);
        Fetched { name, shape, pictures }
    }
}

/// Reads pictures, each as small as it has to be for all of them to fit. They have their room before any of them is
/// read. `at_once` uses as many threads as there are. Without it, this one does everything, and leaves the others to
/// the game.
fn read_pictures(
    packs: &Packs,
    account: &Account,
    wanted: Vec<Key>,
    at_once: bool,
) -> Vec<(Key, Result<Held, Words>)> {
    let known = wanted.into_iter().map(|(path, reads)| {
        let about = picture::about(&path, reads);
        ((path, reads), about)
    });
    let known: Vec<_> = known.collect();
    let abouts: Vec<_> =
        known.iter().filter_map(|(_, about)| about.as_ref().ok().copied()).collect();
    let mut claims = account.claim(&abouts, packs.side, packs.room).into_iter();
    let mut jobs = vec![];
    let mut out = vec![];
    for (key, about) in known {
        match about.map(|about| (about, claims.next())) {
            Ok((about, Some(claim))) => jobs.push((key, about, claim)),
            Ok((_, None)) => {}
            Err(why) => out.push((key, Err(why))),
        }
    }
    let read = |((path, reads), about, claim): (Key, _, _)| {
        let held = Held::read(&path, reads, about, claim);
        ((path, reads), held)
    };
    match at_once {
        true => out.extend(on_threads(jobs, read)),
        false => out.extend(jobs.into_iter().map(read)),
    }
    out
}

impl Fetchers {
    fn new() -> Self {
        let (asked, jobs) = mpsc::channel::<Request>();
        // What is ready does not pile up while nobody takes it.
        let (sender, done) = mpsc::sync_channel(FETCHERS);
        let jobs = Arc::new(Mutex::new(jobs));
        for _ in 0..FETCHERS {
            let (jobs, sender) = (jobs.clone(), sender.clone());
            // They end when nobody can ask them any more, or wants to have what they got.
            std::thread::spawn(move || {
                let next = || jobs.lock().ok()?.recv().ok();
                while let Some(request) = next() {
                    if sender.send(request.fetch()).is_err() {
                        break;
                    }
                }
            });
        }
        Self { asked, done }
    }
}

/// The packs, and what has been read of them for one scene.
#[derive(Default)]
pub(crate) struct Remade {
    pub packs: Packs,
    pub report: FromPacks,
    /// Room that textures take, from before they are read until they leave the graphics card.
    pub account: Account,
    shapes: HashMap<PathBuf, Option<Arc<Shape>>>,
    pictures: HashMap<Key, Option<Arc<Held>>>,
    /// Meshes of the game that can be made without reading any file of a pack.
    ready: HashSet<String>,
    /// What has been made of a model, or that it could not be used.
    levels: HashMap<Wanted, Option<Levels>>,
    fetching: HashSet<String>,
    fetchers: Option<Fetchers>,
    /// By their first picture, the rule for their light, whether both sides are seen, and the name that they have
    /// in the game.
    materials: HashMap<(PathBuf, usize, bool, String), MaterialId>,
    textures: HashMap<Key, TextureId>,
    /// Colours that something can be seen through.
    holes: HashSet<PathBuf>,
}

/// Does something with each of them on as many threads as there are, and gives the results in the same order.
pub(crate) fn on_threads<T: Send, R: Send>(all: Vec<T>, each: impl Fn(T) -> R + Sync) -> Vec<R> {
    let count = all.len();
    let next = Mutex::new(all.into_iter().enumerate());
    let done = Mutex::new(vec![]);
    std::thread::scope(|scope| {
        let threads = std::thread::available_parallelism().map_or(4, usize::from).min(count);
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

    fn picture(&mut self, path: &Path, reads: Reads) -> Option<Arc<Held>> {
        let key = (path.to_owned(), reads);
        if !self.pictures.contains_key(&key) {
            for (key, read) in read_pictures(&self.packs, &self.account, vec![key.clone()], false) {
                self.take_picture(key, read);
            }
        }
        self.pictures.get(&key)?.clone()
    }

    /// Whether everything that a material shows has been read, or cannot be.
    fn has_material(&self, name: &str) -> bool {
        let made = self.packs.material(name);
        made.is_none_or(|used| {
            let mut all = pictures_of(used.what);
            all.all(|key| self.textures.contains_key(&key) || self.pictures.contains_key(&key))
        })
    }

    fn take_picture(&mut self, key: Key, read: Result<Held, Words>) {
        self.report.files.insert(key.0.clone());
        if let Err(why) = &read {
            self.told_of(&key.0, why);
        }
        self.pictures.insert(key, read.ok().map(Arc::new));
    }
}

impl<'a> Catalog<'a> {
    /// Reads what packs have for these meshes, on all threads. Everything can also be read when its turn comes, one
    /// after the other.
    pub(crate) fn look_ahead(&mut self, meshes: &BTreeSet<&str>) {
        let known: HashSet<&str> = self.remade.levels.keys().map(|own| &*own.name).collect();
        let meshes = meshes.iter().filter(|name| !known.contains(&*name.to_ascii_lowercase()));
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
        let shapes = on_threads(wanted.iter().collect(), |(path, mesh)| shape::read(path, mesh));
        let parts =
            shapes.iter().flatten().flat_map(|shape| &shape.levels).flat_map(|level| &level.1);
        materials.extend(parts.map(|part| part.material.as_str()));
        let made = materials.iter().filter_map(|name| packs.material(name));
        let pictures: BTreeMap<PathBuf, Reads> =
            made.flat_map(|used| pictures_of(used.what)).collect();
        let there = &self.remade.textures;
        let pictures = pictures.into_iter().filter(|key| !there.contains_key(key)).collect();
        let read = read_pictures(packs, &self.remade.account, pictures, true);
        for ((path, _), shape) in wanted.iter().zip(shapes) {
            self.remade.take_shape(path, shape);
        }
        for (key, read) in read {
            self.remade.take_picture(key, read);
        }
    }

    /// Whether something that packs have for one of these meshes is still being read. Whoever cannot wait asks again
    /// later. This begins with it, and also takes in what has been read since the last time. With each name, whether
    /// somebody wears it, and in which frame.
    pub(crate) fn is_fetching<'n>(
        &mut self,
        meshes: impl IntoIterator<Item = (&'n str, Option<Option<i32>>)>,
    ) -> bool {
        let library = self.library;
        let remade = &mut self.remade;
        if remade.packs.is_empty() {
            return false;
        }
        while let Some(fetched) = remade.fetchers.as_ref().and_then(|own| own.done.try_recv().ok())
        {
            remade.fetching.remove(&fetched.name);
            if let Some((path, shape)) = fetched.shape
                && !remade.shapes.contains_key(&path)
            {
                remade.take_shape(&path, shape);
            }
            for (key, read) in fetched.pictures {
                if !remade.textures.contains_key(&key) && !remade.pictures.contains_key(&key) {
                    remade.take_picture(key, read);
                }
            }
        }
        let mut waits = false;
        for (name, worn) in meshes {
            let wanted = Wanted { name: name.to_ascii_lowercase(), turned: false, worn };
            let name = &wanted.name;
            let shape = remade.packs.mesh(name).map(|used| used.what.clone());
            let mut materials = BTreeSet::new();
            if let Some(path) = &shape {
                if remade.levels.contains_key(&wanted) || remade.shapes.contains_key(path) {
                    continue;
                }
            } else if !remade.ready.contains(name) {
                let levels = library.levels(name).unwrap_or_default();
                let used = levels.iter().flat_map(|(_, parts)| parts);
                let used = used.filter_map(|part| remade.packs.instead(&part.mesh.material));
                let used = used.map(|used| used.what.material.clone());
                materials.extend(used.filter(|name| !remade.has_material(name)));
            }
            if shape.is_none() && materials.is_empty() {
                remade.ready.insert(wanted.name);
                continue;
            }
            waits = true;
            if remade.fetching.insert(name.clone()) {
                let there = remade.textures.keys().chain(remade.pictures.keys());
                let request = Request {
                    name: wanted.name,
                    shape,
                    materials,
                    known: there.cloned().collect(),
                    packs: remade.packs.clone(),
                    account: remade.account.clone(),
                };
                let fetchers = remade.fetchers.get_or_insert_with(Fetchers::new);
                _ = fetchers.asked.send(request);
            }
        }
        waits
    }

    /// The model that a pack has in place of a mesh, with its levels of detail. Nothing if there is none, or if
    /// something is missing that it needs.
    pub(crate) fn remade_levels(&mut self, name: &str, turned: bool) -> Option<Levels> {
        self.remade_as(Wanted { name: name.to_ascii_lowercase(), turned, worn: None })
    }

    /// The same for something that somebody wears or holds. It bends as the original does, and what is painted on the
    /// original can be painted on it.
    pub(crate) fn remade_worn(&mut self, name: &str, frame: Option<i32>) -> Option<Levels> {
        self.remade_as(Wanted { name: name.to_ascii_lowercase(), turned: false, worn: Some(frame) })
    }

    /// What the finest level of [`Self::remade_levels`] is made of, for who moves it himself.
    pub(crate) fn finest_of(&self, name: &str) -> Vec<Remake> {
        let path = self.remade.packs.mesh(name).map(|used| used.what);
        let shape = path.and_then(|path| self.remade.shapes.get(path)).cloned().flatten();
        let count = shape.iter().flat_map(|shape| &shape.levels[0].1).count();
        let part = |n| {
            shape.clone().map(|model| Remake {
                model,
                at: 0,
                part: n,
                turned: false,
                garment: None,
            })
        };
        (0..count).filter_map(part).collect()
    }

    /// Whether a material is one of a pack.
    pub(crate) fn is_of_pack(&self, material: MaterialId) -> bool {
        self.remade.materials.values().any(|own| *own == material)
    }

    fn remade_as(&mut self, wanted: Wanted) -> Option<Levels> {
        if let Some(known) = self.remade.levels.get(&wanted) {
            return known.clone();
        }
        let used = self.remade.packs.mesh(&wanted.name)?;
        let (path, pack) = (used.what.clone(), used.pack.name.clone());
        let shape = self.remade.shape(&path, &wanted.name);
        let levels = shape.and_then(|shape| self.levels_of(&wanted, &path, &shape));
        if levels.is_some() {
            self.remade.report.meshes.insert(wanted.name.clone(), pack);
        }
        self.remade.levels.insert(wanted, levels.clone());
        levels
    }

    fn levels_of(&mut self, wanted: &Wanted, path: &Path, shape: &Arc<Shape>) -> Option<Levels> {
        // It is as bright as the original, and sounds the same underfoot.
        let library = self.library;
        let original = library.meshes(&wanted.name).unwrap_or_default();
        let near = original.first().copied();
        let looks = near.map(|near| near.mesh.material.clone()).unwrap_or_default();
        let source = near.and_then(|near| library.material(near, &looks).ok());
        let technique = source.and_then(|source| library.technique(&source.shader));
        let (rule, one_lamp) = techniques::remade(technique.unwrap_or_default());
        let garment = match wanted.worn {
            Some(frame) if frame.is_some() || original.iter().any(|part| part.mesh.skinned) => {
                match Garment::new(&original, frame) {
                    Ok(garment) => Some(Arc::new(garment)),
                    Err(error) => {
                        self.remade.told_of(path, &Words::same(format!("{error:#}")));
                        return None;
                    }
                }
            }
            _ => None,
        };
        // All materials, before anything gets into the list.
        let parts = shape.levels.iter().flat_map(|(_, parts)| parts);
        let mut materials = HashMap::new();
        for part in parts {
            let key = (part.material.as_str(), part.two_sided);
            if materials.contains_key(&key) {
                continue;
            }
            let Some(material) = self.material_of(key, near, rule, &looks, wanted.worn.is_some())
            else {
                let (path, material) = (shown(path), short(key.0));
                self.remade.report.tell(say!(
                    "{path} needs the material `{material}`, which neither a pack nor the game has. The original stays",
                    "{path} 要用材质 `{material}`，包和游戏里都没有。保持原版"
                ));
                return None;
            };
            if one_lamp {
                self.one_lamp.insert(material);
            }
            materials.insert(key, material);
        }
        let mut levels = vec![];
        for (at, (level, parts)) in shape.levels.iter().enumerate() {
            let mut drawn = vec![];
            for (n, part) in parts.iter().enumerate() {
                let (model, garment) = (shape.clone(), garment.clone());
                let remake = Remake { model, at, part: n, turned: wanted.turned, garment };
                let source = MeshSource::Remade(remake);
                let mesh = self.add_mesh(MeshEntry { name: wanted.name.clone(), source });
                drawn.push((mesh, materials[&(part.material.as_str(), part.two_sided)]));
            }
            levels.push((*level, drawn));
        }
        Some(levels)
    }

    /// What a model calls this: a material of a pack, or one of the game, as the original has where it is painted.
    fn material_of(
        &mut self,
        (name, two_sided): (&str, bool),
        near: Option<Located<'a>>,
        rule: usize,
        looks: &str,
        worn: bool,
    ) -> Option<MaterialId> {
        if self.remade.packs.material(name).is_some() {
            return self.made_material(name, rule, two_sided, looks);
        }
        let near = near?;
        self.library.material(near, name).ok()?;
        self.material(near, name, worn).ok()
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
            if !self.remade.textures.contains_key(&(path.clone(), reads)) {
                self.remade.picture(&path, reads)?;
            }
        }
        let base_color = Some(self.remade_picture(&made.color, Reads::Color)?);
        let holes = self.remade.holes.contains(&made.color);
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
        let held = self.remade.picture(path, reads)?;
        // From here on the list of textures has it.
        self.remade.pictures.remove(&key);
        if reads == Reads::Color && has_holes(&held.image) {
            self.remade.holes.insert(path.to_owned());
        }
        let usage = if reads == Reads::Color { TextureUse::Color } else { TextureUse::Data };
        self.textures.push((TextureEntry::Remade { held, reads }, usage));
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
            room: None,
        }
    }
}
