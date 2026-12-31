//! Reads files that somebody else has put there, such as those of a plugin.

use openwarband_words::{Words, say};
use std::{
    fmt,
    fs::{self, File},
    io::{self, Read},
    path::Path,
};

/// Why a file is not read.
#[derive(Debug)]
pub enum Unread {
    /// It leads somewhere else.
    Link,
    Folder,
    /// A device, or something else that is no file.
    NoFile,
    TooLong {
        bytes: u64,
        most: u64,
    },
    Io(io::Error),
}

impl Unread {
    pub fn text(&self) -> Words {
        match self {
            Self::Link => say!("it is a link", "它是一个链接"),
            Self::Folder => say!("it is a folder", "它是文件夹"),
            Self::NoFile => say!("it is no file", "它不是文件"),
            Self::TooLong { bytes, most } => say!(
                "it has {bytes} bytes; {most} are the most",
                "它有 {bytes} 字节，最多 {most} 字节"
            ),
            Self::Io(error) => Words::same(error.to_string()),
        }
    }
}

impl fmt::Display for Unread {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.text().fmt(f)
    }
}

impl std::error::Error for Unread {}

impl From<io::Error> for Unread {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// Opens what is there, without following a link and without waiting for anybody.
#[cfg(unix)]
fn open(place: &Path) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    let flags = libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC;
    File::options().read(true).custom_flags(flags).open(place)
}

#[cfg(not(unix))]
fn open(place: &Path) -> io::Result<File> {
    File::open(place)
}

/// Reads a file of at most so many bytes. A link in its place is not followed, but the folders on the way to it may
/// be links: many authors have the folder of their plugin somewhere else.
pub fn read_file(place: &Path, most: u64) -> Result<Vec<u8>, Unread> {
    // Opening some things already does something, so this has to come first.
    let about = fs::symlink_metadata(place)?;
    if about.is_symlink() {
        return Err(Unread::Link);
    }
    if about.is_dir() {
        return Err(Unread::Folder);
    }
    if !about.is_file() {
        return Err(Unread::NoFile);
    }
    let file = open(place)?;
    // Another one may have come in its place since then.
    let about = file.metadata()?;
    if !about.is_file() {
        return Err(Unread::NoFile);
    }
    let too_long = |bytes| Unread::TooLong { bytes, most };
    if about.len() > most {
        return Err(too_long(about.len()));
    }
    let mut bytes = vec![];
    // It may grow while it is read.
    file.take(most.saturating_add(1)).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > most { Err(too_long(bytes.len() as u64)) } else { Ok(bytes) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A folder with one file of three bytes. It goes away with this.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let name = format!("openwarband-read-{}-{name}", std::process::id());
            let folder = std::env::temp_dir().join(name);
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("three"), "abc").unwrap();
            Self(folder)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_file_is_read_up_to_its_limit() {
        let folder = Folder::new("limit");
        assert_eq!(read_file(&folder.0.join("three"), 3).unwrap(), b"abc");
        let long = read_file(&folder.0.join("three"), 2);
        assert!(matches!(long, Err(Unread::TooLong { bytes: 3, most: 2 })), "{long:?}");
        assert!(matches!(read_file(&folder.0, 3), Err(Unread::Folder)));
        assert!(matches!(read_file(&folder.0.join("none"), 3), Err(Unread::Io(_))));
    }

    #[cfg(unix)]
    #[test]
    fn links_are_followed_on_the_way_and_not_at_the_end() {
        use std::os::unix::fs::symlink;
        let folder = Folder::new("links");
        symlink("three", folder.0.join("link")).unwrap();
        assert!(matches!(read_file(&folder.0.join("link"), 3), Err(Unread::Link)));
        symlink(&folder.0, folder.0.join("elsewhere")).unwrap();
        assert_eq!(read_file(&folder.0.join("elsewhere/three"), 3).unwrap(), b"abc");
    }

    #[cfg(unix)]
    #[test]
    fn what_comes_in_place_of_a_file_is_neither_followed_nor_waited_for() {
        let folder = Folder::new("swapped");
        std::os::unix::fs::symlink("three", folder.0.join("link")).unwrap();
        assert_eq!(open(&folder.0.join("link")).unwrap_err().raw_os_error(), Some(libc::ELOOP));
        let pipe = folder.0.join("pipe");
        assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
        assert!(!open(&pipe).unwrap().metadata().unwrap().is_file());
    }

    #[cfg(unix)]
    #[test]
    fn nobody_waits_for_a_pipe() {
        let folder = Folder::new("pipe");
        let pipe = folder.0.join("pipe");
        let made = std::process::Command::new("mkfifo").arg(&pipe).status().unwrap();
        assert!(made.success());
        assert!(matches!(read_file(&pipe, 3), Err(Unread::NoFile)));
    }
}
