//! People thrown at walls, into corners, up stairs and off a roof 45 m high.
//!
//! Where they are is compared with the same places written down as solid boxes, whose depth is worked
//! out here and not by the physics.

mod support;

use glam::{Quat, Vec3};
use openwarband_motion::{Figure, Graph, Part, Person, Rigid, STEP, Told, World};
use std::{f32::consts::PI, sync::Arc};
use support::man;

/// Metres that a body may be in something, and seconds after the first touch in which it lies still.
const DEEP: f32 = 0.02;
const REST: f32 = 3.0;

/// Metres a second at which a push of 10 m throws, ahead and half as fast upwards, with a quarter of the
/// speed of someone who jogs.
const THROWN: f32 = 11.9;

struct Place {
    name: &'static str,
    /// Low and high corners.
    boxes: Vec<[Vec3; 2]>,
    start: Vec3,
    ahead: Vec3,
}

/// The triangles of boxes, in squares of about a metre and a half as levels have them.
fn triangles(boxes: &[[Vec3; 2]]) -> Vec<Vec3> {
    let mut out = vec![];
    for [low, high] in boxes {
        for axis in 0..3 {
            let (a, b) = (Vec3::AXES[(axis + 1) % 3], Vec3::AXES[(axis + 2) % 3]);
            let size = *high - *low;
            let parts = |v: Vec3| (v.dot(size) / 1.5).ceil().clamp(1.0, 120.0);
            let (m, n) = (parts(a), parts(b));
            for side in [Vec3::ZERO, Vec3::AXES[axis] * size] {
                for i in 0..m as usize {
                    for j in 0..n as usize {
                        let (u, v) = (a * size / m, b * size / n);
                        let p = *low + side + u * i as f32 + v * j as f32;
                        out.extend([p, p + u, p + u + v, p, p + u + v, p + v]);
                    }
                }
            }
        }
    }
    out
}

fn places() -> Vec<Place> {
    let v = Vec3::new;
    let ground = [v(-90.0, -90.0, -1.0), v(90.0, 90.0, 0.0)];
    let wall = [v(-8.0, 3.0, 0.0), v(8.0, 3.5, 8.0)];
    let other = [v(1.5, -8.0, 0.0), v(2.0, 3.0, 8.0)];
    let stair = |n: usize| [v(-4.0, 1.5 + n as f32 * 0.3, 0.0), v(4.0, 9.0, 0.18 * (n + 1) as f32)];
    let tower = [v(-8.0, -12.0, 0.0), v(8.0, 1.0, 45.0)];
    let place = |name, boxes: Vec<[Vec3; 2]>, start, ahead| Place { name, boxes, start, ahead };
    vec![
        place("wall", vec![ground, wall], Vec3::ZERO, Vec3::Y),
        place("corner", vec![ground, wall, other], Vec3::ZERO, v(0.6, 0.8, 0.0)),
        place(
            "stairs",
            [ground].into_iter().chain((0..12).map(stair)).collect(),
            Vec3::ZERO,
            Vec3::Y,
        ),
        place("edge", vec![ground, tower], v(0.0, 0.0, 45.0), Vec3::Y),
    ]
}

/// How far a ball would have to go to get out of the box that it is deepest in.
fn depth(boxes: &[[Vec3; 2]], p: Vec3, radius: f32) -> f32 {
    let of = |[low, high]: &[Vec3; 2]| {
        let inside = (p - *low).min(*high - p).min_element();
        if inside > 0.0 { inside + radius } else { radius - p.distance(p.clamp(*low, *high)) }
    };
    boxes.iter().map(of).fold(f32::MIN, f32::max)
}

struct Random(u64);

impl Random {
    fn within(&mut self, low: f32, high: f32) -> f32 {
        self.0 =
            self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        low + (high - low) * ((self.0 >> 40) as f32 / (1u64 << 24) as f32)
    }
}

struct Thrown {
    deepest: f32,
    weapon: f32,
    lost: bool,
    /// Metres a second that it went faster than the throw and the fall can make it.
    faster: f32,
    touched: f32,
    rested: Option<f32>,
    /// At rest: whether a weapon goes through something, how deep it is, and how deep the body is.
    lies: Option<(bool, f32, f32)>,
}

/// When a body that lies at this height has touched the ground that it lies on, and not what it was
/// thrown from. Of each touch, there is the time and the height.
fn first_touch(touches: &[(f32, f32)], low: f32) -> f32 {
    let flown = |(at, high): &&(f32, f32)| *at > 0.3 && (high - low).abs() < 1.2;
    touches.iter().find(flown).map_or(0.0, |(at, _)| *at)
}

fn throw(
    figure: &Arc<Figure>,
    graph: &Arc<Graph>,
    place: &Place,
    solid: &[Vec3],
    n: usize,
) -> Thrown {
    let mut random = Random(n as u64 * 7919 + 17);
    let mut world = World::new();
    world.add_solid(solid).unwrap();
    let facing = random.within(-PI, PI);
    let id = world.add(Person::new(figure.clone(), graph.clone(), place.start, facing));
    let way = Quat::from_rotation_z(random.within(-0.7, 0.7)) * place.ahead;
    world.person_mut(id).unwrap().set("speed", if n.is_multiple_of(2) { 0.0 } else { 2.8 });
    (0..n % 40).for_each(|_| world.step());
    world.person_mut(id).unwrap().send(
        "struck",
        Told {
            dx: way.x,
            dy: way.y,
            push: 10.0,
            height: random.within(0.4, 1.7),
            blow: Some(1),
            ..Told::default()
        },
    );
    let mut out = Thrown {
        deepest: 0.0,
        weapon: 0.0,
        lost: false,
        faster: 0.0,
        touched: 0.0,
        rested: None,
        lies: None,
    };
    let (mut before, mut still): (Vec<Vec3>, usize) = (vec![], 0);
    let mut touches: Vec<(f32, f32)> = vec![];
    let start = world.person(id).unwrap().bones()[figure.hips].at;
    let mut last: Option<Vec3> = None;
    for step in 1..=(9.0 / STEP) as usize {
        world.step();
        if world.person(id).unwrap().state() != "thrown" {
            // Up again, so for 0.8 s the middle of every part has been slower than 0.2 m/s. One that
            // slides down a wall may turn a little faster than that until then.
            if out.rested.is_none() {
                out.rested = Some(step as f32 * STEP - 0.8);
                out.touched = first_touch(&touches, before[0].z);
            }
            break;
        }
        let parts: Vec<(Part, Rigid)> = world.parts(id);
        let mut near = f32::MIN;
        for (part, at) in &parts {
            let looks = 1 + (part.ends[0].distance(part.ends[1]) / 0.03) as usize;
            for look in 0..=looks {
                let p = at.point(part.ends[0].lerp(part.ends[1], look as f32 / looks as f32));
                let deep = depth(&place.boxes, p, part.radius);
                if part.sticks_out {
                    out.weapon = out.weapon.max(deep);
                } else {
                    near = near.max(deep);
                }
            }
            out.lost |= depth(&place.boxes, at.at, 0.0) > 0.0 && !part.sticks_out;
        }
        out.deepest = out.deepest.max(near);
        let time = step as f32 * STEP;
        if near > -0.005 {
            touches.push((time, parts[0].1.at.z));
        }
        let now: Vec<Vec3> = parts.iter().map(|(_, at)| at.at).collect();
        let moved = before.iter().zip(&now).map(|(a, b)| a.distance(*b) / STEP).fold(0.0, f32::max);
        still = if !before.is_empty() && moved < 0.2 { still + 1 } else { 0 };
        if still == 10 && out.rested.is_none() {
            out.rested = Some(time - 10.0 * STEP);
            out.touched = first_touch(&touches, parts[0].1.at.z);
        }
        let middle = parts.iter().map(|(part, at)| at.at * part.mass).sum::<Vec3>()
            / parts.iter().map(|(part, _)| part.mass).sum::<f32>();
        if let Some(last) = last {
            let fallen = (start.z - middle.z).max(0.0);
            let most = (THROWN * THROWN + 2.0 * 9.81 * fallen).sqrt();
            out.faster = out.faster.max(middle.distance(last) / STEP - most);
        }
        last = Some(middle);
        if out.rested.is_some() && out.lies.is_none() {
            // Whether something is between a hand and the ends of what it holds, and how high above
            // the floor the lowest part lies.
            let blocked = |from: Vec3, to: Vec3| {
                (1..100).any(|n| depth(&place.boxes, from.lerp(to, n as f32 / 100.0), 0.0) > 0.03)
            };
            let through = parts.iter().any(|(part, at)| {
                part.sticks_out
                    && part
                        .ends
                        .iter()
                        .any(|end| blocked(parts[part.parent.unwrap()].1.at, at.point(*end)))
            });
            let weapon = parts.iter().filter(|(part, _)| part.sticks_out);
            let deep = weapon.flat_map(|(part, at)| {
                part.ends.map(|e| depth(&place.boxes, at.point(e), part.radius))
            });
            out.lies = Some((through, deep.fold(f32::MIN, f32::max), near));
        }
        before = now;
    }
    out
}

#[test]
fn thrown_people_stay_out_of_walls_and_come_to_rest() {
    throw_everywhere(40);
}

#[test]
#[ignore = "takes minutes"]
fn a_thousand_thrown_people_stay_out_of_walls_and_come_to_rest() {
    throw_everywhere(1000);
}

/// Throws someone this many times at every place, each time another way.
fn throw_everywhere(throws: usize) {
    let (figure, graph) = man();
    let mut good = true;
    for place in places() {
        let solid = triangles(&place.boxes);
        let all: Vec<Thrown> = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..4)
                .map(|w| {
                    let (figure, graph, place, solid) = (&figure, &graph, &place, &solid);
                    scope.spawn(move || {
                        let mine = (0..throws).filter(|n| n % 4 == w);
                        mine.map(|n| throw(figure, graph, place, solid, n)).collect::<Vec<_>>()
                    })
                })
                .collect();
            workers.into_iter().flat_map(|worker| worker.join().unwrap()).collect()
        });
        let mut depths: Vec<f32> = all.iter().map(|t| t.deepest * 100.0).collect();
        depths.sort_by(f32::total_cmp);
        let rest = |t: &Thrown| t.rested.map_or(99.0, |rested| rested - t.touched);
        let mut rests: Vec<f32> = all.iter().map(rest).collect();
        rests.sort_by(f32::total_cmp);
        let last = all.iter().map(|t| t.rested.unwrap_or(99.0)).fold(0.0, f32::max);
        let deep = all.iter().filter(|t| t.deepest > DEEP).count();
        let late = rests.iter().filter(|r| **r > REST).count();
        let faster = all.iter().map(|t| t.faster).fold(f32::MIN, f32::max);
        let lost = all.iter().filter(|t| t.lost).count();
        println!(
            "{:7} {throws} throws: deepest {:.2} cm, median {:.2}, {deep} over 2 cm; {lost} through a wall; {faster:.1} m/s beyond the throw and the fall; at rest {:.2} s after the first touch, median {:.2}, {late} later than 3 s; {last:.2} s after the blow; weapon up to {:.1} cm deep",
            place.name,
            depths[throws - 1],
            depths[throws / 2],
            rests[throws - 1],
            rests[throws / 2],
            all.iter().map(|t| t.weapon * 100.0).fold(0.0, f32::max),
        );
        let lies: Vec<_> = all.iter().filter_map(|t| t.lies).collect();
        println!(
            "        at rest: {} weapons through something, {} deeper than 2 cm, {:.1} cm at most; {} bodies more than 2 cm above what they lie on, {:.2} cm at most",
            lies.iter().filter(|l| l.0).count(),
            lies.iter().filter(|l| l.1 > DEEP).count(),
            lies.iter().map(|l| l.1).fold(f32::MIN, f32::max) * 100.0,
            lies.iter().filter(|l| l.2 < -DEEP).count(),
            -lies.iter().map(|l| l.2).fold(f32::MAX, f32::min) * 100.0
        );
        good &=
            lies.iter().all(|l| l.1 < DEEP) && deep == 0 && late == 0 && lost == 0 && faster < 0.5;
    }
    assert!(good);
}
