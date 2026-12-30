//! The files of a plugin: everything in its folder and nothing outside.
//!
//! A path is checked as a text before anything looks at the disk. On Windows it is enough to ask for
//! the time of `\\server\share\file` to call that server and tell it who is asking.

use openwarband_words::{Words, say};
use std::{
    io,
    path::{Path, PathBuf},
    time::SystemTime,
};

/// More than this is not read at once.
const MOST_BYTES: u64 = 256 << 20;
/// Bytes of a path. Longer ones exist only in mistakes and tricks.
pub const LONGEST_PATH: usize = 1000;

/// Why a script does not get a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    /// A sentence.
    pub why: String,
    /// Where in the folder the file would be, put together from names that were checked. There is
    /// none for a path that leads out, and nobody may look at what such a path names.
    pub place: Option<PathBuf>,
}

impl Refusal {
    fn never(why: Words) -> Self {
        Self { why: why.to_string(), place: None }
    }
}

/// Names that Windows takes for devices, whatever comes after a dot. Reading some of them waits for a
/// key or for a cable.
fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end().to_ascii_lowercase();
    let numbered = |start| {
        let rest = stem.strip_prefix(start);
        rest.is_some_and(|rest| {
            ["1", "2", "3", "4", "5", "6", "7", "8", "9", "¹", "²", "³"].contains(&rest)
        })
    };
    matches!(&*stem, "con" | "prn" | "aux" | "nul" | "conin$" | "conout$")
        || numbered("com")
        || numbered("lpt")
}

/// The names that a path consists of, if it stays in its folder. Does not look at the disk.
fn names(path: &str) -> Result<Vec<&str>, Refusal> {
    let shown: String = path.chars().take(80).collect();
    if path.len() > LONGEST_PATH {
        let bytes = path.len();
        return Err(Refusal::never(say!(
            "{shown}… has {bytes} bytes; {LONGEST_PATH} are the most",
            "{shown}… 有 {bytes} 字节，最多 {LONGEST_PATH} 字节"
        )));
    }
    let outside = || {
        Refusal::never(say!(
            "{path} is outside the folder of the plugin",
            "{path} 在插件的文件夹外面"
        ))
    };
    // A colon is a drive, or a second stream of a file. A slash in front is the root or a server.
    if path.contains([':', '\0']) || path.starts_with(['/', '\\']) {
        return Err(outside());
    }
    let mut names = vec![];
    for name in path.split(['/', '\\']) {
        match name {
            "" | "." => {}
            ".." => return Err(outside()),
            // Windows leaves these out, so that they would be another way to write a name.
            _ if name.ends_with(['.', ' ']) => {
                return Err(Refusal::never(say!(
                    "{path}: a name cannot end with a dot or a space",
                    "{path}：名称不能以点或空格结尾"
                )));
            }
            _ if is_device(name) => {
                return Err(Refusal::never(say!(
                    "{path}: {name} is a device on Windows",
                    "{path}：{name} 在 Windows 上是设备的名称"
                )));
            }
            _ => names.push(name),
        }
    }
    Ok(names)
}

/// The place of a file that a script names by a path within its folder. The file is there.
pub fn within(folder: &Path, path: &str) -> Result<PathBuf, Refusal> {
    let names = names(path)?;
    let mut place = folder.to_owned();
    for (i, name) in names.iter().enumerate() {
        place.push(name);
        // Asks about the name itself. Whatever a link leads to stays untouched.
        match std::fs::symlink_metadata(&place) {
            Ok(about) if about.file_type().is_symlink() => {
                return Err(Refusal::never(say!(
                    "{path} is outside the folder of the plugin: {name} is a link",
                    "{path} 在插件的文件夹外面：{name} 是一个链接"
                )));
            }
            Ok(_) => {}
            Err(error) => {
                let why = match error.kind() {
                    io::ErrorKind::NotFound => say!(
                        "{path} is not in the folder of the plugin",
                        "插件的文件夹里没有 {path}"
                    ),
                    _ => say!("{path}: {error}", "{path}：{error}"),
                };
                place.extend(&names[i + 1..]);
                return Err(Refusal { why: why.to_string(), place: Some(place) });
            }
        }
    }
    Ok(place)
}

/// When a file was saved. Nothing if it is not there.
pub fn changed(place: &Path) -> Option<SystemTime> {
    std::fs::metadata(place).and_then(|about| about.modified()).ok()
}

pub fn read(folder: &Path, path: &str) -> Result<(PathBuf, Vec<u8>), Refusal> {
    let place = within(folder, path)?;
    let no = |why: Words| Refusal { why: why.to_string(), place: Some(place.clone()) };
    let failed = |error: io::Error| no(say!("{path}: {error}", "{path}：{error}"));
    let about = std::fs::metadata(&place).map_err(failed)?;
    if about.is_dir() {
        return Err(no(say!("{path} is a folder", "{path} 是文件夹")));
    }
    if !about.is_file() {
        return Err(no(say!("{path} is no file", "{path} 不是文件")));
    }
    if about.len() > MOST_BYTES {
        let (has, most) = (about.len() >> 20, MOST_BYTES >> 20);
        return Err(no(say!(
            "{path} has {has} MB; {most} are the most",
            "{path} 有 {has} MB，最多 {most} MB"
        )));
    }
    let mut bytes = std::fs::read(&place).map_err(failed)?;
    // Editors on Windows like to put a mark in front that Lua does not know.
    if bytes.starts_with(b"\xef\xbb\xbf") {
        bytes.drain(..3);
    }
    Ok((place, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!("openwarband-{name}-{}", std::process::id()));
        std::fs::create_dir_all(base.join("mine/core")).unwrap();
        base
    }

    #[test]
    fn files_in_the_folder_are_read() {
        let mine = folder("files").join("mine");
        std::fs::write(mine.join("core/a.lua"), "\u{feff}return 1").unwrap();
        for path in ["core/a.lua", ".\\core\\a.lua", "core//./a.lua"] {
            assert_eq!(read(&mine, path).unwrap().1, b"return 1", "{path}");
        }
        assert!(read(&mine, "core").unwrap_err().why.contains("is a folder"));
    }

    #[test]
    fn a_path_that_leads_out_names_no_place_to_look_at() {
        let base = folder("outside");
        std::fs::write(base.join("secret.lua"), "").unwrap();
        let full = base.join("secret.lua").display().to_string();
        let long = "a/".repeat(100_000);
        for path in [
            r"\\server\share\a.ogg",
            "//server/share/a.ogg",
            r"\\?\UNC\server\share\a.ogg",
            r"\\.\pipe\a",
            "/etc/passwd",
            r"\a.ogg",
            "C:a.ogg",
            r"C:\a.ogg",
            "a.ogg:stream",
            "../secret.lua",
            r"..\secret.lua",
            "core/../../secret.lua",
            "con",
            "core/NUL.ogg",
            "com1.lua",
            "a.ogg.",
            "a.ogg ",
            "a\0.ogg",
            &full,
            &long,
        ] {
            let refusal = read(&base.join("mine"), path).unwrap_err();
            assert_eq!(refusal.place, None, "{path}: {}", refusal.why);
            assert!(refusal.why.len() < 400, "{}", refusal.why.len());
        }
    }

    #[test]
    fn a_missing_file_has_a_place_in_the_folder() {
        let mine = folder("missing").join("mine");
        let refusal = read(&mine, r"core\later\b.lua").unwrap_err();
        assert!(refusal.why.contains("not in the folder"), "{}", refusal.why);
        assert_eq!(refusal.place, Some(mine.join("core").join("later").join("b.lua")));
    }

    #[cfg(unix)]
    #[test]
    fn links_are_not_followed() {
        let base = folder("links");
        std::fs::write(base.join("secret.lua"), "").unwrap();
        for (link, to) in [("mine/link.lua", "secret.lua"), ("mine/linked", ".")] {
            if std::fs::symlink_metadata(base.join(link)).is_err() {
                std::os::unix::fs::symlink(base.join(to), base.join(link)).unwrap();
            }
        }
        for path in ["link.lua", "linked/secret.lua"] {
            let refusal = read(&base.join("mine"), path).unwrap_err();
            assert!(refusal.why.contains("outside") && refusal.place.is_none(), "{refusal:?}");
        }
    }
}
