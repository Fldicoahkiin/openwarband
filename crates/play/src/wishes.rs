//! What scripts want of the computer of the player. They come with a module that anybody may have written, so an address is
//! only opened after the player has said so, and pictures go into a folder beside the saved games and nowhere else.

use openwarband_script::{Handed, is_address, is_file_name};
use openwarband_words::{Words, say};
use std::{
    collections::{BTreeSet, VecDeque},
    fs,
    path::{Path, PathBuf},
};
use url::Url;

/// Addresses that wait for the player, and how often he says no until nobody asks any more.
const MOST_WAITING: usize = 4;
const PATIENCE: usize = 3;
/// Files with pictures in one folder.
const MOST_PICTURES: usize = 1000;

/// Letters of the scheme, the server and the port together, which stand in one line, and of a line of what follows.
const MOST_SITE: usize = 64;
const LINE: usize = 64;
/// Lines of what follows.
const LINES: usize = 2;

/// An address that the player can be asked about: he sees all of the server, and what he sees is what is opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Address {
    whole: String,
    /// How much of it is the scheme, the server and the port.
    site: usize,
}

impl Address {
    /// Nothing if no browser may be given it, or if somebody who reads it could take it for another one.
    fn read(text: &str) -> Option<Self> {
        // Some programs take a backslash for a slash, and others do not.
        if !is_address(text) || text.contains('\\') {
            return None;
        }
        let authority = text.split_once("://")?.1.trim_start_matches('/').split(['/', '?', '#']);
        // In `https://one.com@other.com`, the server is the second one.
        if authority.take(1).any(|own| own.contains('@')) {
            return None;
        }
        let url = Url::parse(&text.replace(' ', "%20")).ok()?;
        let host = url.host_str().unwrap_or_default();
        let is_plain = |byte: u8| byte.is_ascii_alphanumeric() || b"-._[]:".contains(&byte);
        let has_name = !url.username().is_empty() || url.password().is_some();
        if host.is_empty() || !host.bytes().all(is_plain) || has_name {
            return None;
        }
        // These signs are a command in texts of the game, and the same with their codes.
        let signs = [('^', "%5E"), ('{', "%7B"), ('}', "%7D"), ('|', "%7C"), ('`', "%60")];
        let whole =
            signs.iter().fold(url.to_string(), |all, (sign, code)| all.replace(*sign, code));
        let begins = whole.find("://")? + 3;
        let site = whole[begins..].find(['/', '?', '#']).map_or(whole.len(), |end| begins + end);
        (site <= MOST_SITE && whole.is_ascii()).then_some(Self { whole, site })
    }

    /// The scheme, the server and the port.
    pub fn site(&self) -> &str {
        &self.whole[..self.site]
    }

    /// The beginning of what comes after that, in lines: nothing in it is a place where a line could end by itself.
    pub fn path(&self) -> String {
        let rest = &self.whole.as_bytes()[self.site..];
        let lines: Vec<_> = rest.chunks(LINE).take(LINES).map(String::from_utf8_lossy).collect();
        let more = if rest.len() > LINE * LINES { "..." } else { "" };
        lines.join("\n") + more
    }
}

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
    waiting: VecDeque<Address>,
    refused: BTreeSet<String>,
    errands: Vec<Errand>,
}

impl Wishes {
    /// A script wants an address to be opened.
    pub fn address(&mut self, text: &str) -> Result<(), Words> {
        let address = Address::read(text).ok_or_else(|| {
            say!(
                "a page is not opened, because its address does not say plainly on which server it is",
                "没有打开网页：网址没有写清楚是哪个服务器"
            )
        })?;
        let may_ask = self.refused.len() < PATIENCE && !self.refused.contains(&address.whole);
        if may_ask && self.waiting.len() < MOST_WAITING && !self.waiting.contains(&address) {
            self.waiting.push_back(address);
        }
        Ok(())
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
    pub fn next(&mut self) -> Option<Address> {
        self.waiting.pop_front()
    }

    /// The player has agreed to this one.
    pub fn open(&mut self, address: &Address) {
        self.errands.push(Errand::Address(address.whole.clone()));
    }

    pub fn refuse(&mut self, address: &Address) {
        self.refused.insert(address.whole.clone());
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

    fn read(text: &str) -> Option<(String, String)> {
        Address::read(text).map(|own| (own.site().to_owned(), own.path()))
    }

    #[test]
    fn the_player_sees_all_of_the_server_and_what_he_sees_is_what_is_opened() {
        for (text, site, path) in [
            ("https://example.com", "https://example.com", "/"),
            ("HTTPS://Example.COM:443/A b", "https://example.com", "/A%20b"),
            ("http://example.com:8080/a@b", "http://example.com:8080", "/a@b"),
            (
                "https://example.com?next=https://good.com",
                "https://example.com",
                "/?next=https://good.com",
            ),
            (
                "ts3server://voice.example.com?port=9987",
                "ts3server://voice.example.com",
                "?port=9987",
            ),
            // A letter that looks like a Latin one is seen for what it is.
            ("https://ex\u{430}mple.com/", "https://xn--exmple-4nf.com", "/"),
            // Nothing in it can push the server out of the picture or be read as something else.
            ("https://example.com/?a=^^^{reg0}", "https://example.com", "/?a=%5E%5E%5E%7Breg0%7D"),
        ] {
            let seen = read(text).unwrap_or_else(|| panic!("{text}"));
            assert_eq!((&*seen.0, &*seen.1), (site, path), "{text}");
            assert_eq!(Address::read(text).unwrap().whole, format!("{site}{path}"), "{text}");
        }
        // Only what follows the server is made shorter.
        let (site, path) = read(&format!("https://example.com/{}", "a".repeat(1000))).unwrap();
        assert_eq!(site, "https://example.com");
        assert!(path.ends_with("a...") && path.lines().count() == LINES, "{path}");
    }

    #[test]
    fn an_address_that_hides_its_server_is_refused() {
        let long = format!("https://example.com.{}.evil.com/", "a".repeat(50));
        for text in [
            "https://good.com@evil.com/",
            "https://good.com:secret@evil.com/",
            "https://@evil.com/",
            "https:///good.com@evil.com/",
            "https://good.com%40evil.com/",
            "ts3server://good.com%40evil.com",
            "https://good.com\\@evil.com/",
            "https://evil.com\\good.com/",
            "https://good.com/a\\b",
            "https://good.com/\nhttps://evil.com",
            "https://",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "calc.exe",
            &long,
        ] {
            assert_eq!(read(text), None, "{text}");
        }
    }

    #[test]
    fn whoever_says_no_is_left_alone() {
        let mut wishes = Wishes::default();
        for page in ["https://a.com", "https://b.com", "https://c.com"] {
            (0..50).for_each(|_| wishes.address(page).unwrap());
            let address = wishes.next().unwrap();
            assert_eq!(wishes.next(), None);
            wishes.refuse(&address);
            wishes.address(page).unwrap();
            assert_eq!(wishes.next(), None);
        }
        wishes.address("https://d.com").unwrap();
        assert_eq!((wishes.next(), wishes.take()), (None, vec![]));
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
