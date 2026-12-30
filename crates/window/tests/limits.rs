//! What other limits for steps, slopes and the size of the body open up and close in the scenes of the
//! game. It is for whoever changes them.
//!
//! `OPENWARBAND_GAME` names the folder of the game. `OPENWARBAND_REFERENCE` has the heights of the grounds in
//! `ground`. `OPENWARBAND_LIMITS` has radius, height, step and degrees to compare with those of the engine.
//! `OPENWARBAND_ONLY` can name some scenes, with commas between them.

use glam::{DVec2, DVec3};
use openwarband_assets::Library;
use openwarband_play::{Scene, Walk, Walker, World};
use openwarband_stage::{day, scene, solid::Solid, stage::Content};
use openwarband_window::place;
use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

/// Metres between the places that are tried, and the parts of the way between two of them.
const CELL: f64 = 0.6;
const PIECES: u32 = 3;

type Key = (i32, i32, i32);

fn key(foot: DVec3) -> Key {
    let whole = |v: f64, cell: f64| (v / cell).round() as i32;
    (whole(foot.x, CELL), whole(foot.y, CELL), whole(foot.z, 1.0))
}

/// Everywhere somebody gets on foot from a place, without letting themselves fall.
fn reached(scene: &Scene, from: DVec3, walker: &Walker) -> HashMap<Key, DVec3> {
    let mut places = HashMap::from([(key(from), from)]);
    let mut open = VecDeque::from([from]);
    while let Some(foot) = open.pop_front() {
        let (x, y, z) = key(foot);
        for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            // The same floor has been reached there another way. One below or above it is at least as far
            // away as a body is high, and a way up between two cells may take a metre of that.
            let known = |dz: i32| places.get(&(x + dx, y + dy, z + dz));
            if (-1..=1).filter_map(known).any(|there| (there.z - foot.z).abs() < 0.4) {
                continue;
            }
            // To the middle of the next cell, so that nobody drifts off the grid.
            let goal = DVec2::new(f64::from(x + dx), f64::from(y + dy)) * CELL;
            let mut at = foot;
            let there = (0..PIECES).rev().all(|left| {
                let piece = (goal - at.truncate()) / f64::from(left + 1);
                let Walk { foot: next, ground, .. } = scene.walk(at, walker, piece.extend(0.0));
                at = next;
                ground.is_some()
            });
            let near = at.truncate().distance(goal) < CELL * 0.4;
            if there && near && !places.contains_key(&key(at)) {
                places.insert(key(at), at);
                open.push_back(at);
            }
        }
    }
    places
}

/// The largest part of some places that lies together, and a place in it.
fn largest(places: &HashMap<Key, DVec3>) -> Option<(usize, DVec3)> {
    let mut left: HashSet<Key> = places.keys().copied().collect();
    let mut best = None;
    while let Some(&first) = left.iter().next() {
        left.remove(&first);
        let (mut open, mut part) = (vec![first], vec![first]);
        while let Some((x, y, z)) = open.pop() {
            for (dx, dy) in (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (dx, dy))) {
                for dz in -1..=1 {
                    let next = (x + dx, y + dy, z + dz);
                    if left.remove(&next) {
                        open.push(next);
                        part.push(next);
                    }
                }
            }
        }
        if best.is_none_or(|(count, _)| part.len() > count) {
            part.sort_unstable();
            best = Some((part.len(), places[&part[part.len() / 2]]));
        }
    }
    best
}

#[test]
#[ignore = "needs OPENWARBAND_GAME, OPENWARBAND_REFERENCE and OPENWARBAND_LIMITS"]
fn what_other_limits_open_and_close() {
    let folder = |name: &str| PathBuf::from(std::env::var_os(name).expect(name));
    let numbers = std::env::var("OPENWARBAND_LIMITS").expect("OPENWARBAND_LIMITS");
    let numbers: Vec<f64> = numbers.split(',').map(|v| v.parse().unwrap()).collect();
    let [radius, height, step, degrees] = numbers[..] else { panic!("four numbers") };
    let other = Walker { radius, height, step, steepest: degrees.to_radians() };
    let library = Library::open(&folder("OPENWARBAND_GAME"), "Native").unwrap();
    let grounds = folder("OPENWARBAND_REFERENCE").join("ground");
    let only = std::env::var("OPENWARBAND_ONLY").unwrap_or_default();
    let (next, lines) = (AtomicUsize::new(0), Mutex::new(BTreeMap::new()));
    let sums = Mutex::new([0usize; 4]);
    std::thread::scope(|threads| {
        for _ in 0..8 {
            threads.spawn(|| {
                while let Some(about) = library.scenes.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if !only.is_empty() && !only.split(',').any(|name| name == about.name) {
                        continue;
                    }
                    let place = scene::Place {
                        scene: about.name.clone(),
                        grounds: Some(grounds.clone()),
                        ..Default::default()
                    };
                    let scene = day::visit(&library, place, [64, 64]).unwrap();
                    let placed = Content::new(&library, &scene).unwrap().place.unwrap();
                    let mut world = World::default();
                    let solid = Solid::new(&library, &placed, &mut BTreeMap::new()).unwrap();
                    place::fill(&mut world, &placed, &solid);
                    let Some((start, _)) = world.entries.values().next().copied() else { continue };
                    let ground = world.scene.ground(start + DVec3::Z * 0.5, 5.0);
                    let Some(ground) = ground else { continue };
                    let foot = start.with_z(ground.height);
                    let old = reached(&world.scene, foot, &Walker::default());
                    let new = reached(&world.scene, foot, &other);
                    let less = |a: &HashMap<Key, DVec3>, b: &HashMap<Key, DVec3>| {
                        // A cell beside one that is there is the same floor on another grid.
                        let near = |(x, y, z): Key| {
                            (-1..=1).any(|dx| {
                                (-1..=1).any(|dy| {
                                    (-1..=1).any(|dz| b.contains_key(&(x + dx, y + dy, z + dz)))
                                })
                            })
                        };
                        let only = a.iter().filter(|(key, _)| !near(**key));
                        only.map(|(key, foot)| (*key, *foot)).collect::<HashMap<_, _>>()
                    };
                    let (opened, closed) = (less(&new, &old), less(&old, &new));
                    // Nobody may get out of the scene.
                    if let (Some(heights), Some(low)) =
                        (&placed.heights, new.values().copied().reduce(DVec3::min))
                    {
                        let high = new.values().copied().reduce(DVec3::max).unwrap();
                        let size = heights.size().as_dvec2();
                        let name = &about.name;
                        assert!(low.x > 23.0 && low.y > 23.0, "{name}: {low}");
                        assert!(high.x < size.x - 23.0 && high.y < size.y - 23.0, "{name}: {high}");
                    }
                    let mut sums = sums.lock().unwrap();
                    for (sum, more) in
                        sums.iter_mut().zip([old.len(), new.len(), opened.len(), closed.len()])
                    {
                        *sum += more;
                    }
                    let area = |count: usize| count as f64 * CELL * CELL;
                    if opened.len() + closed.len() > 30 {
                        // Where people start is where they are meant to be.
                        let entries = |places: &HashMap<Key, DVec3>| {
                            let there = |at: &DVec3| places.values().any(|p| p.distance(*at) < 1.0);
                            let all = world.entries.iter();
                            let all = all.filter(|(_, (at, _))| there(at)).map(|(n, _)| *n);
                            all.collect::<Vec<_>>()
                        };
                        let told = |places: &HashMap<Key, DVec3>| match largest(places) {
                            Some((count, at)) => format!(
                                "{:.0} m2, {:.0} of them around {at:.1}, with the entry points {:?}",
                                area(places.len()),
                                area(count),
                                entries(places)
                            ),
                            None => "nothing".into(),
                        };
                        let line = format!(
                            "{} of {:.0} m2: opens {}; closes {}",
                            about.name,
                            area(old.len()),
                            told(&opened),
                            told(&closed)
                        );
                        lines
                            .lock()
                            .unwrap()
                            .insert(usize::MAX - opened.len() - closed.len(), line);
                    }
                }
            });
        }
    });
    let [old, new, opened, closed] = sums.into_inner().unwrap();
    println!("{old} places before and {new} now, {opened} opened and {closed} closed");
    let lines = lines.into_inner().unwrap();
    println!("{} scenes with more than 10 m2 of difference", lines.len());
    lines.values().take(60).for_each(|line| println!("{line}"));
}
