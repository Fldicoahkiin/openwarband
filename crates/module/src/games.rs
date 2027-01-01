//! The modules that a player has: those in the folder of the game, and those that Steam has loaded from the Workshop.

use crate::{Settings, folder::WORKSHOP};
use serde::Serialize;
use std::path::{Path, PathBuf};

/// Entries of a folder that are looked at.
const MOST: usize = 2000;
/// The largest `module.ini` that is read for a name.
const MOST_BYTES: u64 = 1 << 20;

/// One that can be played.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Listed {
    /// What programs take for it: the name of its folder, which is a number for one of the Workshop.
    pub module: String,
    /// What the player calls it.
    pub name: String,
    pub folder: PathBuf,
    /// Steam keeps it up to date, and nothing is to be written into it.
    pub workshop: bool,
    /// The picture that the game shows where the player chooses a module.
    pub picture: Option<PathBuf>,
}

/// The name that `module.ini` has, where the folder has only a number.
fn own_name(folder: &Path) -> Option<String> {
    let path = folder.join("module.ini");
    let is_small = std::fs::metadata(&path).ok()?.len() <= MOST_BYTES;
    let settings =
        is_small.then(|| std::fs::read(path).ok().map(|bytes| Settings::read(&bytes)))??;
    let name = settings.get("module_name")?.show().replace('_', " ");
    let name: String =
        name.trim().chars().filter(|letter| !letter.is_control()).take(100).collect();
    (!name.is_empty()).then_some(name)
}

fn within(folder: &Path, workshop: bool) -> Vec<Listed> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten().take(MOST);
    let listed = |entry: std::fs::DirEntry| {
        let (module, folder) = (entry.file_name().into_string().ok()?, entry.path());
        let is_number = module.bytes().all(|letter| letter.is_ascii_digit());
        if !folder.join("module.ini").is_file() || (workshop && !is_number) {
            return None;
        }
        let name = is_number.then(|| own_name(&folder)).flatten().unwrap_or(module.clone());
        let picture = Some(folder.join("main.bmp")).filter(|picture| picture.is_file());
        Some(Listed { module, name, folder, workshop, picture })
    };
    entries.filter_map(listed).collect()
}

/// All of them by their names, and Native first. Where the player has a folder under the number of one of the Workshop,
/// his own counts, as in [`crate::Folder::of`].
pub fn modules(game: &Path) -> Vec<Listed> {
    let mut all = within(&game.join("Modules"), false);
    let others = within(&game.join(WORKSHOP), true);
    let new = |other: &Listed| !game.join("Modules").join(&other.module).is_dir();
    all.extend(others.into_iter().filter(new));
    all.sort_by_key(|own| (own.module != "Native", own.name.to_lowercase(), own.module.clone()));
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modules_of_the_workshop_have_the_name_that_they_give_themselves() {
        let steam = std::env::temp_dir().join(format!("openwarband-games-{}", std::process::id()));
        let game = steam.join("common/MountBlade Warband");
        let has = |folder: &str, ini: &str| {
            let folder = steam.join(folder);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("module.ini"), ini).unwrap();
        };
        has("common/MountBlade Warband/Modules/Native", "module_name = Native");
        has("common/MountBlade Warband/Modules/Calradia Renewed", "module_name = Native");
        has("common/MountBlade Warband/Modules/123", "module_name = My_Copy");
        std::fs::create_dir_all(game.join("Modules/Empty")).unwrap();
        has("workshop/content/48700/875202420", "module_name = Prophesy_of_Pendor\r\n");
        has("workshop/content/48700/99", "");
        has("workshop/content/48700/123", "module_name = Not_this_one");
        std::fs::write(steam.join("workshop/content/48700/99/main.bmp"), "").unwrap();
        let all = modules(&game);
        let about = all.iter().map(|own| (&*own.module, &*own.name, own.workshop));
        let wanted = [
            ("Native", "Native", false),
            ("99", "99", true),
            ("Calradia Renewed", "Calradia Renewed", false),
            ("123", "My Copy", false),
            ("875202420", "Prophesy of Pendor", true),
        ];
        assert_eq!(about.collect::<Vec<_>>(), wanted);
        let pictures = all.iter().filter_map(|own| own.picture.as_ref());
        assert_eq!(pictures.collect::<Vec<_>>(), [&all[1].folder.join("main.bmp")]);
        std::fs::remove_dir_all(steam).unwrap();
    }
}
