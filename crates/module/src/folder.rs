//! The files of a module, wherever they come from.

use crate::{Table, read};
use openwarband_table::Problem;
use openwarband_words::say;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
    sync::Arc,
};

/// A file that counts instead of the one in the folder.
#[derive(Clone, Debug, PartialEq)]
pub enum File {
    /// What it says.
    Here(Arc<[u8]>),
    /// Where it lies.
    There(PathBuf),
}

/// Texts of a module in another language that count more than its own.
#[derive(Clone, Debug, PartialEq)]
pub enum Texts {
    /// Names and texts for one language, or for all of them.
    Lines { language: Option<String>, lines: Vec<(String, String)> },
    /// A `.csv` file for one language.
    File { language: String, path: PathBuf },
}

/// A small module that lies over this one.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub id: String,
    #[serde(default)]
    pub version: String,
    /// What it has brought that others know by its number, such as `itm_moon_blade`.
    #[serde(default)]
    pub adds: Vec<String>,
}

/// What saved games have to know about whatever lies over a module.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Layers {
    /// In the order in which they were laid.
    #[serde(default)]
    pub list: Vec<Layer>,
    /// The names of all that was added to each table, in the order of their numbers. Those of the module
    /// come before them.
    #[serde(default)]
    pub added: BTreeMap<String, Vec<String>>,
}

impl Layers {
    /// Those of these that the others do not have, by their names.
    pub fn lacking_in(&self, others: &Self) -> Vec<&str> {
        let there = |layer: &&Layer| !others.list.iter().any(|own| own.id == layer.id);
        self.list.iter().filter(there).map(|layer| &*layer.id).collect()
    }

    /// Whether all that was added with the others has the same number here.
    pub fn numbers_as(&self, others: &Self) -> bool {
        others.added.iter().all(|(file, names)| {
            let own = self.added.get(file).map_or(&[][..], |own| own);
            own.starts_with(names)
        })
    }
}

/// The folder of a module, with files over it that somebody has made or that lie elsewhere. Nothing is
/// written into the folder.
///
/// ```
/// use openwarband_module::{File, Folder};
///
/// let mut folder = Folder::new("Modules/Mine");
/// folder.put("strings.txt", File::Here(b"stringsfile version 1\n1\nstr_yes Yes\n".as_slice().into()));
/// assert!(folder.has("strings.txt"));
/// assert_eq!(folder.table("strings.txt").unwrap().rows("strings").len(), 1);
/// ```
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Folder {
    path: PathBuf,
    /// By their names in lower case, with `/` between folders.
    over: Arc<BTreeMap<String, File>>,
    /// Those that count more come first.
    pub texts: Arc<Vec<Texts>>,
    pub layers: Arc<Layers>,
}

fn key(name: &str) -> String {
    name.replace('\\', "/").to_lowercase()
}

impl Folder {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into(), ..Self::default() }
    }

    /// Where the module itself lies.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The folder of the game that the module is in.
    pub fn game(&self) -> PathBuf {
        self.path.join("../..")
    }

    pub fn name(&self) -> String {
        self.path.file_name().unwrap_or_default().to_string_lossy().into_owned()
    }

    /// Lets a file count instead of the one with this name.
    pub fn put(&mut self, name: &str, file: File) {
        Arc::make_mut(&mut self.over).insert(key(name), file);
    }

    /// The files that count instead of others, by their names in lower case.
    pub fn over(&self) -> impl Iterator<Item = (&str, &File)> {
        self.over.iter().map(|(name, file)| (&**name, file))
    }

    pub fn has(&self, name: &str) -> bool {
        self.over.contains_key(&key(name)) || self.path.join(name).is_file()
    }

    pub fn read(&self, name: &str) -> io::Result<Vec<u8>> {
        match self.over.get(&key(name)) {
            Some(File::Here(bytes)) => Ok(bytes.to_vec()),
            Some(File::There(path)) => std::fs::read(path),
            None => std::fs::read(self.path.join(name)),
        }
    }

    /// Reads one of the tables.
    pub fn table(&self, name: &str) -> Result<Table, Problem> {
        let bytes = self.read(name).map_err(|error| {
            Problem::new(0, say!("it cannot be read: {error}", "读不了：{error}")).in_file(name)
        })?;
        read(name, bytes)
    }

    /// The files over a folder in this one that have this extension, by their names in lower case without it.
    /// Only those that lie on the disk are among them.
    pub fn over_in(&self, folder: &str, extension: &str) -> impl Iterator<Item = (&str, &Path)> {
        let (folder, extension) = (key(folder) + "/", format!(".{}", extension.to_lowercase()));
        self.over.iter().filter_map(move |(name, file)| {
            let name = name.strip_prefix(&folder)?.strip_suffix(&extension)?;
            match file {
                File::There(path) if !name.contains('/') => Some((name, &**path)),
                _ => None,
            }
        })
    }
}

impl From<&Path> for Folder {
    fn from(path: &Path) -> Self {
        Self::new(path)
    }
}

impl From<&PathBuf> for Folder {
    fn from(path: &PathBuf) -> Self {
        Self::new(path)
    }
}

impl From<&Self> for Folder {
    fn from(folder: &Self) -> Self {
        folder.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_over_the_folder_counts_and_the_others_are_those_of_the_folder() {
        let path = std::env::temp_dir().join(format!("openwarband-folder-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        for (name, text) in [("own.txt", "own"), ("both.txt", "old"), ("else.txt", "elsewhere")] {
            std::fs::write(path.join(name), text).unwrap();
        }
        let mut folder = Folder::new(&path);
        folder.put("Both.txt", File::Here(b"new".as_slice().into()));
        folder.put("Resource/Swords.BRF", File::There(path.join("else.txt")));
        let read = |name: &str| folder.read(name).map(|bytes| String::from_utf8(bytes).unwrap());
        assert_eq!(read("own.txt").unwrap(), "own");
        assert_eq!(read("both.txt").unwrap(), "new");
        assert_eq!(read("resource/swords.brf").unwrap(), "elsewhere");
        assert!(folder.has("own.txt") && !folder.has("none.txt") && read("none.txt").is_err());
        let found: Vec<_> = folder.over_in("Resource", "brf").map(|(name, _)| name).collect();
        assert_eq!(found, ["swords"]);
    }
}
