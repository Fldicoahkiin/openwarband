//! Rules of the campaign that a game may put its own in the place of. How the original does these things is not
//! known, so what stands here is a guess.

use openwarband_mission::Law;
use std::sync::Arc;

/// Shares people of one troop out among parties: how many there are, how many parties, and how many people of
/// other troops have been shared out before. It gives a number for each party. What is left over goes to nobody.
pub type ShareLaw = dyn Fn(i64, usize, i64) -> Vec<i64> + Send + Sync;

/// The part of a party's experience that one stack gets: all of it, the people in the stack, and those in the
/// party.
pub type TeachLaw = dyn Fn(i64, i64, i64) -> i64 + Send + Sync;

/// What the faces of a stack are drawn from: the party, the place of the stack, its troop, and whether they are
/// prisoners.
pub type DnaLaw = dyn Fn(i64, i64, i64, bool) -> i64 + Send + Sync;

#[derive(Clone, Debug, PartialEq)]
pub struct CampaignLaws {
    pub share: Law<ShareLaw>,
    pub teach: Law<TeachLaw>,
    pub dna: Law<DnaLaw>,
}

impl Default for CampaignLaws {
    fn default() -> Self {
        Self {
            share: Law::new("in turn", Arc::new(share)),
            teach: Law::new("by number", Arc::new(teach)),
            dna: Law::new("by place", Arc::new(dna)),
        }
    }
}

/// The same for all, and those who are left go to the next parties in turn.
fn share(people: i64, parties: usize, before: i64) -> Vec<i64> {
    let all = (parties as i64).max(1);
    let next = |at: i64| (at - before).rem_euclid(all);
    (0..parties as i64).map(|at| people / all + i64::from(next(at) < people % all)).collect()
}

/// Everybody gets as much.
fn teach(more: i64, stack: i64, party: i64) -> i64 {
    (i128::from(more) * i128::from(stack) / i128::from(party.max(1))) as i64
}

/// Any number, and the same one whenever somebody asks.
fn dna(party: i64, at: i64, troop: i64, is_prisoner: bool) -> i64 {
    let seed = [party, at, troop, i64::from(is_prisoner)].into_iter();
    let mixed = seed.fold(0x9e37_79b9_7f4a_7c15u64, |all, part| {
        (all ^ part as u64).wrapping_mul(0x2545_f491_4f6c_dd1d).rotate_left(29)
    });
    (mixed >> 33) as i64
}
