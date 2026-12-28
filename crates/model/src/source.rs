//! What a reader gets: the bytes of a file, the files beside it, and how much it may use.

use crate::{Error, Result};
use std::{
    cell::Cell,
    io,
    path::{Path, PathBuf},
};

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
}

/// Looks up what a file refers to. A mod in an archive has its own.
pub trait Files {
    /// The path is relative to the model, with `/` between folders. More than `limit` bytes are an
    /// error.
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
        let inside = Path::new(path).components().all(|part| {
            matches!(part, std::path::Component::Normal(_) | std::path::Component::CurDir)
        });
        if !inside {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "outside the model's folder",
            ));
        }
        let mut file = std::fs::File::open(self.0.join(path))?;
        read_up_to(&mut file, limit)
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
    /// times the size of the file.
    pub base: u64,
    pub ratio: u64,
    pub most: u64,
    pub nodes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self { file: 2 << 30, base: 64 << 20, ratio: 64, most: 4 << 30, nodes: 65_535 }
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
        }
    }

    /// Bytes that may still be unpacked.
    pub fn left(&self) -> u64 {
        let Limits { base, ratio, most, .. } = self.limits;
        let all = (self.bytes.len() as u64).saturating_mul(ratio).max(base).min(most);
        all.saturating_sub(self.spent.get())
    }

    /// Has to be called before memory is set aside for a size that the file states and that its own
    /// length does not bound.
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

    /// Reads a file that this one names, wherever its author had it: as it is written, else just
    /// its name next to the model.
    pub fn beside(&self, path: &str) -> io::Result<Vec<u8>> {
        let path = path.replace('\\', "/");
        let path = path.trim_start_matches("./");
        let limit = self.limits.file;
        match self.files.read(path, limit) {
            Ok(bytes) => Ok(bytes),
            Err(first) => {
                let name = path.rsplit('/').next().unwrap_or_default();
                if name.is_empty() || name == path {
                    return Err(first);
                }
                self.files.read(name, limit).map_err(|_| first)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_outside_the_folder_is_read() {
        let folder = Folder(std::env::temp_dir());
        for path in ["../secret", "/etc/hosts", "a/../../b"] {
            let error = folder.read(path, 10).unwrap_err();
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
