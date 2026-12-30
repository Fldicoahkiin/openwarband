//! The random numbers of the original.

/// `rand` of the Microsoft C library, which the original draws from. The same seed gives the same numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dice(u32);

impl Dice {
    pub fn new(seed: u32) -> Self {
        Self(seed)
    }

    /// From 0 to 32767.
    pub fn number(&mut self) -> i32 {
        self.0 = self.0.wrapping_mul(214_013).wrapping_add(2_531_011);
        (self.0 >> 16 & 0x7fff) as i32
    }

    /// From 0 to one less than `count`. Without a choice, nothing is drawn.
    pub fn below(&mut self, count: i32) -> i32 {
        if count > 1 { self.number() % count } else { 0 }
    }

    /// From 0 to just below 1, in 15,817 steps.
    pub fn share(&mut self) -> f32 {
        (self.number() % 15_817) as f32 / 15_817.0
    }

    pub fn between(&mut self, low: f32, high: f32) -> f32 {
        self.share() * (high - low) + low
    }
}
