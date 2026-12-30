//! Feet on slopes and stairs. How high the ground is under a sole is worked out here, and not by the
//! engine. The same person who does the same on level ground is what everything is compared with.

mod support;

use glam::Vec3;
use openwarband_motion::{Figure, Graph, Person, World};
use std::{f32::consts::PI, sync::Arc};
use support::{at_once, man};

/// Bones of a foot, and the low corners of what the mesh has there, seen from the bone.
const SOLES: [(&str, [f32; 2], [f32; 2], f32); 2] = [
    ("foot", [-0.05, 0.05], [-0.065, 0.125], -0.08),
    ("toe", [-0.05, 0.05], [-0.005, 0.075], -0.03),
];

/// A hill of slopes or stairs: level ground, up along Y, level ground, and down again.
#[derive(Clone, Copy)]
struct Hill {
    rise: f32,
    run: f32,
    steps: bool,
}

/// How long the slopes are, and how long the top is, in metres.
const LONG: f32 = 7.2;
const TOP: f32 = 3.0;

impl Hill {
    fn many(self) -> f32 {
        (LONG / self.run).round()
    }

    fn long(self) -> f32 {
        self.many() * self.run
    }

    /// How high the ground is, as someone sees it who leaves the edges of the stairs out.
    fn line(self, y: f32) -> f32 {
        let from_end = y.min(2.0 * self.long() + TOP - y);
        (from_end / self.long()).clamp(0.0, 1.0) * self.many() * self.rise
    }

    fn height(self, y: f32) -> f32 {
        if !self.steps {
            return self.line(y);
        }
        let from_end = y.min(2.0 * self.long() + TOP - y);
        ((from_end / self.run).floor() + 1.0).clamp(0.0, self.many()) * self.rise
    }

    fn solid(self) -> Vec<Vec3> {
        let mut line = vec![(-50.0, 0.0), (0.0, 0.0)];
        let (long, many) = (self.long(), self.many());
        if self.steps {
            for n in 0..many as usize {
                let (y, z) = (n as f32 * self.run, (n + 1) as f32 * self.rise);
                line.extend([(y, z), (y + self.run, z)]);
            }
        } else {
            line.push((long, many * self.rise));
        }
        let back: Vec<_> = line.iter().rev().map(|&(y, z)| (2.0 * long + TOP - y, z)).collect();
        line.extend(back);
        let c = |x: f32, (y, z): (f32, f32)| Vec3::new(x, y, z);
        let faces = line.windows(2).filter(|two| two[0] != two[1]).flat_map(|two| {
            let (a, b, w) = (two[0], two[1], 60.0);
            [c(-w, a), c(w, a), c(w, b), c(-w, a), c(w, b), c(-w, b)]
        });
        faces.collect()
    }

    /// How far a point would have to go, up or sideways, to be out of the ground.
    fn deep(self, p: Vec3) -> f32 {
        let up = (self.height(p.y) - p.z).max(0.0);
        let aside = |d: f32| [p.y - d, p.y + d].iter().any(|&y| self.height(y) < p.z + 1e-3);
        let tries = (0..500).map(|n| n as f32 * 0.002);
        tries.take_while(|&d| d < up).find(|&d| aside(d)).unwrap_or(up)
    }
}

/// Points all over the sole of a foot, in the world.
fn sole(figure: &Figure, person: &Person, leg: usize) -> Vec<Vec3> {
    let side = if figure.legs[leg].left { "L" } else { "R" };
    let mut out = vec![];
    for (bone, [x0, x1], [y0, y1], z) in SOLES {
        let place = person.bones()[figure.bone(&format!("{bone}.{side}")).unwrap()];
        for i in 0..=2 {
            for j in 0..=6 {
                let (u, v) = (i as f32 / 2.0, j as f32 / 6.0);
                out.push(place.point(Vec3::new(x0 + (x1 - x0) * u, y0 + (y1 - y0) * v, z)));
            }
        }
    }
    out
}

/// What there is to know about one step.
struct Moment {
    root: Vec3,
    bones: Vec<Vec3>,
    soles: Vec<Vec<Vec3>>,
    stands: Vec<bool>,
}

fn walk(
    (figure, graph): (&Arc<Figure>, &Arc<Graph>),
    hill: Hill,
    (from, yaw): (f32, f32),
    speed: f32,
    steps: usize,
) -> Vec<Moment> {
    let mut world = World::new();
    at_once(&mut world);
    world.add_solid(&hill.solid()).unwrap();
    let start = Vec3::new(0.0, from, hill.height(from));
    let id = world.add(Person::new(figure.clone(), graph.clone(), start, yaw));
    let legs = 0..figure.legs.len();
    let mut out = vec![];
    for step in 0..steps {
        if step == 30 {
            world.person_mut(id).unwrap().set("speed", speed);
        }
        world.step();
        let person = world.person(id).unwrap();
        out.push(Moment {
            root: person.root.at,
            bones: person.bones().iter().map(|bone| bone.at).collect(),
            soles: legs.clone().map(|leg| sole(figure, person, leg)).collect(),
            stands: legs.clone().map(|leg| person.standing(leg).is_some()).collect(),
        });
    }
    out
}

const LEVEL: Hill = Hill { rise: 0.0, run: 0.3, steps: false };

/// The worst of everything, in metres.
#[derive(Debug, Default)]
struct Worst {
    /// Soles in the ground while they stand and while they are in the air, and above it.
    stands: f32,
    swings: f32,
    above: f32,
    /// What a standing foot moves by in a step.
    slip: f32,
    /// What all joints on average leave their course by in a step.
    beside: f32,
    /// The share of the time for which feet stand.
    share: f32,
    /// The same for the hips upwards, without what they do on level ground.
    bump: f32,
    /// How far the hips are from where they are on level ground, and the hill below them.
    away: f32,
    /// What he is behind the one on level ground at the end.
    behind: f32,
}

fn worst(figure: &Figure, hill: Hill, all: &[Moment], level: &[Moment]) -> Worst {
    let mut out = Worst::default();
    // Someone who has just been placed first looks for ground to stand on.
    for three in all[30..].windows(3) {
        let [first, last, now] = three else { unreachable!() };
        for (leg, sole) in now.soles.iter().enumerate() {
            let deep = sole.iter().map(|&p| hill.deep(p)).fold(0.0, f32::max);
            if !now.stands[leg] {
                out.swings = out.swings.max(deep);
                continue;
            }
            out.share += 0.5 / (all.len() - 32) as f32;
            out.stands = out.stands.max(deep);
            let gap = sole.iter().map(|p| p.z - hill.height(p.y)).fold(f32::MAX, f32::min);
            out.above = out.above.max(gap);
            if last.stands[leg] {
                let ball = figure.legs[leg].ball;
                out.slip = out.slip.max(now.bones[ball].distance(last.bones[ball]));
            }
        }
        let off = |b: usize| (now.bones[b] - last.bones[b] * 2.0 + first.bones[b]).length();
        let sum: f32 = (0..now.bones.len()).map(off).sum();
        out.beside = out.beside.max(sum / now.bones.len() as f32);
    }
    let more = |(a, b): (&Moment, &Moment)| a.bones[figure.hips].z - b.bones[figure.hips].z;
    let more: Vec<f32> = all.iter().zip(level).map(more).collect();
    let bumps = more[30..].windows(3).map(|w| (w[0] - 2.0 * w[1] + w[2]).abs());
    out.bump = bumps.fold(0.0, f32::max);
    // Whoever climbs stairs is anywhere between the lower and the upper edges.
    let edge = if hill.steps { hill.rise } else { 0.0 };
    let away = more.iter().zip(all).skip(30).map(|(more, now)| {
        let off = more - hill.line(now.root.y);
        (-off).max(off - edge)
    });
    out.away = away.fold(0.0, f32::max);
    let far = |all: &[Moment]| (all[all.len() - 1].root - all[0].root).truncate().length();
    out.behind = far(level) - far(all);
    out
}

#[test]
fn feet_find_the_ground_on_slopes_and_stairs() {
    let (figure, graph) = man();
    let slope =
        |degrees: f32| Hill { rise: 0.3 * degrees.to_radians().tan(), run: 0.3, steps: false };
    let stairs = |rise: f32, run: f32| Hill { rise, run, steps: true };
    let hills = [
        ("level", LEVEL),
        ("slope 10", slope(10.0)),
        ("slope 20", slope(20.0)),
        ("slope 30", slope(30.0)),
        ("stairs 10/35", stairs(0.10, 0.35)),
        ("stairs 18/30", stairs(0.18, 0.30)),
        ("stairs 25/28", stairs(0.25, 0.28)),
    ];
    println!(
        "cm: in the ground standing, in the air | above it | slip in mm | joints, hips off their course in a step | hips off the hill | stands % (level) | behind"
    );
    let mut good = true;
    for (name, hill) in hills {
        for speed in [0.0, 1.4, 4.2] {
            let over = 2.0 * hill.long() + TOP + 3.0;
            let middle = hill.long() * 0.52;
            let ways = [
                ("over", -1.5, 0.0, over),
                ("askew", -1.5, 0.6, over / 0.6f32.cos()),
                ("along", middle, PI / 2.0, 12.0),
            ];
            for (way, from, yaw, far) in ways {
                let from = if speed == 0.0 { middle } else { from };
                let steps = if speed == 0.0 { 120.0 } else { far / speed * 60.0 + 30.0 };
                let who = (&figure, &graph);
                let all = walk(who, hill, (from, yaw), speed, steps as usize);
                let level = walk(who, LEVEL, (from, yaw), speed, steps as usize);
                let now = worst(&figure, hill, &all, &level);
                let plain = worst(&figure, LEVEL, &level, &level);
                // Nobody can run up 42° without touching anything.
                let [swings, bump, beside] = match (speed > 2.0, name) {
                    (false, "stairs 25/28") => [0.055, 0.012, 0.015],
                    (true, "stairs 25/28") => [0.12, 0.020, 0.05],
                    (false, _) => [0.04, 0.004, 0.006],
                    (true, _) => [0.02, 0.012, 0.020],
                };
                let fine = now.stands < plain.stands + 0.02
                    && now.swings < plain.swings + swings
                    && now.above < plain.above + 0.022
                    && now.slip < plain.slip + 0.004
                    && now.beside < plain.beside + beside
                    && now.bump < bump
                    && now.away < 0.2
                    && (now.share - plain.share).abs() < 0.12
                    && now.behind < 0.1;
                println!(
                    "{} {name:13} {way:5} {speed:.1}: {:5.1} {:5.1} | {:6.1} | {:4.1} | {:5.2} {:5.2} | {:6.1} | {:2.0} ({:2.0}) | {:5.2} m",
                    if fine { "     " } else { "WRONG" },
                    now.stands * 100.0,
                    now.swings * 100.0,
                    now.above * 100.0,
                    now.slip * 1e3,
                    now.beside * 100.0,
                    now.bump * 100.0,
                    now.away * 100.0,
                    now.share * 100.0,
                    plain.share * 100.0,
                    now.behind,
                );
                good &= fine;
            }
        }
    }
    assert!(good);
}

#[test]
fn whoever_walks_over_an_edge_falls_and_goes_on() {
    let (figure, graph) = man();
    let high = |y: f32| if y < 0.0 { 2.0 } else { 0.0 };
    let mut world = World::new();
    let plate = |from: f32, to: f32, z: f32| {
        [(-9.0, from), (9.0, from), (9.0, to), (-9.0, from), (9.0, to), (-9.0, to)]
            .map(|(x, y)| Vec3::new(x, y, z))
    };
    world.add_solid(&plate(-9.0, 0.0, 2.0)).unwrap();
    world.add_solid(&plate(-9.0, 9.0, 0.0)).unwrap();
    let id = world.add(Person::new(figure.clone(), graph, Vec3::new(0.0, -2.0, 2.0), 0.0));
    world.person_mut(id).unwrap().set("speed", 1.4);
    let (mut falls, mut deepest) = (0, 0.0f32);
    for _ in 0..300 {
        world.step();
        let person = world.person(id).unwrap();
        falls += usize::from((0.05..1.95).contains(&person.root.at.z));
        for p in (0..figure.legs.len()).flat_map(|leg| sole(&figure, person, leg)) {
            // Beside the edge, a foot may still be on its way down along it.
            deepest = deepest.max(if p.y.abs() < 0.3 { -p.z } else { high(p.y) - p.z });
        }
    }
    let person = world.person(id).unwrap();
    // Two metres take 0.64 s.
    assert!((32..50).contains(&falls), "{falls} steps in the air");
    assert!(deepest < 0.03, "{deepest} m in the ground");
    assert!(person.root.at.z.abs() < 0.01 && person.root.at.y > 3.0, "{:?}", person.root.at);
}
