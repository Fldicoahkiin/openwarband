//! Valleys, the wall around a scene, and hills.

use crate::{Dice, Terrain, layered};
use std::f32::consts::{LOG2_E, PI};

/// The cosine in double precision, rounded, as the C library of the original has it.
fn cos(angle: f32) -> f32 {
    libm::cos(f64::from(angle)) as f32
}

/// To the nearest whole number, and down from a half.
fn round(value: f32) -> i32 {
    let low = libm::floorf(value);
    low as i32 + i32::from(value - low > 0.5)
}

/// Draws where noise is, and with it where hills can hardly rise.
pub fn valleys(ground: &mut Terrain, dice: &mut Dice) {
    let [width, length] = ground.size();
    ground.hill_width = (length + width) * 0.5 * dice.between(1.0, 1.5);
    ground.noise_width = (length + width) * 0.2 * dice.between(1.0, 1.5);
    ground.noise_from = [0; 3].map(|_| dice.share() * 10_000.0);
    let valley = ground.code.valley() as f32 / 100.0;
    for (x, y) in ground.grid() {
        let [a, b, c] = layered(ground.noise_width, 0.6, 1, ground.in_noise(x, y));
        let deep = ((a + b + c) * valley * 9.0).clamp(0.0, 1.0);
        ground.corner_mut(x, y).rises = (cos(deep * PI) + 1.0) * 0.45 + 0.1;
    }
}

/// Raises the 13 outer rows of corners, so that nobody sees the end of the ground.
pub fn edge(ground: &mut Terrain, dice: &mut Dice) {
    let most = dice.between(7.0, 10.0);
    let (last_x, last_y) = (ground.columns - 1, ground.rows - 1);
    let mut raise = |x, y, n: usize| {
        let high = libm::sin(f64::from((1.0 - n as f32 / 13.0) * 3.2)) as f32 * most;
        let [.., noise] = layered(40.0, 0.6, 4, ground.in_noise(x, y));
        let corner = ground.corner_mut(x, y);
        corner.height = corner.height.max((noise + noise + 0.4) * high);
    };
    for n in 0..13 {
        for y in 0..=last_y {
            raise(n, y, n);
            raise(last_x - n, y, n);
        }
    }
    for n in 0..13 {
        for x in 0..=last_x {
            raise(x, n, n);
            raise(x, last_y - n, n);
        }
    }
}

/// Many round hills: some wide ones first, then more of half the width, and so on.
pub fn hills(ground: &mut Terrain, dice: &mut Dice) {
    let gentle = 100 - ground.code.ruggedness().min(99);
    let rough = libm::pow(2.0, f64::from(gentle as f32 * 0.045)) as f32 * 4.0;
    let sizes = (ground.hill_width / rough).max(2.0);
    let halvings = (libm::log(f64::from(sizes)) as f32 * LOG2_E) as u32;
    let mut flatter = 1.0;
    for n in 0..=halvings {
        let half = (1_u64 << n) as f32;
        // The smallest ones are as many as are left over.
        let dense = if n == halvings { (sizes - half) / half } else { 1.0 };
        let width = ground.hill_width / half;
        let [across, along] = ground.size();
        let room = round(across * dense * along / (width * width * 0.25)) as f32;
        let count = (room * dice.between(0.4, 0.6) * 30.0) as i32;
        for _ in 0..count {
            let four = dice.share() + dice.share() + dice.share() + dice.share();
            let radius = (four / 4.0 * 0.5 + 0.05) * width;
            let y = (along + width * 2.0) * dice.share() - width;
            let x = (across + width * 2.0) * dice.share() - width;
            let high = dice.between(0.2, 0.3) * radius * flatter;
            hill(ground, [x, y], radius, high);
        }
        flatter -= 0.05;
    }
}

fn hill(ground: &mut Terrain, middle: [f32; 2], radius: f32, high: f32) {
    let share = ground.code.hill_height() as f32;
    let cell = ground.cell;
    let corners = [ground.columns, ground.rows];
    let [columns, rows] = [0, 1].map(|n| {
        let from = libm::ceilf((middle[n] - radius) / cell) as i32;
        let to = libm::floorf((middle[n] + radius) / cell) as i32;
        from.max(0) as usize..((to + 1).max(0) as usize).min(corners[n])
    });
    for y in rows {
        for x in columns.clone() {
            let [dx, dy] = [x as f32 * cell - middle[0], y as f32 * cell - middle[1]];
            let away = (dx * dx + dy * dy).sqrt() / radius;
            if away < 1.0 {
                let corner = ground.corner_mut(x, y);
                corner.height += (cos(away * PI) + 1.0) * 0.5 * high * corner.rises * share * 0.01;
            }
        }
    }
}

/// Lowers everything, so that the lowest corner is at 0.
pub fn lower(ground: &mut Terrain, _: &mut Dice) {
    let lowest = ground.corners.iter().fold(10_000.0, |low: f32, corner| low.min(corner.height));
    ground.corners.iter_mut().for_each(|corner| corner.height -= lowest);
}
