//! What a reader gets: the bytes of a file, the files beside it, and how much it may use.

use crate::{Error, Result};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    io,
    path::{Component, Path, PathBuf},
    sync::Arc,
};

/// How many files a model may name. Opening one takes time even if it is not there.
const MOST_FILES: usize = 4096;

/// One file to read.
pub struct Source<'a> {
    /// The file's name, for messages and as the last hint about the format.
    pub name: &'a str,
    pub bytes: &'a [u8],
    /// Images and parts that the file names.
    pub files: &'a dyn Files,
    pub limits: Limits,
    pub assume: Assume,
    spent: Cell<u64>,
    /// Bytes of the files beside this one.
    given: Cell<u64>,
    beside: RefCell<HashMap<String, Beside>>,
}

/// The content of a file, or why there is none.
pub type Beside = Result<Arc<[u8]>, String>;

/// Looks up what a file refers to. A mod in an archive has its own.
pub trait Files {
    /// The path is relative to the model, with `/` between folders. If there are more than `limit`
    /// bytes, the error is [`io::ErrorKind::FileTooLarge`].
    fn read(&self, path: &str, limit: u64) -> io::Result<Vec<u8>>;
}

/// For a model without anything beside it.
pub struct NoFiles;

impl Files for NoFiles {
    fn read(&self, _: &str, _: u64) -> io::Result<Vec<u8>> {
        Err(io::ErrorKind::NotFound.into())
    }
}

/// The files in a folder and the folders in it, but nothing outside.
pub struct Folder(pub PathBuf);

impl Files for Folder {
    fn read(&self, path: &str, limit: u64) -> io::Result<Vec<u8>> {
        // A colon, or a dot or a space at the end, is another way to write a name on Windows.
        let plain = |part: &str| !part.contains(':') && !part.ends_with(['.', ' ']);
        let inside = Path::new(path).components().all(|part| match part {
            Component::Normal(part) => part.to_str().is_some_and(plain),
            part => part == Component::CurDir,
        });
        if !inside {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "outside the model's folder",
            ));
        }
        // A link may lead anywhere, and on Windows to another computer. Only the names are looked at.
        let mut place = self.0.clone();
        for part in Path::new(path).components() {
            place.push(part);
            if std::fs::symlink_metadata(&place)?.file_type().is_symlink() {
                return Err(io::Error::new(io::ErrorKind::PermissionDenied, "a link"));
            }
        }
        let path = self.0.join(path);
        // Windows has devices under names such as `CON`, which would wait for a key.
        if !std::fs::metadata(&path)?.is_file() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a file"));
        }
        read_up_to(&mut std::fs::File::open(path)?, limit)
    }
}

pub(crate) fn read_up_to(file: &mut std::fs::File, limit: u64) -> io::Result<Vec<u8>> {
    let too_large =
        || io::Error::new(io::ErrorKind::FileTooLarge, format!("more than {limit} bytes"));
    let length = file.metadata()?.len();
    if length > limit {
        return Err(too_large());
    }
    let mut bytes = Vec::with_capacity(length as usize);
    // A file may grow while it is read.
    io::Read::read_to_end(&mut io::Read::take(file, limit + 1), &mut bytes)?;
    if bytes.len() as u64 > limit { Err(too_large()) } else { Ok(bytes) }
}

/// Bounds for files that nobody has checked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    /// Bytes of one file.
    pub file: u64,
    /// Bytes that a model may unpack to: at least `base`, and at most `most`. Between them, `ratio`
    /// times the size of the file and of those that it names.
    pub base: u64,
    pub ratio: u64,
    pub most: u64,
    pub nodes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self { file: 2 << 30, base: 64 << 20, ratio: 64, most: 2 << 30, nodes: 65_535 }
    }
}

/// What to take for granted where a format does not say.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Assume {
    /// Metres per unit, for BVH, OBJ and SMD. Without it, a skeleton is taken for that of a person,
    /// and an OBJ file is in metres.
    pub unit: Option<f32>,
    /// Which way the model faces, for BVH, OBJ and SMD: an axis from 0 to 2 and a sign.
    pub front: Option<(usize, f32)>,
    pub up: Option<(usize, f32)>,
}

impl<'a> Source<'a> {
    pub fn new(name: &'a str, bytes: &'a [u8], files: &'a dyn Files) -> Self {
        Self {
            name,
            bytes,
            files,
            limits: Limits::default(),
            assume: Assume::default(),
            spent: Cell::new(0),
            given: Cell::new(0),
            beside: RefCell::default(),
        }
    }

    /// Bytes that may still be unpacked.
    pub fn left(&self) -> u64 {
        let Limits { base, ratio, most, .. } = self.limits;
        let given = self.bytes.len() as u64 + self.given.get();
        let all = given.saturating_mul(ratio).max(base).min(most);
        all.saturating_sub(self.spent.get())
    }

    /// Has to be called before memory is set aside for a number that the file states, or for each of
    /// many things that take fewer bytes in the file.
    pub fn spend(&self, bytes: u64, what: &str) -> Result<()> {
        if bytes > self.left() {
            return Err(Error::TooLarge(format!(
                "{}: {what} would take {bytes} bytes, and {} are left",
                self.name,
                self.left()
            )));
        }
        self.spent.set(self.spent.get() + bytes);
        Ok(())
    }

    /// The extension of the name in lower case, or nothing.
    pub fn extension(&self) -> String {
        Path::new(self.name).extension().unwrap_or_default().to_string_lossy().to_lowercase()
    }

    /// As [`Self::spend`], for `count` things of type `T` with `more` bytes each.
    pub fn spend_on<T>(&self, count: usize, more: usize, what: &str) -> Result<()> {
        let each = (size_of::<T>() + more) as u64;
        self.spend((count as u64).saturating_mul(each), what)
    }

    /// Reads a file that this one names, wherever its author had it: as it is written, else just
    /// its name next to the model. Each file is read once, however often it is named. The error is
    /// that there is more than the model may use.
    pub fn beside(&self, path: &str) -> Result<Beside> {
        let path = path.replace('\\', "/");
        let found = self.look_up(&path)?;
        let name = path.rsplit('/').next().unwrap_or_default();
        if found.is_ok() || name.is_empty() || name == path {
            return Ok(found);
        }
        Ok(self.look_up(name)?.or(found))
    }

    fn look_up(&self, path: &str) -> Result<Beside> {
        let parts: Vec<&str> = path.split('/').filter(|part| !matches!(*part, "" | ".")).collect();
        let path = parts.join("/");
        // Most disks do not tell capitals from small letters.
        let key = path.to_lowercase();
        if let Some(found) = self.beside.borrow().get(&key) {
            return Ok(found.clone());
        }
        if self.beside.borrow().len() >= MOST_FILES {
            return Err(Error::TooLarge(format!(
                "{}: names more than {MOST_FILES} files",
                self.name
            )));
        }
        let limit = self.limits.file.min(self.limits.most.saturating_sub(self.spent.get()));
        let found = match self.files.read(&path, limit) {
            Ok(bytes) => {
                self.given.set(self.given.get() + bytes.len() as u64);
                self.spend(bytes.len() as u64, &path)?;
                Ok(Arc::from(bytes))
            }
            Err(error) if error.kind() == io::ErrorKind::FileTooLarge => {
                return Err(Error::TooLarge(format!(
                    "{}: `{path}` has more than the {limit} bytes that are left",
                    self.name
                )));
            }
            // Texts of the system are in the language of the system.
            Err(error) if error.raw_os_error().is_some() => Err(error.kind().to_string()),
            Err(error) => Err(error.to_string()),
        };
        self.beside.borrow_mut().insert(key, found.clone());
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_outside_the_folder_is_read() {
        let folder = Folder(std::env::temp_dir());
        for path in ["../secret", "/etc/hosts", "a/../../b", "a.png:x", "a.png."] {
            let error = folder.read(path, 10).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::PermissionDenied, "{path}");
        }
        // Devices of Windows, which would wait for a key or a cable, and a folder.
        for path in ["CON", "con.png", "NUL", "COM1", "."] {
            assert!(folder.read(path, 10).is_err(), "{path}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn links_are_not_followed() {
        let folder =
            std::env::temp_dir().join(format!("openwarband-model-links-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for (name, to) in [("a.png", "/etc/hosts"), ("etc", "/etc")] {
            let _ = std::fs::remove_file(folder.join(name));
            std::os::unix::fs::symlink(to, folder.join(name)).unwrap();
        }
        for path in ["a.png", "etc/hosts", "./etc/hosts"] {
            let error = Folder(folder.clone()).read(path, 1 << 20).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::PermissionDenied, "{path}");
        }
    }

    #[test]
    fn a_small_file_cannot_ask_for_much() {
        let source = Source::new("small", &[0; 100], &NoFiles);
        assert!(source.spend(60 << 20, "vertices").is_ok());
        assert!(matches!(source.spend(60 << 20, "vertices"), Err(Error::TooLarge(_))));
    }
}
