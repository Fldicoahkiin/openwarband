//! The socket of a server or a guest, and how servers nearby are found.
//!
//! Whoever looks for servers sends a question to everybody in his network, and to those that he knows. The answer
//! is never longer than the question, so that nobody can use a server to flood somebody else.

use crate::{
    link::Link,
    wire::{Wire, parts, read, written},
};
use std::{
    io::{self, ErrorKind},
    net::{Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket},
    time::{Duration, Instant},
};

/// The port of a server, unless it is told another one.
pub const PORT: u16 = 7340;

/// How questions and answers begin. Packets of connections never do.
const ASKS: &[u8] = b"\x01OpenWarband?1";
const SAYS: &[u8] = b"\x01OpenWarband!1";

/// Bytes of a question.
const LENGTH: usize = 512;

/// The longest packet that is read, and how many in one step.
const LONGEST: usize = 2048;
const MOST_READ: usize = 4096;

/// Answers in a second.
const MOST_ANSWERS: u32 = 50;

/// What a server says about itself to those who look for one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sign {
    pub name: String,
    pub module: String,
    /// The sum of the module with its plugins.
    pub sum: [u8; 32],
    pub mission: String,
    pub scene: String,
    pub players: u32,
    pub most: u32,
    pub has_password: bool,
}

parts! {
    Sign { name, module, sum, mission, scene, players, most, has_password }
}

pub struct Socket {
    udp: UdpSocket,
    answered: (Option<Instant>, u32),
}

impl Socket {
    /// Opens it at this address. A port of 0 is any that is free.
    pub fn open(address: SocketAddr) -> io::Result<Self> {
        let udp = UdpSocket::bind(address)?;
        udp.set_nonblocking(true)?;
        Ok(Self { udp, answered: (None, 0) })
    }

    /// Opens one to go to this address.
    pub fn towards(address: SocketAddr) -> io::Result<Self> {
        Self::open(match address {
            SocketAddr::V4(_) => (Ipv4Addr::UNSPECIFIED, 0).into(),
            SocketAddr::V6(_) => (Ipv6Addr::UNSPECIFIED, 0).into(),
        })
    }

    pub fn address(&self) -> io::Result<SocketAddr> {
        self.udp.local_addr()
    }

    /// Hands everything that has come to the link, and answers those who look for a server.
    pub fn read(&mut self, now: Instant, link: &mut Link, sign: Option<&Sign>) {
        let mut buffer = [0; LONGEST];
        for _ in 0..MOST_READ {
            match self.udp.recv_from(&mut buffer) {
                Ok((length, from)) if buffer[..length].starts_with(ASKS) => {
                    if let Some(sign) = sign.filter(|_| length >= LENGTH) {
                        self.answer(now, from, sign);
                    }
                }
                Ok((length, from)) => link.receive(now, from, &buffer[..length]),
                Err(error) if error.kind() == ErrorKind::WouldBlock => return,
                // Windows says here that somebody whom something was sent to is not there.
                Err(_) => {}
            }
        }
    }

    fn answer(&mut self, now: Instant, to: SocketAddr, sign: &Sign) {
        let (since, count) = self.answered;
        let is_same = since.is_some_and(|since| now - since < Duration::from_secs(1));
        self.answered = if is_same { (since, count + 1) } else { (Some(now), 1) };
        let answer = [SAYS, &written(sign)].concat();
        if self.answered.1 <= MOST_ANSWERS && answer.len() <= LENGTH {
            _ = self.udp.send_to(&answer, to);
        }
    }

    /// Sends what the link has for others. What has no room is lost, as it may be on any way.
    pub fn write(&mut self, link: &mut Link) {
        for (to, bytes) in link.packets() {
            _ = self.udp.send_to(&bytes, to);
        }
    }
}

/// A server that has answered.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub address: SocketAddr,
    pub sign: Sign,
    /// How long the answer took.
    pub delay: Duration,
}

/// Looks for servers.
pub struct Search {
    udp: UdpSocket,
    /// Servers that are asked besides those nearby.
    pub known: Vec<SocketAddr>,
    asked: Option<Instant>,
    found: Vec<Found>,
}

/// Time between two questions.
const AGAIN: Duration = Duration::from_secs(2);

/// Servers in the list. Anybody nearby can say that he is one.
const MOST_FOUND: usize = 200;

impl Search {
    pub fn new(known: Vec<SocketAddr>) -> io::Result<Self> {
        let udp = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
        udp.set_nonblocking(true)?;
        udp.set_broadcast(true)?;
        Ok(Self { udp, known, asked: None, found: vec![] })
    }

    /// Asks again if it is time, and takes in the answers.
    pub fn step(&mut self, now: Instant) {
        if self.asked.is_none_or(|asked| now - asked >= AGAIN) {
            self.asked = Some(now);
            let mut question = ASKS.to_vec();
            question.resize(LENGTH, 0);
            let nearby = SocketAddr::from((Ipv4Addr::BROADCAST, PORT));
            for to in self.known.iter().chain([&nearby]) {
                _ = self.udp.send_to(&question, to);
            }
        }
        let mut buffer = [0; LONGEST];
        for _ in 0..MOST_READ {
            let (length, address) = match self.udp.recv_from(&mut buffer) {
                Ok(came) => came,
                Err(error) if error.kind() == ErrorKind::WouldBlock => return,
                Err(_) => continue,
            };
            let Some(sign) = buffer[..length].strip_prefix(SAYS).and_then(read::<Sign>) else {
                continue;
            };
            let delay = self.asked.map_or(Duration::ZERO, |asked| now - asked);
            let has_room = self.found.len() < MOST_FOUND;
            match self.found.iter_mut().find(|found| found.address == address) {
                Some(found) => (found.sign, found.delay) = (sign, delay.min(found.delay)),
                None if has_room => self.found.push(Found { address, sign, delay }),
                None => {}
            }
        }
    }

    pub fn found(&self) -> &[Found] {
        &self.found
    }
}
