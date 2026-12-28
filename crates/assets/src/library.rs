//! The resources of one module, found by name the way the module declares them.

use crate::{
    Archive, Clip, Error, Material, Mesh, Result, Skeleton, read, read_text,
    tables::{self, Action, Item, Skin},
};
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
    /// Archive and mesh index by lower case name.
    meshes: HashMap<String, Vec<(usize, usize)>>,
    clips: HashMap<String, (usize, usize)>,
    pub actions: Vec<Action>,
    pub items: Vec<Item>,
    pub skins: Vec<Skin>,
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

/// `armor.1` is a part of `armor`. `armor.lod1` is not.
fn part_of(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((base, number)) if number.bytes().all(|b| b.is_ascii_digit()) => base,
        _ => name,
    }
}

impl Library {
    /// `game` holds CommonRes, Textures and Modules.
    pub fn open(game: &Path, module: &str) -> Result<Self> {
        let root = game.join("Modules").join(module);
        let ini = read_text(&root.join("module.ini"))?;
        let common = files(&game.join("CommonRes"), "brf")?;
        let own = files(&root.join("Resource"), "brf")?;
        let mut library = Self {
            archives: vec![],
            // The module's own textures win over the game's.
            textures: [
                files(&root.join("Textures"), "dds")?,
                files(&game.join("Textures"), "dds")?,
                files(&game.join("TexturesHD"), "dds")?,
            ],
            meshes: HashMap::new(),
            clips: HashMap::new(),
            actions: vec![],
            items: vec![],
            skins: vec![],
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
        let table = |file: &str| read_text(&root.join(file)).map(|text| (root.join(file), text));
        let (path, text) = table("actions.txt")?;
        library.actions = tables::actions(&text).map_err(|e| e.at(&path))?;
        let (path, text) = table("item_kinds1.txt")?;
        library.items = tables::items(&text).map_err(|e| e.at(&path))?;
        let (path, text) = table("skins.txt")?;
        library.skins = tables::skins(&text).map_err(|e| e.at(&path))?;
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
            self.meshes.entry(mesh.name.to_ascii_lowercase()).or_default().push((source, i));
        }
        for (i, name) in archive.animations().enumerate() {
            self.clips.entry(name.to_ascii_lowercase()).or_insert((source, i));
        }
        self.archives.push(archive);
    }

    /// A mesh and its numbered parts, from the first archive that has it.
    pub fn meshes(&self, name: &str) -> Result<Vec<Located<'_>>> {
        let wanted = name.to_ascii_lowercase();
        let first = self.archives.iter().enumerate().find_map(|(source, archive)| {
            let parts: Vec<_> = archive
                .meshes
                .iter()
                .filter(|mesh| {
                    let name = mesh.name.to_ascii_lowercase();
                    name == wanted || part_of(&name) == wanted
                })
                .map(|mesh| Located { archive, mesh, source })
                .collect();
            (!parts.is_empty()).then_some(parts)
        });
        first.ok_or_else(|| Error::Missing { kind: "mesh", name: name.into() })
    }

    /// The material of this name in the mesh's own archive, or else the last one loaded.
    pub fn material(&self, near: Located, name: &str) -> Result<&Material> {
        let own = self.archives[near.source].materials.iter();
        let all = self.archives.iter().rev().flat_map(|a| a.materials.iter().rev());
        named("material", name, own.chain(all), |m| &m.name)
    }

    /// Every material of the loaded archives.
    pub fn materials(&self) -> impl Iterator<Item = &Material> {
        self.archives.iter().flat_map(|archive| &archive.materials)
    }

    pub fn texture(&self, name: &str) -> Result<&Path> {
        let name = name.to_ascii_lowercase();
        let stem = name.strip_suffix(".dds").unwrap_or(&name);
        let found = self.textures.iter().find_map(|folder| folder.get(stem));
        found
            .map(PathBuf::as_path)
            .ok_or_else(|| Error::Missing { kind: "texture", name: name.clone() })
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

    pub fn skin(&self, name: &str) -> Result<&Skin> {
        named("skin", name, self.skins.iter(), |s| &s.name)
    }
}

#[test]
fn numbered_parts_belong_to_the_mesh_and_levels_of_detail_do_not() {
    assert_eq!(part_of("armor.12"), "armor");
    assert_eq!(part_of("armor.lod1"), "armor.lod1");
    assert_eq!(part_of("armor"), "armor");
}

#[test]
fn declarations_ignore_comments_and_other_settings() {
    let ini = "load_resource = a # first\n#load_resource = b\nload_mod_resource=c\nx = 1";
    assert_eq!(declared(ini).collect::<Vec<_>>(), [(false, "a"), (true, "c")]);
}
