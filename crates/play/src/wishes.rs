//! What scripts want of the computer of the player. They come with a module that anybody may have written, so an address is
//! only opened after the player has said so, and pictures go into a folder beside the saved games and nowhere else.

use openwarband_script::{Handed, is_address, is_file_name};
use openwarband_words::{Words, say};
use std::{
    collections::{BTreeSet, VecDeque},
    fs,
    path::{Path, PathBuf},
};

/// Addresses that wait for the player, and how often he says no until nobody asks any more.
const MOST_WAITING: usize = 4;
const PATIENCE: usize = 3;
/// Files with pictures in one folder.
const MOST_PICTURES: usize = 1000;

/// How the file of a picture is written, by the numbers of `make_screenshot`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pictured {
    Bmp,
    Tga,
    Png,
}

/// Something that whoever has the window does now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Errand {
    /// Opens an address. The player has agreed.
    Address(String),
    /// Writes what is on the screen into this file.
    Picture(PathBuf, Pictured),
}

#[derive(Debug, Default)]
pub(crate) struct Wishes {
    /// Addresses that the player has not been asked about yet.
    waiting: VecDeque<String>,
    refused: BTreeSet<String>,
    errands: Vec<Errand>,
}

impl Wishes {
    /// A script wants an address to be opened.
    pub fn address(&mut self, address: &str) {
        let is_new = !self.waiting.iter().any(|own| own == address);
        let may_ask = self.refused.len() < PATIENCE && !self.refused.contains(address);
        if is_address(address) && is_new && may_ask && self.waiting.len() < MOST_WAITING {
            self.waiting.push_back(address.to_owned());
        }
    }

    /// A script wants a picture of the screen. `saves` is where the games are saved.
    pub fn picture(&mut self, saves: Option<&Path>, format: i64, name: &str) -> Result<(), Words> {
        let Some(folder) = saves.map(|saves| saves.with_file_name("screenshots")) else {
            return Ok(());
        };
        if !is_file_name(name) {
            return Ok(());
        }
        let (how, ending) = match format {
            0 => (Pictured::Bmp, "bmp"),
            2 => (Pictured::Tga, "tga"),
            // There is nothing here that writes JPEG, and a PNG shows the same.
            _ => (Pictured::Png, "png"),
        };
        let path = folder.join(format!("{name}.{ending}"));
        let count = fs::read_dir(&folder).map_or(0, |files| files.take(MOST_PICTURES).count());
        if count >= MOST_PICTURES && !path.exists() {
            let folder = folder.display();
            return Err(say!(
                "there are {MOST_PICTURES} pictures in {folder} already",
                "{folder} 里已经有 {MOST_PICTURES} 张图片"
            ));
        }
        let wanted = Errand::Picture(path, how);
        // There is one picture on the screen, so more than a few files of it make no sense.
        if self.errands.len() < MOST_WAITING && !self.errands.contains(&wanted) {
            self.errands.push(wanted);
        }
        Ok(())
    }

    /// The next address to ask the player about.
    pub fn next(&mut self) -> Option<String> {
        self.waiting.pop_front()
    }

    /// What the player has said about an address.
    pub fn answer(&mut self, address: String, agrees: bool) {
        if agrees {
            self.errands.push(Errand::Address(address));
        } else {
            self.refused.insert(address);
        }
    }

    pub fn take(&mut self) -> Vec<Errand> {
        std::mem::take(&mut self.errands)
    }
}

/// The values of an operation: a number and a text in these places.
pub(crate) fn number(values: &[Handed], at: usize) -> Option<i64> {
    if let Handed::Number(number) = values.get(at)? { Some(*number) } else { None }
}

pub(crate) fn text(values: &[Handed], at: usize) -> Option<&str> {
    if let Handed::Text(text) = values.get(at)? { Some(text) } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: &str = "https://example.com";

    #[test]
    fn an_address_is_opened_only_after_the_player_has_agreed() {
        let mut wishes = Wishes::default();
        (0..50).for_each(|_| wishes.address(HOME));
        assert_eq!((wishes.take(), wishes.waiting.len()), (vec![], 1));
        let address = wishes.next().unwrap();
        wishes.answer(address, true);
        assert_eq!(wishes.take(), [Errand::Address(HOME.into())]);
        // The next time he is asked again.
        wishes.address(HOME);
        assert_eq!(wishes.next().as_deref(), Some(HOME));
    }

    #[test]
    fn whoever_says_no_is_left_alone() {
        let mut wishes = Wishes::default();
        wishes.answer(HOME.into(), false);
        wishes.address(HOME);
        assert_eq!(wishes.next(), None);
        ["https://a", "https://b"].iter().for_each(|other| wishes.answer((*other).into(), false));
        wishes.address("https://c");
        assert_eq!((wishes.next(), wishes.take()), (None, vec![]));
        // And nothing waits that no browser may be given.
        let mut wishes = Wishes::default();
        ["file:///etc/passwd", "calc.exe"].iter().for_each(|other| wishes.address(other));
        assert_eq!(wishes.next(), None);
    }

    #[test]
    fn pictures_go_beside_the_saved_games_and_nowhere_else() {
        let mut wishes = Wishes::default();
        let saves = Path::new("/somewhere/setup/saves");
        wishes.picture(Some(saves), 3, "after the battle").unwrap();
        for name in ["../up", "/etc/passwd", "a/b", "c:d", ""] {
            wishes.picture(Some(saves), 3, name).unwrap();
        }
        wishes.picture(None, 3, "nowhere").unwrap();
        let file = "/somewhere/setup/screenshots/after the battle.png";
        assert_eq!(wishes.take(), [Errand::Picture(file.into(), Pictured::Png)]);
        (0..50).for_each(|n| wishes.picture(Some(saves), 0, &n.to_string()).unwrap());
        assert_eq!(wishes.take().len(), 4);
    }
}
