//! The pictures that particles have if no file gives them one.

use crate::Dice;

/// Four channels of eight bits, from the top left on. The first three are sRGB.
pub struct Picture {
    pub size: [u32; 2],
    pub pixels: Vec<u8>,
}

/// Points of a tile, along each edge.
const EDGE: usize = 128;

/// Smooth heights between random ones on a grid that has `cells` along each edge.
struct Bumps {
    cells: usize,
    heights: Vec<f32>,
}

impl Bumps {
    fn new(cells: usize, dice: &mut Dice) -> Self {
        Self { cells, heights: (0..(cells + 1) * (cells + 1)).map(|_| dice.share()).collect() }
    }

    /// `x` and `y` are from 0 to 1.
    fn at(&self, x: f32, y: f32) -> f32 {
        let split = |v: f32| {
            let v = v * self.cells as f32;
            let whole = (v as usize).min(self.cells - 1);
            let part = v - whole as f32;
            (whole, part * part * (3.0 - 2.0 * part))
        };
        let ((column, right), (row, down)) = (split(x), split(y));
        let height = |c: usize, r: usize| self.heights[(row + r) * (self.cells + 1) + column + c];
        let line = |r| height(0, r) + (height(1, r) - height(0, r)) * right;
        line(0) + (line(1) - line(0)) * down
    }
}

/// Four ragged tufts in the upper half, and a round light below them on the left. White, with all of
/// it in alpha.
pub fn puffs() -> Picture {
    let size = [EDGE * 2, EDGE * 4];
    let mut pixels = vec![255; size[0] * size[1] * 4];
    let mut set = |tile: [usize; 2], x: usize, y: usize, alpha: f32| {
        let (x, y) = (tile[0] * EDGE + x, tile[1] * EDGE + y);
        pixels[(y * size[0] + x) * 4 + 3] = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    };
    let middle = |n: usize| (n as f32 + 0.5) / EDGE as f32;
    for y in 0..2 * EDGE {
        for x in 0..2 * EDGE {
            set([0, 2], x, y, 0.0);
        }
    }
    for kind in 0..4 {
        let mut dice = Dice::new(0x5e1f).part(kind as u64);
        let layers = [3, 6, 12, 24].map(|cells| Bumps::new(cells, &mut dice));
        for y in 0..EDGE {
            for x in 0..EDGE {
                let (u, v) = (middle(x), middle(y));
                let noise: f32 =
                    layers.iter().zip([0.5, 0.27, 0.15, 0.08]).map(|(l, w)| l.at(u, v) * w).sum();
                let out = ((u - 0.5) * (u - 0.5) + (v - 0.5) * (v - 0.5)).sqrt() * 2.0;
                // The noise eats into the rim, and leaves hollows further in.
                let body = 1.0 - out * out + (noise - 0.5) * (1.1 + 1.9 * out);
                let alpha = (body * 1.35 - 0.12).clamp(0.0, 1.0);
                // Thicker and thinner places within.
                let thick = 0.45 + 0.55 * (noise * 2.4 - 0.7).clamp(0.0, 1.0);
                // Nothing may reach the edge of the tile.
                let rim = ((1.0 - out) * 6.0).clamp(0.0, 1.0);
                set([kind % 2, kind / 2], x, y, alpha * alpha * (3.0 - 2.0 * alpha) * rim * thick);
            }
        }
    }
    for y in 0..EDGE {
        for x in 0..EDGE {
            let (u, v) = (middle(x) * 2.0 - 1.0, middle(y) * 2.0 - 1.0);
            let left = (1.0 - (u * u + v * v)).max(0.0);
            set([0, 2], x, y, left * left * left);
        }
    }
    Picture { size: size.map(|edge| edge as u32), pixels }
}
