//! The resources of one module, found by name the way the module declares them.

use crate::{
    AT_HAND, Archive, BodyShape, Clip, Error, GroundKind, Material, Mesh, Offer, ParticleSystem,
    PictureEffect, PlantKind, PropKind, Result, Scene, SceneDocument, SceneFile, Skeleton, Sky,
    WalkMesh, decoded,
    models::{LEVELS, Models},
    particles, read,
    tables::{self, Action, Item, Skin, Troop},
    world,
};
use openwarband_module::Folder;
use openwarband_terrain::Recipe;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

/// Archives that are loaded without being listed in module.ini.
const CORE: [&str; 5] =
    ["core_shaders", "core_textures", "core_materials", "core_pictures", "core_ui_meshes"];

type Files = HashMap<String, PathBuf>;

/// A mesh and the archive it is in.
#[derive(Clone, Copy)]
pub struct Located<'a> {
    pub archive: &'a Archive,
    pub mesh: &'a Mesh,
    source: usize,
}

pub struct Library {
    archives: Vec<Archive>,
    textures: [Files; 3],
    models: Models,
    clips: HashMap<String, (usize, usize)>,
    /// Collision bodies by lower case name.
    bodies: HashMap<String, (usize, usize)>,
    pub actions: Vec<Action>,
    pub items: Vec<Item>,
    pub skins: Vec<Skin>,
    pub troops: Vec<Troop>,
    pub scenes: Vec<Scene>,
    pub props: Vec<PropKind>,
    pub plants: Vec<PlantKind>,
    /// In the order of their numbers.
    pub grounds: Vec<GroundKind>,
    /// How grounds are made from their codes. A plugin can change it.
    pub recipe: Recipe,
    pub skies: Vec<Sky>,
    /// What is done to finished pictures, by the names that skies have for it.
    pub picture_effects: Vec<PictureEffect>,
    /// In the order of their numbers.
    pub particle_systems: Vec<ParticleSystem>,
    scene_files: Files,
    /// Declared archives that are missing or damaged.
    pub warnings: Vec<String>,
}

/// Files in a folder by lower case name without extension.
fn files(folder: &Path, extension: &str) -> Result<Files> {
    let mut found = Files::new();
    if !folder.is_dir() {
        return Ok(found);
    }
    let error = |source| Error::File { path: folder.to_owned(), source };
    for entry in std::fs::read_dir(folder).map_err(error)? {
        let path = entry.map_err(error)?.path();
        if path.extension().is_some_and(|e| e.eq_ignore_ascii_case(extension))
            && let Some(stem) = path.file_stem()
        {
            found.insert(stem.to_string_lossy().to_ascii_lowercase(), path);
        }
    }
    Ok(found)
}

/// `load_resource` lines name archives of the game, `load_mod_resource` lines those of the module.
fn declared(ini: &str) -> impl Iterator<Item = (bool, &str)> {
    ini.lines().filter_map(|line| {
        let (key, value) = line.split('#').next()?.split_once('=')?;
        let own = match key.trim() {
            "load_resource" => false,
            "load_mod_resource" | "load_module_resource" => true,
            _ => return None,
        };
        Some((own, value.split_whitespace().next()?))
    })
}

fn named<'a, T>(
    kind: &'static str,
    name: &str,
    mut items: impl Iterator<Item = &'a T>,
    id: impl Fn(&T) -> &str,
) -> Result<&'a T> {
    items
        .find(|item| id(item).eq_ignore_ascii_case(name))
        .ok_or_else(|| Error::Missing { kind, name: name.into() })
}

/// Files in a folder of a module by lower case name without extension, with those that lie over it.
fn own_files(module: &Folder, folder: &str, extension: &str) -> Result<Files> {
    let mut found = files(&module.path().join(folder), extension)?;
    let over = module.over_in(folder, extension);
    found.extend(over.map(|(name, path)| (name.to_owned(), path.to_owned())));
    Ok(found)
}

impl Library {
    /// `game` holds CommonRes, Textures and Modules.
    pub fn open(game: &Path, module: &str) -> Result<Self> {
        Self::open_module(game, &Folder::of(game, module))
    }

    /// The same for a module that has something over it.
    pub fn open_module(game: &Path, module: &Folder) -> Result<Self> {
        let root = module.path();
        let read_text = |name: &str| {
            let error = |source| Error::File { path: root.join(name), source };
            module.read(name).map(decoded).map_err(error)
        };
        let ini = read_text("module.ini")?;
        let common = files(&game.join("CommonRes"), "brf")?;
        let own = own_files(module, "Resource", "brf")?;
        let mut library = Self {
            archives: vec![],
            // The module's own textures win over the game's, and the finer ones of those over the others.
            textures: [
                own_files(module, "Textures", "dds")?,
                files(&game.join("TexturesHD"), "dds")?,
                files(&game.join("Textures"), "dds")?,
            ],
            models: Models::default(),
            clips: HashMap::new(),
            bodies: HashMap::new(),
            actions: vec![],
            items: vec![],
            skins: vec![],
            troops: vec![],
            scenes: vec![],
            props: vec![],
            plants: vec![],
            grounds: vec![],
            recipe: Recipe::original(),
            skies: vec![],
            picture_effects: vec![],
            particle_systems: vec![],
            scene_files: HashMap::new(),
            warnings: vec![],
        };
        let core = CORE.iter().map(|&name| (own.contains_key(name), name));
        for (is_own, name) in core.chain(declared(&ini)) {
            let folder = if is_own { &own } else { &common };
            match folder.get(&name.to_ascii_lowercase()) {
                Some(path) => library.add(path),
                None => library.warnings.push(format!("archive {name} is missing")),
            }
        }
        let table = |file: &str| read_text(file).map(|text| (root.join(file), text));
        let (path, text) = table("particle_systems.txt")?;
        library.particle_systems = particles::systems(&text).map_err(|e| e.at(&path))?;
        let (path, text) = table("actions.txt")?;
        library.actions = tables::actions(&text).map_err(|e| e.at(&path))?;
        let (path, text) = table("item_kinds1.txt")?;
        library.items = tables::items(&text).map_err(|e| e.at(&path))?;
        let (path, text) = table("skins.txt")?;
        library.skins = tables::skins(&text).map_err(|e| e.at(&path))?;
        let (path, text) = table("troops.txt")?;
        library.troops = tables::troops(&text).map_err(|e| e.at(&path))?;
        let (path, text) = table("scenes.txt")?;
        library.scenes = world::scenes(&text).map_err(|e| e.at(&path))?;
        // Modules from before 1.150 have none.
        if module.has("postfx.txt") {
            let (path, text) = table("postfx.txt")?;
            library.picture_effects = world::picture_effects(&text).map_err(|e| e.at(&path))?;
        }
        let (path, text) = table("scene_props.txt")?;
        library.props = world::props(&text).map_err(|e| e.at(&path))?;
        // Tables that a module leaves out are those of the game.
        let table = |file: &str| {
            let own = format!("Data/{file}");
            if module.has(&own) {
                return read_text(&own).map(|text| (root.join(&own), text));
            }
            let path = game.join("Data").join(file);
            read(&path).map(|bytes| (path, decoded(bytes)))
        };
        let (path, text) = table("flora_kinds.txt")?;
        library.plants = world::plants(&text).map_err(|e| e.at(&path))?;
        let (path, text) = table("ground_specs.txt")?;
        library.grounds = world::grounds(&text).map_err(|e| e.at(&path))?;
        let (path, text) = table("skyboxes.txt")?;
        library.skies = world::skies(&text).map_err(|e| e.at(&path))?;
        library.scene_files = own_files(module, "SceneObj", "sco")?;
        Ok(library)
    }

    fn add(&mut self, path: &Path) {
        let archive = match read(path).and_then(Archive::parse).map_err(|e| e.at(path)) {
            Ok(archive) => archive,
            // The game skips a damaged archive, so one does not make a module unusable.
            Err(e) => return self.warnings.push(e.to_string()),
        };
        let source = self.archives.len();
        for (i, mesh) in archive.meshes.iter().enumerate() {
            self.models.add(&mesh.name, (source, i));
        }
        for (i, name) in archive.animations().enumerate() {
            self.clips.entry(name.to_ascii_lowercase()).or_insert((source, i));
        }
        for (i, (name, _)) in archive.bodies.iter().enumerate() {
            self.bodies.entry(name.to_ascii_lowercase()).or_insert((source, i));
        }
        self.archives.push(archive);
    }

    /// The meshes of a level of a model, in the order of loading. Those without triangles are left out: some
    /// coarse levels are nothing else. None if it has no such level.
    fn level(&self, name: &str, level: usize) -> Option<Vec<Located<'_>>> {
        let located = |(source, i): (usize, usize)| {
            let archive = &self.archives[source];
            Located { archive, mesh: &archive.meshes[i], source }
        };
        let parts = self.models.level(name, level)?.map(located);
        Some(parts.filter(|part| part.mesh.triangles > 0).collect())
    }

    /// All meshes of a model as it looks from near: the one of this name, and those with a dot and anything else
    /// behind it.
    pub fn meshes(&self, name: &str) -> Result<Vec<Located<'_>>> {
        self.level(name, 0).ok_or_else(|| Error::Missing { kind: "mesh", name: name.into() })
    }

    /// A model in all its levels of detail, by number from 0 for the finest to 4. Few things have all of them:
    /// the one before stands for one that is not there.
    pub fn levels(&self, name: &str) -> Result<Vec<(usize, Vec<Located<'_>>)>> {
        let mut levels = vec![(0, self.meshes(name)?)];
        levels.extend((1..LEVELS).filter_map(|level| Some((level, self.level(name, level)?))));
        Ok(levels)
    }

    /// The material of this name in the mesh's own archive, or else the last one loaded.
    pub fn material(&self, near: Located, name: &str) -> Result<&Material> {
        let own = self.archives[near.source].materials.iter();
        let all = self.archives.iter().rev().flat_map(|a| a.materials.iter().rev());
        named("material", name, own.chain(all), |m| &m.name)
    }

    /// The material of this name that was loaded last.
    pub fn any_material(&self, name: &str) -> Option<&Material> {
        let all = self.archives.iter().rev().flat_map(|archive| archive.materials.iter().rev());
        all.into_iter().find(|material| material.name.eq_ignore_ascii_case(name))
    }

    /// What is done to a finished picture, by its name.
    pub fn picture_effect(&self, name: &str) -> Option<&PictureEffect> {
        self.picture_effects.iter().find(|effect| effect.name.eq_ignore_ascii_case(name))
    }

    /// The technique that a shader name of a material stands for.
    pub fn technique(&self, shader: &str) -> Option<&str> {
        let all = self.archives.iter().rev().flat_map(|archive| &archive.shaders);
        let mut found = all.filter(|known| known.name.eq_ignore_ascii_case(shader));
        found.next().map(|known| known.technique.as_str())
    }

    /// Every material of the loaded archives.
    pub fn materials(&self) -> impl Iterator<Item = &Material> {
        self.archives.iter().flat_map(|archive| &archive.materials)
    }

    /// The file of a texture. Of one that moves, it is the first picture.
    pub fn texture(&self, name: &str) -> Result<&Path> {
        let name = name.to_ascii_lowercase();
        let stem = name.strip_suffix(".dds").unwrap_or(&name);
        let find = |stem: &str| self.textures.iter().find_map(|folder| folder.get(stem));
        find(stem)
            .or_else(|| find(&format!("{stem}_0")))
            .map(PathBuf::as_path)
            .ok_or_else(|| Error::Missing { kind: "texture", name: name.clone() })
    }

    /// The names of the pictures of a texture that moves, such as `waterbump_0` to `waterbump_19`. None for one that
    /// stays as it is.
    pub fn texture_frames(&self, name: &str) -> Vec<String> {
        let name = name.to_ascii_lowercase();
        let stem = name.strip_suffix(".dds").unwrap_or(&name);
        let has = |stem: &str| self.textures.iter().any(|folder| folder.contains_key(stem));
        if has(stem) {
            return vec![];
        }
        // The flags of a texture have room for 60.
        (0..60).map(|n| format!("{stem}_{n}")).take_while(|name| has(name)).collect()
    }

    pub fn scene(&self, name: &str) -> Result<&Scene> {
        named("scene", name, self.scenes.iter(), |s| &s.name)
    }

    /// What stands in a scene. Some of the names that a module declares have no file.
    pub fn scene_file(&self, name: &str) -> Result<SceneFile> {
        let path = self.scene_path(name)?;
        SceneFile::parse(&read(path)?).map_err(|e| e.at(path))
    }

    /// Where soldiers can walk in a scene. Nothing if its file does not say so.
    pub fn walkable(&self, name: &str) -> Result<WalkMesh> {
        let Some(path) = self.scene_files.get(&name.to_ascii_lowercase()) else {
            return Ok(WalkMesh::default());
        };
        let scene = SceneDocument::parse(&read(path)?);
        scene.and_then(|scene| scene.walkable()).map_err(|error| error.at(path))
    }

    /// Takes a scene from another file from now on, such as one that somebody is changing. The answer is
    /// where it was before.
    pub fn take_scene_from(&mut self, name: &str, path: PathBuf) -> Option<PathBuf> {
        self.scene_files.insert(name.to_ascii_lowercase(), path)
    }

    /// The file of a scene.
    pub fn scene_path(&self, name: &str) -> Result<&Path> {
        let path = self.scene_files.get(&name.to_ascii_lowercase());
        let path = path.ok_or_else(|| Error::Missing { kind: "scene file", name: name.into() })?;
        Ok(path)
    }

    pub fn prop(&self, name: &str) -> Result<&PropKind> {
        named("prop", name, self.props.iter(), |p| &p.name)
    }

    pub fn plant(&self, name: &str) -> Result<&PlantKind> {
        named("plant", name, self.plants.iter(), |p| &p.name)
    }

    /// The collision body that a prop, a room or a plant names.
    pub fn body(&self, name: &str) -> Result<Vec<BodyShape>> {
        match self.bodies.get(&name.to_ascii_lowercase()) {
            Some(&(source, index)) => self.archives[source].body(index),
            None => Err(Error::Missing { kind: "collision body", name: name.into() }),
        }
    }

    pub fn skeleton(&self, name: &str) -> Result<&Skeleton> {
        named("skeleton", name, self.archives.iter().flat_map(|a| &a.skeletons), |s| &s.name)
    }

    pub fn clip(&self, name: &str) -> Result<Clip> {
        match self.clips.get(&name.to_ascii_lowercase()) {
            Some(&(source, index)) => self.archives[source].clip(index),
            None => Err(Error::Missing { kind: "clip", name: name.into() }),
        }
    }

    pub fn action(&self, name: &str) -> Result<&Action> {
        named("action", name, self.actions.iter(), |a| &a.name)
    }

    pub fn item(&self, id: &str) -> Result<&Item> {
        named("item", id, self.items.iter(), |i| &i.id)
    }

    /// What one of the soldiers of a troop wears and has at hand, by his number.
    pub fn gear(&self, troop: &Troop, seed: i32) -> Vec<&Item> {
        let bag = troop.items.iter().map(|item| Some(*item));
        let mut things: Vec<_> = std::iter::repeat_n(None, AT_HAND).chain(bag).collect();
        troop.chooser(seed).choose(&mut things, |at| {
            let item = self.items.get(*at)?;
            let flags = item.flags as i64;
            Some(Offer { item: *at as i64, flags, value: item.value, is_usable: true })
        });
        let at_hand = things.into_iter().take(AT_HAND).flatten();
        at_hand.filter_map(|at| self.items.get(at)).collect()
    }

    pub fn skin(&self, name: &str) -> Result<&Skin> {
        named("skin", name, self.skins.iter(), |s| &s.name)
    }
}

#[test]
fn declarations_ignore_comments_and_other_settings() {
    let ini = "load_resource = a # first\n#load_resource = b\nload_mod_resource=c\nx = 1";
    assert_eq!(declared(ini).collect::<Vec<_>>(), [(false, "a"), (true, "c")]);
}
