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

/// What lies between the machines.
pub struct Net {
    pub now: Instant,
    pub way: Way,
    /// Nothing gets through.
    pub cut: bool,
    addresses: Vec<SocketAddr>,
    /// When they arrive, from where, to whom.
    flying: Vec<(Instant, u64, SocketAddr, SocketAddr, Vec<u8>)>,
    seed: u64,
    count: u64,
    /// Bytes that have been sent from each.
    pub sent: Vec<usize>,
}

impl Net {
    pub fn new(way: Way) -> Self {
        Self {
            now: Instant::now(),
            way,
            cut: false,
            addresses: vec![],
            flying: vec![],
            seed: 0x9e37_79b9_7f4a_7c15,
            count: 0,
            sent: vec![],
        }
    }

    /// Another place at this address, with a port of its own.
    pub fn place(&mut self, host: u8) -> usize {
        let port = 1000 + self.addresses.len() as u16;
        self.addresses.push(([10, 0, 0, host], port).into());
        self.sent.push(0);
        self.addresses.len() - 1
    }

    pub fn address(&self, at: usize) -> SocketAddr {
        self.addresses[at]
    }

    fn chance(&mut self) -> f64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Brings what has arrived for somebody by now.
    pub fn bring(&mut self, at: usize, link: &mut Link) {
        let (now, address) = (self.now, self.addresses[at]);
        let due = |own: &mut (Instant, u64, SocketAddr, SocketAddr, Vec<u8>)| {
            own.0 <= now && own.3 == address
        };
        let mut due: Vec<_> = self.flying.extract_if(.., due).collect();
        due.sort_by_key(|own| (own.0, own.1));
        due.into_iter().for_each(|(_, _, from, _, bytes)| link.receive(now, from, &bytes));
    }

    /// Takes with it what somebody sends.
    pub fn take(&mut self, at: usize, link: &mut Link) {
        let packets: Vec<_> = link.packets().collect();
        for (to, bytes) in packets {
            self.sent[at] += bytes.len();
            let copies = if self.chance() < self.way.doubled { 2 } else { 1 };
            for _ in 0..copies {
                if self.cut || self.chance() < self.way.lost {
                    continue;
                }
                let later = self.way.delay + self.way.spread.mul_f64(self.chance());
                self.count += 1;
                let (arrives, from) = (self.now + later, self.addresses[at]);
                self.flying.push((arrives, self.count, from, to, bytes.clone()));
            }
        }
    }
}

/// Links that are joined by it, and nothing around them.
pub struct Web {
    pub net: Net,
    pub links: Vec<Link>,
    pub happened: Vec<Vec<Happening>>,
}

impl Web {
    pub fn new(way: Way) -> Self {
        Self { net: Net::new(way), links: vec![], happened: vec![] }
    }

    pub fn add(&mut self, link: Link) -> usize {
        self.add_at(link, self.links.len() as u8 + 1)
    }

    /// Somebody at this address.
    pub fn add_at(&mut self, link: Link, host: u8) -> usize {
        self.links.push(link);
        self.happened.push(vec![]);
        self.net.place(host)
    }

    pub fn connect(&mut self, from: usize, to: usize) -> PeerId {
        self.links[from].connect(self.net.now, self.net.address(to)).unwrap()
    }

    pub fn send(&mut self, from: usize, to: PeerId, channel: Channel, bytes: &[u8]) -> bool {
        self.links[from].send(self.net.now, to, channel, bytes)
    }

    pub fn toss(&mut self, from: usize, to: PeerId, bytes: Vec<u8>) -> bool {
        self.links[from].toss(to, bytes)
    }

    pub fn close(&mut self, from: usize, peer: PeerId, why: Words) {
        self.links[from].close(self.net.now, peer, why);
    }

    /// Lets time pass, two milliseconds at a time.
    pub fn run(&mut self, time: Duration) {
        let end = self.net.now + time;
        while self.net.now < end {
            self.net.now += Duration::from_millis(2);
            for at in 0..self.links.len() {
                self.net.bring(at, &mut self.links[at]);
                self.links[at].step(self.net.now);
                self.net.take(at, &mut self.links[at]);
                self.happened[at].extend(self.links[at].take());
            }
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
