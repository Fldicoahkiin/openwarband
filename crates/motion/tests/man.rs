//! What the man of blocks does when he follows `examples/figure/man.lua`.

mod support;

use glam::{Quat, Vec3};
use openwarband_motion::{Figure, Graph, Person, PersonId, STEP, Told, World};
use std::sync::Arc;
use support::man;

const WATCHED: [&str; 13] = [
    "pelvis",
    "chest",
    "head",
    "forearm.R",
    "forearm.L",
    "hand.R",
    "hand.L",
    "shin.R",
    "shin.L",
    "foot.R",
    "foot.L",
    "toe.R",
    "toe.L",
];

struct Field {
    world: World,
    id: PersonId,
    figure: Arc<Figure>,
}

type Man = (Arc<Figure>, Arc<Graph>);

impl Field {
    /// The man on level ground, facing a direction.
    fn new((figure, graph): &Man, facing: f32) -> Self {
        let mut world = World::new();
        let mut corners = vec![];
        for (x, y) in (-20..20).flat_map(|x| (-20..20).map(move |y| (x as f32, y as f32))) {
            let at = |u: f32, v: f32| Vec3::new(x + u, y + v, 0.0) * 3.0;
            let [a, b, c, d] = [at(0.0, 0.0), at(1.0, 0.0), at(1.0, 1.0), at(0.0, 1.0)];
            corners.extend([a, b, c, a, c, d]);
        }
        world.add_solid(&corners).unwrap();
        let id = world.add(Person::new(figure.clone(), graph.clone(), Vec3::ZERO, facing));
        Self { world, id, figure: figure.clone() }
    }

    fn person(&self) -> &Person {
        self.world.person(self.id).unwrap()
    }

    fn change(&mut self) -> &mut Person {
        self.world.person_mut(self.id).unwrap()
    }

    fn go(&mut self, seconds: f32) {
        (0..(seconds / STEP).round() as usize).for_each(|_| self.world.step());
    }

    fn at(&self, bone: &str) -> Vec3 {
        self.person().bones()[self.figure.bone(bone).unwrap()].at
    }

    /// The middle of his mass.
    fn middle(&self) -> Vec3 {
        let parts = self.world.parts(self.id);
        let mass: f32 = parts.iter().map(|(part, _)| part.mass).sum();
        parts.iter().map(|(part, at)| at.at * part.mass).sum::<Vec3>() / mass
    }

    fn watched(&self) -> Vec<Vec3> {
        WATCHED.iter().map(|bone| self.at(bone)).collect()
    }
}

fn blow(way: Vec3, push: f32, number: u64) -> Told {
    Told { dx: way.x, dy: way.y, push, height: 1.3, blow: Some(number), ..Told::default() }
}

/// Things that he may be doing when a blow arrives.
const DOING: [&str; 7] =
    ["stand", "walk", "run", "strike", "strike on the way", "stagger", "get up"];

fn begin(field: &mut Field, doing: &str, moment: f32) {
    field.go(0.5);
    match doing {
        "walk" => _ = field.change().set("speed", 1.4),
        "run" => _ = field.change().set("speed", 4.2),
        "strike" => _ = field.change().send("attack", Told::default()),
        "strike on the way" => {
            field.change().set("speed", 1.4);
            field.go(1.0);
            field.change().send("attack", Told::default());
        }
        "stagger" => _ = field.change().send("struck", blow(Vec3::NEG_X, 1.0, 900)),
        "get up" => {
            field.change().send("struck", blow(Vec3::NEG_Y, 6.0, 901));
            let up = (0..600).any(|_| {
                field.world.step();
                field.person().state() == "get_up"
            });
            assert!(up, "he does not get up");
        }
        _ => {}
    }
    field.go(moment);
}

/// How far each joint is from where its speed would have carried it, on average.
fn beside([a, b, c]: [&Vec<Vec3>; 3]) -> f32 {
    let off = |n: usize| (c[n] - b[n] * 2.0 + a[n]).length();
    (0..a.len()).map(off).sum::<f32>() / a.len() as f32
}

#[test]
fn whatever_he_does_a_blow_moves_him_in_the_next_step() {
    let man = man();
    let (mut least, mut count) = (f32::MAX, 0);
    for doing in DOING {
        for moment in [0.05, 0.4, 0.9] {
            for push in [1.0, 9.0] {
                for turn in 0..8 {
                    let way =
                        Quat::from_rotation_z(turn as f32 * std::f32::consts::FRAC_PI_4) * Vec3::Y;
                    let [mut struck, mut spared] = [(); 2].map(|()| {
                        let mut field = Field::new(&man, 0.7);
                        begin(&mut field, doing, moment);
                        field
                    });
                    struck.change().send("struck", blow(way, push, 1));
                    struck.world.step();
                    spared.world.step();
                    let moved = |field: &Field| {
                        ["pelvis", "chest", "head"].map(|bone| field.at(bone)).iter().sum::<Vec3>()
                            / 3.0
                    };
                    let gave = (moved(&struck) - moved(&spared)).dot(way);
                    let wanted = if push > 5.0 { "thrown" } else { "stagger" };
                    assert_eq!(struck.person().state(), wanted, "{doing}");
                    assert!(
                        gave > 0.001,
                        "{doing} at {moment}, push {push}, {turn}: {:.2} mm",
                        gave * 1e3
                    );
                    least = least.min(gave);
                    count += 1;
                }
            }
        }
    }
    println!(
        "{count} blows: the trunk gives way by at least {:.1} mm in the next step",
        least * 1e3
    );
}

#[test]
fn the_same_blow_is_felt_once() {
    let man = man();
    for push in [1.0, 9.0] {
        let [mut once, mut often] = [(); 2].map(|()| {
            let mut field = Field::new(&man, 0.0);
            field.go(0.5);
            field.change().send("struck", blow(Vec3::X, push, 7));
            field
        });
        for _ in 0..40 {
            often.change().send("struck", blow(Vec3::X, push, 7));
            once.world.step();
            often.world.step();
        }
        assert_eq!(once.watched(), often.watched());
        often.change().send("struck", blow(Vec3::X, push, 8));
        often.world.step();
        once.world.step();
        assert_ne!(once.watched(), often.watched());
    }
}

#[test]
fn a_strike_is_one_blow_from_its_first_moment_to_its_last() {
    let mut field = Field::new(&man(), 0.0);
    let mut seen: Vec<(u64, f32, f32)> = vec![];
    field.go(0.5);
    for step in 0..200 {
        if step % 100 == 0 {
            field.change().send("attack", Told::default());
        }
        field.world.step();
        let time = field.person().time();
        if let Some(blow) = field.person().blow() {
            match seen.last_mut() {
                Some((number, _, until)) if *number == blow.number => *until = time,
                _ => seen.push((blow.number, time, time)),
            }
        }
    }
    // The file says from 0.28 to 0.46 s.
    assert_eq!(seen.len(), 2, "{seen:?}");
    for (_, from, until) in seen {
        assert!((from - 0.28).abs() < 0.02 && (until - 0.46).abs() < 0.02, "{from} {until}");
    }
}

#[test]
fn a_blow_in_the_air_sends_the_body_another_way() {
    let man = man();
    let speed = |field: &mut Field| {
        let before = field.middle();
        field.world.step();
        (field.middle() - before) / STEP
    };
    for turn in 0..8 {
        let way = Quat::from_rotation_z(turn as f32 * std::f32::consts::FRAC_PI_4) * Vec3::Y;
        let mut field = Field::new(&man, 0.0);
        field.go(0.5);
        field.change().send("struck", blow(Vec3::Y, 10.0, 1));
        field.go(0.3);
        let before = speed(&mut field);
        field.change().send("struck", blow(way, 8.0, 2));
        let after = speed(&mut field);
        // Eight metres are 8.9 m/s ahead and half of that upwards. A quarter of the old speed stays.
        let wanted = way * 8.859 + Vec3::Z * 4.43 + before * 0.25;
        assert!((after - wanted).length() < 0.8, "{turn}: {before} then {after}, not {wanted}");
        assert_eq!(field.person().state(), "thrown");
    }
}

#[test]
fn his_legs_go_on_while_his_arms_strike() {
    let man = man();
    let legs =
        ["thigh.R", "shin.R", "foot.R", "toe.R", "thigh.L", "shin.L", "foot.L", "toe.L", "pelvis"];
    for (speed, moment) in [(1.4, 0.0), (1.4, 0.3), (2.8, 0.2), (4.2, 0.1), (0.0, 0.0)] {
        let [mut striking, mut walking] = [(); 2].map(|()| {
            let mut field = Field::new(&man, 0.3);
            field.change().set("speed", speed);
            field.go(1.0 + moment);
            field
        });
        striking.change().send("attack", Told::default());
        let (mut far, mut last) = (0.0f32, vec![striking.watched(), striking.watched()]);
        let mut worst = 0.0f32;
        for step in 0..90 {
            striking.world.step();
            walking.world.step();
            for bone in legs {
                assert_eq!(striking.at(bone), walking.at(bone), "{bone} at step {step}");
            }
            far = far.max(striking.at("hand.R").distance(walking.at("hand.R")));
            let now = striking.watched();
            if step > 1 {
                worst = worst.max(beside([&last[0], &last[1], &now]));
            }
            last = vec![last.remove(1), now];
        }
        assert!(far > 0.3, "the hand is at most {far} m from where it is without a blow");
        assert_eq!(striking.person().state(), walking.person().state());
        println!(
            "{speed} m/s: the hand goes {far:.2} m, joints are beside their course by {:.2} cm at most",
            worst * 100.0
        );
        assert!(worst < 0.062);
    }
}

#[test]
fn he_gets_up_from_the_pose_he_lies_in() {
    let man = man();
    let (mut fronts, mut backs, mut worst, mut off, mut slip) = (0, 0, 0.0f32, 0.0f32, 0.0f32);
    for n in 0..60 {
        let mut field = Field::new(&man, n as f32 * 0.7);
        field.go(0.3);
        let way = Quat::from_rotation_z(n as f32 * 1.9) * Vec3::Y;
        let height = [0.4, 1.0, 1.7][n % 3];
        let push = 5.0 + (n % 5) as f32 * 2.0;
        field.change().send("struck", Told { height, ..blow(way, push, 1) });
        let mut last = vec![field.watched(), field.watched()];
        let mut stood: Vec<Option<Vec3>> = vec![None; 2];
        let mut up = 0;
        for _ in 0..(12.0 / STEP) as usize {
            let state = field.person().state().to_owned();
            let faces = field.person().bones()[man.0.hips].turn * Vec3::Y;
            field.world.step();
            let now = field.watched();
            if field.person().state() == "get_up" && state == "thrown" {
                up = 1;
                if faces.z < 0.0 {
                    fronts += 1
                } else {
                    backs += 1
                }
                off = off.max(beside([&last[0], &last[1], &now]));
            } else if up > 0 {
                up += 1;
                worst = worst.max(beside([&last[0], &last[1], &now]));
                for (leg, stood) in stood.iter_mut().enumerate() {
                    let ball = field.person().bones()[man.0.legs[leg].ball].at;
                    let stands = field.person().standing(leg).map(|_| ball);
                    if let (Some(a), Some(b)) = (*stood, stands) {
                        slip = slip.max(Vec3::new(a.x - b.x, a.y - b.y, 0.0).length());
                    }
                    *stood = stands;
                }
            }
            last = vec![last.remove(1), now];
        }
        assert_eq!(field.person().state(), "stand", "throw {n}");
        assert!(field.at("head").z > 1.4);
    }
    println!(
        "{fronts} from the front, {backs} from the back; joints beside their course, in the world: {:.2} cm in the first step, {:.2} cm later; standing feet slide {:.2} mm",
        off * 100.0,
        worst * 100.0,
        slip * 1000.0
    );
    assert!(fronts > 5 && backs > 5);
    assert!(off < 0.062 && worst < 0.062 && slip < 0.005);
}

#[test]
fn the_same_steps_give_the_same_bits() {
    let man = man();
    let run = || {
        let mut field = Field::new(&man, 0.2);
        for doing in ["run", "strike", "stagger", "get up"] {
            begin(&mut field, doing, 0.3);
        }
        field.go(2.0);
        let bits = field.person().bones().iter().flat_map(|b| b.at.to_array().map(f32::to_bits));
        bits.collect::<Vec<u32>>()
    };
    let first = run();
    assert!((0..3).all(|_| run() == first));
}

#[test]
fn a_push_moves_him_as_far_as_it_says() {
    let man = man();
    let (mut worst, mut count) = (0.0f32, 0);
    for doing in ["stand", "walk", "run", "strike on the way", "stagger"] {
        for push in [0.3, 0.9, 1.5, 3.0, 5.0] {
            for turn in 0..8 {
                let way =
                    Quat::from_rotation_z(turn as f32 * std::f32::consts::FRAC_PI_4) * Vec3::Y;
                let mut field = Field::new(&man, 0.7);
                begin(&mut field, doing, 0.3);
                field.change().set("speed", 0.0);
                let from = field.person().root.at;
                field.change().send("struck", blow(way, push, 1));
                field.world.step();
                let state = if push > 1.0 { "pushed" } else { "stagger" };
                assert_eq!(field.person().state(), state);
                field.go(1.5);
                assert_eq!(field.person().state(), "stand");
                let off = (field.person().root.at - from - way * push).length();
                assert!(off < 0.01, "{doing}, {push} m, {turn}: {:.1} cm off", off * 100.0);
                worst = worst.max(off);
                count += 1;
            }
        }
    }
    println!("{count} pushes: up to {:.1} mm away from where they should end", worst * 1e3);
}

#[test]
fn a_push_ends_at_a_wall() {
    let man = man();
    for push in [2.0, 5.0] {
        let mut field = Field::new(&man, 0.0);
        let c = |x: f32, z: f32| Vec3::new(x, 1.5, z) * Vec3::new(20.0, 1.0, 4.0);
        let wall =
            [c(-1.0, 0.0), c(1.0, 0.0), c(1.0, 1.0), c(-1.0, 0.0), c(1.0, 1.0), c(-1.0, 1.0)];
        field.world.add_solid(&wall).unwrap();
        field.go(0.2);
        field.change().send("struck", blow(Vec3::Y, push, 1));
        field.go(1.5);
        let at = field.person().root.at.y;
        assert!((1.0..1.3).contains(&at), "{push} m: he is at {at}");
    }
}

#[test]
fn someone_who_is_held_goes_on_as_if_nothing_had_been() {
    let man = man();
    for doing in ["stand", "walk", "run", "strike on the way", "stagger", "thrown"] {
        let [mut held, mut free] = [(); 2].map(|()| {
            let mut field = Field::new(&man, 0.4);
            if doing == "thrown" {
                field.go(0.5);
                field.change().send("struck", blow(Vec3::Y, 8.0, 1));
                field.go(0.35);
            } else {
                begin(&mut field, doing, 0.2);
            }
            field
        });
        let before = held.watched();
        held.change().hold(0.1);
        for _ in 0..6 {
            assert!(held.person().is_held());
            held.world.step();
            assert_eq!(held.watched(), before, "{doing}: he moves while he is held");
        }
        assert!(!held.person().is_held());
        let mut apart = 0.0f32;
        for _ in 0..60 {
            held.world.step();
            free.world.step();
            let two = held.watched().into_iter().zip(free.watched());
            apart = two.map(|(a, b)| a.distance(b)).fold(apart, f32::max);
        }
        println!("{doing}: at most {:.2} mm from someone who was not held", apart * 1e3);
        // Bodies keep nothing of what pressed on them, so they may bounce a little differently.
        assert!(apart < if doing == "thrown" { 0.3 } else { 1e-6 });
    }
}

#[test]
fn a_blow_waits_until_he_is_no_longer_held() {
    let mut field = Field::new(&man(), 0.0);
    field.go(0.5);
    field.change().send("struck", blow(Vec3::NEG_Y, 3.0, 1));
    field.change().hold(0.05);
    for _ in 0..3 {
        field.world.step();
        assert_eq!(field.person().state(), "stand");
    }
    field.world.step();
    assert_eq!(field.person().state(), "pushed");
}

#[test]
fn someone_who_is_thrown_flies_as_far_as_the_blow_says() {
    let man = man();
    for push in [6.0, 10.0, 16.0] {
        for turn in 0..4 {
            let way = Quat::from_rotation_z(turn as f32 * std::f32::consts::FRAC_PI_2) * Vec3::Y;
            let mut field = Field::new(&man, 0.0);
            field.go(0.5);
            let from = field.middle();
            field.change().send("struck", blow(way, push, 1));
            field.go(0.2);
            // Back at the height that he was thrown from.
            let lands = (0..300).any(|_| {
                field.world.step();
                field.middle().z < from.z
            });
            let far = (field.middle() - from).dot(way);
            assert!(
                lands && (far / push - 1.0).abs() < 0.1,
                "{push} m, {turn}: he flies {far:.2} m"
            );
        }
    }
}
