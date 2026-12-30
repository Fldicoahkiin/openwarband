//! Saved games. Each is a file in a folder of its own for the module. Its first line says what is in it, so that a
//! list of them can be shown without reading them whole.

use crate::{Error, Module, Result};
use openwarband_table::Problem;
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
    pub fn save_game(&self, slot: &str, title: &str) -> Result<()> {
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

    /// Goes on from a saved game. If something is wrong with it, all stays as it is.
    pub fn load_game(&mut self, slot: &str) -> Result<()> {
        let path = self.save_file(slot)?;
        let bytes = fs::read(&path).map_err(|error| Error::file(&path, error))?;
        let first = bytes.iter().position(|byte| *byte == b'\n').map_or(bytes.len(), |at| at + 1);
        // The player reads why it cannot be loaded, so there is nothing about files and lines.
        self.machine.load(&bytes[first..]).map_err(|problem| {
            // The player reads it, who has no use for a file and a line.
            let Problem { what, hint, .. } = problem;
            Error::Input(if hint.is_empty() { what } else { format!("{what}. {hint}") })
        })?;
        self.goes_on();
        Ok(())
    }

    pub fn delete_game(&mut self, slot: &str) -> Result<()> {
        let path = self.save_file(slot)?;
        fs::remove_file(&path).map_err(|error| Error::file(&path, error))
    }
}
