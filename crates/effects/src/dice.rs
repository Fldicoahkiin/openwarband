//! Numbers that look like chance and come out the same every time.

use glam::Vec3;

/// SplitMix64 by Steele, Lea and Flood, 2014. Every start gives a row of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dice(u64);

impl Dice {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// Dice for a part of something, which do not depend on how often others are thrown.
    pub fn part(self, number: u64) -> Self {
        let mut own = Self(self.0 ^ number.wrapping_mul(0xd6e8_feb8_6659_fd93));
        Self(own.throw())
    }

    pub fn throw(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ z >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ z >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ z >> 31
    }

    /// From 0 to 1, without 1.
    pub fn share(&mut self) -> f32 {
        // As many bits as a float holds.
        (self.throw() >> 40) as f32 / (1u32 << 24) as f32
    }

    pub fn between(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.share()
    }

    /// A direction, all of them alike.
    pub fn direction(&mut self) -> Vec3 {
        let (rise, turn) = (self.between(-1.0, 1.0), self.between(0.0, std::f32::consts::TAU));
        let level = (1.0 - rise * rise).max(0.0).sqrt();
        Vec3::new(libm::cosf(turn) * level, libm::sinf(turn) * level, rise)
    }
}
