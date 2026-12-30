//! Writes a scene file so that there is a whole one at every moment, whatever happens meanwhile.

use crate::{Problem, Result};
use openwarband_assets::SceneDocument;
use openwarband_words::say;
use std::{
    ffi::OsString,
    fs::File,
    io::{self, Write},
    path::{Path, PathBuf},
};

/// What was written.
#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub path: PathBuf,
    /// The file as it was before, if there was one with something else in it.
    pub previous: Option<PathBuf>,
}

/// The same path with something more at its end, which the game does not take for a scene.
fn beside(path: &Path, more: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(more);
    name.into()
}

/// Writes a file next to its place, reads it again, and puts it there in one go.
fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let new = beside(path, ".new");
    let mut file = File::create(&new)?;
    file.write_all(bytes)?;
    // Before it gets its name, it has to be on the disk and not only on the way there.
    file.sync_all()?;
    drop(file);
    if std::fs::read(&new)? != bytes {
        return Err(io::Error::other("what was written reads as something else"));
    }
    std::fs::rename(&new, path)?;
    #[cfg(unix)]
    if let Some(folder) = path.parent() {
        File::open(folder)?.sync_all()?;
    }
    Ok(())
}

/// Writes a scene to its file, and keeps the one before beside it with `.old` at the end of its name.
///
/// Whenever this is cut short, by a crash or a power failure, the file is either the old one or the
/// new one. A scene that could not be read again is not written at all.
pub fn save(path: &Path, bytes: &[u8]) -> Result<Saved> {
    let wrong = |error: openwarband_assets::Error| {
        Problem::new(
            "bad_file",
            say!(
                "this scene could not be read again: {error}",
                "这个场景存下来就读不回来了：{error}"
            ),
            say!("nothing was written; report it", "什么也没有写，请报告这个问题"),
        )
    };
    let again = SceneDocument::parse(bytes).and_then(|document| document.write()).map_err(wrong)?;
    if again != bytes {
        return Err(wrong(openwarband_assets::Error::Format("it reads as something else".into())));
    }
    let failed = |error: io::Error| {
        let file = path.display();
        Problem::new(
            "not_written",
            say!("{file} could not be written: {error}", "{file} 写不进去：{error}"),
            say!(
                "the file is as it was; look whether another program has it open, and at the space on the disk",
                "文件还是原来的样子；请看看是不是被别的程序打开着，磁盘还有没有空间"
            ),
        )
    };
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    let before = match std::fs::read(path) {
        Ok(before) => Some(before),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(failed(error)),
    };
    let saved = |previous| Ok(Saved { path: path.to_owned(), previous });
    match before {
        Some(before) if before == bytes => saved(None),
        Some(before) => {
            let old = beside(path, ".old");
            replace(&old, &before).map_err(failed)?;
            replace(path, bytes).map_err(failed)?;
            saved(Some(old))
        }
        None => {
            replace(path, bytes).map_err(failed)?;
            saved(None)
        }
    }
}
