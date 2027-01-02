//! How people walk, by the rules of the original: see `docs/measurements.md`.

mod support;

use glam::{Vec3, Vec3Swizzles};
use openwarband_motion::{PARAMETERS, Person, PersonId, STEP, World};
use openwarband_table::{By, Parameters};
use std::f32::consts::PI;
use support::man;

/// Metres a second that he shall go at most, and where the obstacle of a lane begins.
const FAST: f32 = 3.5;
const EDGE: f32 = 9.0;

/// Somebody at (0, 0) who looks along Y, on a wide floor with something in his way.
struct Lane {
    world: World,
    id: PersonId,
}

impl Lane {
    fn new(solids: &[[Vec3; 2]]) -> Self {
        let mut world = World::new();
        let floor = [Vec3::new(-60.0, -60.0, -1.0), Vec3::new(60.0, 60.0, 0.0)];
        let corners: Vec<Vec3> = solids.iter().chain([&floor]).flat_map(|b| boxed(*b)).collect();
        world.add_solid(&corners).unwrap();
        let (figure, graph) = man();
        let id = world.add(Person::new(figure, graph, Vec3::ZERO, 0.0));
        Self { world, id }
    }

    fn man(&mut self) -> &mut Person {
        self.world.person_mut(self.id).unwrap()
    }

    fn at(&self) -> Vec3 {
        self.world.person(self.id).unwrap().root.at
    }

    /// Goes ahead for so long. The answer is where he is after each step.
    fn go(&mut self, speed: f32, seconds: f32) -> Vec<Vec3> {
        self.man().set("speed", speed);
        let steps = (seconds / STEP).round() as usize;
        (0..steps)
            .map(|_| {
                self.world.step();
                self.at()
            })
            .collect()
    }
}

/// The triangles of a box, from its low to its high corner.
fn boxed([low, high]: [Vec3; 2]) -> Vec<Vec3> {
    let mut out = vec![];
    for axis in 0..3 {
        let (a, b) = (Vec3::AXES[(axis + 1) % 3], Vec3::AXES[(axis + 2) % 3]);
        let (a, b) = (a * (high - low), b * (high - low));
        for p in [low, low + Vec3::AXES[axis] * (high - low)] {
            out.extend([p, p + a, p + a + b, p, p + a + b, p + b]);
        }
    }
    out
}

/// Metres a second along the ground at a time, over a tenth of a second.
fn speed(way: &[Vec3], time: f32) -> f32 {
    let n = (time / STEP) as usize;
    way[n + 3].xy().distance(way[n - 3].xy()) / (6.0 * STEP)
}

/// A wedge that rises from [`EDGE`] at this many degrees for 6 m along Y.
fn slope(degrees: f32) -> Vec<Vec3> {
    let high = 6.0 * degrees.to_radians().tan();
    let v = |x: f32, y: f32, z: f32| Vec3::new(x * 3.0, EDGE + y, z);
    let (a, b) = (v(-1.0, 0.0, 0.0), v(1.0, 0.0, 0.0));
    let (c, d) = (v(1.0, 6.0, high), v(-1.0, 6.0, high));
    let (e, f) = (v(1.0, 12.0, high), v(-1.0, 12.0, high));
    vec![a, b, c, a, c, d, d, c, e, d, e, f]
}

#[test]
fn he_starts_and_stops_as_quickly_as_in_the_original() {
    let mut lane = Lane::new(&[]);
    let mut way = lane.go(FAST, 5.0);
    // 7.33 metres a second more in each second, up to 1 / 1.2 of his speed for the first two seconds, and all of it a second later.
    let first = [0.1, 0.2, 0.3, 0.6, 1.0, 1.8].map(|time| speed(&way, time));
    println!("at first {first:.2?}, later {:.2} {:.2}", speed(&way, 2.5), speed(&way, 3.5));
    for (speed, original) in first.into_iter().zip([0.73, 1.47, 2.2, 2.92, 2.92, 2.92]) {
        assert!((speed - original).abs() < 0.2, "{speed} and not {original}");
    }
    assert!((3.1..3.35).contains(&speed(&way, 2.5)) && (speed(&way, 3.5) - FAST).abs() < 0.03);
    way.extend(lane.go(0.0, 1.0));
    let stops = [5.1, 5.2, 5.3, 5.4, 5.6].map(|time| speed(&way, time));
    println!("and stops {stops:.2?}");
    for (speed, original) in stops.into_iter().zip([2.77, 2.03, 1.3, 0.57, 0.0]) {
        assert!((speed - original).abs() < 0.35, "{speed} and not {original}");
    }
}

#[test]
fn a_wall_stops_him_at_once_and_as_far_from_his_middle() {
    let mut lane = Lane::new(&[[Vec3::new(-3.0, EDGE, 0.0), Vec3::new(3.0, EDGE + 0.5, 3.0)]]);
    let way = lane.go(FAST, 6.0);
    let near = way.iter().position(|at| EDGE - at.y < 0.41).unwrap();
    println!(
        "{:.2} m/s just before, then {:.3} m away",
        speed(&way, near as f32 * STEP - 0.05),
        EDGE - lane.at().y
    );
    assert!(speed(&way, near as f32 * STEP - 0.05) > 0.95 * FAST);
    assert!((EDGE - lane.at().y - 0.3).abs() < 0.01, "{}", lane.at());
}

#[test]
fn he_passes_what_people_of_the_original_pass() {
    let v = Vec3::new;
    // The numbers are those for somebody who is 1.8 m high.
    let size = man().0.height / 1.8;
    let past = |solids: &[[Vec3; 2]]| {
        let mut lane = Lane::new(solids);
        lane.go(FAST, 7.0);
        lane.at()
    };
    for (wide, passes) in [(0.61, true), (0.59, false)] {
        let wide = wide * size;
        let side = |x: f32| [v(x, EDGE, 0.0), v(x + 1.0, EDGE + 2.0, 3.0)];
        let at = past(&[side(wide / 2.0), side(-wide / 2.0 - 1.0)]);
        assert_eq!(at.y > EDGE + 2.5, passes, "a gap of {wide} m: {at}");
    }
    for (low, passes) in [(1.76, true), (1.74, false)] {
        let low = low * size;
        let at = past(&[[v(-3.0, EDGE, low), v(3.0, EDGE + 0.5, 3.0)]]);
        assert_eq!(at.y > EDGE + 1.0, passes, "below a beam at {low} m: {at}");
    }
    for (high, passes) in [
        (0.2, true),
        (0.4, true),
        (0.5, true),
        (0.515, true),
        (0.53, false),
        (0.6, false),
        (0.9, false),
    ] {
        let high = high * size;
        let at = past(&[[v(-3.0, EDGE, 0.0), v(3.0, EDGE + 30.0, high)]]);
        assert_eq!(at.y > EDGE + 1.0, passes, "a step of {high} m: {at}");
        if passes {
            assert!((at.z - high).abs() < 0.02, "on a step of {high} m he is at {at}");
        } else {
            // One that is only a little too high may stop him up to 13 cm later.
            let far = EDGE - at.y - 0.3 * size;
            assert!((-0.13..0.02).contains(&far), "before a step of {high} m: {at}");
        }
    }
}

#[test]
fn steps_slow_him_down_only_once_he_is_on_them() {
    let step = [Vec3::new(-3.0, EDGE, 0.0), Vec3::new(3.0, EDGE + 4.0, 0.3)];
    let mut lane = Lane::new(&[step]);
    let way = lane.go(FAST, 8.0);
    let reached = |y: f32| way.iter().position(|at| at.y > y).unwrap() as f32 * STEP;
    let [before, on, down] = [EDGE - 0.4, EDGE + 1.5, EDGE + 5.0].map(|y| speed(&way, reached(y)));
    println!("{before:.2} m/s before it, {on:.2} on it, {down:.2} down again");
    assert!(before > 0.95 * FAST && (on - 0.7 * FAST).abs() < 0.2 && down > 0.95 * FAST);
}

#[test]
fn slopes_slow_him_down_and_the_steepest_ones_stop_him() {
    // Metres a second along the slope, for somebody whose fastest is 3.5: 3.5 x (1 - 0.8 x sin) / cos.
    for (degrees, original) in [
        (30.0, Some(2.42)),
        (40.0, Some(2.22)),
        (50.0, Some(2.11)),
        (61.5, Some(2.18)),
        (68.0, None),
    ] {
        let mut lane = Lane::new(&[]);
        lane.world.add_solid(&slope(degrees)).unwrap();
        let way = lane.go(FAST, 9.0);
        let high = 6.0 * f32::to_radians(degrees).tan();
        let top = way.iter().map(|at| at.z).fold(0.0, f32::max);
        let Some(original) = original else {
            assert!(top < 1.1, "he gets up {degrees} degrees to {top} m");
            continue;
        };
        let at = |z: f32| way.iter().position(|at| at.z > z).map(|n| n as f32 * STEP);
        let (Some(from), Some(to)) = (at(0.3 * high), at(0.8 * high)) else {
            panic!("he gets only {top} m high on {degrees} degrees");
        };
        let speed = 0.5 * high / f32::to_radians(degrees).sin() / (to - from);
        println!("{degrees} degrees: {speed:.2} m/s, and {original} in the original");
        assert!((speed - original).abs() < 0.2);
    }
}

#[test]
fn he_turns_as_fast_as_in_the_original() {
    let mut lane = Lane::new(&[]);
    lane.man().facing = Some(PI * 0.9);
    let mut turned = 0;
    while (lane.world.person(lane.id).unwrap().root.yaw() - PI * 0.9).abs() > 0.01 {
        lane.world.step();
        turned += 1;
        assert!(turned < 200);
    }
    let speed = PI * 0.9 / (turned as f32 * STEP);
    println!("{speed:.2} radians a second");
    assert!((4.4..4.9).contains(&speed));
}

#[test]
fn whoever_wants_another_walk_changes_the_parameters() {
    let mut parameters = Parameters::of(&PARAMETERS);
    for name in ["walk.first", "walk.climbs"] {
        parameters.set(By::Player, name, 1.0).unwrap();
    }
    parameters.set(By::Player, "walk.brakes", true).unwrap();
    let wall = [Vec3::new(-3.0, EDGE, 0.0), Vec3::new(3.0, EDGE + 0.5, 3.0)];
    let mut lane = Lane::new(&[wall]);
    lane.world.follow(&parameters);
    let way = lane.go(FAST, 6.0);
    assert!(speed(&way, 1.0) > 0.98 * FAST);
    let near = way.iter().position(|at| EDGE - at.y < 0.47).unwrap();
    assert!(speed(&way, near as f32 * STEP) < 0.8 * FAST);
}
