//! The example, from step to step. The ground is worked out by hand.

use glam::{DVec3, Vec3};
use openwarband_effects::{
    Around, BatchKind, Effect, Eye, Heard, MOST_PARTICLES, Nothing, STEP, Show, Start,
};
use std::{sync::Arc, time::Instant};

const LANDING: &str = include_str!("../../../examples/plugins/landing/effects/landing.lua");

/// A flat floor.
struct Floor;

impl Around for Floor {
    fn ray(&self, from: DVec3, way: DVec3) -> Option<(f64, Vec3)> {
        let share = -from.z / way.z;
        (way.z < 0.0 && (0.0..=1.0).contains(&share)).then_some((share, Vec3::Z))
    }
}

fn effect(text: &str) -> Arc<Effect> {
    Arc::new(Effect::parse("test.lua", text).unwrap())
}

fn landing(drop: f32, seed: u64) -> Start {
    let (at, up) = (DVec3::new(120.0, -40.0, 0.0), Vec3::Z);
    Start { owner: 1, at, up, way: Vec3::Z, takes: vec![drop], seed }
}

const EYE: Eye =
    Eye { place: DVec3::new(120.0, -48.0, 2.0), right: Vec3::X, up: Vec3::Z, forward: Vec3::Y };

/// Bits of the places of all particles, after each of 60 steps.
fn flight(seed: u64, pictures: usize) -> Vec<Vec<[u64; 3]>> {
    let (effect, mut show) = (effect(LANDING), Show::default());
    show.start(&effect, landing(40.0, seed), &Floor);
    let mut out = vec![];
    for _ in 0..60 {
        (0..pictures).for_each(|n| drop(show.draw(n as f32 / pictures as f32, &EYE)));
        out.push(show.particles().map(|p| p.to_array().map(f64::to_bits)).collect());
        show.step(&Floor, EYE.place);
    }
    out
}

#[test]
fn a_seed_always_gives_the_same_flight_at_any_number_of_pictures() {
    let first = flight(7, 0);
    assert_eq!(first[0].len(), 100);
    assert_eq!(first, flight(7, 1));
    assert_eq!(first, flight(7, 3));
    assert_ne!(first, flight(8, 0));
}

#[test]
fn the_flight_is_the_same_on_every_system() {
    // FNV-1a over all places of all steps.
    let bytes = flight(7, 0).into_iter().flatten().flatten().flat_map(u64::to_le_bytes);
    let sum = bytes.fold(0xcbf2_9ce4_8422_2325u64, |sum, byte| {
        (sum ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    assert_eq!(sum, 0xad26_b422_3416_67fa, "{sum:#x}");
}

#[test]
fn dust_is_gone_after_half_a_second_and_stones_after_their_time() {
    let (effect, mut show) = (effect(LANDING), Show::default());
    let id = show.start(&effect, landing(40.0, 7), &Floor);
    let count = |show: &Show, seconds: f32| (seconds, show.particles().count());
    let mut counts = vec![count(&show, 0.0)];
    for step in 1..=60 {
        show.step(&Floor, EYE.place);
        counts.push(count(&show, step as f32 * STEP));
    }
    assert_eq!(counts[0].1, 100);
    assert!(counts.windows(2).all(|pair| pair[1].1 <= pair[0].1), "{counts:?}");
    assert!(counts.iter().filter(|(time, _)| *time > 0.51).all(|(_, count)| *count <= 44));
    assert_eq!(counts[55].1, 0);
    assert!(!show.runs(id));
}

#[test]
fn stones_bounce_and_come_to_rest_on_the_ground() {
    let text = r#"return { { particles = "grit", count = 200, throw = "up", speed = { 2, 5.5 },
        gravity = 16, bounce = 0.3, life = 5, size = 0.02 } }"#;
    let (effect, mut show) = (effect(text), Show::default());
    show.start(&effect, landing(0.0, 3), &Floor);
    let mut turns = vec![0; 200];
    let mut before: Vec<_> = show.particles().map(|p| (p.z, 1.0)).collect();
    for _ in 0..180 {
        show.step(&Floor, EYE.place);
        for (n, place) in show.particles().enumerate() {
            assert!(place.z > -1e-3, "{place}");
            let rises = place.z - before[n].0;
            turns[n] += u32::from(rises > 0.0 && before[n].1 < 0.0);
            before[n] = (place.z, rises);
        }
    }
    let once = turns.iter().filter(|turns| (1..=3).contains(*turns)).count();
    assert!(once > 150, "{turns:?}");
    assert!(before.iter().all(|(z, rises)| *z < 0.02 && *rises == 0.0));
}

#[test]
fn a_lower_landing_does_less() {
    let effect = effect(LANDING);
    let start = |drop: f32| {
        let mut show = Show::default();
        show.start(&effect, landing(drop, 7), &Floor);
        let volume = match &show.heard()[..] {
            [Heard::Start { volume, .. }] => *volume,
            other => panic!("one sound, not {other:?}"),
        };
        (show.particles().count(), show.marks(), volume)
    };
    let [step, low, high] = [1.0, 7.9, 40.0].map(start);
    assert_eq!((step.0, step.1), (0, 0));
    assert_eq!((low.0, low.1), (31 + 16, 0));
    assert_eq!((high.0, high.1), (100, 1));
    assert!(step.2 < low.2 && low.2 < high.2);
}

#[test]
fn cracks_open_fast_and_stay_until_nobody_is_near() {
    let (effect, mut show) = (effect(LANDING), Show::default());
    show.start(&effect, landing(250.0, 7), &Floor);
    let place = landing(0.0, 0).at;
    // How far the corners of all marks reach, and how much of them is there.
    let look = |show: &Show| {
        let batches = show.draw(1.0, &EYE);
        let corners = batches.iter().filter(|b| b.kind == BatchKind::Mark).flat_map(|b| &b.corners);
        corners.fold((0.0, 0.0f32), |(far, alpha), corner| {
            let at = Vec3::from(corner.position).as_dvec3();
            (at.distance(place).max(far), corner.color[3].max(alpha))
        })
    };
    let mut reach = vec![look(&show).0];
    for _ in 0..5 {
        show.step(&Floor, EYE.place);
        reach.push(look(&show).0);
    }
    assert!(reach[0] < 0.1 && reach[2] > 1.0 && reach[2] < 2.5, "{reach:?}");
    assert!((2.8..4.0).contains(&reach[5]), "{reach:?}");
    // Ten minutes with somebody at the edge.
    (0..36_000).for_each(|_| show.step(&Floor, place + DVec3::X * 21.9));
    assert_eq!(look(&show).1, 0.93);
    show.step(&Floor, place + DVec3::X * 22.1);
    (0..66).for_each(|_| show.step(&Floor, place));
    assert!((look(&show).1 - 0.465).abs() < 0.01);
    (0..70).for_each(|_| show.step(&Floor, place));
    assert_eq!(show.marks(), 0);
}

#[test]
fn a_fifth_crack_lets_the_oldest_fade() {
    let (effect, mut show) = (effect(LANDING), Show::default());
    for n in 0..5 {
        assert_eq!(show.marks(), n);
        show.start(&effect, landing(40.0, n as u64), &Floor);
    }
    (0..140).for_each(|_| show.step(&Floor, EYE.place));
    assert_eq!(show.marks(), 4);
}

#[test]
fn what_lasts_follows_its_values_and_its_place_until_it_is_stopped() {
    let text = r#"return {
        takes = { charge = { from = 0, to = 1 } },
        { particles = "glow", rate = { by = "charge", { 0, 0 }, { 1, 120 } }, life = 0.25, size = 0.1 },
        { sound = "hum.ogg", loop = true, volume = { by = "charge", { 0, 0.1 }, { 1, 1 } } },
    }"#;
    let (effect, mut show) = (effect(text), Show::default());
    let id = show.start(&effect, landing(0.0, 1), &Nothing);
    let [Heard::Start { voice, looped: true, .. }] = show.heard()[..] else { panic!("no hum") };
    (0..30).for_each(|_| show.step(&Nothing, EYE.place));
    assert_eq!((show.particles().count(), show.heard()), (0, vec![]));

    show.set(id, 0, 1.0);
    let place = DVec3::new(130.0, -40.0, 1.0);
    show.move_to(id, place);
    (0..30).for_each(|_| show.step(&Nothing, EYE.place));
    let change = Heard::Change { voice, place, volume: 1.0, pitch: 1.0 };
    assert_eq!(show.heard(), [change]);
    assert!((28..=30).contains(&show.particles().count()));
    assert!(show.particles().all(|p| p.distance(place) < 1e-3));

    show.stop(id);
    show.step(&Nothing, EYE.place);
    assert!(matches!(show.heard()[..], [Heard::Stop { voice: which, .. }] if which == voice));
    (0..15).for_each(|_| show.step(&Nothing, EYE.place));
    assert_eq!((show.particles().count(), show.runs(id)), (0, false));
}

#[test]
fn the_camera_dips_at_first_and_is_calm_after_a_third_of_a_second() {
    let (effect, mut show) = (effect(LANDING), Show::default());
    show.start(&effect, landing(40.0, 7), &Floor);
    let mut moves = vec![];
    for _ in 0..60 {
        moves.push(show.shake(1.0, EYE.place));
        show.step(&Floor, EYE.place);
    }
    assert_eq!(moves[0], Vec3::ZERO);
    assert!(moves[1].z < 0.0 || moves[1].y < -0.02, "{:?}", moves[1]);
    let most = |moves: &[Vec3]| moves.iter().map(|m| m.length()).fold(0.0, f32::max);
    assert!((0.03..0.16).contains(&most(&moves)));
    assert!(most(&moves[30..]) < 0.002, "{}", most(&moves[30..]));
    assert_eq!(show.shake(1.0, EYE.place + DVec3::Y * 40.0), Vec3::ZERO);
}

#[test]
fn no_show_has_more_particles_than_there_may_be() {
    let line = r#"{ particles = "dust", count = 2000, life = 9, size = 0.1 },"#;
    let (effect, mut show) = (effect(&format!("return {{ {} }}", line.repeat(4))), Show::default());
    (0..5).for_each(|_| _ = show.start(&effect, landing(0.0, 1), &Floor));
    show.step(&Floor, EYE.place);
    assert_eq!(show.particles().count(), MOST_PARTICLES);
    assert_eq!(show.lost(), 40_000 - MOST_PARTICLES as u64);
}

#[test]
fn a_picture_with_too_many_marks_leaves_out_the_oldest() {
    let line = r#"{ mark = "crack", radius = 3, rays = 24, forks = 4, arcs = 1, at_once = 16 },"#;
    let (effect, mut show) =
        (effect(&format!("return {{ {} }}", line.repeat(64))), Show::default());
    show.start(&effect, landing(0.0, 1), &Floor);
    (0..10).for_each(|_| show.step(&Floor, EYE.place));
    assert_eq!(show.marks(), 64);
    let batches = show.draw(1.0, &EYE);
    let corners: usize = batches.iter().map(|batch| batch.corners.len()).sum();
    println!("{} marks have {corners} corners", batches.len() / 2);
    assert!((300_000..=400_000).contains(&corners));
}

#[test]
#[ignore = "measures time"]
fn how_long_2000_particles_and_four_large_cracks_take() {
    let text = r#"return {
        { particles = "dust", count = 1000, throw = "ring", speed = 5, drag = 2, life = 9, size = 0.3, swirl = { 1, 3 } },
        { particles = "grit", count = 1000, speed = { 2, 5 }, bounce = 0.3, life = 9, size = 0.02 },
    }"#;
    let (dust, crack, mut show) = (effect(text), effect(LANDING), Show::default());
    show.start(&dust, landing(0.0, 1), &Floor);
    let start = Instant::now();
    (0..4).for_each(|n| _ = show.start(&crack, landing(250.0, n), &Floor));
    println!("four cracks begin in {:?}", start.elapsed());
    let mut times = [vec![], vec![]];
    for _ in 0..120 {
        let start = Instant::now();
        show.step(&Floor, EYE.place);
        times[0].push(start.elapsed());
        let start = Instant::now();
        let batches = show.draw(0.5, &EYE);
        times[1].push(start.elapsed());
        assert!(!batches.is_empty());
    }
    let corners: usize = show.draw(0.5, &EYE).iter().map(|batch| batch.corners.len()).sum();
    for (times, what) in times.iter_mut().zip(["a step", "a picture"]) {
        times.sort();
        println!("{what}: {:?}, at most {:?}", times[60], times[119]);
    }
    println!("{corners} corners");
}
