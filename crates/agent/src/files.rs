//! The one folder that agents can write into.

use crate::Failure;
use openwarband_words::{Words, say};
use std::{
    fs::File,
    io::Write,
    path::{Path, PathBuf},
};

/// Files of one kind that may be there.
const MOST: usize = 1000;
const LONGEST_NAME: usize = 64;

/// Names that Windows takes for devices, whatever comes after them.
fn is_device(name: &str) -> bool {
    let numbered = |start| {
        name.strip_prefix(start).is_some_and(|rest| matches!(rest.as_bytes(), [b'0'..=b'9']))
    };
    matches!(name, "con" | "prn" | "aux" | "nul") || numbered("com") || numbered("lpt")
}

/// Files of one kind, by names of letters, digits, `_` and `-`.
pub struct Shelf {
    folder: PathBuf,
}

impl Shelf {
    pub fn new(folder: &Path, kind: &str) -> Self {
        Self { folder: folder.join(kind) }
    }

    fn path(&self, name: &str) -> Result<PathBuf, Failure> {
        let good = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-';
        let fine = (1..=LONGEST_NAME).contains(&name.len()) && name.bytes().all(good);
        if !fine || is_device(name) {
            return Err(Failure::new(
                "bad_name",
                say!("this name cannot be used for a file", "这个名称不能用作文件名"),
                say!(
                    "use up to 64 letters a to z, digits, _ and -",
                    "最多 64 个小写字母 a 到 z、数字、_ 和 -"
                ),
            ));
        }
        Ok(self.folder.join(format!("{name}.json")))
    }

    pub fn names(&self) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(&self.folder) else { return vec![] };
        let name = |entry: std::fs::DirEntry| {
            Some(entry.file_name().to_str()?.strip_suffix(".json")?.to_owned())
        };
        let mut names: Vec<String> = entries.flatten().filter_map(name).collect();
        names.sort();
        names
    }

    /// Writes a new file. One that is there stays as it is.
    pub fn save(&self, name: &str, text: &str) -> Result<(), Failure> {
        let path = self.path(name)?;
        let failed = |error: std::io::Error| match error.kind() {
            std::io::ErrorKind::AlreadyExists => Failure::new(
                "name_taken",
                say!("there is something named {name} already", "已经有叫 {name} 的了"),
                say!("take another name", "换一个名称"),
            ),
            _ => {
                Failure::new("not_written", Words::same(error), say!("tell the player", "告诉玩家"))
            }
        };
        if self.names().len() >= MOST {
            return Err(Failure::new(
                "too_many_files",
                say!("{MOST} are kept already", "已经存了 {MOST} 份"),
                say!("ask the player to clear the folder", "请玩家清理那个文件夹"),
            ));
        }
        std::fs::create_dir_all(&self.folder).map_err(failed)?;
        let mut file = File::create_new(path).map_err(failed)?;
        file.write_all(text.as_bytes()).map_err(failed)
    }

    pub fn load(&self, name: &str) -> Result<String, Failure> {
        let path = self.path(name)?;
        std::fs::read_to_string(path).map_err(|_| {
            let names = self.names();
            let known = match names.is_empty() {
                true => say!("nothing", "什么也没有"),
                false => Words::same(names.join(", ")),
            };
            let why = say!("there is nothing named {name}", "没有叫 {name} 的");
            let help = say!("kept so far: {known}", "存下的有：{known}", known = known);
            Failure::new("unknown_name", why, help)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_lead_nowhere_else_and_nothing_is_overwritten() {
        let folder = std::env::temp_dir().join(format!("openwarband-shelf-{}", std::process::id()));
        let shelf = Shelf::new(&folder, "values");
        for name in [
            "",
            ".",
            "..",
            "../a",
            "..\\a",
            "a/b",
            "a\\b",
            "/a",
            "C:a",
            "a:b",
            "a.json",
            "a ",
            "A",
            "con",
            "nul",
            "com1",
            "lpt9",
            "名",
            "a\0",
            &"a".repeat(65),
        ] {
            assert_eq!(shelf.save(name, "").unwrap_err().code, "bad_name", "{name:?}");
            assert_eq!(shelf.load(name).unwrap_err().code, "bad_name", "{name:?}");
        }
        assert!(!folder.exists());
        assert_eq!(shelf.load("a").unwrap_err().code, "unknown_name");
        shelf.save("a-1_b", "one").unwrap();
        assert_eq!(shelf.save("a-1_b", "two").unwrap_err().code, "name_taken");
        assert_eq!(
            (shelf.load("a-1_b").unwrap().as_str(), shelf.names()),
            ("one", vec!["a-1_b".to_owned()])
        );
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
