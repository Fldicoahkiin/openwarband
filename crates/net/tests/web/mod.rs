//! A network that is made up: every packet takes its time, and some get lost or come twice.

#![allow(dead_code, reason = "each test uses a part of it")]

use openwarband_net::{Channel, Happening, Identity, Link, PeerId};
use openwarband_words::Words;
use std::{
    net::SocketAddr,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Default)]
pub struct Way {
    /// Each packet takes this long, and up to `spread` longer.
    pub delay: Duration,
    pub spread: Duration,
    /// Shares of all packets.
    pub lost: f64,
    pub doubled: f64,
}

pub struct Web {
    pub now: Instant,
    pub way: Way,
    /// Nothing gets through.
    pub cut: bool,
    pub links: Vec<Link>,
    pub happened: Vec<Vec<Happening>>,
    addresses: Vec<SocketAddr>,
    /// When they arrive, from where, to whom.
    flying: Vec<(Instant, u64, SocketAddr, SocketAddr, Vec<u8>)>,
    seed: u64,
    count: u64,
    /// Bytes that have been sent from each.
    pub sent: Vec<usize>,
}

impl Web {
    pub fn new(way: Way) -> Self {
        Self {
            now: Instant::now(),
            way,
            cut: false,
            links: vec![],
            happened: vec![],
            addresses: vec![],
            flying: vec![],
            seed: 0x9e37_79b9_7f4a_7c15,
            count: 0,
            sent: vec![],
        }
    }

    pub fn add(&mut self, link: Link) -> usize {
        self.add_at(link, self.links.len() as u8 + 1)
    }

    /// Somebody at this address, with a port of his own.
    pub fn add_at(&mut self, link: Link, host: u8) -> usize {
        let port = 1000 + self.links.len() as u16;
        self.addresses.push(([10, 0, 0, host], port).into());
        self.links.push(link);
        self.happened.push(vec![]);
        self.sent.push(0);
        self.links.len() - 1
    }

    pub fn address(&self, at: usize) -> SocketAddr {
        self.addresses[at]
    }

    pub fn connect(&mut self, from: usize, to: usize) -> PeerId {
        self.links[from].connect(self.now, self.addresses[to]).unwrap()
    }

    pub fn send(&mut self, from: usize, to: PeerId, channel: Channel, bytes: &[u8]) -> bool {
        self.links[from].send(self.now, to, channel, bytes)
    }

    pub fn toss(&mut self, from: usize, to: PeerId, bytes: Vec<u8>) -> bool {
        self.links[from].toss(to, bytes)
    }

    pub fn close(&mut self, from: usize, peer: PeerId, why: Words) {
        self.links[from].close(self.now, peer, why);
    }

    fn chance(&mut self) -> f64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Lets time pass, two milliseconds at a time.
    pub fn run(&mut self, time: Duration) {
        let end = self.now + time;
        while self.now < end {
            self.now += Duration::from_millis(2);
            self.step();
        }
    }

    pub fn step(&mut self) {
        let now = self.now;
        let mut due: Vec<_> = self.flying.extract_if(.., |own| own.0 <= now).collect();
        due.sort_by_key(|own| (own.0, own.1));
        for (_, _, from, to, bytes) in due {
            if let Some(at) = self.addresses.iter().position(|own| *own == to) {
                self.links[at].receive(now, from, &bytes);
            }
        }
        for at in 0..self.links.len() {
            self.links[at].step(now);
            let packets: Vec<_> = self.links[at].packets().collect();
            for (to, bytes) in packets {
                self.sent[at] += bytes.len();
                let copies = if self.chance() < self.way.doubled { 2 } else { 1 };
                for _ in 0..copies {
                    if self.cut || self.chance() < self.way.lost {
                        continue;
                    }
                    let later = self.way.delay + self.way.spread.mul_f64(self.chance());
                    self.count += 1;
                    let from = self.addresses[at];
                    self.flying.push((now + later, self.count, from, to, bytes.clone()));
                }
            }
            let new: Vec<_> = self.links[at].take().collect();
            self.happened[at].extend(new);
        }
    }

    pub fn arrived(&self, at: usize) -> Vec<PeerId> {
        let own = self.happened[at].iter().filter_map(|own| match own {
            Happening::Arrived { peer, .. } => Some(*peer),
            _ => None,
        });
        own.collect()
    }

    pub fn identities(&self, at: usize) -> Vec<Identity> {
        let own = self.happened[at].iter().filter_map(|own| match own {
            Happening::Arrived { identity, .. } => Some(*identity),
            _ => None,
        });
        own.collect()
    }

    pub fn gone(&self, at: usize) -> Vec<String> {
        let own = self.happened[at].iter().filter_map(|own| match own {
            Happening::Gone { why, .. } => Some(why.en.clone()),
            _ => None,
        });
        own.collect()
    }
}
