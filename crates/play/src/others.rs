//! Other people in the game: a server that lets them in, or the way to one.

use openwarband_mission::Ground;
use openwarband_net::{Client, Console, Going, Key, PORT, Server, Sign, Socket, Visitor, sum_of};
use openwarband_script::{Folder, Machine, Newcomer};
use openwarband_words::{Words, say};
use std::{
    fmt,
    net::{Ipv4Addr, SocketAddr},
    path::Path,
    time::Instant,
};

/// The other side of the network.
pub enum Others {
    /// They come here.
    Server(Box<House>),
    /// This is the machine of a guest.
    Guest(Box<Away>),
}

impl fmt::Debug for Others {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Self::Server(_) => "Server",
            Self::Guest(_) => "Guest",
        })
    }
}

/// A server and its door.
pub struct House {
    pub server: Server,
    pub console: Console,
    socket: Socket,
    /// The name of the module.
    module: String,
    sign: Sign,
    steps: u64,
}

/// A guest and his way to the server.
pub struct Away {
    pub client: Client,
    socket: Socket,
}

fn closed(address: SocketAddr, error: &std::io::Error) -> Words {
    say!("{address} cannot be opened: {error}", "打不开 {address}：{error}")
}

impl House {
    /// Opens the doors. `player` plays at this machine, and `keeps` is the folder with what the server remembers.
    pub(crate) fn open(
        machine: &mut Machine,
        keeps: &Path,
        address: Option<SocketAddr>,
        player: Option<Newcomer>,
    ) -> Result<Self, Words> {
        let sum = sum(machine)?;
        let address = address.unwrap_or((Ipv4Addr::UNSPECIFIED, PORT).into());
        let socket = Socket::open(address).map_err(|error| closed(address, &error))?;
        machine.host(player);
        machine.quick_start();
        Ok(Self {
            server: Server::open(Instant::now(), keeps, sum, machine)?,
            console: Console::default(),
            socket,
            module: machine.folder().map(Folder::name).unwrap_or_default(),
            sign: Sign::default(),
            steps: 0,
        })
    }

    /// Where guests come in.
    pub fn address(&self) -> std::io::Result<SocketAddr> {
        self.socket.address()
    }
}

fn sum(machine: &Machine) -> Result<openwarband_net::Sum, Words> {
    let folder = machine.folder().ok_or_else(|| say!("no module is open", "没有打开模组"))?;
    sum_of(folder)
        .map_err(|error| say!("the module cannot be read: {error}", "模组读不了：{error}"))
}

impl Away {
    pub(crate) fn go(
        machine: &Machine,
        address: SocketAddr,
        key: &Key,
        mut who: Visitor,
    ) -> Result<Self, Words> {
        who.sum = sum(machine)?;
        let socket = Socket::towards(address).map_err(|error| closed(address, &error))?;
        Ok(Self { client: Client::new(Instant::now(), key, address, who)?, socket })
    }

    /// Why it is over, once it is.
    pub fn over(&self) -> Option<&Words> {
        match &self.client.going {
            Going::Over(why) => Some(why),
            _ => None,
        }
    }
}

impl Others {
    /// The first part of a step: what has come from the others.
    pub(crate) fn before(&mut self, machine: &mut Machine) {
        let now = Instant::now();
        match self {
            Self::Server(house) => {
                if house.steps.is_multiple_of(60) {
                    house.sign = house.server.sign(&house.module, machine);
                }
                house.steps += 1;
                house.socket.read(now, house.server.link(), Some(&house.sign));
                house.server.before(now, machine);
            }
            Self::Guest(away) => {
                away.socket.read(now, away.client.link(), None);
                away.client.before(now, machine);
            }
        }
    }

    /// Lets the mission go on, once the player has said what he wants.
    pub(crate) fn step_mission(&mut self, machine: &mut Machine, ground: &dyn Ground) {
        match self {
            Self::Server(_) => _ = machine.step_mission(ground),
            Self::Guest(away) => away.client.step(machine, ground),
        }
    }

    /// The last part of a step: what the others have to know.
    pub(crate) fn after(&mut self, machine: &mut Machine) {
        let now = Instant::now();
        match self {
            Self::Server(house) => {
                house.server.after(now, machine);
                house.socket.write(house.server.link());
            }
            Self::Guest(away) => {
                away.client.after(now, machine);
                away.socket.write(away.client.link());
            }
        }
    }

    /// Leaves the server, if this is a guest.
    pub(crate) fn leave(&mut self, machine: &mut Machine) {
        if let Self::Guest(away) = self {
            away.client.leave(Instant::now(), machine);
            away.socket.write(away.client.link());
        }
    }
}
