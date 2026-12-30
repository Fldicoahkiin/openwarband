//! Horses and those who ride them.

use glam::{Mat3, Vec2, Vec3};
use openwarband_assets as assets;
use openwarband_mission::{
    Able, Actions, AgentId, Arrival, Attack, Blow, Capsule, Clips, Effect, Figure, Frame, Gear,
    Item, ItemKind, Kind, Law, Level, Mission, Origin, Rulebook, STEP, Side, Skeleton, Status, Way,
    behavior,
};
use std::{f32::consts::FRAC_PI_2, sync::Arc};

const KEEPS: u32 = 0x0420_000a;
const ONCE: u32 = 0x0220_000a;
/// The name, `acf_`, `amf_` and the seconds of each movement.
const LIST: [(&str, u32, u32, f32); 24] = [
    ("stand_unarmed", 0, 0, 1.0),
    ("stand_single", 0, 0, 1.0),
    ("run_forward", 0, 0, 1.0),
    ("ride_0", 0x101, 0, 1.0),
    ("ride_1", 0x101, 0, 1.0),
    ("ride_2", 0x101, 0, 1.0),
    ("ride_3", 0x101, 0, 1.0),
    ("ride_4", 0x101, 0, 1.0),
    ("horse_stand", 0, 0, 1.0),
    ("horse_pace_1", 0, 0, 1.0),
    ("horse_pace_2", 0, 0, 0.8),
    ("horse_pace_3", 0, 0, 0.6),
    ("horse_pace_4", 0, 0, 0.5),
    ("horse_walk_backward", 0, 0, 1.9),
    ("horse_fall_right", 0, 0x0500_005f, 1.75),
    ("horse_fall_roll", 0, 0x0500_005f, 2.5),
    ("ready_slash_horseback_right", 0, KEEPS, 0.35),
    ("release_slash_horseback_right", 0, ONCE, 0.7),
    ("ready_slash_horseback_left", 0, KEEPS, 0.35),
    ("release_slash_horseback_left", 0, ONCE, 0.7),
    ("strike_fall_back_rise", 0, 0x0a00_0050, 1.7),
    ("jump_end", 0, 0x0a00_0040, 0.3),
    ("fall_rider_right", 0, 0x0400_005f, 2.2),
    ("fall_chest_front", 0, 0x0400_005f, 1.0),
];

/// A sword that also strikes from a horse, and a courser: speed 50, maneuver 44, charge 12.
const ITEMS: &str = "itemsfile version 3
2
 itm_sword Sword Swords 1 sword 0 2 25165836 100 0 1.5 100 0 0 0 0 0 100 0 100 0 0 28 
 0
0
 itm_horse Horse Horses 1 horse 0 1 0 100 0 0.0 100 0 12 0 2 110 44 50 106 0 12 0 
 0
0
";
const SWORD: u32 = 0;
const HORSE: u32 = 1;

fn figure(bones: usize, capsule: Capsule) -> Figure {
    let bone = |n: usize| assets::Bone {
        name: format!("bone {n}"),
        parent: if n == 0 { None } else { Some(0) },
        axes: Mat3::IDENTITY.to_cols_array(),
        position: [0.0; 3],
    };
    let skeleton = assets::Skeleton::new("skel".into(), (0..bones).map(bone).collect()).unwrap();
    Figure {
        skeleton: Skeleton::new(&skeleton),
        clips: Arc::new(Clips::default()),
        capsules: vec![capsule],
        item: bones - 1,
        hands: [bones - 1; 2],
        foot: None,
    }
}

fn rules() -> Rulebook {
    let mut text = format!("{}\n", LIST.len());
    for (name, flags, master, seconds) in LIST {
        // Those that go on for ever begin anew at their end.
        let part = if master == 0 { 0x1000_0000 } else { 0 };
        text += &format!(" {name} {flags} {master}  1\n");
        text += &format!("  {seconds} clip 0 30 {part} 0 0.0 0.0 0.0 0.0 \n");
    }
    let table = |file: &str, text: &str| openwarband_module::read(file, text.into()).unwrap();
    let actions = Actions::new(&table("actions.txt", &text)).unwrap();
    let mut rules = Rulebook::new(actions, ItemKind::all(&table("item_kinds1.txt", ITEMS)));
    let pole = Capsule { bone: 8, ends: [Vec3::ZERO, Vec3::Z * 1.8], radius: 0.25 };
    rules.figure = Some(figure(20, pole));
    let trunk = Capsule { bone: 0, ends: [Vec3::NEG_Y * 0.7, Vec3::Y * 0.7], radius: 0.3 };
    rules.mount = Some(figure(28, trunk));
    rules
}

struct Field(Mission);

impl Field {
    fn new() -> Self {
        let mut mission = Mission::new(Arc::new(rules()), 0, 0);
        mission.set_relation(0, 1, -1);
        Self(mission)
    }

    fn add(&mut self, kind: Kind, team: i32, at: Vec3, item: Option<(usize, u32)>) -> AgentId {
        let mut gear = Gear::default();
        if let Some((place, item)) = item {
            gear.items[place] = Some(Item::new(&self.0.rules.items, item, 0));
        }
        let who = Arrival {
            kind,
            origin: Origin { troop: 1, party: -1, entry: 0, dna: 0 },
            able: Able { proficiencies: [100; 7], ..Able::default() },
            at: Frame::upright(at, 0.0),
            health: 100.0,
            side: Side { team, group: team, ..Side::default() },
            gear,
            scale: 1.0,
        };
        let id = self.0.arrive(who).unwrap();
        self.0.agents.minds[id].steered = true;
        id
    }

    fn man(&mut self, team: i32, at: Vec3) -> AgentId {
        let id = self.add(Kind::Human, team, at, Some((0, SWORD)));
        self.0.hold(id, Some(0));
        id
    }

    /// Somebody on a horse, and the horse.
    fn rider(&mut self, team: i32, at: Vec3) -> (AgentId, AgentId) {
        let (man, horse) = (self.man(team, at), self.add(Kind::Horse, -1, at, Some((8, HORSE))));
        self.0.agents.mount(man, Some(horse));
        (man, horse)
    }

    fn step(&mut self, seconds: f32) -> Vec<(Blow, Effect)> {
        let mut out = vec![];
        for _ in 0..(seconds / STEP).round() as usize {
            self.0.step(&Level);
            for blow in self.0.take_blows() {
                out.push((blow, self.0.strike(&blow, blow.damage)));
            }
        }
        out
    }

    fn does(&self, id: AgentId, channel: usize) -> &str {
        let running = self.0.agents.doing[id].channels[channel].running(&self.0.rules.actions);
        running.map_or("", |(action, _)| &action.name)
    }
}

#[test]
fn a_horse_gallops_by_its_speed_and_turns_in_a_curve() {
    let mut field = Field::new();
    let (man, horse) = field.rider(0, Vec3::ZERO);
    field.0.agents.controls[man].go = Vec2::Y;
    field.0.agents.controls[man].heading = Some(0.0);
    field.step(5.0);
    // 50 points are 12.5 metres a second.
    assert!((field.0.agents.bodies[horse].speed.y - 12.5).abs() < 0.01);
    assert_eq!((field.does(man, 0), field.does(horse, 0)), ("ride_4", "horse_pace_4"));
    let steps = |field: &Field, id: AgentId| field.0.agents.doing[id].channels[0].progress;
    assert_eq!(steps(&field, man), steps(&field, horse));
    // A quarter turn takes a while, and the way of it.
    field.0.agents.controls[man].heading = Some(FRAC_PI_2);
    field.step(0.5);
    let yaw = field.0.agents.bodies[horse].yaw;
    assert!((0.3..0.9).contains(&yaw), "{yaw}");
    field.step(3.0);
    assert!((field.0.agents.bodies[horse].yaw - FRAC_PI_2).abs() < 0.01);
    assert_eq!(field.0.agents.frame(man).at, field.0.agents.bodies[horse].at);
    // Without a direction he pulls it to a side with the keys.
    field.0.agents.controls[man].heading = None;
    field.0.agents.controls[man].go = Vec2::new(1.0, 1.0);
    let before = field.0.agents.bodies[horse].yaw;
    field.step(0.5);
    assert!(field.0.agents.bodies[horse].yaw < before - 0.2);
    // Good riders turn faster.
    let turned = |riding: i32| {
        let mut field = Field::new();
        let (man, horse) = field.rider(0, Vec3::ZERO);
        field.0.agents.able[man].riding = riding;
        field.0.agents.controls[man].heading = Some(3.0);
        field.step(0.25);
        field.0.agents.bodies[horse].yaw
    };
    assert!((turned(10) / turned(0) - 1.3).abs() < 0.01);
}

#[test]
fn a_horse_runs_people_down_who_fall_or_stumble() {
    let hit = |charge: f32| {
        let mut field = Field::new();
        let mut rules = rules();
        rules.laws.charge = Law::new("so much", Arc::new(move |_, _, _| charge));
        field.0.rules = Arc::new(rules);
        let (man, _) = field.rider(0, Vec3::ZERO);
        let enemy = field.man(1, Vec3::Y * 25.0);
        field.0.agents.controls[man].go = Vec2::Y;
        field.0.agents.controls[man].heading = Some(0.0);
        let mut all = vec![];
        while all.is_empty() {
            all = field.step(STEP);
        }
        let (blow, effect) = all[0];
        assert_eq!((blow.by, blow.to, blow.horse), (man, enemy, Some(1)));
        field.step(STEP);
        let place = field.0.agents.bodies[enemy].at;
        field.step(1.0);
        // He is not pushed away.
        assert!(field.0.agents.bodies[enemy].at.distance(place) < 0.1);
        (blow.damage, effect, field.0.agents.lives[enemy].health)
    };
    let (damage, effect, health) = hit(20.0);
    assert!((damage - 20.0).abs() < 1e-3 && effect.down && health == 80.0);
    let (_, effect, health) = hit(2.0);
    assert!(!effect.down && health == 98.0);
    // The usual rule: all of its charge at full speed, and a quarter of it at half.
    let mut field = Field::new();
    let (_, horse) = field.rider(0, Vec3::ZERO);
    let law = field.0.rules.laws.charge.run.clone();
    for (speed, wanted) in [(12.5, 12.0), (6.25, 3.0), (0.0, 0.0)] {
        field.0.agents.bodies[horse].speed.y = speed;
        assert!((law(&field.0, horse, 0) - wanted).abs() < 1e-3);
    }
}

#[test]
fn friends_are_ridden_past_and_whoever_rides_slowly_pushes() {
    let mut field = Field::new();
    let (man, _) = field.rider(0, Vec3::ZERO);
    let friend = field.man(0, Vec3::Y * 20.0);
    field.0.agents.controls[man].go = Vec2::Y;
    field.0.agents.controls[man].heading = Some(0.0);
    assert!(field.step(4.0).is_empty());
    assert_eq!(field.0.agents.lives[friend].health, 100.0);
}

#[test]
fn when_a_horse_dies_its_rider_falls_and_gets_up_on_foot() {
    let mut field = Field::new();
    let (man, horse) = field.rider(0, Vec3::ZERO);
    let enemy = field.man(1, Vec3::Y * 1.3);
    field.0.agents.lives[horse].health = 5.0;
    let blow = Blow {
        by: enemy,
        to: horse,
        weapon: field.0.held(enemy),
        missile: None,
        horse: None,
        way: Way::Thrust,
        hurts: openwarband_mission::Hurts::Pierce,
        raw: 30.0,
        damage: 25.0,
        at: Vec3::Z,
        from: Vec3::Y,
        bone: 0,
        blocked: false,
    };
    let effect = field.0.strike(&blow, 25.0);
    assert!(effect.falls && effect.dies);
    assert_eq!(field.0.agents.lives[horse].status, Status::Dead);
    assert_eq!(
        (field.does(horse, 0), field.does(man, 0)),
        ("horse_fall_right", "strike_fall_back_rise")
    );
    assert!(field.0.agents.is_alive(man) && field.0.agents.riding[man].horse.is_none());
    field.0.agents.controls[man].go = Vec2::Y;
    field.0.agents.put(enemy, Frame::upright(Vec3::X * 50.0, 0.0));
    field.step(4.0);
    assert!(field.0.agents.bodies[man].at.y > 4.0, "{}", field.0.agents.bodies[man].at);
}

#[test]
fn from_a_horse_he_strikes_to_the_side_where_he_looks() {
    let mut field = Field::new();
    let (man, horse) = field.rider(0, Vec3::ZERO);
    field.0.agents.controls[man].attack = Some(Way::Right);
    // To the right of the horse, and beyond how far he can turn.
    field.0.agents.controls[man].look.x = -FRAC_PI_2;
    field.step(0.5);
    assert_eq!(field.does(man, 1), "ready_slash_horseback_right");
    assert!((field.0.agents.doing[man].twist + FRAC_PI_2).abs() < 0.01);
    assert_eq!(field.0.agents.bodies[horse].yaw, 0.0);
    field.0.agents.controls[man].look.x = 3.0;
    field.step(0.6);
    assert!((field.0.agents.doing[man].twist - 1.9).abs() < 0.01);
    field.0.agents.controls[man].attack = None;
    field.step(2.0);
    assert_eq!(
        (field.0.agents.doing[man].twist, field.0.agents.doing[man].attack),
        (0.0, Attack::None)
    );
    // No strike from above.
    assert_eq!(field.0.ways(man), [Way::Right, Way::Left]);
}

#[test]
fn a_rider_charges_past_his_enemy_and_comes_again() {
    let mut field = Field::new();
    let (man, _) = field.rider(0, Vec3::ZERO);
    let enemy = field.man(1, Vec3::Y * 40.0);
    field.0.agents.lives[enemy].health = 1e6;
    field.0.agents.lives[enemy].most = 1e6;
    field.0.agents.minds[man].steered = false;
    let (mut near, mut passes, mut hits) = (false, 0, 0);
    for _ in 0..240 {
        hits += field.step(0.25).len();
        let far = field.0.agents.frame(man).at.distance(field.0.agents.bodies[enemy].at);
        if !near && far < 4.0 {
            (near, passes) = (true, passes + 1);
        } else if far > 10.0 {
            near = false;
        }
    }
    assert_eq!(field.0.agents.minds[man].behavior, behavior::CHARGE_HORSEBACK);
    // Nothing moves the sword in this test, so that not every strike gets to him.
    assert!(passes >= 8 && hits >= 1, "{passes} passes and {hits} hits");
}
