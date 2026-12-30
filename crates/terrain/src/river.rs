//! A river from one side of the ground to another.

use crate::{AROUND, Dice, Terrain};

/// Steps that a river may take.
const LONGEST: i32 = 100_000;
/// How near the edge of the ground a river turns away from it, in corners, and where it ends.
const NEAR: i32 = 20;
const END: i32 = 3;

fn unit([x, y]: [f32; 2]) -> [f32; 2] {
    let length = (x * x + y * y).sqrt();
    if length <= 0.0 { [0.0, 1.0] } else { [x / length, y / length] }
}

fn dot(a: [f32; 2], b: [f32; 2]) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

/// Lets a river flow, if the code has one. It is tried four times.
pub fn river(ground: &mut Terrain, dice: &mut Dice) {
    *dice = Dice::new(ground.code.river_seed());
    let last = [ground.columns as i32 - 1, ground.rows as i32 - 1];
    let mut placed = false;
    for _ in 0..if ground.code.river() != 0 { 4 } else { 0 } {
        let start = beginning(dice, last);
        if let Some(end) = ending(dice, last, start) {
            // One that only runs over high ground is no river.
            placed = flow(ground, dice, last, start, end) < 3.5;
            if placed {
                break;
            }
            for corner in &mut ground.corners {
                (corner.river, corner.bank) = (false, false);
            }
        }
    }
    let deep = ground.code.deep_water() != 0;
    let wider = match dice.number() % 3 {
        _ if deep || ground.cell > 3.1 => 0,
        wider if ground.cell >= 2.1 => wider.min(1),
        wider => wider,
    };
    if placed {
        widen(ground, &[2, 4, 5, 6], |corner| corner.river, true);
        for _ in 0..wider {
            widen(ground, &[0, 1, 2, 3, 4, 5, 6, 7], |corner| corner.river, true);
        }
        widen(ground, &[0, 1, 2, 3, 4, 5, 6, 7], |corner| corner.river, false);
        widen(ground, &[0, 1, 2, 3, 4, 5, 6, 7], |corner| corner.bank, false);
        let depth = if deep { -2.3 } else { -1.3 };
        for corner in ground.corners.iter_mut().filter(|corner| corner.river) {
            corner.height = depth;
        }
        banks(ground);
    }
}

/// A place near the edge. The original draws twenty of them, and takes the first one.
fn beginning(dice: &mut Dice, last: [i32; 2]) -> [i32; 2] {
    let places = [(); 20].map(|()| {
        // Near the lower or upper edge, or near the left or right one.
        if dice.share() >= 0.5 {
            let x = dice.below(last[0] - 3) + 3;
            let y = dice.number() % 4 + 3;
            [x, if dice.share() < 0.5 { last[1] - y } else { y }]
        } else {
            let x = dice.number() % 4 + 3;
            let x = if dice.share() < 0.5 { last[0] - x } else { x };
            [x, dice.below(last[1] - 3) + 3]
        }
    });
    places[0]
}

/// A place on the edge, far enough from the start.
fn ending(dice: &mut Dice, last: [i32; 2], start: [i32; 2]) -> Option<[i32; 2]> {
    (0..50).find_map(|_| {
        let end = if dice.share() >= 0.5 {
            let y = if dice.share() < 0.5 { last[1] + 1 } else { 0 };
            [dice.below(last[0] + 1), y]
        } else {
            let x = if dice.share() < 0.5 { last[0] + 1 } else { 0 };
            [x, dice.below(last[1] + 1)]
        };
        let away = (end[0] - start[0]).abs() + (end[1] - start[1]).abs();
        ((last[0] + last[1]) as f32 * 0.7 < away as f32).then_some(end)
    })
}

/// Lets a river flow, corner by corner: rather downwards, rather straight on and rather to its end. Gives
/// the height of the lowest corner on its way.
fn flow(
    ground: &mut Terrain,
    dice: &mut Dice,
    last: [i32; 2],
    start: [i32; 2],
    end: [i32; 2],
) -> f32 {
    let ways = AROUND.map(|way| unit(way.map(|n| n as f32)));
    let towards = |from: [i32; 2]| unit([0, 1].map(|n| (end[n] - from[n]) as f32));
    let climbs = 0.25 - ground.code.hill_height() as f32 * 0.0022;
    let mut lowest = 10_000.0f32;
    let mut direction = towards(start);
    let mut here = start;
    let corner = ground.corner_mut(here[0] as usize, here[1] as usize);
    (corner.river, corner.flows) = (true, direction);
    for step in 0..LONGEST {
        let height = ground.corner(here[0] as usize, here[1] as usize).height;
        let to_end = towards(here);
        let mut meets_itself = false;
        let likely = [0, 1, 2, 3, 4, 5, 6, 7].map(|n| {
            let way = ways[n];
            let next = [here[0] + AROUND[n][0], here[1] + AROUND[n][1]];
            let outside = (0..2).any(|n| next[n] < 0 || next[n] > last[n]);
            if outside {
                return (dot(way, direction) + 1.0) / 2.0;
            }
            let there = ground.corner(next[0] as usize, next[1] as usize);
            if there.river {
                meets_itself |= there.course < step - 30;
                return -1.0;
            }
            let near = |n: usize| (NEAR - next[n]).max(0) + (next[n] + NEAR - last[n]).max(0);
            let near = near(0) + near(1);
            let nearer = (0..2).any(|n| {
                next[n] <= NEAR && way[n] <= 0.0 || next[n] >= last[n] - NEAR && way[n] >= 0.0
            });
            let edge = if near > 0 && nearer { near.min(24) as f32 * -0.04 } else { 0.0 };
            let falls = (height - there.height) * 0.9 * 3.0;
            let falls = if falls < 0.0 { falls * climbs } else { falls };
            falls
                + (dot(direction, way) + 0.7) * 0.5 * 1.5
                + (dot(to_end, way) + 0.7) * 0.5 * 0.65
                + edge
        });
        let likely = likely.map(|n| if n > 0.0 { n * n * n } else { n });
        let positive = |n: &&f32| **n > 0.0;
        let chosen = likely.iter().filter(positive).fold(0.0, |sum, n| sum + n) * dice.share();
        let mut sum = 0.0;
        let mut way = None;
        for (n, likely) in likely.iter().enumerate().filter(|(_, likely)| **likely > 0.0) {
            if sum <= chosen && likely + sum > chosen {
                way = Some(n);
            }
            sum += likely;
        }
        let Some(way) = way else { break };
        let next = [here[0] + AROUND[way][0], here[1] + AROUND[way][1]];
        if (0..2).any(|n| next[n] < END || next[n] > last[n] - END) {
            break;
        }
        here = next;
        direction = unit([0, 1].map(|n| direction[n] * 0.9 + ways[way][n] * 0.1));
        let corner = ground.corner_mut(here[0] as usize, here[1] as usize);
        (corner.river, corner.course, corner.flows) = (true, step + 1, direction);
        lowest = lowest.min(corner.height);
        if meets_itself {
            break;
        }
    }
    lowest
}

/// Adds the corners next to those that are `from`, on some of the eight sides, to the bank, and also to the
/// river if it is to get `wider`. They flow as their neighbours do.
fn widen(ground: &mut Terrain, sides: &[usize], from: fn(&crate::Corner) -> bool, wider: bool) {
    let mut added = vec![];
    for (x, y) in ground.grid() {
        let (mut sum, mut count) = ([0.0; 2], 0.0);
        for (_, x, y) in ground.around(x, y).filter(|(n, ..)| sides.contains(n)) {
            let next = ground.corner(x, y);
            if from(next) {
                sum = [sum[0] + next.flows[0], sum[1] + next.flows[1]];
                count += 1.0;
            }
        }
        if count > 0.0 {
            ground.corner_mut(x, y).flows = unit(sum.map(|along| along / count));
            added.push((x, y));
        }
    }
    for (x, y) in added {
        let corner = ground.corner_mut(x, y);
        corner.bank = true;
        corner.river |= wider;
    }
}

/// Lowers what lies next to the river towards it.
fn banks(ground: &mut Terrain) {
    for (x, y) in ground.grid() {
        // Beside it, and not only at a corner.
        let mut beside = None;
        let mut height = 0.0;
        for (n, x, y) in ground.around(x, y) {
            let next = ground.corner(x, y);
            if next.river {
                beside = Some(beside == Some(true) || n % 2 == 0);
                height = next.height;
            }
        }
        if let Some(beside) = beside {
            let corner = ground.corner_mut(x, y);
            let way = if beside { 0.5 } else { 0.5 * 0.7 };
            corner.height += (height - corner.height) * way;
        }
    }
}
