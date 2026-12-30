//! The way to a server: which ones there are, who the player is there, and what has come of it.

use crate::{
    Module,
    others::{Others, edition},
};
use openwarband_net::{About, Edition, Found, Going, Identity, Key, PORT, Search, Visitor, key_in};
use openwarband_screens::{Data, Datum};
use openwarband_words::{Words, say};
use std::{
    fs, io,
    net::{SocketAddr, ToSocketAddrs},
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, TryRecvError, channel},
    thread,
    time::Instant,
};

/// What belongs to the player and not to the game: his key, his name and the servers that he knows.
pub struct Online {
    folder: PathBuf,
    key: Key,
    /// What others call him.
    pub name: String,
    known: Vec<Known>,
    search: Option<Search>,
    /// Where he wants to go. The address is still being looked up.
    wish: Option<(Wish, Receiver<io::Result<SocketAddr>>)>,
    /// Where he goes or is.
    pub(crate) at: Option<String>,
    /// Why he is not where he wanted to go.
    pub trouble: Words,
    /// What is played here, to tell which servers fit.
    own: Option<Edition>,
}

/// A server where the player has been.
#[derive(Clone, Debug, PartialEq)]
struct Known {
    /// As he has written it.
    address: String,
    /// The key that it had.
    identity: Identity,
    name: String,
}

struct Wish {
    address: String,
    password: String,
}

const KEY: &str = "player.key";
const NAME: &str = "player.txt";
const SERVERS: &str = "servers.txt";

/// Servers that are remembered. The one that was visited last comes first.
const MOST_KNOWN: usize = 100;

fn text_in(path: &Path) -> io::Result<String> {
    match fs::read_to_string(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        text => text,
    }
}

/// An address with its port, which is the usual one if there is none.
fn with_port(address: &str) -> String {
    let address = address.trim();
    let has_port = match address.rfind(']') {
        // IPv6 has colons of its own.
        Some(end) => address[end..].contains(':'),
        None => address.matches(':').count() == 1,
    };
    match has_port {
        true => address.to_owned(),
        false if address.matches(':').count() > 1 && !address.starts_with('[') => {
            format!("[{address}]:{PORT}")
        }
        false => format!("{address}:{PORT}"),
    }
}

impl Online {
    /// Opens the folder where the player keeps this, and makes what is not there yet.
    pub fn open(folder: &Path) -> io::Result<Self> {
        let known = |line: &str| {
            let mut words = line.splitn(3, ' ');
            let (address, identity) = (words.next()?.to_owned(), words.next()?.parse().ok()?);
            Some(Known { address, identity, name: words.next().unwrap_or_default().to_owned() })
        };
        Ok(Self {
            key: key_in(&folder.join(KEY))?,
            name: text_in(&folder.join(NAME))?.trim().to_owned(),
            known: text_in(&folder.join(SERVERS))?.lines().filter_map(known).collect(),
            folder: folder.to_owned(),
            search: None,
            wish: None,
            at: None,
            trouble: Words::default(),
            own: None,
        })
    }

    /// Looks for servers from now on, or not any more.
    pub(crate) fn look(&mut self, looks: bool) {
        self.search = None;
        if looks {
            let known = self.known.iter().filter_map(|known| known.address.parse().ok()).collect();
            match Search::new(known) {
                Ok(search) => self.search = Some(search),
                Err(error) => {
                    self.trouble =
                        say!("servers cannot be looked for: {error}", "没法查找服务器：{error}");
                }
            }
        }
    }

    /// The player wants to go to a server, by its address or its name on the internet.
    pub fn go(&mut self, address: &str, password: &str) {
        let (to, from) = channel();
        let whole = with_port(address);
        // The system may take seconds to look up a name.
        thread::spawn(move || {
            let found = whole.to_socket_addrs().and_then(|mut all| {
                all.next().ok_or_else(|| io::Error::other("it has no address"))
            });
            _ = to.send(found);
        });
        let (address, password) = (address.trim().to_owned(), password.to_owned());
        self.trouble = Words::default();
        self.wish = Some((Wish { address, password }, from));
    }

    pub(crate) fn is_going(&self) -> bool {
        self.wish.is_some()
    }

    fn keep(&self) -> io::Result<()> {
        let line = |own: &Known| format!("{} {} {}\n", own.address, own.identity, own.name);
        fs::write(self.folder.join(SERVERS), self.known.iter().map(line).collect::<String>())?;
        fs::write(self.folder.join(NAME), format!("{}\n", self.name))
    }

    /// Takes the next steps on the way.
    pub(crate) fn step(&mut self, now: Instant, module: &mut Module) {
        self.search.iter_mut().for_each(|search| search.step(now));
        if self.search.is_some() && self.own.is_none() {
            self.own = edition(&module.machine).ok();
        }
        if let Some((wish, coming)) = self.wish.take() {
            match coming.try_recv() {
                Err(TryRecvError::Empty) => self.wish = Some((wish, coming)),
                Ok(Ok(address)) => self.set_out(module, address, wish),
                Ok(Err(error)) => {
                    let to = wish.address;
                    self.trouble = say!("{to} is not known: {error}", "找不到 {to}：{error}");
                }
                Err(TryRecvError::Disconnected) => {}
            }
        }
        let Some(Others::Guest(away)) = &module.others else { return };
        if let Some(why) = away.over() {
            self.trouble = why.clone();
            self.at = None;
            module.leave();
            return;
        }
        // Once he is in, the server is remembered with its key.
        let is_in = matches!(away.client.going, Going::Waits | Going::Plays);
        if let (true, Some(address), Some(identity)) = (is_in, &self.at, away.client.server()) {
            let name = module.machine.online.hosting.name.clone();
            let own = Known { address: address.clone(), identity, name };
            if self.known.first() != Some(&own) {
                self.known.retain(|known| known.address != own.address);
                self.known.insert(0, own);
                self.known.truncate(MOST_KNOWN);
                if let Err(error) = self.keep() {
                    let folder = self.folder.display();
                    self.trouble =
                        say!("{folder} cannot be written: {error}", "{folder} 写不进去：{error}");
                }
            }
        }
    }

    fn set_out(&mut self, module: &mut Module, address: SocketAddr, wish: Wish) {
        let trusts = self.known.iter().find(|known| known.address == wish.address);
        let who = Visitor {
            about: About { name: self.name.clone(), ..About::default() },
            password: wish.password,
            // It is read when he sets out.
            edition: Default::default(),
            trusts: trusts.map(|known| known.identity),
        };
        match module.go_to(address, &self.key, who) {
            Ok(()) => self.at = Some(wish.address),
            Err(why) => self.trouble = why,
        }
    }

    /// What the screen `multiplayer` is given: `name`, `trouble`, `going`, which is 1 while he is on his way, and the
    /// lines of `servers`. Those that have answered come first, and then those that he knows and that are silent.
    pub(crate) fn data(&self, module: &Module) -> Data {
        let text = |text: &str| Datum::Text(text.to_owned());
        let number = |number: f64| Datum::Number(number);
        let found = self.search.iter().flat_map(Search::found);
        let has = |address: &str| {
            let address = address.parse().ok();
            self.search.iter().flat_map(Search::found).any(|own| Some(own.address) == address)
        };
        let line = |own: &Found| {
            let sign = &own.sign;
            Data::from([
                ("address".to_owned(), Datum::Text(own.address.to_string())),
                ("title".to_owned(), text(&sign.name)),
                ("module".to_owned(), text(&sign.module)),
                ("mission".to_owned(), text(&sign.mission)),
                ("scene".to_owned(), text(&sign.scene)),
                ("players".to_owned(), number(sign.players.into())),
                ("most".to_owned(), number(sign.most.into())),
                ("delay".to_owned(), number(own.delay.as_millis() as f64)),
                ("locked".to_owned(), number(u8::from(sign.has_password).into())),
                ("answers".to_owned(), number(1.0)),
                (
                    "fits".to_owned(),
                    number(
                        u8::from(self.own.as_ref().is_some_and(|own| own.sum() == sign.sum)).into(),
                    ),
                ),
            ])
        };
        let silent = self.known.iter().filter(|known| !has(&known.address)).map(|known| {
            Data::from([
                ("address".to_owned(), text(&known.address)),
                ("title".to_owned(), text(&known.name)),
                ("answers".to_owned(), number(0.0)),
            ])
        });
        let lines = found.map(line).chain(silent).collect();
        let is_going = self.is_going() || module.others.is_some();
        Data::from([
            ("name".to_owned(), text(&self.name)),
            ("trouble".to_owned(), Datum::Text(self.trouble.to_string())),
            ("going".to_owned(), number(u8::from(is_going).into())),
            ("servers".to_owned(), Datum::Lines(lines)),
        ])
    }
}

impl std::fmt::Debug for Online {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Online({})", self.folder.display())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_gets_the_usual_port_if_it_has_none() {
        for (written, whole) in [
            ("yard.example", format!("yard.example:{PORT}")),
            (" 10.0.0.7:7000 ", "10.0.0.7:7000".into()),
            ("::1", format!("[::1]:{PORT}")),
            ("[::1]", format!("[::1]:{PORT}")),
            ("[::1]:7000", "[::1]:7000".into()),
        ] {
            assert_eq!(with_port(written), whole);
        }
    }

    #[test]
    fn servers_and_the_name_are_remembered_with_a_key_that_stays() {
        let folder =
            std::env::temp_dir().join(format!("openwarband-online-{}", std::process::id()));
        _ = fs::remove_dir_all(&folder);
        let mut own = Online::open(&folder).unwrap();
        let identity = Key::new().unwrap().identity();
        own.name = "Ada".into();
        own.known.push(Known { address: "yard.example".into(), identity, name: "The Yard".into() });
        own.keep().unwrap();
        let again = Online::open(&folder).unwrap();
        assert_eq!((again.name.as_str(), &again.known), ("Ada", &own.known));
        assert_eq!(again.key.identity(), own.key.identity());
        _ = fs::remove_dir_all(&folder);
    }
}
