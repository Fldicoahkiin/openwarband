//! Horses and those who ride them.

use glam::{Mat3, Vec2, Vec3};
use openwarband_assets as assets;
use openwarband_mission::{
    Able, Actions, AgentId, Arrival, Attack, Blow, Capsule, Carry, Clips, Defence, Effect, Figure,
    Footing, Frame, Gear, Ground, Handled, Hurts, Item, ItemKind, Kind, Law, Level, Mission,
    Origin, Rulebook, STEP, Side, Skeleton, Status, Touch, Walk, Way, behavior,
};
use std::{f32::consts::FRAC_PI_2, sync::Arc};

const KEEPS: u32 = 0x0420_000a;
const ONCE: u32 = 0x0220_000a;
/// The name, `acf_`, `amf_` and the seconds of each movement.
const LIST: [(&str, u32, u32, f32); 35] = [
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
    ("ready_slash_horseback_right", 0, KEEPS | 0x7000, 0.35),
    ("release_slash_horseback_right", 0, ONCE | 0x7000, 0.7),
    ("ready_slash_horseback_left", 0, KEEPS | 0x8000, 0.35),
    ("release_slash_horseback_left", 0, ONCE | 0x8000, 0.7),
    ("strike_fall_back_rise", 0, 0x0a00_0050, 1.7),
    ("ready_slashright_onehanded", 0, KEEPS, 0.35),
    ("release_slashright_onehanded", 0, ONCE, 0.7),
    ("rider_fall_right", 0, 0x0380_0051, 2.5),
    ("lancer_charge_parried", 0, 0x0220_000f, 1.0),
    ("jump_end", 0, 0x0a00_0040, 0.3),
    ("fall_rider_right", 0, 0x0400_005f, 2.2),
    ("fall_chest_front", 0, 0x0400_005f, 1.0),
    ("horse_rear", 0x8100, 0x0200_004a, 1.2),
    ("mount_horse", 0x400, 0x0300_0040, 1.3),
    ("dismount_horse", 0x4100, 0x0380_0040, 1.1),
    ("lancer_ride_4", 0x101, 0, 0.5),
    ("lancer_ride_4_no_shield", 0x101, 0, 0.5),
    ("horse_jump", 0, 0x0200_0046, 0.8),
    ("horse_jump_end", 0, 0x0200_0043, 0.4),
];

/// A sword that also strikes from a horse, a courser: speed 50, maneuver 44, charge 12, which only somebody with
/// two levels of riding can ride, and a lance.
const ITEMS: &str = "itemsfile version 3
3
 itm_sword Sword Swords 1 sword 0 2 25165836 100 0 1.5 100 0 0 0 0 0 100 0 100 0 0 28 
 0
0
 itm_horse Horse Horses 1 horse 0 1 0 100 0 0.0 100 0 12 0 2 110 44 50 106 0 12 0 
 0
0
 itm_lance Lance Lances 1 lance 0 2147483652 64 100 0 2.5 100 0 0 0 0 0 100 0 240 0 282 0 
 0
0
";
const SWORD: u32 = 0;
const HORSE: u32 = 1;
const LANCE: u32 = 2;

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
        items: [bones - 1; 2],
        foot: None,
        head: None,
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
    field.step(10.0);
    // 0.19 x 51 metres a second.
    assert!((field.0.agents.bodies[horse].speed.y - 9.69).abs() < 0.01);
    assert_eq!((field.does(man, 0), field.does(horse, 0)), ("ride_4", "horse_pace_4"));
    let steps = |field: &Field, id: AgentId| field.0.agents.doing[id].channels[0].progress;
    assert_eq!(steps(&field, man), steps(&field, horse));
    // A quarter turn takes a while, and the way of it.
    field.0.agents.controls[man].heading = Some(FRAC_PI_2);
    field.step(0.5);
    let yaw = field.0.agents.bodies[horse].yaw;
    // It gets to 0.2 x 45 x 25 / 27 / 9.69 = 0.86 radians a second little by little, and more as it gets slower.
    assert!((0.27..0.5).contains(&yaw), "{yaw}");
    field.step(3.0);
    assert!((field.0.agents.bodies[horse].yaw - FRAC_PI_2).abs() < 0.02);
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
    assert!((turned(10) / turned(0) - 35.0 / 25.0).abs() < 0.01);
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
        let (blow, _) = all[0];
        assert_eq!((blow.by, blow.to, blow.horse), (man, enemy, Some(1)));
        field.step(STEP);
        // He goes up, and comes down again.
        let lifts = field.0.agents.bodies[enemy].lifts.is_some();
        let falls = field.does(enemy, 0) == "strike_fall_back_rise";
        field.step(1.0);
        assert!(field.0.agents.bodies[enemy].lifts.is_none());
        (blow.damage, falls, lifts, field.0.agents.lives[enemy].health)
    };
    // More than 10 points throw him over, and with less he only stumbles.
    let (damage, falls, lifts, health) = hit(20.0);
    assert!((18.0..=20.0).contains(&damage) && falls && lifts && health == 100.0 - damage);
    let (damage, falls, lifts, health) = hit(9.0);
    assert!(!falls && lifts && health == 100.0 - damage);
    // The usual rule: 12 of charge and five more, by how fast it is and how fast both come together.
    let mut field = Field::new();
    let (_, horse) = field.rider(0, Vec3::ZERO);
    let enemy = field.man(1, Vec3::Y * 2.0);
    let law = field.0.rules.laws.charge.run.clone();
    for (speed, wanted) in [(10.0, 12.02), (5.0, 3.034), (0.0, 0.0)] {
        field.0.agents.bodies[horse].speed.y = speed;
        assert!((law(&field.0, horse, enemy) - wanted).abs() < 1e-2);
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
        along: Vec3::NEG_Y,
        bone: 0,
        blocked: false,
        beyond: 0.0,
        met: Defence::None,
        pierces: false,
        how: Default::default(),
    };
    let effect = field.0.strike(&blow, 25.0);
    assert!(effect.falls && effect.dies);
    assert_eq!(field.0.agents.lives[horse].status, Status::Dead);
    assert_eq!(
        (field.does(horse, 0), field.does(man, 0)),
        ("horse_fall_right", "rider_fall_right")
    );
    assert!(field.0.agents.is_alive(man) && field.0.agents.riding[man].horse.is_none());
    field.0.agents.controls[man].go = Vec2::Y;
    field.0.agents.put(enemy, Frame::upright(Vec3::X * 50.0, 0.0));
    field.step(4.0);
    // He lies there for 2.5 seconds, and then walks for a second and a half.
    let far = field.0.agents.bodies[man].at.y;
    assert!((3.3..3.7).contains(&far), "{far}");
}

#[test]
fn a_strike_that_is_hard_enough_goes_through_a_horse_and_hits_who_is_behind_it() {
    let met = |factor: f32| {
        let mut field = Field::new();
        let man = field.man(0, Vec3::ZERO);
        field.0.agents.factors[man].damage = factor;
        // Nobody rides this horse, and its armor is 12.
        let horse = field.add(Kind::Horse, -1, Vec3::Y * 20.0, Some((8, HORSE)));
        let enemy = field.man(1, Vec3::Y * 20.0);
        field.0.agents.controls[man].attack = Some(Way::Right);
        field.step(0.4);
        field.0.agents.controls[man].attack = None;
        // They get in its way when it has all of its force.
        field.step(0.38);
        field.0.agents.put(horse, Frame::upright(Vec3::Y * 0.6, 0.0));
        field.0.agents.put(enemy, Frame::upright(Vec3::Y, 0.0));
        [man, horse, enemy].into_iter().for_each(|id| field.0.agents.bodies[id].fixed = true);
        let blows = field.step(0.3);
        (horse, enemy, blows.iter().map(|(blow, _)| (blow.to, blow.raw)).collect::<Vec<_>>())
    };
    let (horse, enemy, blows) = met(2.0);
    let [(first, hard), (second, rest)] = blows[..] else { panic!("{blows:?}") };
    assert_eq!((first, second), (horse, enemy));
    assert!(hard > 50.0 && (0.4..0.6).contains(&(rest / hard)), "{hard}, then {rest}");
    let (horse, _, blows) = met(0.5);
    assert!(matches!(blows[..], [(to, hard)] if to == horse && hard < 22.0), "{blows:?}");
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
    // How far he can turn goes from nothing to two radians in a while: 2 x (1 - 1 / e) by now, and he comes a little behind.
    let twist = field.0.agents.doing[man].twist;
    assert!((-1.264..-1.1).contains(&twist), "{twist}");
    field.step(0.7);
    assert!((field.0.agents.doing[man].twist + FRAC_PI_2).abs() < 0.01);
    assert_eq!(field.0.agents.bodies[horse].yaw, 0.0);
    field.0.agents.controls[man].look.x = 3.0;
    field.step(3.0);
    assert!((field.0.agents.doing[man].twist - 2.0).abs() < 0.01);
    field.0.agents.controls[man].attack = None;
    field.step(4.0);
    assert_eq!(field.0.agents.doing[man].attack, Attack::None);
    assert!(field.0.agents.doing[man].twist.abs() < 0.01);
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
    assert!(passes >= 6 && hits >= 1, "{passes} passes and {hits} hits");
}

#[test]
fn somebody_gets_on_a_horse_and_off_again_as_long_as_it_takes() {
    let mut field = Field::new();
    let man = field.man(0, Vec3::ZERO);
    let horse = field.add(Kind::Horse, -1, Vec3::X * 1.2, Some((8, HORSE)));
    field.0.agents.controls[man].look.x = -FRAC_PI_2;
    let wants = |field: &mut Field| field.0.agents.controls[man].carries = Some(Carry::Mount);
    // He does not ride well enough yet.
    wants(&mut field);
    field.step(0.5);
    assert_eq!(field.0.agents.riding[man].horse, None);
    field.0.agents.able[man].riding = 2;
    field.0.agents.controls[man].go = Vec2::Y;
    wants(&mut field);
    field.step(0.1);
    assert_eq!(
        (field.0.agents.riding[man].horse, field.does(man, 0)),
        (Some(horse), "mount_horse")
    );
    // The horse waits until he sits on it.
    field.step(1.0);
    assert_eq!(field.0.agents.bodies[horse].speed.y, 0.0);
    field.step(3.0);
    assert!(field.0.agents.bodies[horse].speed.y > 5.0);
    // He cannot get off at a gallop.
    wants(&mut field);
    field.step(0.2);
    assert_ne!(field.does(man, 0), "dismount_horse");
    // It goes on if he only lets go, and stops if he reins it in.
    field.0.agents.controls[man].go = Vec2::ZERO;
    field.step(1.0);
    assert!(field.0.agents.bodies[horse].speed.y > 5.0);
    field.0.agents.controls[man].go = Vec2::NEG_Y;
    field.step(3.0);
    assert_eq!(field.0.agents.bodies[horse].speed.y, 0.0);
    wants(&mut field);
    field.step(0.5);
    assert_eq!((field.does(man, 0), field.0.agents.riding[man].horse), ("dismount_horse", None));
    // He stands where the horse is, and goes nowhere for two seconds. Then it is in his way again.
    let apart =
        |field: &Field| field.0.agents.bodies[man].at.distance(field.0.agents.bodies[horse].at);
    field.0.agents.controls[man].go = Vec2::NEG_Y;
    field.step(1.4);
    assert_eq!(apart(&field), 0.0);
    field.step(2.0);
    assert!(apart(&field) > 0.7);
    let handled: Vec<_> = field.0.take_handled().into_iter().map(|(_, what)| what).collect();
    assert_eq!(handled, [Handled::Mounted(horse), Handled::Dismounted(horse)]);
}

#[test]
fn a_lance_under_the_arm_hits_by_how_fast_both_come_together() {
    let blows = |fast: f32, item: u32| {
        let mut field = Field::new();
        let (man, horse) = field.rider(0, Vec3::ZERO);
        field.0.agents.gear[man].items[0] = Some(Item::new(&field.0.rules.items, item, 0));
        field.0.agents.bodies[horse].speed.y = fast;
        field.0.agents.controls[man].go = Vec2::Y;
        // It takes six seconds until a lance is ready.
        field.0.agents.strides[man].lance.ready = 1.0;
        field.man(1, Vec3::Y * 9.0);
        let before = field.does(man, 0).to_owned();
        let blows = field.step(0.7);
        let does = [before, field.does(man, 1).to_owned()];
        (does, blows.into_iter().map(|(blow, _)| blow).collect::<Vec<_>>())
    };
    let (does, met) = blows(9.69, LANCE);
    let [blow] = met[..] else { panic!("{met:?}") };
    assert_eq!((blow.hurts, blow.horse, blow.how.charges), (Hurts::Pierce, None, true));
    // 26 points and five more at 9.69 metres a second to the power of 1.8, 0.24 of that for a lance that points straight
    // ahead, 0.65, and less because he holds a long weapon with one hand.
    assert!((blow.raw - 208.3).abs() < 3.0, "{}", blow.raw);
    // He takes it from under his arm then.
    assert_eq!(does[1], "lancer_charge_parried");
    // Neither at a trot nor with a sword.
    assert!(blows(5.0, LANCE).1.iter().all(|blow| blow.horse.is_some()));
    assert!(blows(9.69, SWORD).1.iter().all(|blow| blow.weapon.is_none()));
}

#[test]
fn soldiers_get_on_and_off_as_they_are_told() {
    let mut field = Field::new();
    let man = field.man(0, Vec3::ZERO);
    let horse = field.add(Kind::Horse, -1, Vec3::Y * 12.0, Some((8, HORSE)));
    field.0.agents.able[man].riding = 5;
    field.0.agents.minds[man].steered = false;
    // Nobody listens to orders before something has alarmed him.
    field.0.agents.minds[man].alarmed = true;
    let tell = |field: &mut Field, riding: i32| {
        field.0.team_mut(0).unwrap().divisions[0].riding = riding;
    };
    tell(&mut field, 1);
    field.step(8.0);
    assert_eq!(field.0.agents.riding[man].horse, Some(horse));
    tell(&mut field, 2);
    field.step(6.0);
    assert_eq!(field.0.agents.riding[man].horse, None);
}

#[test]
fn a_horse_rears_before_the_thrust_of_a_long_weapon_if_it_is_fast_enough() {
    let rears = |fast: f32, item: u32, way: Way| {
        let mut field = Field::new();
        let (man, horse) = field.rider(0, Vec3::ZERO);
        let enemy = field.man(1, Vec3::Y * 3.0);
        field.0.agents.bodies[horse].speed.y = fast;
        field.0.agents.controls[man].go = Vec2::Y;
        let blow = Blow {
            by: enemy,
            to: horse,
            weapon: Some(Item::new(&field.0.rules.items, item, 0)),
            missile: None,
            horse: None,
            way,
            hurts: Hurts::Pierce,
            raw: 10.0,
            damage: 10.0,
            at: Vec3::Z,
            from: Vec3::Y,
            along: Vec3::NEG_Y,
            bone: 0,
            blocked: false,
            beyond: 0.0,
            met: Defence::None,
            pierces: false,
            how: Default::default(),
        };
        field.0.strike(&blow, 10.0);
        field.step(0.5);
        (field.does(horse, 0) == "horse_rear", field.0.agents.bodies[horse].speed.y == 0.0)
    };
    assert_eq!(rears(3.1, LANCE, Way::Thrust), (true, true));
    assert_eq!(rears(3.0, LANCE, Way::Thrust), (false, false));
    assert_eq!(rears(8.0, LANCE, Way::Over), (false, false));
    assert_eq!(rears(8.0, SWORD, Way::Thrust), (false, false));
}

#[test]
fn whoever_is_ridden_down_costs_the_horse_speed() {
    // The speed of the horse right after it has met somebody, who stands in its way or to the side of it.
    let after = |team: i32, aside: f32| {
        let mut field = Field::new();
        let (man, horse) = field.rider(0, Vec3::ZERO);
        field.0.agents.bodies[horse].speed.y = 9.0;
        field.0.agents.controls[man].go = Vec2::Y;
        let other = field.man(team, Vec3::new(aside, 2.0, 0.0));
        let before = |field: &Field| field.0.agents.bodies[horse].speed.y;
        let mut speed = before(&field);
        for _ in 0..30 {
            field.step(STEP);
            let now = before(&field);
            if now < speed {
                return (now / speed, field.0.agents.lives[other].health < 100.0);
            }
            speed = now;
        }
        (1.0, false)
    };
    // 0.75 - 0.014 x 12 of its speed towards an enemy, and 0.4 towards a friend.
    let (enemy, hurts) = after(1, 0.0);
    assert!((enemy - (1.0 - 0.582)).abs() < 0.01 && hurts, "{enemy}");
    let (friend, hurts) = after(0, 0.0);
    assert!((friend - 0.6).abs() < 0.01 && !hurts, "{friend}");
    // Somebody whom it only grazes hardly holds it up, and it does not meet one who is 0.8 metres beside it.
    let (grazed, hurts) = after(1, 0.7);
    assert!((0.7..0.99).contains(&grazed) && hurts, "{grazed}");
    assert_eq!(after(1, 0.8), (1.0, false));
}

#[test]
fn a_horse_jumps_if_it_is_fast_enough_and_not_again_at_once() {
    let jumps = |fast: f32, seconds: f32| {
        let mut field = Field::new();
        let (man, horse) = field.rider(0, Vec3::ZERO);
        field.0.agents.bodies[horse].speed.y = fast;
        (field.0.agents.controls[man].go, field.0.agents.controls[man].jumps) = (Vec2::Y, true);
        let (mut highest, mut count, mut floats) = (0.0f32, 0, false);
        for _ in 0..(seconds / STEP) as usize {
            field.step(STEP);
            let body = &field.0.agents.bodies[horse];
            highest = highest.max(body.at.z);
            count += usize::from(body.lifts.is_some() && !floats);
            floats = body.lifts.is_some();
        }
        (highest, count)
    };
    // 6 metres a second upwards, and the air takes 0.002 of the square of its whole speed from it: 1.705 metres.
    let (highest, count) = jumps(9.0, 3.5);
    assert!((highest - 1.705).abs() < 0.005, "{highest}");
    assert_eq!((count, jumps(9.0, 5.0).1), (1, 2));
    assert_eq!(jumps(1.0, 0.5), (0.0, 0));
}

#[test]
fn a_horse_rears_at_a_wall_and_two_that_press_on_each_other_turn_away() {
    let mut field = Field::new();
    let (man, horse) = field.rider(0, Vec3::ZERO);
    field.0.agents.bodies[horse].yaw = -FRAC_PI_2;
    field.0.agents.bodies[horse].speed.y = 9.0;
    field.0.agents.controls[man].go = Vec2::Y;
    // What takes more than 5.2 metres a second from it makes it rear, and it stands then.
    let walls = Walls(vec![1.0]);
    (0..12).for_each(|_| field.0.step(&walls));
    assert_eq!(field.does(horse, 0), "horse_rear");
    assert_eq!(field.0.agents.bodies[horse].speed.y, 0.0);

    let mut field = Field::new();
    let riders = [Vec3::ZERO, Vec3::new(0.3, 1.9, 0.0)].map(|at| field.rider(0, at));
    field.0.agents.bodies[riders[1].1].yaw = std::f32::consts::PI;
    riders.iter().for_each(|(man, _)| field.0.agents.controls[*man].go = Vec2::Y);
    field.step(0.2);
    // The other one is to the right of each of them.
    for (_, horse) in riders {
        assert!(field.0.agents.strides[horse].turns > 0.1);
    }
}

/// Level ground with walls that run from the south to the north, by how far they are in the east.
struct Walls(Vec<f32>);

impl Ground for Walls {
    fn walk(&self, walk: &Walk) -> Footing {
        let (foot, radius) = (walk.foot, 0.3);
        let mut to = foot + walk.way;
        for wall in &self.0 {
            match foot.x < *wall {
                true => to.x = to.x.min(foot.x.max(wall - radius)),
                false => to.x = to.x.max(foot.x.min(wall + radius)),
            }
        }
        Footing::level(to)
    }

    fn touches(&self, from: Vec3, to: Vec3) -> Option<Touch> {
        let between = |wall: &f32| (from.x < *wall) != (to.x < *wall);
        self.0.iter().any(between).then_some(Touch { at: to, normal: Vec3::X, thing: None })
    }

    fn terrain(&self, _: Vec2) -> Option<f32> {
        Some(0.0)
    }
}

#[test]
fn walls_keep_a_horse_from_him() {
    let has_horse = |walls: &[f32]| {
        let mut field = Field::new();
        let man = field.man(0, Vec3::ZERO);
        let horse = field.add(Kind::Horse, -1, Vec3::X * 1.2, Some((8, HORSE)));
        field.0.agents.able[man].riding = 9;
        field.0.agents.bodies[man].look.x = -FRAC_PI_2;
        field.0.horse_ahead(&Walls(walls.to_vec()), man) == Some(horse)
    };
    assert_eq!([&[][..], &[0.6], &[3.0]].map(has_horse), [true, false, true]);
}
