//! A fight with the tables, movements and bodies of the original. `OPENWARBAND_GAME` names its folder.

use glam::Vec3;
use openwarband_assets::Library;
use openwarband_mission::{
    Arrival, FIGHTING, Fighting, Frame, Gear, Ground, Item, Kind, Level, Mission, Origin, Rulebook,
    STEP, Side, Touch, Way,
};
use openwarband_module::Settings;
use openwarband_table::Parameters;
use std::{path::PathBuf, sync::Arc};

/// Strikes of all four ways with these weapons, at somebody without armor who stands still, from so many
/// metres away: which bone each of them hits.
#[test]
#[ignore = "needs OPENWARBAND_GAME"]
fn weapons_of_the_original_hit_where_they_should() {
    let game: PathBuf = std::env::var_os("OPENWARBAND_GAME").expect("OPENWARBAND_GAME").into();
    let module = game.join("Modules/Native");
    let library = Library::open(&game, "Native").unwrap();
    let rules = Rulebook::open(&game, "Native", &library).unwrap();
    let rules = Arc::new(rules);

    let mut parameters = Parameters::of(&FIGHTING);
    let settings = Settings::read(&std::fs::read(module.join("module.ini")).unwrap());
    assert!(settings.tune("module.ini", "Native", &mut parameters).is_empty());
    assert_eq!(Fighting::of(&parameters), Fighting::default());

    let hit = |weapon: Option<&str>, way: Way, far: f32| {
        let mut mission = Mission::new(rules.clone(), 0, 0);
        for team in 0..2 {
            let mut gear = Gear::default();
            let wanted = weapon.filter(|_| team == 0);
            gear.items[0] = wanted.map(|name| {
                let kind = rules.items.iter().position(|kind| kind.id == name).expect(name);
                Item::new(&rules.items, kind as u32, 0)
            });
            let yaw = if team == 0 { 0.0 } else { std::f32::consts::PI };
            let who = Arrival {
                kind: Kind::Human,
                origin: Origin { troop: 1, party: -1, entry: 0, dna: 0 },
                able: Default::default(),
                at: Frame::upright(Vec3::Y * far * team as f32, yaw),
                health: 1000.0,
                side: Side { team, group: team, ..Side::default() },
                gear,
                scale: 1.0,
            };
            let id = mission.arrive(who).unwrap();
            mission.agents.minds[id].steered = true;
        }
        if weapon.is_some() {
            mission.hold(0, Some(0));
        }
        mission.set_relation(0, 1, -1);
        mission.agents.controls[0].attack = Some(way);
        for n in 0..(3.0 / STEP) as usize {
            if n == (1.0 / STEP) as usize {
                mission.agents.controls[0].attack = None;
            }
            mission.step(&Level);
            if let Some(blow) = mission.take_blows().first() {
                let when = mission.agents.doing[0].channels[1].progress;
                return Some((blow.bone, blow.at.z, blow.raw, when));
            }
        }
        None
    };
    // Not every weapon can strike every way.
    let can = |weapon: Option<&str>, way: Way| {
        let kind = weapon.and_then(|name| rules.items.iter().find(|kind| kind.id == name));
        let bits = [0x111, 0x444, 0x888, 0x222][way as usize];
        kind.is_none_or(|kind| kind.capabilities & bits != 0)
    };
    let mut wrong = vec![];
    for (weapon, near, beyond) in [
        (Some("itm_sword_medieval_a"), 1.0, 2.6),
        (Some("itm_two_handed_axe"), 1.1, 2.8),
        (Some("itm_quarter_staff"), 1.2, 3.2),
        (None, 0.75, 2.0),
    ] {
        for way in Way::ALL.into_iter().filter(|way| can(weapon, *way)) {
            let name = weapon.unwrap_or("fists");
            // These two are blows with the left hand, which never hits anybody.
            let is_left = weapon.is_none() && matches!(way, Way::Thrust | Way::Left);
            match hit(weapon, way, near) {
                Some(_) if is_left => wrong.push(format!("{name} {way:?} hits with the left hand")),
                None if is_left => (),
                Some((bone, height, raw, when)) => {
                    println!(
                        "{name} {way:?}: bone {bone}, {height:.2} m, {raw} points, at {when:.2}"
                    );
                    // Above the knees, and with some damage.
                    if !(0.5..2.0).contains(&height) || raw <= 0.0 {
                        wrong.push(format!("{name} {way:?} at {height} m with {raw}"));
                    }
                }
                None => wrong.push(format!("{name} {way:?} does not hit")),
            }
            if hit(weapon, way, beyond).is_some() {
                wrong.push(format!("{name} {way:?} hits from {beyond} m"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Level ground with a wall across Y 5 that is so high.
struct Wall(f32);

impl Ground for Wall {
    fn walk(&self, foot: Vec3, radius: f32, way: Vec3) -> Vec3 {
        Level.walk(foot, radius, way)
    }

    fn touches(&self, from: Vec3, to: Vec3) -> Option<Touch> {
        let at = from.lerp(to, (5.0 - from.y) / (to.y - from.y));
        let stops = (from.y < 5.0) != (to.y < 5.0) && at.z < self.0;
        stops.then_some(Touch { at, normal: Vec3::NEG_Y, thing: None })
    }

    fn terrain(&self, at: glam::Vec2) -> Option<f32> {
        Level.terrain(at)
    }
}

#[test]
#[ignore = "needs OPENWARBAND_GAME"]
fn somebody_looks_from_his_head_over_a_wall() {
    let game: PathBuf = std::env::var_os("OPENWARBAND_GAME").expect("OPENWARBAND_GAME").into();
    let library = Library::open(&game, "Native").unwrap();
    let rules = Arc::new(Rulebook::open(&game, "Native", &library).unwrap());
    let sees = |high: f32, saddle: bool, yaw: f32| {
        let mut mission = Mission::new(rules.clone(), 0, 0);
        mission.set_relation(0, 1, -1);
        for (team, kind, at) in [
            (0, Kind::Human, Vec3::ZERO),
            (1, Kind::Human, Vec3::Y * 10.0),
            (-1, Kind::Horse, Vec3::ZERO),
        ] {
            let who = Arrival {
                kind,
                origin: Origin { troop: 1, party: -1, entry: 0, dna: 0 },
                able: Default::default(),
                at: Frame::upright(at, if team == 0 { yaw } else { 0.0 }),
                health: 50.0,
                side: Side { team, group: team, ..Side::default() },
                gear: Gear::default(),
                scale: 1.0,
            };
            if kind == Kind::Human || saddle {
                let id = mission.arrive(who).unwrap();
                mission.agents.minds[id].steered = team != 0;
            }
        }
        if saddle {
            mission.agents.mount(0, Some(2));
        }
        // He breathes, and moves his head.
        (0..120).for_each(|_| mission.step(&Wall(high)));
        mission.agents.minds[0].alarmed
    };
    // The bone is about 1.54 metres high, and the eyes are 0.2 above it. Both of them look over the wall.
    assert!(sees(1.68, false, 0.0) && !sees(1.8, false, 0.0));
    // From a horse he looks down to the other one, who stands as far behind the wall as he before it.
    assert!(sees(1.9, true, 0.0) && !sees(2.5, true, 0.0));
    // His face looks away.
    assert!(!sees(0.0, false, std::f32::consts::PI));
}

/// Fifteen men charge one who stands still, as in "A crowd against one man" in `docs/measurements.md`.
#[test]
#[ignore = "needs OPENWARBAND_GAME"]
fn a_crowd_presses_on_one_man_about_as_in_the_original() {
    let game: PathBuf = std::env::var_os("OPENWARBAND_GAME").expect("OPENWARBAND_GAME").into();
    let library = Library::open(&game, "Native").unwrap();
    let rules = Arc::new(Rulebook::open(&game, "Native", &library).unwrap());
    let middle = |mut all: Vec<f32>| {
        all.sort_by(f32::total_cmp);
        all.get(all.len() / 2).copied().unwrap_or(f32::NAN)
    };
    for (name, count, around) in
        [("15 ahead", 15, false), ("15 around", 15, true), ("30 ahead", 30, false)]
    {
        let mut mission = Mission::new(rules.clone(), 0, 0);
        for n in 0..=count {
            let mut gear = Gear::default();
            let things = ["itm_sword_medieval_b", "itm_tab_shield_kite_b"];
            for (place, name) in gear.items.iter_mut().zip(things) {
                let kind = rules.items.iter().position(|kind| kind.id == name).expect(name);
                *place = Some(Item::new(&rules.items, kind as u32, 0));
            }
            let m = n as f32 - 1.0;
            let at = match (n, around) {
                (0, _) => Vec3::ZERO,
                (_, false) => Vec3::new((m % 8.0) * 1.2 - 4.2, 15.0 + (m / 8.0).floor() * 1.2, 0.0),
                (_, true) => {
                    let (x, y) = (m / count as f32 * std::f32::consts::TAU).sin_cos();
                    Vec3::new(x, y, 0.0) * 15.0
                }
            };
            let team = i32::from(n > 0);
            let who = Arrival {
                kind: Kind::Human,
                origin: Origin { troop: 1, party: -1, entry: 0, dna: n as u32 },
                able: Default::default(),
                at: Frame::upright(at, std::f32::consts::PI),
                health: 1e6,
                side: Side { team, group: team, ..Side::default() },
                gear,
                scale: 1.0,
            };
            let id = mission.arrive(who).unwrap();
            mission.agents.minds[id].steered = n == 0;
        }
        let (mut near, mut nearer, mut gaps, mut strikes, mut open) =
            (vec![], vec![], vec![], vec![], vec![]);
        let mut hits = 0;
        for step in 0..(34.0 / STEP) as usize {
            mission.step(&Level);
            for blow in mission.take_blows() {
                mission.strike(&blow, blow.damage);
                hits += 1;
            }
            if step < (8.0 / STEP) as usize || step % 3 != 0 {
                continue;
            }
            let at = |id: usize| mission.agents.bodies[id].at;
            let far: Vec<f32> = (1..=count).map(|id| at(id).distance(at(0))).collect();
            let within = |most: f32| far.iter().filter(|far| **far < most).count() as f32;
            nearer.push(within(1.5));
            near.push(within(3.0));
            for id in (1..=count).filter(|id| far[id - 1] < 3.0) {
                let others = (1..=count).filter(|other| *other != id);
                gaps.push(others.map(|other| at(id).distance(at(other))).fold(f32::MAX, f32::min));
            }
            let doing =
                |id: &usize| mission.agents.doing[*id].attack != openwarband_mission::Attack::None;
            strikes.push((1..=count).filter(doing).count() as f32);
            let mut angles: Vec<f32> = (1..=count)
                .filter(|id| far[id - 1] < 3.0)
                .map(|id| (at(id) - at(0)).x.atan2((at(id) - at(0)).y).to_degrees())
                .collect();
            angles.sort_by(f32::total_cmp);
            let wide = angles.windows(2).map(|pair| pair[1] - pair[0]);
            let last = angles.first().zip(angles.last()).map(|(a, b)| a + 360.0 - b);
            open.push(wide.chain(last).fold(0.0, f32::max));
        }
        let (nearer, near, gaps, open) = (middle(nearer), middle(near), middle(gaps), middle(open));
        let striking = middle(strikes);
        println!(
            "{name}: {nearer} within 1.5 m and {near} within 3 m, {gaps:.2} m apart, {striking} strike at once, {open:.0} degrees are free, {hits} hits"
        );
        // Whoever comes from the front stays there, and many strike at once.
        assert!(if around { open < 90.0 } else { open > 150.0 }, "{name}");
        assert!(striking >= 4.0 && gaps > 0.6, "{name}");
    }
}

/// A knight on a courser against somebody who stands still: how often he comes by, and how often he hits.
#[test]
#[ignore = "needs OPENWARBAND_GAME"]
fn a_knight_strikes_while_he_gallops_past() {
    let game: PathBuf = std::env::var_os("OPENWARBAND_GAME").expect("OPENWARBAND_GAME").into();
    let library = Library::open(&game, "Native").unwrap();
    let rules = Arc::new(Rulebook::open(&game, "Native", &library).unwrap());
    let item = |name: &str| {
        let kind = rules.items.iter().position(|kind| kind.id == name).expect(name);
        Item::new(&rules.items, kind as u32, 0)
    };
    for weapon in ["itm_sword_medieval_b", "itm_lance", "itm_military_hammer"] {
        let mut mission = Mission::new(rules.clone(), 0, 0);
        let mut add = |kind: Kind, team: i32, at: Vec3, things: &[(usize, &str)]| {
            let mut gear = Gear::default();
            things.iter().for_each(|(place, name)| gear.items[*place] = Some(item(name)));
            let who = Arrival {
                kind,
                origin: Origin { troop: 1, party: -1, entry: 0, dna: 3 },
                able: Default::default(),
                at: Frame::upright(at, 0.0),
                health: 1e6,
                side: Side { team, group: team, ..Side::default() },
                gear,
                scale: 1.0,
            };
            mission.arrive(who).unwrap()
        };
        let knight = add(Kind::Human, 0, Vec3::ZERO, &[(0, weapon)]);
        let horse = add(Kind::Horse, -1, Vec3::ZERO, &[(8, "itm_courser")]);
        let enemy = add(Kind::Human, 1, Vec3::Y * 40.0, &[]);
        mission.agents.mount(knight, Some(horse));
        mission.take_up_arms(knight);
        mission.agents.minds[enemy].steered = true;
        let (mut near, mut passes, mut strikes, mut charges) = (false, 0, vec![], 0);
        for _ in 0..(60.0 / STEP) as usize {
            mission.step(&Level);
            for blow in mission.take_blows() {
                mission.strike(&blow, blow.damage);
                match blow.horse {
                    Some(_) => charges += 1,
                    None => strikes.push(blow.raw.round()),
                }
            }
            let far = mission.agents.frame(knight).at.distance(mission.agents.bodies[enemy].at);
            if !near && far < 4.0 {
                (near, passes) = (true, passes + 1);
            } else if far > 10.0 {
                near = false;
            }
        }
        println!("{weapon}: {passes} passes, strikes {strikes:?}, run into {charges} times");
        assert!(passes >= 6 && strikes.len() * 2 >= passes, "{weapon}");
    }
}
