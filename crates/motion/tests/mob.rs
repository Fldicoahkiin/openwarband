//! Many against one, beside what was measured in the original: `docs/measurements.md` says how. There,
//! each arrangement was measured once, so the numbers here are given room.

mod support;

#[allow(dead_code)]
#[path = "../examples/mob.rs"]
mod mob;

use mob::Moment;
use std::f32::consts::TAU;
use support::man;

struct Mob {
    /// How many are within 1.5 m of him, and how far the nearest other one is for whoever is within
    /// 3 m: both in the middle.
    near: f32,
    apart: f32,
    /// The share of those within 3 m that have somebody closer than 0.6 m.
    close: f32,
    /// How many strike at the same time.
    strike: f32,
    /// The widest angle around him in which there is nobody within 3 m, in degrees.
    open: f32,
    /// How far he is pushed, who stands there.
    pushed: f32,
}

fn middle(mut all: Vec<f32>) -> f32 {
    all.sort_by(f32::total_cmp);
    all[all.len() / 2]
}

/// From four seconds after the first one has come until the end.
fn mob(around: bool, count: usize) -> Mob {
    let (figure, graph) = man();
    let moments = mob::fight(&figure, &graph, around, count, 34);
    let far = |moment: &Moment, n: usize| moment.men[n].at.distance(moment.middle);
    let first = moments.iter().position(|m| (0..count).any(|n| far(m, n) < 2.0)).unwrap();
    let later = &moments[first + 80..];
    let within = |m: &Moment, most: f32| (0..count).filter(|n| far(m, *n) < most).count() as f32;
    let mut apart = vec![];
    let mut open = vec![];
    for moment in later {
        let near = |n: &usize| far(moment, *n) < 3.0;
        for n in (0..count).filter(near) {
            let others = (0..count).filter(|other| *other != n);
            let to = |other: usize| moment.men[other].at.distance(moment.men[n].at);
            apart.push(others.map(to).fold(f32::MAX, f32::min));
        }
        let angle = |n: usize| {
            let way = moment.men[n].at - moment.middle;
            way.y.atan2(way.x).rem_euclid(TAU)
        };
        let mut angles: Vec<f32> = (0..count).filter(near).map(angle).collect();
        angles.sort_by(f32::total_cmp);
        let next = angles.iter().skip(1).copied().chain([angles[0] + TAU]);
        open.push(angles.iter().zip(next).map(|(a, b)| b - a).fold(0.0, f32::max).to_degrees());
    }
    let strike = |m: &Moment| m.men.iter().filter(|man| man.strikes).count() as f32;
    let pushed = later.iter().map(|m| m.middle.length()).fold(0.0, f32::max);
    Mob {
        near: middle(later.iter().map(|m| within(m, 1.5)).collect()),
        close: apart.iter().filter(|far| **far < 0.6).count() as f32 / apart.len() as f32,
        apart: middle(apart),
        strike: middle(later.iter().map(strike).collect()),
        open: middle(open),
        pushed,
    }
}

impl Mob {
    fn tell(self, what: &str) -> Self {
        println!(
            "{what}: {} within 1.5 m, {:.2} m apart and {:.1} % closer than 0.6 m, {} strike, {:.0} degrees open, pushed {:.1} m",
            self.near,
            self.apart,
            self.close * 100.0,
            self.strike,
            self.open,
            self.pushed
        );
        self
    }
}

#[test]
fn fifteen_who_come_from_the_front_press_in_from_there() {
    // The original: 5, 0.74 m, 1 to 3 %, 4, 198 degrees, 4 m.
    let mob = mob(false, 15).tell("15 from the front");
    assert!((3.0..=9.0).contains(&mob.near) && (0.65..0.85).contains(&mob.apart));
    assert!(mob.close < 0.05 && (2.0..=7.0).contains(&mob.strike));
    assert!(mob.open > 150.0 && (2.0..12.0).contains(&mob.pushed));
}

#[test]
fn thirty_who_come_from_the_front_are_no_ring_either() {
    // The original: 3, 0.73 m, 1 to 3 %, 7, 276 degrees, 7 m.
    let mob = mob(false, 30).tell("30 from the front");
    assert!((2.0..=10.0).contains(&mob.near) && (0.65..0.85).contains(&mob.apart));
    assert!(mob.close < 0.05 && (2.0..=10.0).contains(&mob.strike) && mob.open > 150.0);
}

#[test]
fn fifteen_who_come_from_all_sides_stand_as_close() {
    // The original: 7, 0.74 m, 1 to 3 %, 5, 100 degrees, 4 m.
    let mob = mob(true, 15).tell("15 from all sides");
    assert!((5.0..=14.0).contains(&mob.near) && (0.65..0.85).contains(&mob.apart));
    assert!(mob.close < 0.05 && (3.0..=9.0).contains(&mob.strike));
}
