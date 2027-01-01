//! Saved games. Each is a file in a folder of its own for the module. Its first line says what is in it, so that a
//! list of them can be shown without reading them whole.

use crate::{Error, Module, Result};
use openwarband_script::layers_of;
use openwarband_table::Problem;
use openwarband_words::say;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    time::SystemTime,
};

/// Files that are listed, and bytes of a first line.
const MOST_SAVES: usize = 1000;
const LONGEST_LINE: u64 = 4096;
const ENDING: &str = "save";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedGame {
    /// The name of the file without its ending.
    #[serde(skip)]
    pub slot: String,
    /// What the player reads.
    pub title: String,
    /// Hours since the campaign began.
    pub hours: f64,
}

fn begins(path: &Path) -> Option<SavedGame> {
    let mut line = String::new();
    BufReader::new(File::open(path).ok()?).take(LONGEST_LINE).read_line(&mut line).ok()?;
    let slot = path.file_stem()?.to_str()?.to_owned();
    Some(SavedGame { slot, ..serde_json::from_str(&line).ok()? })
}

/// The number that scripts have for a place where a game is saved, from 0, or -1 for one that the game itself keeps.
fn number_of(slot: &str) -> i64 {
    let number = slot.strip_prefix("save ").and_then(|number| number.parse::<i64>().ok());
    number.map_or(-1, |number| number - 1)
}

impl Module {
    fn save_file(&self, slot: &str) -> Result<PathBuf> {
        let folder = self
            .saves
            .as_ref()
            .ok_or_else(|| Error::Input("there is no folder for saved games".into()))?;
        // The name comes from a screen, which an author has written.
        let fits = |letter: char| letter.is_alphanumeric() || matches!(letter, ' ' | '-' | '_');
        if slot.is_empty() || slot.len() > 100 || !slot.chars().all(fits) {
            return Err(Error::Input(format!("{slot:?} is no name for a saved game")));
        }
        Ok(folder.join(slot).with_extension(ENDING))
    }

    /// The saved games of this module, the newest first.
    pub fn saved_games(&self) -> Vec<SavedGame> {
        let Some(files) = self.saves.as_ref().and_then(|folder| fs::read_dir(folder).ok()) else {
            return vec![];
        };
        let files = files.filter_map(|file| {
            let path = file.ok()?.path();
            let saved = path.extension()? == ENDING;
            let time = fs::metadata(&path).and_then(|about| about.modified()).ok()?;
            saved.then_some((time, path))
        });
        let mut files: Vec<(SystemTime, PathBuf)> = files.take(MOST_SAVES).collect();
        files.sort_by(|a, b| b.cmp(a));
        files.iter().filter_map(|(_, path)| begins(path)).collect()
    }

    /// Saves the game under this name, in place of what is there. The old file stays until the new one is whole.
    pub fn save_game(&mut self, slot: &str, title: &str) -> Result<()> {
        let done = self.write_game(slot, title);
        // The module hears of it, whether it has worked or not.
        self.machine.tell_saved(number_of(slot));
        done
    }

    fn write_game(&self, slot: &str, title: &str) -> Result<()> {
        let path = self.save_file(slot)?;
        let hours = self.machine.state.campaign.hours;
        let first = SavedGame { slot: slot.to_owned(), title: title.to_owned(), hours };
        let mut bytes = serde_json::to_vec(&first).expect("a text and a number");
        bytes.push(b'\n');
        bytes.extend(self.machine.save());
        let wrong = |path: &Path| {
            let path = path.to_owned();
            move |error| Error::file(&path, error)
        };
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(wrong(folder))?;
        }
        let new = path.with_extension("new");
        fs::write(&new, bytes).map_err(wrong(&new))?;
        fs::rename(&new, &path).map_err(wrong(&path))
    }

    /// Goes on from a saved game. If something is wrong with it, all stays as it is. If plugins are missing that were
    /// on when it was saved, the player is asked before.
    pub fn load_game(&mut self, slot: &str) -> Result<()> {
        self.load(slot, false)
    }

    /// The same after the player has said that it does not matter.
    pub fn load_all_the_same(&mut self, slot: &str) -> Result<()> {
        self.load(slot, true)
    }

    fn load(&mut self, slot: &str, agreed: bool) -> Result<()> {
        let path = self.save_file(slot)?;
        let bytes = fs::read(&path).map_err(|error| Error::file(&path, error))?;
        let first = bytes.iter().position(|byte| *byte == b'\n').map_or(bytes.len(), |at| at + 1);
        let (now, saved) = (self.machine.layers(), layers_of(&bytes[first..]).unwrap_or_default());
        let gone = saved.lacking_in(&now).join(", ");
        if !gone.is_empty() && !agreed {
            self.asks = true;
            let what = say!(
                "Plugins that were on when this game was saved are missing: {gone}. What they brought becomes empty, and what they changed is as in the module again. Load it all the same?",
                "存这个档时开着的插件，现在没有：{gone}。它们带来的东西会变成空的，改过的数值变回模组原来的样子。仍然载入吗？"
            );
            return Err(Error::Input(what.to_string()));
        }
        self.keep_fresh();
        match self.machine.load(&bytes[first..]) {
            Ok(()) => {
                self.slot = Some(slot.to_owned());
                self.machine.tell_loaded(number_of(slot));
                self.goes_on();
            }
            // The things of plugins have other numbers now. The module has to be opened anew, so that they have
            // those of the saved game.
            Err(_) if self.reopens && saved != *now => self.reopen = Some(slot.to_owned()),
            // The player reads it, who has no use for a file and a line.
            Err(Problem { what, hint, .. }) => {
                let both = say!("{what}. {hint}", "{what}。{hint}");
                let why = if hint.is_empty() { what } else { both.to_string() };
                return Err(Error::Input(why));
            }
        }
        Ok(())
    }

    /// Tells the player why a game cannot be loaded.
    pub fn refuse_load(&mut self, why: String) {
        (self.trouble, self.asks) = (why, false);
    }

    pub fn delete_game(&mut self, slot: &str) -> Result<()> {
        let path = self.save_file(slot)?;
        fs::remove_file(&path).map_err(|error| Error::file(&path, error))
    }
}
