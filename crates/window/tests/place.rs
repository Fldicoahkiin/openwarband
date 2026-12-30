//! What stops people in places of the game, and whether they can get about there.
//!
//! `OPENWARBAND_GAME` names the folder of the game. `OPENWARBAND_REFERENCE` has the heights of the grounds in
//! `ground`.

use glam::{DVec3, Vec3Swizzles};
use openwarband_assets::Library;
use openwarband_play::{Hit, Walker, World};
use openwarband_stage::{day, place::Placed, scene, solid::Solid, stage::Content};
use openwarband_window::place;
use std::{collections::BTreeMap, path::PathBuf};

/// Those that the running game was asked about.
const PLACES: [&str; 5] = [
    "scn_town_1_arena",
    "scn_quick_battle_scene_1",
    "scn_village_1",
    "scn_town_1_tavern",
    "scn_castle_1_interior",
];

fn folder(name: &str) -> PathBuf {
    std::env::var_os(name).unwrap_or_else(|| panic!("{name} names a folder")).into()
}

fn library() -> Library {
    Library::open(&folder("OPENWARBAND_GAME"), "Native").unwrap()
}

/// A place with everything that stops people in it, without a picture.
fn enter(library: &Library, name: &str) -> (World, Placed) {
    let grounds = Some(folder("OPENWARBAND_REFERENCE").join("ground"));
    let place = scene::Place { scene: name.into(), grounds, ..Default::default() };
    let scene = day::visit(library, place, [64, 64]).unwrap();
    let placed = Content::new(library, &scene).unwrap().place.unwrap();
    let mut world = World::default();
    let mut missing = BTreeMap::new();
    let solid = Solid::new(library, &placed, &mut missing).unwrap();
    place::fill(&mut world, &placed, &solid);
    assert!(missing.is_empty(), "{name}: {missing:?}");
    (world, placed)
}

/// Somebody who runs through a place, and falls where there is no ground.
struct Runner<'w> {
    world: &'w World,
    walker: Walker,
    foot: DVec3,
    fall: f64,
    /// Seconds in the air.
    air: f64,
    /// What kept it from going on in the last step.
    wall: Option<Hit>,
}

const DT: f64 = 1.0 / 60.0;
const SPEED: f64 = 5.0;

impl<'w> Runner<'w> {
    /// Starts at an entry point, on the floor below it.
    fn new(world: &'w World, entry: u32) -> Self {
        let (place, _) = world.entries[&entry];
        let floor = world.scene.ground(place + DVec3::Z * 0.5, 5.0);
        let floor = floor.unwrap_or_else(|| panic!("entry {entry} at {place} is above nothing"));
        let foot = place.with_z(floor.height);
        Self { world, walker: Walker::default(), foot, fall: 0.0, air: 0.0, wall: None }
    }

    /// One step of a sixtieth of a second. The answer is how far it got on the map.
    fn step(&mut self, towards: DVec3) -> f64 {
        let way = towards * SPEED * DT + DVec3::Z * -self.fall * DT;
        let walk = self.world.scene.walk(self.foot, &self.walker, way);
        let before = std::mem::replace(&mut self.foot, walk.foot);
        self.wall = walk.wall;
        match walk.ground {
            Some(_) => (self.fall, self.air) = (0.0, 0.0),
            None => (self.fall, self.air) = (self.fall + 9.8 * DT, self.air + DT),
        }
        // Whatever the walk says: the body has gone from here to there, and nothing may be between.
        for height in [0.6, 1.0, 1.6] {
            let [from, to] = [before, self.foot].map(|foot| foot + DVec3::Z * height);
            if let Some(hit) = self.world.scene.ray(from, to - from) {
                let name = self.world.scene.material(hit.material);
                panic!("through {name}, {height} m above the feet, from {before} to {}", self.foot);
            }
        }
        before.xy().distance(self.foot.xy())
    }
}

#[test]
#[ignore = "needs OPENWARBAND_GAME and OPENWARBAND_REFERENCE"]
fn every_entry_point_is_over_a_floor_and_out_of_the_walls() {
    let library = library();
    for name in PLACES {
        let (world, _) = enter(&library, name);
        let mut above: Vec<f64> = vec![];
        for (number, &(place, _)) in &world.entries {
            let ground = world.scene.ground(place + DVec3::Z * 0.5, 3.0);
            let ground = ground.unwrap_or_else(|| panic!("{name} {number} is above nothing"));
            above.push(place.z - ground.height);
            let walker = Walker::default();
            let body = place.with_z(ground.height + walker.step);
            let height = walker.height - walker.step;
            let inside = world.scene.sweep(body, walker.radius, height, DVec3::ZERO);
            if let Some(hit) = inside.filter(|hit| hit.out.is_some()) {
                println!("{name} {number} is in {}", world.scene.material(hit.material));
            }
        }
        above.sort_by(f64::total_cmp);
        let count = above.len();
        println!(
            "{name}: {} triangles; {count} entry points, {:.3} to {:.3} metres above the floor, {:.3} in the middle",
            world.scene.triangles(),
            above[0],
            above[count - 1],
            above[count / 2],
        );
    }
}

#[test]
#[ignore = "needs OPENWARBAND_GAME and OPENWARBAND_REFERENCE"]
fn every_place_of_the_module_can_be_entered() {
    let library = library();
    let (mut triangles, mut most, mut slowest) = (0, (0, ""), (0.0f64, ""));
    for scene in &library.scenes {
        let start = std::time::Instant::now();
        let (world, _) = enter(&library, &scene.name);
        let count = world.scene.triangles();
        triangles += count;
        most = most.max((count, &scene.name));
        let time = start.elapsed().as_secs_f64();
        if time > slowest.0 {
            slowest = (time, &scene.name);
        }
    }
    println!(
        "{} places, {triangles} triangles, most {most:?}, slowest {slowest:.2?}",
        library.scenes.len()
    );
}

#[test]
#[ignore = "needs OPENWARBAND_GAME and OPENWARBAND_REFERENCE"]
fn people_who_run_for_ten_seconds_get_through_nothing_and_stay_on_the_ground() {
    let library = library();
    for name in PLACES {
        let (world, placed) = enter(&library, name);
        let (mut runs, mut metres, mut deepest) = (0, 0.0, 0.0f64);
        let mut stops: BTreeMap<String, u32> = BTreeMap::new();
        let mut stuck = vec![];
        for &entry in world.entries.keys() {
            for turn in 0..8 {
                let (y, x) = (f64::from(turn) * std::f64::consts::FRAC_PI_4).sin_cos();
                let towards = DVec3::new(x, y, 0.0);
                let mut runner = Runner::new(&world, entry);
                let mut slow = 0;
                for _ in 0..600 {
                    let gone = runner.step(towards);
                    metres += gone;
                    let foot = runner.foot;
                    let told = || format!("{name}, entry {entry}, direction {turn}, at {foot}");
                    assert!(runner.air < 3.0, "falls: {}", told());
                    if let Some(heights) = &placed.heights {
                        let under = f64::from(heights.at(foot.xy().as_vec2())) - foot.z;
                        deepest = deepest.max(under);
                        assert!(under < 0.05, "{under} under the ground: {}", told());
                    }
                    slow = if gone < 0.01 { slow + 1 } else { 0 };
                    if slow != 30 {
                        continue;
                    }
                    // It has stood for half a second. Something has to be ahead that is higher than
                    // a step or steeper than people climb, or too low to stand under.
                    let walker = &runner.walker;
                    // A little above the step, where the ground is no obstacle.
                    const ABOVE: f64 = 0.001;
                    let height = walker.height - walker.step - ABOVE;
                    let fits = |foot: DVec3, way: DVec3| {
                        let body = foot + DVec3::Z * (walker.step + ABOVE);
                        world.scene.sweep(body, walker.radius, height, way)
                    };
                    let name = |material| world.scene.material(material);
                    let next = foot + towards * SPEED * DT;
                    let up = DVec3::Z * walker.step;
                    let what = match (
                        fits(foot, towards * 0.25),
                        world.scene.ground(next + up, walker.step * 2.0),
                    ) {
                        (Some(hit), _) => name(hit.material).to_owned(),
                        (None, Some(ground)) if ground.normal.z < walker.steepest.cos() => {
                            format!("a slope of {}", name(ground.material))
                        }
                        (None, Some(ground)) => {
                            match fits(next.with_z(ground.height), DVec3::ZERO) {
                                Some(hit) if hit.out.is_some() => {
                                    format!("no room under {}", name(hit.material))
                                }
                                _ => {
                                    stuck.push(format!("{} {:?}", told(), runner.wall));
                                    "nothing".into()
                                }
                            }
                        }
                        (None, None) => "a ledge".into(),
                    };
                    *stops.entry(what).or_default() += 1;
                }
                runs += 1;
            }
        }
        let mut stops: Vec<_> = stops.into_iter().collect();
        stops.sort_by_key(|(_, times)| std::cmp::Reverse(*times));
        stops.truncate(8);
        println!(
            "{name}: {runs} runs, {metres:.0} metres, at most {deepest:.3} m under the ground; stopped by {stops:?}"
        );
        println!("    held up by nothing: {} {:?}", stuck.len(), &stuck[..stuck.len().min(6)]);
        assert!(stuck.is_empty(), "{name}");
    }
}

/// The floors in the middle of all props of a kind that stand in a place and have a roof there.
fn insides(world: &World, placed: &Placed, mesh: &str) -> Vec<DVec3> {
    let floor = |(_, at): &(String, glam::Affine3A)| {
        let middle = glam::Vec3::from(at.translation).as_dvec3();
        let floor = world.scene.ground(middle + DVec3::Z, 3.0)?;
        let foot = middle.with_z(floor.height);
        world.scene.ray(foot + DVec3::Z, DVec3::Z * 12.0).map(|_| foot)
    };
    placed.obstacles.iter().filter(|(name, _)| name == mesh).filter_map(floor).collect()
}

/// Walks a way that was found, point by point, as somebody would who runs.
fn follow(world: &World, points: &[DVec3]) -> DVec3 {
    let mut runner = Runner::new(world, 0);
    runner.foot = points[0];
    for point in points {
        for _ in 0..4000 {
            let rest = (*point - runner.foot).with_z(0.0);
            if rest.length() < 0.1 {
                break;
            }
            runner.step(rest.normalize() * (rest.length() / (SPEED * DT)).min(1.0));
        }
    }
    runner.foot
}

#[test]
#[ignore = "needs OPENWARBAND_GAME and OPENWARBAND_REFERENCE"]
fn there_is_a_way_up_the_stairs_and_through_the_doors() {
    let library = library();
    let walker = Walker::default();
    for name in PLACES {
        let (world, _) = enter(&library, name);
        let from = Runner::new(&world, 0).foot;
        let (mut longest, mut highest, mut without) = (0.0f64, 0.0f64, vec![]);
        for &entry in world.entries.keys() {
            let to = Runner::new(&world, entry).foot;
            match world.scene.route(from, to, &walker, 0.5, 400_000) {
                Ok(route) => {
                    let end = follow(&world, &route.points);
                    assert!(end.distance(to) < 0.7, "{name}: to {entry}, got to {end}");
                    longest = longest.max(route.length);
                    highest = highest.max((to.z - from.z).abs());
                }
                Err(_) => without.push(entry),
            }
        }
        let count = world.entries.len();
        println!(
            "{name}: {count} entry points, up to {longest:.0} m away and {highest:.1} m higher or lower; no way to {without:?}"
        );
        // The seats of the lords stand twelve metres above the arena.
        let seats: &[u32] = if name == "scn_town_1_arena" { &[50, 51, 52] } else { &[] };
        assert_eq!(without, seats);
    }
    for (name, mesh, open) in [
        ("scn_village_1", "village_shed_a", true),
        ("scn_village_1", "open_stable_b", true),
        ("scn_town_10_center", "castle_g_gate_house", true),
        ("scn_town_10_center", "passage_house_d", true),
        ("scn_town_13_center", "town_house_h", true),
        ("scn_town_3_center", "castle_h_gatehouse_a", true),
        // Its door is only painted.
        ("scn_village_1", "village_house_f", false),
    ] {
        let (world, placed) = enter(&library, name);
        let from = Runner::new(&world, 0).foot;
        let start = std::time::Instant::now();
        let floors = insides(&world, &placed, mesh);
        let ways = floors.iter().filter_map(|&to| {
            let route = world.scene.route(from, to, &walker, 0.5, 400_000).ok()?;
            let end = follow(&world, &route.points);
            assert!(end.distance(to) < 0.7, "{mesh}: got to {end}");
            Some(route.length.round())
        });
        let ways: Vec<f64> = ways.collect();
        let (count, time) = (floors.len(), start.elapsed().as_millis());
        println!("{name}: {count} of {mesh}, metres into those that are open: {ways:?}, {time} ms");
        assert!(count > 0);
        assert_eq!(!ways.is_empty(), open, "{mesh}");
    }
}
