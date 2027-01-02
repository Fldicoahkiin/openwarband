//! Compiled shaders on the disk. The compiler of Direct3D 11 takes seconds for what the engine draws with, and gives the
//! same for the same text every time.

use crate::Result;
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    time::SystemTime,
};

/// No more files than this stay. A new version of the engine asks for other shaders, and never for the old ones.
const MOST_FILES: usize = 512;
const DIGEST: usize = 32;

/// A folder with compiled shaders.
pub(crate) struct Kept {
    folder: PathBuf,
}

impl Kept {
    pub fn new(folder: PathBuf) -> Self {
        // Without the folder everything is compiled, which takes longer and does the same.
        _ = thin_out(&folder);
        Self { folder }
    }

    /// What belongs to these parts. `make` does it if nobody has done it before.
    pub fn get(&self, parts: &[&[u8]], make: impl FnOnce() -> Result<Vec<u8>>) -> Result<Vec<u8>> {
        let mut name = Sha256::new();
        for part in parts {
            name.update((part.len() as u64).to_le_bytes());
            name.update(part);
        }
        let name: String = name.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
        let path = self.folder.join(name);
        if let Some(code) = read(&path) {
            return Ok(code);
        }
        let code = make()?;
        _ = self.write(&path, &code);
        Ok(code)
    }

    /// Nobody ever sees half a file, even if two programs write the same one.
    fn write(&self, path: &Path, code: &[u8]) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.folder)?;
        let own = path.with_extension(format!("{}", std::process::id()));
        std::fs::write(&own, [&Sha256::digest(code)[..], code].concat())?;
        std::fs::rename(&own, path)
    }
}

/// A file is its content behind the digest of that.
fn read(path: &Path) -> Option<Vec<u8>> {
    let all = std::fs::read(path).ok()?;
    let (digest, code) = all.split_at_checked(DIGEST)?;
    (Sha256::digest(code)[..] == *digest).then(|| code.to_vec())
}

/// Takes the oldest files away if there are too many.
fn thin_out(folder: &Path) -> std::io::Result<()> {
    let mut files: Vec<(SystemTime, PathBuf)> = vec![];
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        files.push((entry.metadata()?.modified()?, entry.path()));
    }
    files.sort();
    let many = files.len().saturating_sub(MOST_FILES);
    files[..many].iter().try_for_each(|(_, path)| std::fs::remove_file(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let name = format!("openwarband-kept-{name}-{}", std::process::id());
            Self(std::env::temp_dir().join(name))
        }

        fn files(&self) -> Vec<PathBuf> {
            std::fs::read_dir(&self.0).unwrap().map(|entry| entry.unwrap().path()).collect()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn never() -> Result<Vec<u8>> {
        Err(Error::Invalid("compiled again".into()))
    }

    #[test]
    fn what_was_compiled_once_comes_from_the_disk() {
        let folder = Folder::new("once");
        let kept = Kept::new(folder.0.clone());
        assert_eq!(kept.get(&[b"text", b"entry"], || Ok(vec![1, 2, 3])).unwrap(), [1, 2, 3]);
        let later = Kept::new(folder.0.clone());
        assert_eq!(later.get(&[b"text", b"entry"], never).unwrap(), [1, 2, 3]);
        // Another entry point is another shader, and so is the same text cut elsewhere.
        assert!(later.get(&[b"text", b"other"], never).is_err());
        assert!(later.get(&[b"texte", b"ntry"], never).is_err());
        assert_eq!(folder.files().len(), 1);
    }

    #[test]
    fn a_damaged_file_is_compiled_again() {
        let folder = Folder::new("damaged");
        let kept = Kept::new(folder.0.clone());
        for damage in [vec![], vec![7; 10], vec![7; 50]] {
            kept.get(&[b"text"], || Ok(vec![1, 2, 3])).unwrap();
            std::fs::write(&folder.files()[0], damage).unwrap();
            assert_eq!(kept.get(&[b"text"], || Ok(vec![4, 5])).unwrap(), [4, 5]);
            assert_eq!(kept.get(&[b"text"], never).unwrap(), [4, 5]);
        }
    }

    #[test]
    fn a_folder_that_cannot_be_written_only_costs_time() {
        let folder = Folder::new("file");
        std::fs::write(&folder.0, "a file").unwrap();
        let kept = Kept::new(folder.0.clone());
        assert_eq!(kept.get(&[b"text"], || Ok(vec![1])).unwrap(), [1]);
        assert_eq!(kept.get(&[b"text"], || Ok(vec![2])).unwrap(), [2]);
        std::fs::remove_file(&folder.0).unwrap();
    }

    #[test]
    fn the_oldest_files_go_when_there_are_too_many() {
        let folder = Folder::new("many");
        std::fs::create_dir_all(&folder.0).unwrap();
        let begun = SystemTime::UNIX_EPOCH;
        for n in 0..MOST_FILES as u64 + 3 {
            let file = std::fs::File::create(folder.0.join(n.to_string())).unwrap();
            file.set_modified(begun + std::time::Duration::from_secs(1000 + n)).unwrap();
        }
        Kept::new(folder.0.clone());
        let files = folder.files();
        assert_eq!(files.len(), MOST_FILES);
        assert!(["0", "1", "2"].iter().all(|name| !files.contains(&folder.0.join(name))));
    }
}
