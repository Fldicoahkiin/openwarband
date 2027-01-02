//! What stands in a scene and moves.

use glam::{Mat3, Vec2, Vec3, Vec3Swizzles};
use openwarband_assets as assets;
use openwarband_mission::{
    Able, Actions, Arrival, Clips, Figure, Footing, Frame, Gear, Ground, Item, ItemKind, Kind,
    Mission, Occurs, Origin, PropKind, Rulebook, STEP, Side, Skeleton, Sort, Touch, Walk, Way,
};
use std::{cell::Cell, sync::Arc};

/// A platform four metres wide, the only thing there, at this height. Around it there is level ground.
struct Lift(Cell<f32>);

impl Ground for Lift {
    fn walk(&self, walk: &Walk) -> Footing {
        let to = walk.foot + walk.way;
        let floor = if to.xy().length() < 2.0 { self.0.get() } else { 0.0 };
        Footing::level(to.with_z(floor.max(to.z - 0.15)))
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
    fn walk(&self, walk: &Walk) -> Footing {
        Footing::level(walk.foot)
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

#[test]
fn a_door_feels_blows_that_come_soon_after_each_other_less() {
    const ITEMS: &str = "itemsfile version 3\n2\n itm_sword Sword Swords 1 sword 0 2 4 100 0 1.5 100 0 0 0 0 0 100 0 100 0 0 28 \n 0\n0\n itm_ram Ram Rams 1 ram 0 67108866 4 100 0 1.5 100 0 0 0 0 0 100 0 100 0 0 28 \n 0\n0\n";
    const ACTIONS: &str = "2\n ready_slashright_onehanded 0 69206026  1\n  0.35 clip 0 30 0 0 0.0 0.0 0.0 0.0 \n release_slashright_onehanded 0 35651594  1\n  0.6 clip 0 30 0 0 0.0 0.0 0.0 0.0 \n";
    let table = |file: &str, text: &str| openwarband_module::read(file, text.into()).unwrap();
    let blows = |kind: u32, team: i32| {
        let actions = Actions::new(&table("actions.txt", ACTIONS)).unwrap();
        let items = ItemKind::all(&table("item_kinds1.txt", ITEMS));
        let mut rules = Rulebook::new(actions, items);
        rules.props = vec![PropKind { notices: true, ..PropKind::default() }];
        // His hand is two metres up, and a little before the door.
        let bone = |n: usize| assets::Bone {
            name: format!("bone {n}"),
            parent: (n > 0).then_some(0),
            axes: Mat3::IDENTITY.to_cols_array(),
            position: if n == 0 { [0.0, 0.5, 2.0] } else { [0.0; 3] },
        };
        let bones = assets::Skeleton::new("skel".into(), (0..20).map(bone).collect()).unwrap();
        rules.figure = Some(Figure {
            skeleton: Skeleton::new(&bones),
            clips: Arc::new(Clips::default()),
            capsules: vec![],
            items: [14, 19],
            foot: None,
            head: None,
        });
        let mut mission = Mission::new(Arc::new(rules), 0, 0);
        let door = mission.put_thing(Sort::Prop, 0, Frame::upright(Vec3::Y, 0.0)).unwrap();
        mission.things.change(door, |own| own.team = team);
        let mut gear = Gear::default();
        gear.items[0] = Some(Item::new(&mission.rules.items, kind, 0));
        for _ in 0..2 {
            let who = Arrival {
                kind: Kind::Human,
                origin: Origin { troop: 0, party: -1, entry: 0, dna: 0 },
                able: Able { proficiencies: [100; 7], ..Able::default() },
                at: Frame::default(),
                health: 50.0,
                side: Side::default(),
                gear,
                scale: 1.0,
            };
            let id = mission.arrive(who).unwrap();
            mission.agents.minds[id].steered = true;
            mission.hold(id, Some(0));
        }
        let mut felt = vec![];
        for (attack, seconds) in [(Some(Way::Right), 0.4), (None, 0.5)] {
            mission.agents.controls.iter_mut().for_each(|own| own.attack = attack);
            (0..(seconds / STEP) as usize).for_each(|_| mission.step(&Doorway));
        }
        for (_, what) in mission.take_occurs() {
            let Occurs::Struck(struck) = what else { panic!("{what:?}") };
            felt.push(struck.damage);
        }
        felt
    };
    // Two strike at the same time with 28 points and a little more for the time that they have held them. The first blow
    // takes 28.7 eightieths off the second one.
    let near = |own: &[f32], wanted: [f32; 2]| {
        let all = own.iter().zip(wanted).all(|(own, wanted)| (own - wanted).abs() < 0.2);
        assert!(own.len() == 2 && all, "{own:?}, not {wanted:?}");
    };
    near(&blows(0, 1), [28.7, 18.4]);
    // Something that is good against shields does a tenth more.
    near(&blows(1, 1), [31.6, 20.2]);
    // A door of his own team feels nothing.
    near(&blows(0, 0), [0.0, 0.0]);
}
