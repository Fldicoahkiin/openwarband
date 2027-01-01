//! Makes a module of one's own out of another one.

use crate::{Problem, Result};
use openwarband_play::Folder;
use openwarband_words::say;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// The modules that come with the game. Nothing is written into them.
const ORIGINALS: [&str; 4] = ["Native", "Napoleonic Wars", "Viking Conquest", "Ogniem i Mieczem"];

/// Folders that the engine reads. The game also wants the others.
const READ: [&str; 4] = ["Data", "Resource", "SceneObj", "Textures"];

/// Whether scenes may be written into a module: it is no module that comes with the game, and none by
/// another name either.
pub fn check_own(game: &Path, module: &str) -> Result<()> {
    if !is_plain(module) {
        return Err(bad_name(module));
    }
    let folder = Folder::of(game, module).path().to_owned();
    // Steam writes over what comes from the Workshop.
    let is_own = folder.starts_with(game.join("Modules"));
    let real = fs::canonicalize(&folder).unwrap_or(folder);
    let leads_to = real.file_name().unwrap_or_default().to_string_lossy();
    let original = |name: &str| ORIGINALS.iter().any(|known| known.eq_ignore_ascii_case(name));
    if original(module) || original(&leads_to) || !is_own {
        return Err(Problem::new(
            "original",
            say!(
                "{module} comes with the game or from the Workshop, and nothing is written into it",
                "{module} 是游戏自带或创意工坊的模组，不会往里面写"
            ),
            say!(
                "make a module of your own with `openwarband-edit copy {module} MyModule` and take that one",
                "先用 `openwarband-edit copy {module} 我的模组` 复制一份，再用那一份"
            ),
        ));
    }
    Ok(())
}

fn bad_name(name: &str) -> Problem {
    Problem::new(
        "bad_name",
        say!("\"{name}\" cannot be the name of a module", "“{name}”不能当模组的名称"),
        say!("take letters, digits, spaces and _", "用字母、数字、空格和 _"),
    )
}

/// What a copy will take.
#[derive(Clone, Debug, PartialEq)]
pub struct Copy {
    from: PathBuf,
    /// Below the folder of the module, with their sizes.
    files: Vec<(PathBuf, u64)>,
}

fn failed(path: &Path, error: &io::Error) -> Problem {
    let file = path.display();
    Problem::new(
        "not_copied",
        say!("{file}: {error}", "{file}：{error}"),
        say!(
            "look at the space on the disk, and whether the folder can be written",
            "看看磁盘还有没有空间，这个文件夹能不能写"
        ),
    )
}

/// A name that is a folder of its own below `Modules` on every system.
fn is_plain(name: &str) -> bool {
    let odd = |c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c);
    !name.is_empty()
        && !name.contains(odd)
        && !name.starts_with([' ', '.'])
        && !name.ends_with([' ', '.'])
}

impl Copy {
    /// Looks at a module. A light copy has only what the engine reads, and does not run in the game.
    pub fn of(game: &Path, module: &str, light: bool) -> Result<Self> {
        let from = Folder::of(game, module).path().to_owned();
        if !is_plain(module) || !from.join("module.ini").is_file() {
            let folder = from.display();
            return Err(Problem::new(
                "no_module",
                say!(
                    "{folder} is no module: it has no module.ini",
                    "{folder} 不是模组：里面没有 module.ini"
                ),
                say!("give the name of a folder in Modules", "写 Modules 里一个文件夹的名称"),
            ));
        }
        let (mut files, mut open) = (vec![], vec![PathBuf::new()]);
        while let Some(folder) = open.pop() {
            let there = from.join(&folder);
            for entry in fs::read_dir(&there).map_err(|error| failed(&there, &error))? {
                let name = entry.map_err(|error| failed(&there, &error))?.file_name();
                let path = folder.join(&name);
                // Some have linked their textures from elsewhere. A copy has the files themselves.
                let about = fs::metadata(from.join(&path));
                let about = about.map_err(|error| failed(&from.join(&path), &error))?;
                let top = folder.as_os_str().is_empty();
                let read = |known: &str| name.eq_ignore_ascii_case(known);
                if about.is_dir() {
                    if !light || !top || READ.iter().any(|known| read(known)) {
                        open.push(path);
                    }
                } else if !light || !top || is_table(&path) {
                    files.push((path, about.len()));
                }
            }
        }
        files.sort_unstable();
        Ok(Self { from, files })
    }

    pub fn files(&self) -> usize {
        self.files.len()
    }

    pub fn bytes(&self) -> u64 {
        self.files.iter().map(|(_, bytes)| bytes).sum()
    }

    /// Makes the module. It gets its name when all of it is there, so whatever goes wrong, no half module
    /// is left that the game would show. `done` hears how many bytes there are so far.
    pub fn make(&self, name: &str, mut done: impl FnMut(u64)) -> Result<PathBuf> {
        let modules = self.from.parent().unwrap_or(&self.from);
        let to = modules.join(name);
        if !is_plain(name) {
            return Err(bad_name(name));
        }
        if to.exists() {
            let folder = to.display();
            return Err(Problem::new(
                "taken",
                say!("{folder} is there already", "{folder} 已经有了"),
                say!("take another name; nothing is written over", "换个名称，不会覆盖已有的"),
            ));
        }
        let part = modules.join(format!("{name}.part"));
        if part.exists() {
            let folder = part.display();
            return Err(Problem::new(
                "cut_short",
                say!(
                    "{folder} is left from a copy that was cut short",
                    "{folder} 是上次没有复制完留下的"
                ),
                say!("delete it and try again", "删掉它，再试一次"),
            ));
        }
        // Only a folder that was made here is taken away again.
        fs::create_dir(&part).map_err(|error| failed(&part, &error))?;
        let made = self
            .fill(&part, &mut done)
            .and_then(|()| fs::rename(&part, &to).map_err(|error| failed(&to, &error)));
        if made.is_err() {
            let _ = fs::remove_dir_all(&part);
        }
        made.map(|()| to)
    }

    fn fill(&self, to: &Path, done: &mut dyn FnMut(u64)) -> Result<()> {
        let mut bytes = 0;
        for (file, size) in &self.files {
            let (old, new) = (self.from.join(file), to.join(file));
            if let Some(folder) = new.parent() {
                fs::create_dir_all(folder).map_err(|error| failed(folder, &error))?;
            }
            // The content only. A game from a disc or a store may have files that nobody can change.
            let mut from = fs::File::open(&old).map_err(|error| failed(&old, &error))?;
            let copied = fs::File::create(&new).and_then(|mut to| io::copy(&mut from, &mut to));
            copied.map_err(|error| failed(&new, &error))?;
            bytes += size;
            done(bytes);
        }
        Ok(())
    }
}

/// `module.ini` and the tables of a module.
fn is_table(path: &Path) -> bool {
    path.extension()
        .is_some_and(|end| end.eq_ignore_ascii_case("txt") || end.eq_ignore_ascii_case("ini"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A game with a small module in it.
    fn game(name: &str) -> PathBuf {
        let game =
            std::env::temp_dir().join(format!("openwarband-copy-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&game);
        for (file, text) in [
            ("module.ini", "module_name = Test"),
            ("scenes.txt", "scenesfile"),
            ("main.bmp", "picture"),
            ("SceneObj/scn_a.sco", "scene"),
            ("languages/cns/ui.csv", "words"),
            ("Sounds/a.ogg", "sound"),
        ] {
            let path = game.join("Modules/Mine").join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        game
    }

    fn there(folder: &Path) -> Vec<String> {
        let mut files: Vec<String> = Copy::of(
            folder.parent().unwrap().parent().unwrap(),
            &folder.file_name().unwrap().to_string_lossy(),
            false,
        )
        .unwrap()
        .files
        .iter()
        .map(|(file, _)| file.to_string_lossy().replace('\\', "/"))
        .collect();
        files.sort_unstable();
        files
    }

    #[test]
    fn a_copy_has_everything_and_a_light_one_what_the_engine_reads() {
        let game = game("all");
        let ini = game.join("Modules/Mine/module.ini");
        let mut rights = fs::metadata(&ini).unwrap().permissions();
        rights.set_readonly(true);
        fs::set_permissions(&ini, rights).unwrap();
        let copy = Copy::of(&game, "Mine", false).unwrap();
        assert_eq!((copy.files(), copy.bytes()), (6, 50));
        let mut heard = vec![];
        let made = copy.make("Other", |bytes| heard.push(bytes)).unwrap();
        assert_eq!(there(&made), there(&game.join("Modules/Mine")));
        assert_eq!(heard.last(), Some(&copy.bytes()));
        assert_eq!(fs::read(made.join("languages/cns/ui.csv")).unwrap(), b"words");
        assert!(!fs::metadata(made.join("module.ini")).unwrap().permissions().readonly());
        let light = Copy::of(&game, "Mine", true).unwrap().make("Light", |_| ()).unwrap();
        assert_eq!(there(&light), ["SceneObj/scn_a.sco", "module.ini", "scenes.txt"]);
        fs::remove_dir_all(&game).unwrap();
    }

    #[test]
    fn nothing_is_written_over_and_no_half_module_stays() {
        let game = game("half");
        let copy = Copy::of(&game, "Mine", false).unwrap();
        assert_eq!(copy.make("Mine", |_| ()).unwrap_err().code, "taken");
        for name in ["../Other", "", "a/b", "c:", "..", "ends."] {
            assert_eq!(copy.make(name, |_| ()).unwrap_err().code, "bad_name", "{name}");
        }
        assert_eq!(Copy::of(&game, "Gone", false).unwrap_err().code, "no_module");
        // One that was cut short by the power is named, and not taken for a full disk.
        let part = game.join("Modules/Other.part");
        fs::create_dir(&part).unwrap();
        assert_eq!(copy.make("Other", |_| ()).unwrap_err().code, "cut_short");
        fs::remove_dir(&part).unwrap();
        // One file goes away while the copy is made.
        let gone = game.join("Modules/Mine/scenes.txt");
        let failed = copy.make("Other", |_| _ = fs::remove_file(&gone)).unwrap_err();
        assert_eq!(failed.code, "not_copied");
        let left: Vec<_> = fs::read_dir(game.join("Modules")).unwrap().flatten().collect();
        assert_eq!(left.len(), 1, "{left:?}");
        fs::remove_dir_all(&game).unwrap();
    }
    #[test]
    fn the_modules_of_the_game_are_not_written_into_by_any_name() {
        let game = game("own");
        fs::create_dir(game.join("Modules/Native")).unwrap();
        assert!(check_own(&game, "Mine").is_ok());
        for name in ["Native", "native", "VIKING CONQUEST"] {
            assert_eq!(check_own(&game, name).unwrap_err().code, "original", "{name}");
        }
        // Windows takes these for the same folder.
        for name in ["Native.", "Native ", "Mine/../Native", "."] {
            assert_eq!(check_own(&game, name).unwrap_err().code, "bad_name", "{name}");
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("Native", game.join("Modules/Linked")).unwrap();
            assert_eq!(check_own(&game, "Linked").unwrap_err().code, "original");
        }
        fs::remove_dir_all(&game).unwrap();
    }
}
