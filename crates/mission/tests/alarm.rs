//! What alarms somebody, and when he takes a weapon into his hand.

use glam::{Vec2, Vec3};
use openwarband_mission::{
    Actions, AgentId, Arrival, Frame, Gear, Ground, Item, ItemKind, Kind, Level, Mission, Origin,
    Rulebook, STEP, Side, Touch, behavior,
};
use std::{cell::Cell, f32::consts::PI, sync::Arc};

/// Two swords, of which the second one hurts more, a bow and arrows.
const ITEMS: &str = "itemsfile version 3
4
 itm_sword Sword Swords 1 sword 0 2 4 100 0 1.5 100 0 0 0 0 0 100 0 100 0 20 28 
 0
0
 itm_better Sword Swords 1 sword 0 2 4 100 0 1.5 100 0 0 0 0 0 100 0 100 0 20 40 
 0
0
 itm_bow Bow Bows 1 bow 0 8 4096 100 0 1.0 100 0 0 0 0 0 100 52 0 0 271 0 
 0
0
 itm_arrows Arrows Arrows 1 arrow 0 5 0 100 0 3.0 100 0 0 0 0 0 0 0 95 3 257 0 
 0
0
";
const SWORD: u32 = 0;
const BETTER: u32 = 1;
const BOW: u32 = 2;
const ARROWS: u32 = 3;

fn mission() -> Mission {
    let table = |file: &str, text: &str| openwarband_module::read(file, text.into()).unwrap();
    let actions = Actions::new(&table("actions.txt", "0\n")).unwrap();
    let items = ItemKind::all(&table("item_kinds1.txt", ITEMS));
    let mut mission = Mission::new(Arc::new(Rulebook::new(actions, items)), 0, 0);
    mission.set_relation(0, 1, -1);
    mission.set_relation(0, 2, 0);
    mission
}

/// Lets somebody of a team come who looks in a direction.
fn come(mission: &mut Mission, team: i32, at: Vec3, yaw: f32, things: &[u32]) -> AgentId {
    let mut gear = Gear::default();
    for (place, kind) in gear.items.iter_mut().zip(things) {
        *place = Some(Item::new(&mission.rules.items, *kind, 0));
    }
    let who = Arrival {
        kind: Kind::Human,
        origin: Origin { troop: 1, party: -1, entry: 0, dna: 0 },
        able: Default::default(),
        at: Frame::upright(at, yaw),
        health: 50.0,
        side: Side { team, group: team, ..Side::default() },
        gear,
        scale: 1.0,
    };
    mission.arrive(who).unwrap()
}

fn go(mission: &mut Mission, ground: &dyn Ground, seconds: f32) {
    (0..(seconds / STEP) as usize).for_each(|_| mission.step(ground));
}

/// Level ground with a wall across Y 5, that counts who asks for it.
#[derive(Default)]
struct Wall(Cell<usize>);

impl Ground for Wall {
    fn walk(&self, foot: Vec3, radius: f32, way: Vec3) -> Vec3 {
        Level.walk(foot, radius, way)
    }

    fn touches(&self, from: Vec3, to: Vec3) -> Option<Touch> {
        self.0.set(self.0.get() + 1);
        let wall = Touch { at: to.with_y(5.0), normal: Vec3::NEG_Y, thing: None };
        ((from.y < 5.0) != (to.y < 5.0)).then_some(wall).or_else(|| Level.touches(from, to))
    }

    fn terrain(&self, at: Vec2) -> Option<f32> {
        Level.terrain(at)
    }
}

#[test]
fn an_enemy_whom_somebody_sees_alarms_him() {
    // He looks along Y. The other one stands still and looks away.
    let alarms = |team: i32, at: Vec3, ground: &dyn Ground| {
        let mut mission = mission();
        let guard = come(&mut mission, 0, Vec3::ZERO, 0.0, &[SWORD]);
        let other = come(&mut mission, team, at, 0.0, &[]);
        mission.agents.minds[other].steered = true;
        go(&mut mission, ground, 0.1);
        mission.agents.minds[guard].alarmed
    };
    assert!(alarms(1, Vec3::Y * 299.0, &Level) && !alarms(1, Vec3::Y * 301.0, &Level));
    // At his side as well, but not behind him unless he is very close.
    assert!(alarms(1, Vec3::X * 20.0, &Level));
    assert!(!alarms(1, Vec3::Y * -3.0, &Level) && alarms(1, Vec3::Y * -1.5, &Level));
    let wall = Wall::default();
    assert!(!alarms(1, Vec3::Y * 20.0, &wall) && alarms(1, Vec3::Y * 4.0, &wall));
    // Neither friends nor those who are no enemies.
    assert!(!alarms(0, Vec3::Y * 20.0, &Level) && !alarms(2, Vec3::Y * 20.0, &Level));
}

#[test]
fn he_looks_around_many_times_a_second_and_makes_up_his_mind_at_once() {
    for level in [0, 30] {
        let mut mission = mission();
        let guard = come(&mut mission, 0, Vec3::ZERO, 0.0, &[SWORD]);
        mission.agents.minds[guard].level = level;
        // Long after the last time that he thought of what to do.
        go(&mut mission, &Level, 3.0);
        let other = come(&mut mission, 1, Vec3::Y * 30.0, 0.0, &[]);
        mission.agents.minds[other].steered = true;
        let quiet = (0..60).take_while(|_| {
            mission.step(&Level);
            !mission.agents.minds[guard].alarmed
        });
        let waited = (quiet.count() + 1) as f32 * STEP;
        // Somebody of level 0 waits for 0.14 seconds at most, and one of level 30 for 0.125.
        assert!(waited < if level == 0 { 0.16 } else { 0.145 }, "{level}: {waited}");
        let mind = &mission.agents.minds[guard];
        assert_eq!((mind.behavior, mind.behavior_target), (behavior::MELEE, Some(other)));
    }
}

#[test]
fn he_looks_around_more_often_the_better_soldiers_are() {
    let looks = [0, 1, 2].map(|ease| {
        let mut mission = mission();
        mission.ease = ease;
        let guard = come(&mut mission, 0, Vec3::ZERO, 0.0, &[]);
        mission.agents.minds[guard].level = 30;
        let other = come(&mut mission, 1, Vec3::Y * 20.0, 0.0, &[]);
        mission.agents.minds[other].steered = true;
        let wall = Wall::default();
        go(&mut mission, &wall, 30.0);
        30.0 / wall.0.get() as f32
    });
    // Every 0.07 seconds on average, and 0.02 more for each step. A step of the mission takes a while itself.
    let [best, middle, worst] = looks;
    assert!((0.07..0.08).contains(&best), "{looks:?}");
    assert!((best + 0.015..best + 0.025).contains(&middle), "{looks:?}");
    assert!((best + 0.035..best + 0.045).contains(&worst), "{looks:?}");
}

#[test]
fn nothing_limits_how_many_a_thousand_people_look_at() {
    let goes = |people: usize, looks: usize| {
        let mut mission = mission();
        mission.thinking.looks = looks;
        for n in 0..people {
            let (team, place) = ((n % 2) as i32, n / 2);
            let side = if team == 0 { -1.0 } else { 1.0 };
            let along = 5.0 + side * (6.0 + (place / 50) as f32);
            let at = Vec3::new((place % 50) as f32 - 25.0, along, 0.0);
            come(&mut mission, team, at, if team == 0 { 0.0 } else { PI }, &[SWORD]);
        }
        // A wall hides all of them from each other, so that they look at each other all the time. Then it is gone.
        go(&mut mission, &Wall::default(), 0.5);
        assert!(mission.agents.minds.iter().all(|mind| !mind.alarmed));
        go(&mut mission, &Level, 0.5);
        mission.thinking.looks = 0;
        mission
    };
    assert!(goes(1000, 1) == goes(1000, usize::MAX));
    assert!(goes(1002, 1) != goes(1002, usize::MAX));
}

#[test]
fn he_finds_the_only_enemy_whom_he_can_see_among_all_the_others() {
    let mut mission = mission();
    let guard = come(&mut mission, 0, Vec3::ZERO, 0.0, &[]);
    // Seven thousand stand behind the wall, and one before it, farther away than all of them.
    for n in 0..7000 {
        let at = Vec3::new((n % 100) as f32 - 50.0, 6.0 + (n / 100) as f32, 0.0);
        let other = come(&mut mission, 1, at, 0.0, &[]);
        mission.agents.minds[other].steered = true;
    }
    let last = come(&mut mission, 1, Vec3::X * 200.0, 0.0, &[]);
    mission.agents.minds[last].steered = true;
    mission.agents.bodies.iter_mut().for_each(|body| body.fixed = true);
    let wall = Wall::default();
    let mut steps = 0;
    while !mission.agents.minds[guard].alarmed {
        let before = wall.0.get();
        mission.step(&wall);
        steps += 1;
        // He takes several steps for them, so that no step takes long.
        assert!(wall.0.get() - before <= 2000 && steps < 20, "{} in step {steps}", wall.0.get());
    }
    assert!(steps >= 4, "{steps}");
}

#[test]
fn friends_alarm_each_other_although_nobody_gets_done_with_looking() {
    let mut mission = mission();
    mission.thinking.looks = 1;
    let guards: Vec<_> =
        (0..200).map(|n| come(&mut mission, 0, Vec3::X * n as f32 * 9.0, 0.0, &[])).collect();
    for n in 0..200 {
        let at = Vec3::new(n as f32 * 9.0, 20.0, 0.0);
        let other = come(&mut mission, 1, at, 0.0, &[]);
        mission.agents.minds[other].steered = true;
    }
    let wall = Wall::default();
    go(&mut mission, &wall, 1.0);
    assert!(guards.iter().all(|guard| !mission.agents.minds[*guard].alarmed));
    mission.agents.minds[guards[0]].alarmed = true;
    // Each of them hears it from the one before him, within the 0.14 seconds until he looks around again.
    go(&mut mission, &wall, 199.0 * 0.16);
    assert!(guards.iter().all(|guard| mission.agents.minds[*guard].alarmed));
}

#[test]
fn the_alarm_goes_from_friend_to_friend_within_ten_metres() {
    let mut mission = mission();
    let guards = [0.0, 9.0, 18.0, 27.0, 38.0];
    let guards = guards.map(|x| come(&mut mission, 0, Vec3::X * x, 0.0, &[]));
    let other = come(&mut mission, 2, Vec3::X * 4.0, 0.0, &[]);
    mission.agents.minds[guards[0]].alarmed = true;
    go(&mut mission, &Level, 5.0);
    let alarmed = guards.map(|guard| mission.agents.minds[guard].alarmed);
    assert_eq!(alarmed, [true, true, true, true, false]);
    assert!(!mission.agents.minds[other].alarmed);
}

#[test]
fn whoever_is_not_alarmed_only_goes_where_a_script_sends_him() {
    let mut mission = mission();
    let guard = come(&mut mission, 0, Vec3::ZERO, PI, &[SWORD]);
    let other = come(&mut mission, 1, Vec3::Y * 30.0, 0.0, &[]);
    mission.agents.minds[other].steered = true;
    mission.order(0, 9, 0);
    go(&mut mission, &Level, 3.0);
    let state = |mission: &Mission| {
        let mind = &mission.agents.minds[guard];
        (mind.behavior, mind.alarmed, mission.agents.gear[guard].held[0])
    };
    assert_eq!(state(&mission), (behavior::IDLE, false, None));
    assert!(mission.agents.bodies[guard].at.length() < 0.01);
    // On this way the other one stays behind him.
    mission.agents.minds[guard].goes = Some(Frame::upright(Vec3::Y * -5.0, PI));
    mission.agents.minds[guard].rethinks = true;
    go(&mut mission, &Level, 0.1);
    assert_eq!(state(&mission), (behavior::GO_TO_POS, false, None));
}

#[test]
fn somebody_takes_a_weapon_when_he_begins_to_fight_and_never_puts_it_away() {
    let mut mission = mission();
    let archer = come(&mut mission, 0, Vec3::ZERO, 0.0, &[SWORD, BOW, ARROWS]);
    mission.agents.minds[archer].alarmed = true;
    // His place is where he stands.
    mission.order(0, 9, 0);
    let held = |mission: &Mission| mission.held(archer).map(|item| item.kind);
    go(&mut mission, &Level, 40.0);
    assert_eq!(held(&mission), None);
    mission.order(0, 9, 2);
    let enemy = come(&mut mission, 1, Vec3::Y * 60.0, 0.0, &[]);
    mission.agents.minds[enemy].steered = true;
    go(&mut mission, &Level, 1.0);
    assert_eq!(held(&mission), Some(BOW));
    let before = mission.agents.bodies[archer].at + Vec3::Y * 1.5;
    mission.agents.put(enemy, Frame::upright(before, 0.0));
    go(&mut mission, &Level, 2.0);
    assert_eq!(held(&mission), Some(SWORD));
    // Without an enemy he takes what is best from afar, and then does not put it away any more.
    mission.hurt(enemy, 1000.0, false);
    mission.order(0, 9, 0);
    go(&mut mission, &Level, 40.0);
    assert_eq!(held(&mission), Some(BOW));
}

#[test]
fn while_he_fights_he_looks_for_a_better_weapon_every_ten_to_thirty_seconds() {
    let mut waits = vec![];
    for seed in 0..20 {
        let mut mission = mission();
        mission.seed = seed;
        let soldier = come(&mut mission, 0, Vec3::ZERO, 0.0, &[SWORD]);
        // The other one is too far away to be reached.
        let enemy = come(&mut mission, 1, Vec3::Y * 290.0, 0.0, &[]);
        mission.agents.minds[enemy].steered = true;
        go(&mut mission, &Level, 1.0);
        mission.agents.bodies[soldier].fixed = true;
        assert_eq!(mission.held(soldier).unwrap().kind, SWORD);
        mission.agents.gear[soldier].items[1] = Some(Item::new(&mission.rules.items, BETTER, 0));
        let has = |mission: &Mission| mission.held(soldier).is_some_and(|own| own.kind == BETTER);
        let waited = (0..).take_while(|_| {
            mission.step(&Level);
            !has(&mission)
        });
        waits.push(waited.count() as f32 * STEP);
    }
    // He also has to think of it, which he does twice a second.
    assert!(waits.iter().all(|wait| (8.9..31.0).contains(wait)), "{waits:?}");
    let [least, most] = [f32::min, f32::max].map(|of| waits.iter().copied().reduce(of).unwrap());
    assert!(least < 15.0 && most > 23.0, "{waits:?}");
}
