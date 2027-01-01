//! Setups: which plugins are on and in which order, with settings and saved games of their own. Each of them is
//! a folder, and none of them touches the folder of the game.

use crate::{Order, path::is_device};
use openwarband_table::{Problem, meant};
use openwarband_words::say;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Write,
    path::{Path, PathBuf},
};

/// The one that is there from the start.
pub const USUAL: &str = "default";

/// What the files of saved games end with.
const SAVED: &str = "save";
/// The most that is read of the file of a saved game.
const MOST_BYTES: u64 = 512 << 20;

/// Requests that wait for the player, and changes that are kept.
const MOST_WISHES: usize = 20;
const MOST_LINES: usize = 200;
/// Bytes of a request.
const LONGEST: usize = 300;

/// What a plugin or an agent would like to change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wish {
    /// Who asks, as [`crate::Who`] is written.
    pub by: String,
    /// The command.
    pub line: String,
    /// The plugins with code that would run then, and what [`crate::Found::print_of`] says about them.
    pub runs: BTreeSet<String>,
    pub print: Option<String>,
}

/// Requests that wait, by their numbers. A number is used once.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wishes {
    last: u64,
    pub waiting: BTreeMap<u64, Wish>,
}

/// The folder of one setup.
#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    /// The folder of all setups of a module.
    all: PathBuf,
    pub name: String,
}

/// Whether a file or a folder can have this name on every system.
pub fn check_name(name: &str) -> Result<(), Problem> {
    let odd = |c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c);
    let good = !name.is_empty()
        && name.len() <= 100
        && !name.contains(odd)
        && !name.starts_with([' ', '.', '-'])
        && !name.ends_with([' ', '.'])
        && !is_device(name);
    if good {
        return Ok(());
    }
    let what = say!("\"{name}\" cannot be a name here", "“{name}”不能当名称");
    Err(Problem::new(0, what)
        .hint(say!("Take letters, digits, spaces and _.", "用字母、数字、空格和 _。")))
}

fn failed(path: &Path, error: &std::io::Error) -> Problem {
    Problem::new(0, say!("it cannot be written: {error}", "写不了：{error}"))
        .in_file(path.display().to_string())
}

/// Writes a file that is either whole or not there.
pub fn write(path: &Path, bytes: &[u8]) -> Result<(), Problem> {
    let part = path.with_extension("part");
    let done = (|| {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let mut file = std::fs::File::create(&part)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        std::fs::rename(&part, path)
    })();
    done.map_err(|error| failed(path, &error))
}

/// The names of the entries of a folder that pass, in order.
fn entries(folder: &Path, pass: impl Fn(&Path) -> Option<String>) -> Vec<String> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut names: Vec<_> = entries.filter_map(|entry| pass(&entry.path())).collect();
    names.sort();
    names
}

impl Setup {
    /// The setup of a module with this name, or without one the setup that was used last. `root` is the folder of
    /// the setups of all modules.
    pub fn of(root: &Path, module: &str, name: Option<&str>) -> Result<Self, Problem> {
        check_name(module)?;
        let all = root.join(module);
        let last = || std::fs::read_to_string(all.join("current.txt")).ok();
        let last = || last().map(|name| name.trim().to_owned()).filter(|n| check_name(n).is_ok());
        let name = match name {
            Some(name) => name.to_owned(),
            None => last().unwrap_or_else(|| USUAL.to_owned()),
        };
        check_name(&name)?;
        let setup = Self { all, name };
        if setup.name != USUAL && !setup.folder().is_dir() {
            return Err(setup.missing());
        }
        Ok(setup)
    }

    fn missing(&self) -> Problem {
        let name = &self.name;
        let what = say!("there is no setup `{name}`", "没有叫 `{name}` 的配置");
        let names = self.names();
        Problem::new(0, what).hint(meant(name, names.iter().map(String::as_str)))
    }

    /// The one that is there from the start.
    pub fn usual(&self) -> Self {
        Self { name: USUAL.to_owned(), ..self.clone() }
    }

    pub fn folder(&self) -> PathBuf {
        self.all.join(&self.name)
    }

    /// The names of all setups of the module.
    pub fn names(&self) -> Vec<String> {
        let mut names = entries(&self.all, |path| {
            path.is_dir().then(|| path.file_name().map(|n| n.to_string_lossy().into_owned()))?
        });
        if !names.iter().any(|name| name == USUAL) {
            names.insert(0, USUAL.to_owned());
        }
        names
    }

    /// The file that says which plugins are on.
    pub fn order_file(&self) -> PathBuf {
        self.folder().join("plugins.txt")
    }

    /// The file that keeps what the player has set.
    pub fn settings_file(&self) -> PathBuf {
        self.folder().join("settings.json")
    }

    /// Which plugins are on. Nothing as long as nobody has changed it.
    pub fn order(&self) -> Option<Order> {
        std::fs::read_to_string(self.order_file()).ok().map(|text| Order::parse(&text))
    }

    pub fn write_order(&self, order: &Order) -> Result<(), Problem> {
        write(&self.order_file(), order.text().as_bytes())
    }

    /// Another setup of the same module.
    pub fn other(&self, name: &str) -> Result<Self, Problem> {
        check_name(name)?;
        let other = Self { name: name.to_owned(), ..self.clone() };
        if name != USUAL && !other.folder().is_dir() {
            return Err(other.missing());
        }
        Ok(other)
    }

    /// Goes on with another one from the next start.
    pub fn switch(&self, name: &str) -> Result<Self, Problem> {
        let other = self.other(name)?;
        write(&self.all.join("current.txt"), format!("{name}\n").as_bytes())?;
        Ok(other)
    }

    /// Makes another one with the same plugins and settings, and without saved games.
    pub fn copy(&self, name: &str, order: &Order) -> Result<Self, Problem> {
        check_name(name)?;
        let other = Self { name: name.to_owned(), ..self.clone() };
        if other.folder().exists() || name == USUAL {
            let what = say!("there is a setup `{name}` already", "已经有叫 `{name}` 的配置了");
            return Err(Problem::new(0, what));
        }
        other.write_order(order)?;
        if let Ok(settings) = std::fs::read(self.settings_file()) {
            write(&other.settings_file(), &settings)?;
        }
        Ok(other)
    }

    /// What the game last got going with, for [`crate::went::Went`].
    pub fn went_file(&self) -> PathBuf {
        self.folder().join("went.json")
    }

    fn starting_file(&self) -> PathBuf {
        self.folder().join("starting.txt")
    }

    /// Whether the last start has not got as far as the game.
    pub fn is_stuck(&self) -> bool {
        self.starting_file().is_file()
    }

    /// Writes down that a start begins, or that it has got as far as the game.
    pub fn write_start(&self, begins: bool) -> Result<(), Problem> {
        let path = self.starting_file();
        match begins {
            true => write(&path, b""),
            false if path.exists() => {
                std::fs::remove_file(&path).map_err(|error| failed(&path, &error))
            }
            false => Ok(()),
        }
    }

    fn wishes_file(&self) -> PathBuf {
        self.folder().join("asked.json")
    }

    /// What has been asked for and the player has not decided yet.
    pub fn wishes(&self) -> Wishes {
        let text = std::fs::read(self.wishes_file()).unwrap_or_default();
        serde_json::from_slice(&text).unwrap_or_default()
    }

    fn write_wishes(&self, wishes: &Wishes) -> Result<(), Problem> {
        write(&self.wishes_file(), &serde_json::to_vec_pretty(wishes).expect("only texts"))
    }

    /// Keeps a request until the player decides, and says which number it has. The same one keeps its number as long
    /// as it means the same. With other code it is another one, and the one before is void.
    pub fn add_wish(&self, wish: Wish) -> Result<u64, Problem> {
        let mut wishes = self.wishes();
        let same = wishes.waiting.iter().find(|(_, own)| **own == wish && own.print.is_some());
        if let Some((number, _)) = same {
            return Ok(*number);
        }
        wishes.waiting.retain(|_, own| (&own.by, &own.line) != (&wish.by, &wish.line));
        if wishes.waiting.len() >= MOST_WISHES || wish.line.len() > LONGEST {
            let what = say!("no more requests are kept", "请求太多或太长，不再记了");
            return Err(Problem::new(0, what));
        }
        wishes.last += 1;
        wishes.waiting.insert(wishes.last, wish);
        self.write_wishes(&wishes)?;
        Ok(wishes.last)
    }

    pub fn drop_wish(&self, number: u64) -> Result<(), Problem> {
        let mut wishes = self.wishes();
        wishes.waiting.remove(&number);
        self.write_wishes(&wishes)
    }

    fn changes_file(&self) -> PathBuf {
        self.folder().join("changed.txt")
    }

    /// Who has changed what, the last one first.
    pub fn written_down(&self) -> Vec<String> {
        let text = std::fs::read_to_string(self.changes_file()).unwrap_or_default();
        text.lines().rev().map(str::to_owned).collect()
    }

    /// Writes down who has changed something.
    pub fn write_down(&self, who: &str, line: &str) -> Result<(), Problem> {
        let mut lines = self.written_down();
        lines.insert(0, format!("{who}: {line}"));
        lines.truncate(MOST_LINES);
        let text: String = lines.iter().rev().map(|line| format!("{line}\n")).collect();
        write(&self.changes_file(), text.as_bytes())
    }

    /// Where its saved games lie, each in a file that ends with `.save`. The first line says what the player reads in
    /// a list, and behind it comes what [`openwarband_script::Machine::save`] gives.
    pub fn saves_folder(&self) -> PathBuf {
        self.folder().join("saves")
    }

    /// Brings saved games here that lie in another folder, and says how many there were. One whose name is taken here
    /// stays where it is.
    pub fn take_saves(&self, from: &Path) -> Result<usize, Problem> {
        let found = entries(from, |path| {
            let saved = path.extension().is_some_and(|end| end == SAVED);
            saved.then(|| path.file_name().map(|name| name.to_string_lossy().into_owned()))?
        });
        let to = self.saves_folder();
        let mut count = 0;
        for name in found {
            let (old, new) = (from.join(&name), to.join(&name));
            if new.exists() {
                continue;
            }
            std::fs::create_dir_all(&to).map_err(|error| failed(&to, &error))?;
            std::fs::rename(&old, &new).map_err(|error| failed(&new, &error))?;
            count += 1;
        }
        Ok(count)
    }

    pub fn saves(&self) -> Vec<String> {
        entries(&self.saves_folder(), |path| {
            let saved = path.extension().is_some_and(|end| end == SAVED);
            saved.then(|| path.file_stem().map(|name| name.to_string_lossy().into_owned()))?
        })
    }

    fn save_file(&self, name: &str) -> Result<PathBuf, Problem> {
        check_name(name)?;
        Ok(self.saves_folder().join(format!("{name}.{SAVED}")))
    }

    /// Keeps the file of a saved game, for the player, who may save over one of his own. The old one is there
    /// until the new one is whole.
    pub fn write_save(&self, name: &str, bytes: &[u8]) -> Result<(), Problem> {
        write(&self.save_file(name)?, bytes)
    }

    /// The same for everybody else. A game that has this name already stays as it is.
    pub fn write_new_save(&self, name: &str, bytes: &[u8]) -> Result<(), Problem> {
        let path = self.save_file(name)?;
        std::fs::create_dir_all(self.saves_folder()).map_err(|error| failed(&path, &error))?;
        let mut file = std::fs::File::create_new(&path).map_err(|error| match error.kind() {
            std::io::ErrorKind::AlreadyExists => {
                let what =
                    say!("there is a saved game `{name}` already", "已经有叫 `{name}` 的存档了");
                Problem::new(0, what).hint(say!("Take another name.", "换一个名称。"))
            }
            _ => failed(&path, &error),
        })?;
        file.write_all(bytes).and_then(|()| file.sync_all()).map_err(|error| {
            // Half of a game is none. Nobody else has made this file.
            let _ = std::fs::remove_file(&path);
            failed(&path, &error)
        })
    }

    /// What [`openwarband_script::Machine::load`] takes: a saved game without its first line.
    pub fn read_save(&self, name: &str) -> Result<Vec<u8>, Problem> {
        let path = self.save_file(name)?;
        let about = std::fs::metadata(&path).map_err(|_| {
            let what = say!("there is no saved game `{name}`", "没有叫 `{name}` 的存档");
            let names = self.saves();
            Problem::new(0, what).hint(meant(name, names.iter().map(String::as_str)))
        })?;
        if about.len() > MOST_BYTES {
            let what = say!("this file is too large for a saved game", "这个文件太大，不像存档");
            return Err(Problem::new(0, what).in_file(name));
        }
        let mut bytes = std::fs::read(&path).map_err(|error| {
            Problem::new(0, say!("it cannot be read: {error}", "读不了：{error}")).in_file(name)
        })?;
        // There is no end of a line in the rest.
        if let Some(end) = bytes.iter().position(|byte| *byte == b'\n') {
            bytes.drain(..=end);
        }
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_that_leads_elsewhere_is_no_name() {
        for name in ["", "..", "a/b", r"a\b", "c:", "nul", "com1.txt", " a", "a.", "-x"] {
            assert!(check_name(name).is_err(), "{name:?}");
        }
        for name in ["default", "hard mode", "困难", "1.0", "company"] {
            assert!(check_name(name).is_ok(), "{name:?}");
        }
    }
}
