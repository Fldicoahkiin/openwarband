//! Bytes that textures of packs take, wherever they are at the moment.

use openwarband_remaster::picture::{self, About, Reads};
use openwarband_render::Image;
use openwarband_table::Words;
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

/// One count for everything of a scene: what is being read, what waits in memory, and what is on the graphics card.
#[derive(Clone, Debug, Default)]
pub struct Account(Arc<AtomicU64>);

/// A part of the account. It goes along with a texture, and is given back when that is dropped.
#[derive(Debug)]
pub struct Claim {
    account: Account,
    bytes: AtomicU64,
}

/// A picture of a pack in memory, and the room that it takes there or on the graphics card.
#[derive(Debug)]
pub struct Held {
    pub image: Image,
    pub claim: Arc<Claim>,
    /// The longest side that its file has.
    pub whole: u32,
}

impl Held {
    /// Reads a picture whose room is taken already.
    pub fn read(path: &Path, reads: Reads, about: About, own: (u32, Claim)) -> Result<Self, Words> {
        let (side, claim) = own;
        let image = picture::read(path, reads, side)?;
        claim.settle(image.bytes());
        Ok(Self { image, claim: Arc::new(claim), whole: about.longest() })
    }
}

impl Account {
    pub fn taken(&self) -> u64 {
        self.0.load(Ordering::Acquire)
    }

    /// Takes room for textures before any of them is read, and says how long the longest side of each may be. Those
    /// who ask at the same time get different parts of what is left.
    pub fn claim(&self, textures: &[About], side: u32, room: u64) -> Vec<(u32, Claim)> {
        loop {
            let taken = self.taken();
            let sides = picture::fit(textures, side, room.saturating_sub(taken));
            let bytes: Vec<u64> =
                textures.iter().zip(&sides).map(|(own, side)| own.bytes(*side)).collect();
            let more = taken + bytes.iter().sum::<u64>();
            if self.0.compare_exchange(taken, more, Ordering::AcqRel, Ordering::Acquire).is_ok() {
                let claim = |bytes| Claim { account: self.clone(), bytes: AtomicU64::new(bytes) };
                return sides.into_iter().zip(bytes.into_iter().map(claim)).collect();
            }
        }
    }
}

impl Claim {
    pub fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::Acquire)
    }

    /// Gives back what is more than this.
    pub fn settle(&self, bytes: u64) {
        let before = self.bytes.fetch_min(bytes, Ordering::AcqRel);
        self.account.0.fetch_sub(before.saturating_sub(bytes), Ordering::AcqRel);
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        self.account.0.fetch_sub(self.bytes(), Ordering::AcqRel);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1 << 20;

    fn picture() -> About {
        About { size: [2048, 2048], packed: true, levels: 12 }
    }

    #[test]
    fn whoever_asks_later_gets_what_is_left_until_something_is_given_back() {
        let account = Account::default();
        let first = account.claim(&[picture()], 4096, 6 * MB);
        assert_eq!(first[0].0, 2048);
        let second = account.claim(&[picture()], 4096, 6 * MB);
        assert_eq!(second[0].0, 512);
        second[0].1.settle(100);
        drop(first);
        assert_eq!(account.taken(), 100);
        assert_eq!(account.claim(&[picture()], 4096, 6 * MB)[0].0, 2048);
    }

    #[test]
    fn many_who_ask_at_once_never_take_more_than_there_is() {
        let account = Account::default();
        let most = AtomicU64::new(0);
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    for _ in 0..200 {
                        let own = account.claim(&[picture(), picture()], 4096, 40 * MB);
                        most.fetch_max(account.taken(), Ordering::AcqRel);
                        drop(own);
                    }
                });
            }
        });
        // A single block stays of each, even where there is no room at all.
        assert!(most.load(Ordering::Acquire) <= 40 * MB + 16 * 100);
        assert_eq!(account.taken(), 0);
    }
}
