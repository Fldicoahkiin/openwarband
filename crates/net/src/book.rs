//! What a server remembers of its guests: the number of each, who leads it, and who may not come back.
//!
//! These are text files in the folder of the server, a line for each. Whoever writes them by hand does so while the
//! server is not running, or uses its commands.

use crate::key::{Identity, Key};
use openwarband_script::Ban;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub struct Book {
    folder: PathBuf,
    numbers: BTreeMap<Identity, i64>,
    last: i64,
    pub leaders: BTreeSet<Identity>,
    pub banned: Vec<Ban>,
}

const KEY: &str = "server.key";
const PLAYERS: &str = "players.txt";
const LEADERS: &str = "admins.txt";
const BANS: &str = "bans.txt";

/// Lines that say something. What comes behind the first word is for people.
fn lines(folder: &Path, name: &str) -> io::Result<Vec<(String, String)>> {
    let text = match fs::read_to_string(folder.join(name)) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        Err(error) => return Err(named(name, error)),
    };
    let line = |line: &str| {
        let (word, rest) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
        (word.to_owned(), rest.trim().to_owned())
    };
    let all = text.lines().filter(|line| !line.trim().is_empty() && !line.starts_with('#'));
    Ok(all.map(line).collect())
}

fn named(name: &str, error: io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{name}: {error}"))
}

/// Writes a file in one go, so that it is never half there.
fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let new = path.with_extension("new");
    fs::write(&new, bytes)?;
    fs::rename(new, path)
}

/// The key in a file, or a new one if there is none yet. Only its owner may read it, where systems know that.
pub fn key_in(path: &Path) -> io::Result<Key> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    match fs::read(path) {
        Ok(bytes) => Key::read(&bytes)
            .ok_or_else(|| named(&name, io::Error::other("this is not a key of OpenWarband"))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let key = Key::new().map_err(io::Error::other)?;
            if let Some(folder) = path.parent() {
                fs::create_dir_all(folder)?;
            }
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            options.open(path)?.write_all(&key.bytes())?;
            Ok(key)
        }
        Err(error) => Err(named(&name, error)),
    }
}

impl Book {
    /// Opens the folder of a server, and makes what is not there yet.
    pub fn open(folder: &Path) -> io::Result<(Self, Key)> {
        fs::create_dir_all(folder)?;
        let key = key_in(&folder.join(KEY))?;
        let odd = |name: &str, line: &str| {
            named(name, io::Error::other(format!("`{line}` is not the key of anybody")))
        };
        let mut numbers = BTreeMap::new();
        for (number, rest) in lines(folder, PLAYERS)? {
            let identity = rest.split(' ').next().unwrap_or_default();
            let identity: Identity = identity.parse().map_err(|()| odd(PLAYERS, identity))?;
            let number = number.parse().map_err(|_| odd(PLAYERS, &number))?;
            numbers.insert(identity, number);
        }
        let leaders = lines(folder, LEADERS)?.into_iter();
        let leaders = leaders.map(|(word, _)| word.parse().map_err(|()| odd(LEADERS, &word)));
        let ban = |(identity, name)| Ban { identity, name, is_short: false, ends: None, by: None };
        let own = Self {
            last: numbers.values().copied().max().unwrap_or(0),
            numbers,
            leaders: leaders.collect::<io::Result<_>>()?,
            banned: lines(folder, BANS)?.into_iter().map(ban).collect(),
            folder: folder.to_owned(),
        };
        Ok((own, key))
    }

    /// The number of somebody. It is his for ever, and nobody else gets it.
    pub fn number(&mut self, identity: Identity, name: &str) -> io::Result<i64> {
        if let Some(number) = self.numbers.get(&identity) {
            return Ok(*number);
        }
        let number = self.last + 1;
        let path = self.folder.join(PLAYERS);
        let mut file = OpenOptions::new().append(true).create(true).open(path)?;
        writeln!(file, "{number} {identity} {name}")?;
        self.last = number;
        self.numbers.insert(identity, number);
        Ok(number)
    }

    pub fn knows(&self, identity: Identity) -> bool {
        self.numbers.contains_key(&identity)
    }

    pub fn keep_leaders(&self) -> io::Result<()> {
        let lines: String = self.leaders.iter().map(|identity| format!("{identity}\n")).collect();
        write(&self.folder.join(LEADERS), lines.as_bytes())
    }

    /// Keeps the bans that are for ever.
    pub fn keep_bans(&mut self, banned: &[Ban]) -> io::Result<()> {
        let lasting = |ban: &&Ban| !ban.is_short && ban.ends.is_none();
        let banned: Vec<_> = banned.iter().filter(lasting).cloned().collect();
        if banned == self.banned {
            return Ok(());
        }
        let line = |ban: &Ban| format!("{} {}\n", ban.identity, ban.name);
        write(&self.folder.join(BANS), banned.iter().map(line).collect::<String>().as_bytes())?;
        self.banned = banned;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_remembers_its_guests() {
        let folder = std::env::temp_dir().join(format!("openwarband-book-{}", std::process::id()));
        _ = fs::remove_dir_all(&folder);
        let [ada, bo] = [Key::new().unwrap(), Key::new().unwrap()].map(|key| key.identity());
        let (mut book, key) = Book::open(&folder).unwrap();
        assert_eq!([ada, bo, ada].map(|who| book.number(who, "somebody").unwrap()), [1, 2, 1]);
        book.leaders.insert(bo);
        book.keep_leaders().unwrap();
        let ban = |identity: Identity, is_short| Ban {
            identity: identity.to_string(),
            name: "Ada of the hills".into(),
            is_short,
            ends: None,
            by: None,
        };
        book.keep_bans(&[ban(ada, false), ban(bo, true)]).unwrap();
        let (mut again, same) = Book::open(&folder).unwrap();
        assert_eq!(same.identity(), key.identity());
        assert_eq!((again.number(bo, "").unwrap(), again.leaders.contains(&bo)), (2, true));
        assert_eq!(again.banned, [ban(ada, false)]);
        fs::write(folder.join(LEADERS), "somebody\n").unwrap();
        assert!(Book::open(&folder).unwrap_err().to_string().contains("admins.txt"));
        _ = fs::remove_dir_all(&folder);
    }
}
