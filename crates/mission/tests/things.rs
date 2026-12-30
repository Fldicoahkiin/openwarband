//! What stands in a scene and moves.

use glam::{Vec2, Vec3, Vec3Swizzles};
use openwarband_mission::{
    Able, Actions, Arrival, Frame, Gear, Ground, Kind, Mission, Occurs, Origin, PropKind, Rulebook,
    STEP, Side, Sort, Touch,
};
use std::{cell::Cell, sync::Arc};

/// A platform four metres wide, the only thing there, at this height. Around it there is level ground.
struct Lift(Cell<f32>);

impl Ground for Lift {
    fn walk(&self, foot: Vec3, _: f32, way: Vec3) -> Vec3 {
        let to = foot + way;
        let floor = if to.xy().length() < 2.0 { self.0.get() } else { 0.0 };
        to.with_z(floor.max(to.z - 0.15))
    }

    fn touches(&self, from: Vec3, to: Vec3) -> Option<Touch> {
        let on = from.xy().length() < 2.0;
        let floor = if on { self.0.get() } else { 0.0 };
        let hits = from.z >= floor && to.z < floor;
        let thing = on.then_some(0);
        hits.then_some(Touch { at: from.with_z(floor), normal: Vec3::Z, thing })
    }

    fn terrain(&self, _: Vec2) -> Option<f32> {
        Some(0.0)
    }
}

#[test]
fn whoever_stands_on_a_platform_goes_with_it() {
    let table = openwarband_module::read("actions.txt", "0\n".into()).unwrap();
    let rules = Rulebook::new(Actions::new(&table).unwrap(), vec![]);
    let mut mission = Mission::new(Arc::new(rules), 0, 0);
    let platform = mission.put_thing(Sort::Prop, -1, Frame::default()).unwrap();
    for at in [Vec3::X, Vec3::X * 5.0] {
        let who = Arrival {
            kind: Kind::Human,
            origin: Origin { troop: 0, party: -1, entry: 0, dna: 0 },
            able: Able::default(),
            at: Frame::upright(at, 0.0),
            health: 50.0,
            side: Side::default(),
            gear: Gear::default(),
            scale: 1.0,
        };
        let id = mission.arrive(who).unwrap();
        mission.agents.minds[id].steered = true;
    }
    // Two metres up, and a quarter around, in a second.
    let to = Frame::upright(Vec3::Z * 2.0, std::f32::consts::FRAC_PI_2);
    mission.send_thing(platform, to, 1.0, 0.0);
    let ground = Lift(Cell::new(0.0));
    for _ in 0..70 {
        mission.step(&ground);
        ground.0.set(mission.things.get(platform).unwrap().at.at.z);
    }
    let [on, beside] = [0, 1].map(|id| mission.agents.bodies[id].at);
    assert!(on.distance(Vec3::new(0.0, 1.0, 2.0)) < 1e-3, "{on}");
    assert_eq!(beside, Vec3::X * 5.0);
}

/// A door across the way at Y 1, which is thing 0.
struct Doorway;

impl Ground for Doorway {
    fn walk(&self, foot: Vec3, _: f32, _: Vec3) -> Vec3 {
        foot
    }

    fn touches(&self, from: Vec3, to: Vec3) -> Option<Touch> {
        let share = (1.0 - from.y) / (to.y - from.y);
        let at = from.lerp(to, share);
        (0.0..=1.0).contains(&share).then_some(Touch { at, normal: Vec3::NEG_Y, thing: Some(0) })
    }

    fn terrain(&self, _: Vec2) -> Option<f32> {
        None
    }
}

#[test]
fn somebody_uses_the_door_that_he_looks_at_for_as_long_as_it_takes() {
    let table = openwarband_module::read("actions.txt", "0\n".into()).unwrap();
    let mut rules = Rulebook::new(Actions::new(&table).unwrap(), vec![]);
    // A second of use.
    rules.props = vec![PropKind { flags: 1 << 28, usable: true, ..PropKind::default() }];
    let mut mission = Mission::new(Arc::new(rules), 0, 0);
    mission.put_thing(Sort::Prop, 0, Frame::upright(Vec3::Y, 0.0)).unwrap();
    let who = Arrival {
        kind: Kind::Human,
        origin: Origin { troop: 0, party: -1, entry: 0, dna: 0 },
        able: Able::default(),
        at: Frame::default(),
        health: 50.0,
        side: Side::default(),
        gear: Gear::default(),
        scale: 1.0,
    };
    let id = mission.arrive(who).unwrap();
    mission.agents.minds[id].steered = true;
    let hold = |mission: &mut Mission, uses: bool, seconds: f32| {
        mission.agents.controls[id].uses = uses;
        (0..(seconds / STEP).round() as usize).for_each(|_| mission.step(&Doorway));
        mission.take_occurs()
    };
    assert_eq!(hold(&mut mission, true, 0.5), [(0, Occurs::Begins(id))]);
    assert_eq!(hold(&mut mission, false, 0.1), [(0, Occurs::Stops(id))]);
    let used = [(0, Occurs::Begins(id)), (0, Occurs::Used(id))];
    // Once, however long he holds the key.
    assert_eq!(hold(&mut mission, true, 3.0), used);
    assert_eq!(hold(&mut mission, false, 0.1), []);
    // Not while it rests, and not from behind.
    let later = mission.time + 1.0;
    mission.things.change(0, |door| door.usable_at = later);
    assert_eq!(hold(&mut mission, true, 0.5), []);
    // What the scene has and the list does not is nothing that he could use.
    let mut empty = mission.clone();
    empty.things = Default::default();
    hold(&mut empty, false, 0.1);
    assert_eq!(hold(&mut empty, true, 0.1), []);
    mission.agents.controls[id].look.x = std::f32::consts::PI;
    hold(&mut mission, false, 1.0);
    assert_eq!(hold(&mut mission, true, 0.5), []);
}
