//! Strikes, parries, and what comes of a blow.

use glam::{Mat3, Quat, Vec2, Vec3};
use openwarband_assets as assets;
use openwarband_mission::{
    Able, Act, Actions, AgentId, Arrival, Attack, Blow, Capsule, Carry, Clips, Control, Defence,
    Effect, Figure, Footing, Frame, Gear, Ground, Handled, Hurts, Item, ItemKind, Kind, Law, Level,
    Mission, Origin, Rulebook, STEP, Side, Skeleton, Sort, Status, Touch, Turn, Walk, Way,
    behavior,
};
use std::sync::Arc;

/// Movements with their flags and seconds as in `actions.txt`: `ready_` stays at its end, `release_` goes on
/// to the next one, and the others run once.
const KEEPS: u32 = 0x0420_000a;
const RELEASES: u32 = 0x8220_000a;
const ONCE: u32 = 0x0200_000f;
const LIST: [(&str, u32, f32); 47] = [
    ("stand_single", 0, 1.0),
    ("ready_slashright_onehanded", KEEPS, 0.35),
    ("release_slashright_onehanded", RELEASES, 0.6),
    ("release_slashright_onehanded_continue", 0x0220_0001, 0.4),
    ("blocked_slashright_onehanded", ONCE, 0.3),
    ("parried_slashright_onehanded", ONCE, 0.6),
    ("ready_overswing_onehanded", KEEPS, 0.35),
    ("release_overswing_onehanded", RELEASES, 0.6),
    ("release_overswing_onehanded_continue", 0x0220_0001, 0.4),
    ("ready_slashright_twohanded", KEEPS, 0.35),
    ("release_slashright_twohanded", RELEASES, 0.6),
    ("release_slashright_twohanded_continue", 0x0220_0001, 0.4),
    ("ready_swingright_fist", KEEPS, 0.35),
    ("release_swingright_fist", RELEASES, 0.6),
    ("defend_left_onehanded", 0x0200_000e, 0.75),
    ("defend_left_onehanded_keep", 0x0400_000e, 2.0),
    ("defend_left_onehanded_parry_1", ONCE, 0.6),
    ("defend_shield", 0x0200_000e, 0.75),
    ("defend_shield_keep", 0x0400_000e, 2.0),
    ("defend_shield_parry_1", ONCE, 0.6),
    ("ready_thrust_onehanded", KEEPS, 0.35),
    ("release_thrust_onehanded", RELEASES, 0.6),
    ("blocked_thrust_onehanded", ONCE, 0.6),
    ("strike2_chest_front", 0x0a00_0050, 0.55),
    ("strike2_chest_right", 0x0a00_0050, 0.55),
    ("strike2_chest_left", 0x0a00_0050, 0.55),
    ("strike2_chest_back", 0x0a00_0050, 0.55),
    ("strike3_chest_front", 0x0a00_0050, 0.8),
    ("strike3_chest_right", 0x0a00_0050, 0.8),
    ("strike_chest_front", 0x0a00_0050, 0.6),
    ("strike_fall_back_rise", 0x0a00_0050, 1.7),
    ("strike_fall_back_rise_upper", 0x0a00_0050, 1.44),
    ("fall_rider_right", 0x0400_005f, 1.0),
    ("fall_chest_front", 0x0400_005f, 1.0),
    ("fall_abdomen_hold_front", 0x0400_005f, 2.0),
    ("fall_right_front", 0x0400_005f, 1.0),
    ("fall_body_back", 0x0400_005f, 2.0),
    ("equip_sword", 0x0b00_0046, 0.8),
    ("unequip_sword", 0x0b00_0046, 0.3),
    ("equip_shield", 0x0b00_0046, 0.8),
    ("unequip_shield", 0x0b00_0046, 0.4),
    ("jump", 0x8300_0002, 1.0),
    ("jump_loop", 0x0300_0002, 0.5),
    ("jump_end", 0x0300_0021, 0.3),
    ("jump_end_hard", 0x0300_0021, 0.6),
    ("prepare_kick_0", 0x8300_0021, 0.05),
    ("kick_right_leg", 0x0300_0021, 0.7),
];

/// A sword for one hand, one for both, a shield, and a shirt of mail. Both swords can parry.
const ITEMS: &str = "itemsfile version 3
4
 itm_sword Sword Swords 1 sword 0 2 1099780063246 100 0 1.5 100 0 0 0 0 0 100 0 100 0 280 28 
 0
0
 itm_long Sword Swords 1 sword 0 2097155 17592186044480 100 0 2.5 100 0 0 0 0 0 100 0 120 0 280 40 
 0
0
 itm_shield Shield Shields 1 shield 0 7 4831838208 100 0 2.0 100 0 0 0 0 50 100 0 50 0 0 0 
 0
0
 itm_mail Mail Mails 1 mail 0 13 0 100 0 9.0 100 0 20 5 0 0 0 0 0 0 0 0 
 0
0
";
const SWORD: u32 = 0;
const LONG: u32 = 1;
const SHIELD: u32 = 2;
const MAIL: u32 = 3;

/// The left foot. It is always out in front.
const FOOT: usize = 3;

/// One metre above the ground, everybody has a ball for a chest. He holds his weapon straight ahead of it.
fn figure() -> Figure {
    let bone = |n: usize| assets::Bone {
        name: format!("bone {n}"),
        parent: if n == 0 { None } else { Some(0) },
        axes: Mat3::IDENTITY.to_cols_array(),
        position: match n {
            0 => [0.0, 0.0, 1.0],
            FOOT => [0.0, 0.7, 0.0],
            6 => [0.0, 0.0, -1.0],
            9 => [0.0, 0.0, 0.6],
            _ => [0.0; 3],
        },
    };
    let skeleton = assets::Skeleton::new("skel_human".into(), (0..20).map(bone).collect()).unwrap();
    Figure {
        skeleton: Skeleton::new(&skeleton),
        clips: Arc::new(Clips::default()),
        capsules: vec![Capsule { bone: 8, ends: [Vec3::ZERO; 2], radius: 0.25 }],
        items: [14, 19],
        foot: Some(FOOT),
        head: None,
    }
}

fn rules() -> Rulebook {
    let mut text = format!("{}\n", LIST.len());
    for (name, flags, seconds) in LIST {
        text += &format!(" {name} 0 {flags}  1\n  {seconds} clip 0 30 0 0 0.0 0.0 0.0 0.0 \n");
    }
    let table = |file: &str, text: &str| openwarband_module::read(file, text.into()).unwrap();
    let actions = Actions::new(&table("actions.txt", &text)).unwrap();
    let mut rules = Rulebook::new(actions, ItemKind::all(&table("item_kinds1.txt", ITEMS)));
    rules.figure = Some(figure());
    rules
}

/// Two who look at each other from so far away, with these things. The first two are what they hold.
fn duel(far: f32, one: &[u32], other: &[u32]) -> Mission {
    let mut mission = Mission::new(Arc::new(rules()), 0, 0);
    for (team, things) in [one, other].into_iter().enumerate() {
        let mut gear = Gear::default();
        for kind in things {
            let place = if *kind == MAIL { 5 } else { gear.items.iter().flatten().count() };
            gear.items[place] = Some(Item::new(&mission.rules.items, *kind, 0));
        }
        let team = team as i32;
        let yaw = if team == 0 { 0.0 } else { std::f32::consts::PI };
        let who = Arrival {
            kind: Kind::Human,
            origin: Origin { troop: 1, party: -1, entry: 0, dna: 0 },
            able: Able { proficiencies: [100; 7], ..Able::default() },
            at: Frame::upright(Vec3::Y * far * team as f32, yaw),
            health: 50.0,
            side: Side { team, group: team, ..Side::default() },
            gear,
            scale: 1.0,
        };
        let id = mission.arrive(who).unwrap();
        mission.agents.minds[id].steered = true;
        mission.hold(id, Some(0));
    }
    mission.set_relation(0, 1, -1);
    mission
}

/// Goes on, and lets all blows have their effect.
fn go(mission: &mut Mission, seconds: f32) -> Vec<(Blow, Effect)> {
    let mut out = vec![];
    for _ in 0..(seconds / STEP).round() as usize {
        mission.step(&Level);
        for blow in mission.take_blows() {
            let shield = mission.against_shield(&blow);
            let effect = mission.strike(&blow, if blow.blocked { shield } else { blow.damage });
            out.push((blow, effect));
        }
    }
    out
}

/// One whole strike from the right.
fn strike(mission: &mut Mission, by: AgentId) -> Vec<(Blow, Effect)> {
    mission.agents.controls[by].attack = Some(Way::Right);
    let mut all = go(mission, 0.5);
    mission.agents.controls[by].attack = None;
    all.extend(go(mission, 1.2));
    all
}

fn does(mission: &Mission, id: AgentId) -> &str {
    let running = mission.agents.doing[id].channels[1].running(&mission.rules.actions);
    running.map_or("", |(action, _)| &action.name)
}

#[test]
fn a_strike_is_readied_released_and_hits_once() {
    let mut mission = duel(1.0, &[SWORD], &[SWORD]);
    mission.agents.controls[0].attack = Some(Way::Right);
    // He holds it for as long as he wants to, and hits nobody with that.
    assert!(go(&mut mission, 2.0).is_empty());
    assert_eq!(does(&mission, 0), "ready_slashright_onehanded");
    assert_eq!(mission.agents.doing[0].attack, Attack::Readying);
    assert_eq!(mission.agents.doing[0].direction, 1);
    mission.agents.controls[0].attack = None;
    let blows = go(&mut mission, 0.5);
    assert_eq!(mission.agents.doing[0].attack, Attack::Releasing);
    let [(blow, effect)] = blows[..] else { panic!("{} blows", blows.len()) };
    // He has held it for longer than is of use, and the other one has no armor.
    assert!((blow.raw - 30.8).abs() < 0.01 && (27.7..30.8).contains(&blow.damage), "{blow:?}");
    assert_eq!((blow.by, blow.to, blow.hurts), (0, 1, Hurts::Cut));
    assert_eq!((blow.bone, blow.blocked, effect), (8, false, Effect::default()));
    assert!((blow.at.z - 1.0).abs() < 0.01 && blow.from.distance(Vec3::NEG_Y) < 0.01);
    assert_eq!(mission.agents.lives[1].health, 50.0 - blow.damage);
    // It goes from his left to his right.
    assert_eq!(does(&mission, 1), "strike2_chest_right");
    // The one that follows comes to its end, too.
    assert!(go(&mut mission, 1.0).is_empty());
    assert_eq!((does(&mission, 0), mission.agents.doing[0].attack), ("", Attack::None));
}

#[test]
fn a_weapon_reaches_as_far_as_it_is_long() {
    assert_eq!(strike(&mut duel(1.2, &[SWORD], &[]), 0).len(), 1);
    assert!(strike(&mut duel(1.4, &[SWORD], &[]), 0).is_empty());
    assert_eq!(strike(&mut duel(1.4, &[LONG], &[]), 0).len(), 1);
}

#[test]
fn a_script_lets_the_left_hand_move_the_weapon_of_the_right_one() {
    let hits = |far: f32, left_hits: bool, bone: usize| {
        let mut mission = duel(far, &[SWORD, LONG], &[]);
        mission.agents.gear[0].held[1] = Some(1);
        mission.agents.extras_mut(0).left_hits = left_hits;
        Arc::make_mut(&mut mission.rules).figure.as_mut().unwrap().items[0] = bone;
        let blows = strike(&mut mission, 0);
        blows.iter().map(|(blow, _)| blow.weapon.unwrap().kind).collect::<Vec<_>>()
    };
    // A left hand as far ahead as his foot reaches somebody who is too far away for the right one. It is the sword that
    // hits, and not what he holds there.
    assert_eq!((hits(1.4, false, FOOT), hits(1.4, true, FOOT)), (vec![], vec![SWORD]));
    // The right hand hits nobody then, as somebody without a left one shows.
    assert_eq!((hits(1.0, false, 99), hits(1.0, true, 99)), (vec![SWORD], vec![]));
}

#[test]
fn somebody_without_a_weapon_strikes_with_his_right_hand_only() {
    // One of his hands is as far ahead as his foot, and he has no other one.
    let hits = |left_hits: bool, items: [usize; 2]| {
        let mut mission = duel(1.0, &[], &[]);
        mission.agents.extras_mut(0).left_hits = left_hits;
        Arc::make_mut(&mut mission.rules).figure.as_mut().unwrap().items = items;
        strike(&mut mission, 0).len()
    };
    assert_eq!((hits(false, [99, FOOT]), hits(false, [FOOT, 99])), (1, 0));
    assert_eq!((hits(true, [99, FOOT]), hits(true, [FOOT, 99])), (0, 1));
}

#[test]
fn friends_and_the_dead_are_not_hit() {
    let mut mission = duel(1.0, &[SWORD], &[]);
    mission.set_relation(0, 1, 1);
    assert!(strike(&mut mission, 0).is_empty());
    mission.set_relation(0, 1, -1);
    mission.hurt(1, 100.0, false);
    assert!(strike(&mut mission, 0).is_empty());
}

#[test]
fn a_blow_stops_the_strike_of_somebody_unless_it_hardly_hurts() {
    let stopped = |damage: f32| {
        let mut mission = duel(1.0, &[SWORD], &[SWORD]);
        mission.agents.controls[1].attack = Some(Way::Right);
        go(&mut mission, 0.5);
        mission.agents.controls[0].attack = Some(Way::Right);
        go(&mut mission, 0.5);
        mission.agents.controls[0].attack = None;
        let blow = loop {
            mission.step(&Level);
            if let Some(blow) = mission.take_blows().first().copied() {
                break blow;
            }
        };
        mission.strike(&blow, damage);
        mission.agents.doing[1].attack == Attack::None
    };
    // `damage_interrupt_attack_threshold` is 3.
    assert!(stopped(3.0) && !stopped(2.0));
}

#[test]
fn a_shield_holds_off_what_comes_from_the_front_until_it_breaks() {
    let mut mission = duel(1.0, &[SWORD], &[SWORD, SHIELD]);
    mission.agents.controls[1].parry = Some(Way::Thrust);
    go(&mut mission, 1.0);
    assert_eq!(mission.agents.doing[1].defence, Defence::Blocking);
    assert_eq!((mission.agents.doing[1].direction, does(&mission, 1)), (5, "defend_shield_keep"));
    let blows = strike(&mut mission, 0);
    assert!(blows.len() == 1 && blows[0].0.blocked && blows[0].0.damage == 0.0);
    assert_eq!(mission.agents.lives[1].health, 50.0);
    // It takes half of the 30 of each blow, as long as he holds it up.
    assert_eq!(mission.shield(1).unwrap().hit_points, 35);
    (0..3).for_each(|_| _ = strike(&mut mission, 0));
    assert!(mission.shield(1).is_none());

    // From behind it is of no use.
    let mut mission = duel(1.0, &[SWORD], &[SWORD, SHIELD]);
    mission.agents.bodies[1].yaw = 0.0;
    mission.agents.controls[1].look.x = 0.0;
    mission.agents.controls[1].parry = Some(Way::Thrust);
    let blows = strike(&mut mission, 0);
    assert!(!blows[0].0.blocked && mission.agents.lives[1].health < 25.0);
}

#[test]
fn a_weapon_parries_only_the_way_that_it_is_held() {
    let blocked = |attack: Way| {
        let mut mission = duel(1.0, &[SWORD], &[SWORD]);
        mission.agents.controls[0].attack = Some(attack);
        go(&mut mission, 0.5);
        mission.agents.controls[1].parry = Some(Way::Right);
        mission.agents.controls[0].attack = None;
        let mut blows = vec![];
        while blows.is_empty() {
            blows = go(&mut mission, STEP);
        }
        (blows[0].0.blocked, mission.agents.doing[0].attack, does(&mission, 1).to_owned())
    };
    let (held, attack, parries) = blocked(Way::Right);
    assert!(held && attack == Attack::Parried);
    // What comes from the right of the one is on the left of the other.
    assert_eq!(parries, "defend_left_onehanded_parry_1");
    assert!(!blocked(Way::Over).0);
}

#[test]
fn somebody_holds_up_his_weapon_for_as_long_as_he_wants_to_and_a_little_longer() {
    let mut mission = duel(1.0, &[SWORD], &[SWORD]);
    mission.agents.controls[1].parry = Some(Way::Right);
    go(&mut mission, 9.0);
    let guard = |mission: &Mission| {
        let doing = &mission.agents.doing[1];
        (doing.defence, doing.direction)
    };
    assert_eq!(guard(&mission), (Defence::Parrying, 1));
    // He cannot say any more that it is against something else, unless he lets go of it first.
    mission.agents.controls[1].parry = Some(Way::Over);
    go(&mut mission, 1.0);
    assert_eq!(guard(&mission), (Defence::Parrying, 1));
    mission.agents.controls[1].parry = None;
    go(&mut mission, 0.4);
    assert_eq!(guard(&mission), (Defence::Parrying, 1));
    go(&mut mission, 0.2);
    assert_eq!((guard(&mission), does(&mission, 1)), ((Defence::None, -1), ""));
    // A strike does not have to wait for that.
    mission.agents.controls[1].parry = Some(Way::Right);
    go(&mut mission, 0.5);
    (mission.agents.controls[1].parry, mission.agents.controls[1].attack) =
        (None, Some(Way::Right));
    go(&mut mission, 0.1);
    assert_eq!(does(&mission, 1), "ready_slashright_onehanded");
    // And whoever readies one can hold his weapon up at any time.
    mission.agents.controls[1].parry = Some(Way::Right);
    go(&mut mission, 0.1);
    assert_eq!(mission.agents.doing[1].attack, Attack::None);
    assert_eq!(does(&mission, 1), "defend_left_onehanded_keep");
}

#[test]
fn whoever_is_held_off_cannot_strike_again_at_once() {
    // The time from a blow to the next strike, and whether the other one was ready sooner.
    let waits = |guard: bool, parry: bool| {
        let other: &[u32] = if guard { &[SWORD, SHIELD] } else { &[SWORD] };
        let mut mission = duel(1.0, &[SWORD], other);
        mission.agents.controls[1].parry = parry.then_some(Way::Right);
        mission.agents.controls[0].attack = Some(Way::Right);
        go(&mut mission, 0.5);
        mission.agents.controls[0].attack = None;
        while go(&mut mission, STEP).is_empty() {}
        mission.agents.controls[0].attack = Some(Way::Right);
        let begun = mission.agents.doing[0].begun;
        let steps = (0..).take_while(|_| {
            go(&mut mission, STEP);
            mission.agents.doing[0].begun == begun
        });
        steps.count() as f32 * STEP
    };
    // It is stopped early on its way, where it does not have all of its force yet, but he looks at the other one.
    for guard in [true, false] {
        let waited = waits(guard, true);
        assert!((0.33..0.4).contains(&waited), "{guard}: {waited}");
    }
    // Otherwise his strike goes on to its end.
    assert!(waits(false, false) > 0.4);
}

#[test]
fn a_strike_bounces_off_friends_and_walls_and_goes_through_a_horse() {
    let strikes = |far: f32, change: &dyn Fn(&mut Mission), ground: &dyn Ground| {
        let mut mission = duel(far, &[SWORD], &[]);
        change(&mut mission);
        mission.agents.controls[0].attack = Some(Way::Right);
        go(&mut mission, 0.5);
        mission.agents.controls[0].attack = None;
        let (mut blows, mut stops) = (0, false);
        for _ in 0..30 {
            mission.step(ground);
            blows += mission.take_blows().len();
            stops |= does(&mission, 0).starts_with("blocked");
        }
        (blows, stops)
    };
    let friends = |mission: &mut Mission| mission.set_relation(0, 1, 1);
    let nobody = |mission: &mut Mission| mission.set_relation(0, 1, 0);
    assert_eq!(strikes(1.0, &|_| (), &Level), (1, false));
    assert_eq!(strikes(1.0, &friends, &Level), (0, true));
    assert_eq!(strikes(1.0, &nobody, &Level), (0, true));
    // The last 0.3 metres of it meet no wall.
    assert_eq!(strikes(3.0, &|_| (), &Wall(0.5)), (0, true));
    assert_eq!(strikes(3.0, &|_| (), &Wall(0.9)), (0, false));
    // Something that hardly hurts bounces off as well.
    let weak = |mission: &mut Mission| mission.agents.factors[0].damage = 0.05;
    assert_eq!(strikes(1.0, &weak, &Level), (1, true));
}

#[test]
fn whoever_hardly_hurts_somebody_waits_only_until_his_weapon_is_back() {
    // From the moment that something stops it until he readies the next one.
    let waits = |change: &dyn Fn(&mut Mission)| {
        let mut mission = duel(1.0, &[SWORD], &[]);
        change(&mut mission);
        mission.agents.controls[0].attack = Some(Way::Right);
        go(&mut mission, 0.5);
        mission.agents.controls[0].attack = None;
        while !does(&mission, 0).starts_with("blocked") {
            go(&mut mission, STEP);
        }
        mission.agents.controls[0].attack = Some(Way::Right);
        let steps = (0..).take_while(|_| {
            go(&mut mission, STEP);
            !does(&mission, 0).starts_with("ready")
        });
        steps.count() as f32 * STEP
    };
    // `blocked_slashright_onehanded` takes 0.3 seconds, and whoever meets a friend cannot strike for 0.35.
    let light = waits(&|mission| mission.agents.factors[0].damage = 0.05);
    let friend = waits(&|mission| mission.set_relation(0, 1, 1));
    assert!((light - 0.3).abs() < 0.02, "{light}");
    assert!((friend - 0.35).abs() < 0.02, "{friend}");
}

#[test]
fn somebody_stumbles_to_the_side_to_which_a_weapon_goes() {
    let stumbles = |way: Vec3, yaw: f32, bone: usize, damage: f32| {
        let mut mission = duel(1.0, &[SWORD], &[]);
        mission.agents.bodies[1].yaw = yaw;
        mission.agents.controls[1].heading = Some(yaw);
        let (mut blow, _) = strike(&mut mission, 0)[0];
        let mut mission = duel(1.0, &[SWORD], &[]);
        mission.agents.bodies[1].yaw = yaw;
        (blow.along, blow.bone) = (way.normalize(), bone);
        mission.strike(&blow, damage);
        let of = |channel: usize| {
            let running = mission.agents.doing[1].channels[channel].running(&mission.rules.actions);
            running.map(|(action, _)| action.name.to_string())
        };
        if damage > 50.0 { of(0) } else { of(1) }.unwrap_or_default()
    };
    let (facing, turned) = (std::f32::consts::PI, 0.0);
    // His right is at -X, because he looks along -Y. Within 60 degrees of it, and beyond.
    assert_eq!(stumbles(Vec3::NEG_X, facing, 8, 5.0), "strike2_chest_right");
    assert_eq!(stumbles(Vec3::new(-0.55, 0.835, 0.0), facing, 8, 5.0), "strike2_chest_right");
    assert_eq!(stumbles(Vec3::new(-0.45, 0.893, 0.0), facing, 8, 5.0), "strike2_chest_front");
    assert_eq!(stumbles(Vec3::X, facing, 8, 5.0), "strike2_chest_left");
    assert_eq!(stumbles(Vec3::NEG_X, turned, 8, 5.0), "strike2_chest_back");
    // He falls to his right within 73 degrees of it, wherever he is hit but in his head and his belly.
    assert_eq!(stumbles(Vec3::new(-0.31, 0.95, 0.0), facing, 8, 90.0), "fall_right_front");
    assert_eq!(stumbles(Vec3::new(-0.29, 0.957, 0.0), facing, 17, 90.0), "fall_chest_front");
    assert_eq!(stumbles(Vec3::NEG_X, facing, 7, 90.0), "fall_abdomen_hold_front");
}

/// Level ground with something across Y 0.3 between these heights.
struct Bar([f32; 2]);

impl Ground for Bar {
    fn walk(&self, walk: &Walk) -> Footing {
        Level.walk(walk)
    }

    fn touches(&self, from: Vec3, to: Vec3) -> Option<Touch> {
        let at = from.lerp(to, (0.3 - from.y) / (to.y - from.y));
        let is_there = (from.y < 0.3) != (to.y < 0.3) && (self.0[0]..self.0[1]).contains(&at.z);
        let bar = Touch { at, normal: Vec3::NEG_Y, thing: None };
        is_there.then_some(bar).or_else(|| Level.touches(from, to))
    }

    fn terrain(&self, at: Vec2) -> Option<f32> {
        Level.terrain(at)
    }
}

#[test]
fn only_what_is_half_a_metre_above_his_feet_is_in_the_way_of_a_kick() {
    let kicks = |bar: [f32; 2]| {
        let mut mission = duel(0.95, &[SWORD], &[SWORD]);
        mission.agents.controls[0].kicks = true;
        (0..36).any(|_| {
            mission.step(&Bar(bar));
            !mission.take_blows().is_empty()
        })
    };
    assert_eq!([[0.0, 0.45], [0.0, 0.55], [0.55, 2.0]].map(kicks), [true, false, true]);
}

#[test]
fn a_thrust_meets_a_wall_only_in_the_middle_of_its_way() {
    // The shares of the thrust between which a wall stops it that is closer than the weapon is long.
    let meets = |progress: f32| {
        let mut mission = duel(3.0, &[SWORD], &[]);
        // `itcf_thrust_onehanded`, with which it can thrust.
        Arc::make_mut(&mut mission.rules).items[SWORD as usize].capabilities |= 1;
        mission.agents.controls[0].attack = Some(Way::Thrust);
        go(&mut mission, 0.5);
        mission.agents.controls[0].attack = None;
        while !(does(&mission, 0).starts_with("release")
            && mission.agents.doing[0].channels[1].progress >= progress)
        {
            go(&mut mission, STEP);
        }
        mission.step(&Wall(0.5));
        does(&mission, 0).starts_with("blocked")
    };
    assert_eq!([0.3, 0.4, 0.7, 0.8].map(meets), [false, true, true, false]);
}

/// What the sword does to somebody without armor if it was made ready for so many seconds.
fn plain(seconds: f32) -> f32 {
    28.0 * (1.0 + (seconds - 0.35) / 2.0)
}

#[test]
fn armor_takes_off_a_part_and_makes_the_rest_less() {
    let mut mission = duel(1.0, &[SWORD], &[SWORD, MAIL]);
    let blows = strike(&mut mission, 0);
    // 20 points against a cut: 0.45 to all of 0.8 of them are taken off 27.7 to 30.8, and the rest gets less by e to the
    // power of 0.014 for each of them.
    assert!((8.0..21.2).contains(&blows[0].0.damage), "{}", blows[0].0.damage);
    let more: Vec<f32> = (0..50)
        .map(|seed| {
            let mut mission = duel(1.0, &[SWORD], &[SWORD, MAIL]);
            mission.seed = seed;
            strike(&mut mission, 0)[0].0.damage
        })
        .collect();
    let [least, most] = [f32::min, f32::max].map(|of| more.iter().copied().reduce(of).unwrap());
    assert!((8.0..12.0).contains(&least) && (17.0..21.2).contains(&most), "{least} to {most}");
}

#[test]
fn power_strike_adds_eight_hundredths_for_each_level() {
    let mut mission = duel(1.0, &[SWORD], &[]);
    mission.agents.able[0].power_strike = 5;
    let blows = strike(&mut mission, 0);
    assert!((blows[0].0.raw / plain(0.5) - 1.4).abs() < 1e-3, "{}", blows[0].0.raw);
}

#[test]
fn whoever_falls_does_so_as_the_list_says_and_is_counted() {
    let mut mission = duel(1.0, &[SWORD], &[]);
    mission.agents.lives[1].health = 20.0;
    let blows = strike(&mut mission, 0);
    assert_eq!(blows[0].1, Effect { falls: true, dies: true, down: false });
    assert_eq!(mission.agents.lives[1].status, Status::Dead);
    let legs = mission.agents.doing[1].channels[0].running(&mission.rules.actions).unwrap();
    assert_eq!(legs.0.name, "fall_right_front");
    assert_eq!((mission.agents.lives[0].kills, mission.agents.lives[0].wounds), (1, 0));
    // He lies there, whatever he wanted to do.
    mission.agents.controls[1].go.y = 1.0;
    let before = mission.agents.bodies[1].at;
    go(&mut mission, 2.0);
    assert_eq!(mission.agents.bodies[1].at, before);
}

#[test]
fn a_game_may_have_its_own_damage() {
    let mut mission = duel(1.0, &[SWORD], &[]);
    let mut rules = rules();
    rules.laws.damage = Law::new("clubs", Arc::new(|_, _| (100.0, Hurts::Blunt)));
    mission.rules = Arc::new(rules);
    let blows = strike(&mut mission, 0);
    assert_eq!(blows[0].1, Effect { falls: true, dies: false, down: false });
    assert_eq!(mission.agents.lives[1].status, Status::Wounded);
    assert_eq!(mission.agents.lives[0].wounds, 1);
}

#[test]
fn in_a_crowd_each_strike_finds_its_own_enemy() {
    // Pairs in a wide field, each far from the others.
    let mut mission = duel(1.0, &[SWORD], &[SWORD]);
    for n in 1..100 {
        for team in 0..2 {
            let mut gear = Gear::default();
            gear.items[0] = Some(Item::new(&mission.rules.items, SWORD, 0));
            let at = Vec3::new((n % 10) as f32 * 7.0, (n / 10) as f32 * 7.0 + team as f32, 0.0);
            let who = Arrival {
                kind: Kind::Human,
                origin: Origin { troop: 1, party: -1, entry: 0, dna: 0 },
                able: Able { proficiencies: [100; 7], ..Able::default() },
                at: Frame::upright(at, if team == 0 { 0.0 } else { std::f32::consts::PI }),
                health: 50.0,
                side: Side { team, group: team, ..Side::default() },
                gear,
                scale: 1.0,
            };
            let id = mission.arrive(who).unwrap();
            mission.agents.minds[id].steered = true;
            mission.hold(id, Some(0));
        }
    }
    let all: Vec<AgentId> = mission.agents.iter().filter(|id| id % 2 == 0).collect();
    all.iter().for_each(|id| mission.agents.controls[*id].attack = Some(Way::Right));
    go(&mut mission, 0.5);
    all.iter().for_each(|id| mission.agents.controls[*id].attack = None);
    let mut blows: Vec<_> = go(&mut mission, 1.0).iter().map(|(b, _)| (b.by, b.to)).collect();
    blows.sort_unstable();
    assert_eq!(blows, all.iter().map(|id| (*id, id + 1)).collect::<Vec<_>>());
}

#[test]
fn what_he_can_and_how_fast_they_meet_change_the_damage() {
    let raw = |change: fn(&mut Mission)| {
        let mut mission = duel(1.0, &[SWORD], &[]);
        change(&mut mission);
        strike(&mut mission, 0)[0].0.raw
    };
    let near = |own: f32, wanted: f32| assert!((own - wanted).abs() < 0.5, "{own}, not {wanted}");
    let usual = plain(0.5);
    near(raw(|_| ()), usual);
    near(raw(|mission| mission.agents.able[0].strength = 15), usual + 3.0);
    near(raw(|mission| mission.agents.able[0].proficiencies = [0; 7]), usual * 0.85);
    near(raw(|mission| mission.agents.able[0].proficiencies[0] = 200), usual * 1.15);
    // A strike from the side gets no faster by somebody who comes straight on. A thrust of 19.5 metres a second does.
    near(raw(|mission| mission.agents.controls[1].go.y = 1.0), usual);
}

/// Lets people fight by themselves until one side has fallen, and gives how many are left of each.
fn fought(mission: &mut Mission) -> [usize; 2] {
    let left = |mission: &Mission| {
        let alive = |team: i32| {
            let all = mission.agents.iter().filter(|id| mission.agents.is_alive(*id));
            all.filter(|id| mission.agents.sides[*id].team == team).count()
        };
        [alive(0), alive(1)]
    };
    for _ in 0..(120.0 / STEP) as usize {
        go(mission, STEP);
        if left(mission).contains(&0) {
            break;
        }
    }
    left(mission)
}

#[test]
fn enemies_go_for_each_other_and_fight_until_one_side_has_fallen() {
    let run = |seed: u64| {
        let mut mission = duel(12.0, &[SWORD], &[SWORD, SHIELD]);
        mission.seed = seed;
        mission.agents.minds.iter_mut().for_each(|mind| mind.steered = false);
        let left = fought(&mut mission);
        assert!(left == [0, 1] || left == [1, 0], "{left:?}");
        mission
    };
    // The same seed gives the same fight.
    assert!(run(1) == run(1) && run(1) != run(2));
}

#[test]
fn whoever_holds_a_place_goes_back_to_it_and_fights_only_nearby() {
    let mut mission = duel(40.0, &[SWORD], &[SWORD]);
    mission.agents.minds[1].steered = false;
    mission.order(1, 9, 0);
    let place = Frame::upright(Vec3::new(5.0, 45.0, 0.0), 1.0);
    mission.orders_mut(1, 9).into_iter().flatten().for_each(|orders| orders.at = Some(place));
    go(&mut mission, 6.0);
    let body = mission.agents.bodies[1];
    // He stands on the left end of the first row, and looks as the place does.
    let left = place.at + place.axes * (Vec3::NEG_X * 4.5);
    assert!(body.at.distance(left) < 0.6, "{}", body.at);
    assert!(
        (body.yaw - 1.0).abs() < 0.01 && mission.agents.minds[1].behavior == behavior::GO_TO_POS
    );
    // Somebody comes near.
    mission.agents.put(0, Frame::upright(left + Vec3::Y * 4.0, 0.0));
    go(&mut mission, 1.0);
    assert_eq!(mission.agents.minds[1].behavior, behavior::MELEE);
    assert_eq!(mission.agents.minds[1].behavior_target, Some(0));
}

#[test]
fn whoever_flees_runs_from_the_enemy_and_is_gone_at_the_edge() {
    let mut mission = duel(10.0, &[SWORD], &[SWORD]);
    mission.bounds = [Vec2::splat(-30.0), Vec2::splat(30.0)];
    mission.agents.minds[1].steered = false;
    mission.agents.minds[1].flees = true;
    go(&mut mission, 3.0);
    assert!(mission.agents.bodies[1].at.y > 14.0);
    go(&mut mission, 8.0);
    assert!(!mission.agents.there[1]);
    assert_eq!(mission.agents.lives[1].status, Status::Routed);
}

/// So many of each side in one heap, so far apart, who do what they want to.
fn armies(own: usize, theirs: usize, far: f32) -> Mission {
    let mut mission = duel(far, &[SWORD], &[SWORD]);
    for (team, count) in [(0, own), (1, theirs)] {
        for n in 1..count {
            let mut gear = Gear::default();
            gear.items[0] = Some(Item::new(&mission.rules.items, SWORD, 0));
            let at = Vec3::new((n % 5) as f32 * 0.8, team as f32 * far + (n / 5) as f32 * 0.8, 0.0);
            let who = Arrival {
                kind: Kind::Human,
                origin: Origin { troop: 1, party: -1, entry: 0, dna: n as u32 },
                able: Able::default(),
                at: Frame::upright(at, if team == 0 { 0.0 } else { std::f32::consts::PI }),
                health: 50.0,
                side: Side { team, group: team, ..Side::default() },
                gear,
                scale: 1.0,
            };
            mission.arrive(who).unwrap();
        }
    }
    mission.agents.minds.iter_mut().for_each(|mind| mind.steered = false);
    mission
}

#[test]
fn a_division_charges_side_by_side_and_shares_the_enemies() {
    let mut mission = armies(10, 10, 60.0);
    go(&mut mission, 5.0);
    let mut across: Vec<f32> = (mission.agents.iter())
        .filter(|id| mission.agents.sides[*id].team == 0)
        .map(|id| mission.agents.bodies[id].at.x)
        .collect();
    across.sort_by(f32::total_cmp);
    // Ten in a row, a metre from one to the next.
    let gaps: Vec<f32> = across.windows(2).map(|pair| pair[1] - pair[0]).collect();
    assert!(gaps.iter().all(|gap| (0.8..1.3).contains(gap)), "{gaps:?}");
    // When they meet, nobody has more than two against him.
    while mission.agents.bodies[0].at.distance(mission.agents.bodies[1].at) > 6.0 {
        go(&mut mission, 0.25);
    }
    let targets: Vec<AgentId> =
        mission.agents.minds.iter().filter_map(|mind| mind.behavior_target).collect();
    let most = targets.iter().map(|id| targets.iter().filter(|other| *other == id).count()).max();
    assert!(most.unwrap() <= 2, "{targets:?}");
}

#[test]
fn a_battle_goes_the_same_way_on_one_core_and_on_many() {
    let fought = |cores| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(cores).build().unwrap();
        pool.install(|| {
            let mut mission = armies(150, 150, 8.0);
            go(&mut mission, 3.0);
            let people = mission.agents.bodies.iter().zip(&mission.agents.lives);
            people.map(|(body, life)| (body.at, body.yaw, life.health)).collect::<Vec<_>>()
        })
    };
    let one = fought(1);
    assert!(one.iter().any(|(.., health)| *health < 50.0), "nobody has been hit");
    assert_eq!([4, 8].map(fought), [one.clone(), one]);
}

#[test]
fn orders_say_how_a_division_stands() {
    let wide = |orders: &[i64]| {
        let mut mission = armies(12, 1, 200.0);
        orders.iter().for_each(|order| mission.order(0, 9, *order));
        go(&mut mission, 8.0);
        let own = mission.agents.iter().filter(|id| mission.agents.sides[*id].team == 0);
        let x: Vec<f32> = own.map(|id| mission.agents.bodies[id].at.x).collect();
        x.iter().fold(f32::MIN, |a, b| a.max(*b)) - x.iter().fold(f32::MAX, |a, b| a.min(*b))
    };
    // Ten side by side if nobody says anything, twelve in one row, and six in two.
    let near = |own: f32, wanted: f32| assert!((own - wanted).abs() < 1.0, "{own}, not {wanted}");
    near(wide(&[]), 9.0);
    near(wide(&[22]), 11.0);
    near(wide(&[23]), 5.0);
    // Told to spread out twice.
    near(wide(&[8, 8]), 13.5);
}

#[test]
fn a_script_lets_somebody_strike_and_hold_his_weapon_ready() {
    let mut mission = duel(1.0, &[SWORD], &[SWORD]);
    let act = |holds| Some(Act::Strike { way: Way::Right, holds, until: 60.0 });
    mission.agents.minds[0].acts = act(true);
    assert!(go(&mut mission, 2.0).is_empty());
    assert_eq!(mission.agents.doing[0].attack, Attack::Readying);
    mission.agents.minds[0].acts = act(false);
    let blows = go(&mut mission, 0.5);
    assert_eq!((blows.len(), mission.agents.minds[0].acts), (1, None));
    // He does it once.
    assert!(go(&mut mission, 2.0).is_empty());
    mission.agents.minds[1].acts = Some(Act::Parry { way: Way::Right, until: mission.time + 1.0 });
    let blocked = strike(&mut mission, 0);
    assert!(blocked[0].0.blocked, "{:?}", blocked[0].0);
    go(&mut mission, 1.0);
    assert!(!strike(&mut mission, 0)[0].0.blocked);
}

#[test]
fn a_weapon_is_put_away_before_the_next_one_is_drawn_and_strikes_only_then() {
    let mut mission = duel(9.0, &[SWORD, SHIELD, SWORD, LONG], &[]);
    let wants = |mission: &mut Mission, what: Carry| {
        mission.agents.controls[0].carries = Some(what);
        go(mission, STEP);
        mission.agents.gear[0].held
    };
    assert_eq!(wants(&mut mission, Carry::Next), [Some(2), Some(1)]);
    assert_eq!(
        (does(&mission, 0), mission.seen_in_hands(0)),
        ("unequip_sword", [Some(0), Some(1)])
    );
    assert_eq!(
        mission.take_handled(),
        [(0, Handled::PutAway(SWORD, 0)), (0, Handled::Wielded(SWORD, 2))]
    );
    mission.agents.controls[0].attack = Some(Way::Right);
    go(&mut mission, 0.4);
    assert_eq!((does(&mission, 0), mission.seen_in_hands(0)), ("equip_sword", [Some(2), Some(1)]));
    assert_eq!(mission.agents.doing[0].attack, Attack::None);
    go(&mut mission, 0.8);
    assert_eq!(does(&mission, 0), "ready_slashright_onehanded");
    mission.agents.controls[0].attack = None;
    go(&mut mission, 2.0);
    // What is long needs both hands, and there is none left for the shield.
    assert_eq!(wants(&mut mission, Carry::Next), [Some(3), None]);
    go(&mut mission, 2.0);
    assert_eq!(wants(&mut mission, Carry::Shield), [Some(3), None]);
    assert_eq!(wants(&mut mission, Carry::Take(0)), [Some(0), Some(1)]);
    go(&mut mission, 2.0);
    assert_eq!(wants(&mut mission, Carry::Shield), [Some(0), None]);
    assert_eq!(does(&mission, 0), "unequip_shield");
    go(&mut mission, 2.0);
    assert_eq!(wants(&mut mission, Carry::Shield), [Some(0), Some(1)]);
    go(&mut mission, 2.0);
    assert_eq!(wants(&mut mission, Carry::Sheathe), [None, None]);
}

#[test]
fn what_somebody_drops_is_picked_up_as_it_was() {
    let mut mission = duel(9.0, &[SWORD, SHIELD], &[]);
    let wants = |mission: &mut Mission, what: Carry| {
        mission.agents.controls[0].carries = Some(what);
        go(mission, 1.5);
    };
    mission.agents.gear[0].items[1].as_mut().unwrap().hit_points = 7;
    wants(&mut mission, Carry::Drop);
    assert_eq!((mission.agents.gear[0].held, mission.held(0)), ([None, Some(1)], None));
    wants(&mut mission, Carry::Drop);
    assert!(mission.agents.gear[0].items.iter().all(Option::is_none));
    assert_eq!(mission.things.of(Sort::SpawnedItem, SHIELD.into()).len(), 1);
    let lies = mission.item_ahead(&Level, 0).map(|thing| mission.things.get(thing).unwrap().kind);
    assert_eq!(lies, Some(SWORD.into()));
    wants(&mut mission, Carry::PickUp);
    wants(&mut mission, Carry::PickUp);
    wants(&mut mission, Carry::PickUp);
    let gear = mission.agents.gear[0];
    assert_eq!(gear.held, [Some(0), Some(1)]);
    assert_eq!(gear.items[1].map(|item| (item.kind, item.hit_points)), Some((SHIELD, 7)));
    assert!(mission.item_ahead(&Level, 0).is_none());
    let handled = mission.take_handled();
    let picked = handled.iter().filter(|(_, what)| matches!(what, Handled::PickedUp(..)));
    assert_eq!((picked.count(), handled.len()), (2, 6));
}

#[test]
fn somebody_jumps_as_high_as_he_can_and_lands() {
    let mut mission = duel(9.0, &[SWORD], &[]);
    mission.agents.controls[0].go = Vec2::Y;
    go(&mut mission, 1.0);
    let fast = mission.agents.bodies[0].speed.y;
    mission.agents.controls[0].jumps = true;
    let (mut highest, mut lands) = (0.0f32, None);
    for step in 0..120 {
        go(&mut mission, STEP);
        let body = mission.agents.bodies[0];
        highest = highest.max(body.at.z);
        // He keeps his way, and does not jump again while he lands.
        mission.agents.controls[0].jumps = step < 60;
        if lands.is_none() && body.lifts.is_none() {
            lands = Some(step as f32 * STEP);
        }
        // He gets 0.6 metres a second faster, and the air takes hardly any of it.
        if lands.is_none() {
            assert!((fast + 0.48..fast + 0.6).contains(&body.speed.y), "{} {fast}", body.speed);
        }
    }
    // 4.5 metres a second upwards, and 9.8 less after each one.
    assert!((highest - 1.02).abs() < 0.01, "{highest}");
    assert!((lands.unwrap() - 0.92).abs() < 0.02, "{lands:?}");
    assert_eq!(mission.agents.bodies[0].at.z, 0.0);
}

#[test]
fn a_kick_meets_somebody_once_and_makes_him_stumble() {
    let mut mission = duel(0.8, &[SWORD], &[SWORD]);
    mission.agents.controls[1].attack = Some(Way::Right);
    go(&mut mission, 0.5);
    mission.agents.controls[0].kicks = true;
    // He stands, so that he kicks without getting ready for it.
    let legs = |mission: &Mission, id: usize| {
        let running = mission.agents.doing[id].channels[0].running(&mission.rules.actions);
        running.unwrap().0.name.to_string()
    };
    let mut blows = go(&mut mission, STEP);
    assert_eq!(legs(&mission, 0), "kick_right_leg");
    while blows.is_empty() {
        blows = go(&mut mission, STEP);
    }
    mission.agents.controls[0].kicks = false;
    let [(blow, _)] = blows[..] else { panic!("{blows:?}") };
    // 0.35 for each of ten points more than his strength, which is none.
    assert_eq!((blow.by, blow.to, blow.raw, blow.hurts), (0, 1, 3.5, Hurts::Blunt));
    // What he was about to do ends, and he is pushed away.
    assert_eq!((&*legs(&mission, 1), does(&mission, 1)), ("strike3_chest_front", ""));
    assert_eq!(mission.agents.doing[1].attack, Attack::None);
    assert!(go(&mut mission, 1.0).is_empty());
    // 2.24 metres a second at first, and for 0.6 seconds he loses three quarters of it in each.
    let far = mission.agents.bodies[1].at.y - 0.8;
    assert!((1.05..1.1).contains(&far), "{far}");
    let mut far = duel(1.6, &[SWORD], &[SWORD]);
    far.agents.controls[0].kicks = true;
    assert!(go(&mut far, 0.6).is_empty());
}

#[test]
fn a_fall_is_the_fault_of_whoever_has_just_pushed_him() {
    let by = |later: f32| {
        let mut mission = duel(0.8, &[SWORD], &[SWORD]);
        mission.agents.controls[0].kicks = true;
        while go(&mut mission, STEP).is_empty() {}
        mission.agents.controls[0].kicks = false;
        go(&mut mission, later);
        // Twelve metres above the ground.
        mission.agents.bodies[1].at.z = 12.0;
        mission.agents.bodies[1].lifts = Some(0.0);
        let blows = go(&mut mission, 3.0);
        let [(blow, _)] = blows[..] else { panic!("{blows:?}") };
        assert!(blow.how.falls && blow.raw > 30.0, "{blow:?}");
        blow.by
    };
    // He has himself under control again after 0.6 seconds.
    assert_eq!([0.1, 1.0].map(by), [0, 1]);
}

#[test]
fn a_strike_meets_those_whom_somebody_sees_late_where_he_sees_them() {
    let blows = |late: f32| {
        let mut mission = duel(1.1, &[SWORD], &[SWORD]);
        mission.keep_past(0.4);
        mission.sees_late(0, late);
        mission.agents.controls[0].attack = Some(Way::Right);
        go(&mut mission, 0.5);
        // The other one goes back, and is out of reach by now.
        mission.agents.bodies[1].at.y += 2.0;
        mission.agents.controls[0].attack = None;
        go(&mut mission, 0.25).len()
    };
    assert_eq!([0.0, 0.3, 60.0].map(blows), [0, 1, 1]);
}

#[test]
fn whoever_goes_through_his_steps_once_more_gets_to_the_same_place() {
    let mut mission = duel(3.0, &[SWORD, SWORD], &[SWORD]);
    let mut again = mission.clone();
    let wants = |step: usize| Control {
        go: Vec2::new(0.3, 1.0),
        look: Vec2::new(step as f32 * 0.02, 0.0),
        jumps: step == 40,
        attack: (step > 60).then_some(Way::Right),
        carries: (step == 5).then_some(Carry::Next),
        ..Control::default()
    };
    for step in 0..100 {
        mission.agents.controls[0] = wants(step);
        mission.step(&Level);
        again.agents.controls[0] = wants(step);
        again.replay(0, &Level);
    }
    assert_eq!(mission.agents.bodies[0], again.agents.bodies[0]);
    assert_eq!(mission.agents.gear[0], again.agents.gear[0]);
    assert_eq!(mission.agents.doing[0].attack, again.agents.doing[0].attack);
    assert_eq!((again.time, again.take_handled().len()), (0.0, 0));
}

/// Level ground with a wall across the way of somebody who looks along Y.
struct Wall(f32);

impl Ground for Wall {
    fn walk(&self, walk: &Walk) -> Footing {
        Level.walk(walk)
    }

    fn touches(&self, from: Vec3, to: Vec3) -> Option<Touch> {
        let crosses = (from.y < self.0) != (to.y < self.0);
        let wall = Touch { at: to.with_y(self.0), normal: Vec3::NEG_Y, thing: None };
        crosses.then_some(wall).or_else(|| Level.touches(from, to))
    }

    fn terrain(&self, at: Vec2) -> Option<f32> {
        Level.terrain(at)
    }
}

#[test]
fn nobody_reaches_through_a_wall_for_what_lies_behind_it() {
    let mut mission = duel(9.0, &[SWORD], &[]);
    mission.agents.controls[0].carries = Some(Carry::Drop);
    go(&mut mission, 1.0);
    assert!(mission.item_ahead(&Wall(0.3), 0).is_none());
    assert!(mission.item_ahead(&Wall(2.0), 0).is_some());
}

#[test]
fn whoever_drops_and_picks_up_without_an_end_leaves_room_for_the_others() {
    let mut mission = duel(9.0, &[SWORD], &[]);
    let before = mission.things.len();
    for _ in 0..100 {
        for what in [Carry::Drop, Carry::PickUp] {
            mission.agents.controls[0].carries = Some(what);
            go(&mut mission, 1.0);
        }
    }
    assert!(mission.things.len() <= before + 2, "{}", mission.things.len());
    // A new weapon each time, and all of them stay on the ground.
    for _ in 0..30 {
        mission.agents.gear[0].items[0] = Some(Item::new(&mission.rules.items, SWORD, 0));
        mission.hold(0, Some(0));
        mission.agents.controls[0].carries = Some(Carry::Drop);
        go(&mut mission, 0.1);
    }
    let lie = |mission: &Mission| mission.things.of(Sort::SpawnedItem, SWORD.into()).len();
    assert_eq!(lie(&mission), 8);
    go(&mut mission, 181.0);
    assert_eq!(lie(&mission), 0);
}

#[test]
fn something_that_was_made_into_something_else_keeps_its_number_for_itself() {
    let mut mission = duel(9.0, &[SWORD], &[]);
    let at = Frame::upright(Vec3::Y, 0.0);
    let item = |mission: &Mission, kind| Item::new(&mission.rules.items, kind, 0);
    let first = item(&mission, SWORD);
    let first = mission.drop_item(first, at, 0.0).unwrap();
    mission.send_thing(first, Frame::upright(Vec3::Y * 2.0, 0.0), 1.0, 0.0);
    mission.replace_thing(first, Sort::SpawnedItem, SHIELD.into());
    let second = item(&mission, LONG);
    let second = mission.drop_item(second, Frame::upright(Vec3::Y * 9.0, 0.0), 0.0).unwrap();
    assert_ne!(first, second);
    // It is a shield now, still goes where it was sent, and can be picked up.
    go(&mut mission, 1.5);
    let thing = mission.things.get(first).unwrap();
    assert_eq!((thing.kind, thing.at.at.y, thing.item), (SHIELD.into(), 2.0, None));
    assert_eq!(mission.item_ahead(&Level, 0), Some(first));
    // What is gone gives its number back, once.
    mission.replace_thing(second, Sort::SpawnedProp, 0);
    mission.things.remove(second);
    mission.things.remove(first);
    mission.things.remove(first);
    let new: Vec<_> = (0..3)
        .map(|_| {
            let sword = item(&mission, SWORD);
            mission.drop_item(sword, at, 0.0).unwrap()
        })
        .collect();
    assert_eq!(new[0], first);
    assert!(new[1] != new[2] && new[1..].iter().all(|id| *id > second), "{new:?}");
}

#[test]
fn a_strike_meets_several_if_a_script_says_so_and_goes_through_parries() {
    let three = |strikes: u32| {
        let mut mission = duel(1.0, &[SWORD], &[SWORD]);
        // Two more beside the first one.
        for x in [-0.2, 0.2] {
            let who = Arrival {
                kind: Kind::Human,
                origin: Origin { troop: 1, party: -1, entry: 0, dna: 0 },
                able: Able::default(),
                at: Frame::upright(Vec3::new(x, 1.0, 0.0), 0.0),
                health: 50.0,
                side: Side { team: 1, group: 1, ..Side::default() },
                gear: Gear::default(),
                scale: 1.0,
            };
            let id = mission.arrive(who).unwrap();
            mission.agents.minds[id].steered = true;
            mission.agents.bodies[id].fixed = true;
        }
        mission.agents.bodies[1].fixed = true;
        mission.agents.extras_mut(0).strikes = strikes;
        let mut met: Vec<AgentId> =
            strike(&mut mission, 0).iter().map(|(blow, _)| blow.to).collect();
        met.sort_unstable();
        met
    };
    assert_eq!((three(1).len(), three(2).len(), three(9)), (1, 2, vec![1, 2, 3]));
    let blocked = |crushes: u8, hard: f32| {
        let mut mission = duel(1.0, &[SWORD], &[SWORD]);
        mission.agents.factors[0].damage = hard;
        mission.agents.extras_mut(0).crushes = crushes;
        mission.agents.controls[1].parry = Some(Way::Right);
        strike(&mut mission, 0)[0].0.blocked
    };
    // One that only counts from above does not help against a parry from the side, and none does if the strike is weak.
    assert_eq!([0, 1, 2].map(|crushes| blocked(crushes, 12.0)), [true, true, false]);
    assert!(blocked(2, 1.0));
}

#[test]
fn time_and_movements_go_faster_for_one_and_a_stunned_man_strikes_nobody() {
    let mut mission = duel(9.0, &[SWORD], &[SWORD]);
    mission.agents.extras_mut(0).time = 2.0;
    for id in [0, 1] {
        mission.agents.controls[id].attack = Some(Way::Right);
        mission.agents.controls[id].go = Vec2::Y;
    }
    go(&mut mission, 0.1);
    let ready = [0, 1].map(|id| mission.agents.doing[id].channels[1].progress);
    assert!((ready[0] / ready[1] - 2.0).abs() < 0.01, "{ready:?}");
    let far = [0, 1].map(|id| (mission.agents.bodies[id].at.y - 9.0 * id as f32).abs());
    assert!(far[0] > far[1] * 1.9, "{far:?}");
    let until = mission.time + 1.0;
    mission.agents.extras_mut(1).stunned = until;
    go(&mut mission, 0.1);
    assert_eq!(mission.agents.doing[1].attack, Attack::None);
    mission.agents.controls[1].attack = Some(Way::Right);
    go(&mut mission, 0.5);
    assert_eq!(mission.agents.doing[1].attack, Attack::None);
}

#[test]
fn somebody_shows_a_movement_of_his_own_and_nothing_else_changes() {
    let mut mission = duel(1.0, &[SWORD], &[SWORD]);
    let find = |mission: &Mission, name: &str| mission.rules.actions.find(name).unwrap();
    let usual = find(&mission, "ready_slashright_onehanded");
    let other = find(&mission, "ready_overswing_onehanded");
    mission.agents.extras_mut(0).personal.insert(usual, other);
    mission.agents.controls[0].attack = Some(Way::Right);
    go(&mut mission, 1.0);
    assert_eq!(does(&mission, 0), "ready_overswing_onehanded");
    assert_eq!(mission.agents.doing[0].channels[1].action(), Some(usual));
    mission.agents.controls[0].attack = None;
    assert_eq!(go(&mut mission, 0.5).len(), 1);
}

#[test]
fn a_bone_that_a_script_turns_takes_along_what_hangs_from_it() {
    let mut mission = duel(9.0, &[SWORD], &[]);
    let rules = mission.rules.clone();
    let figure = rules.figure.as_ref().unwrap();
    let foot = |mission: &Mission| mission.bones(figure, 0)[FOOT].translation;
    let before = foot(&mission);
    let turn = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
    let turn = Turn { from: Quat::IDENTITY, to: turn, begins: 0.0, lasts: 1.0 };
    // All bones hang from the first one, which is one metre above the ground.
    mission.agents.extras_mut(0).bones.insert(0, turn);
    go(&mut mission, 2.0);
    let after = foot(&mission);
    assert!((before.y - 0.7).abs() < 1e-3 && (after.x + 0.7).abs() < 1e-3, "{before} {after}");
    let hit = mission.first_on(Vec3::new(-3.0, 0.0, 1.0), Vec3::new(3.0, 0.0, 1.0), 100).0;
    assert!(hit.is_some_and(|(id, at, _)| id == 0 && at.x < -0.2), "{hit:?}");
}

#[test]
fn nobody_jumps_or_kicks_again_before_some_time_has_passed() {
    let mut mission = duel(9.0, &[SWORD], &[SWORD]);
    // When he leaves the ground, if he wants to all the time.
    let mut begins = vec![];
    for step in 0..(6.5 / STEP) as usize {
        let was = mission.agents.bodies[0].lifts.is_some();
        mission.agents.controls[0].jumps = true;
        mission.step(&Level);
        if !was && mission.agents.bodies[0].lifts.is_some() {
            begins.push((step as f32 * STEP).round());
        }
    }
    assert_eq!(begins, [0.0, 2.0, 4.0, 6.0]);
}

#[test]
fn nobody_is_hit_outside_of_the_room_that_a_script_has_given_him() {
    let far = ([Vec3::new(0.0, 1.0, 9.0), Vec3::new(0.0, 1.0, 10.0)], 0.4);
    let near = ([Vec3::new(0.0, 1.0, 0.4), Vec3::new(0.0, 1.0, 1.6)], 0.4);
    let hits = [None, Some(far), Some(near)].map(|hull| {
        let mut mission = duel(1.0, &[SWORD], &[SWORD]);
        mission.agents.extras_mut(1).hull = hull;
        strike(&mut mission, 0).len()
    });
    assert_eq!(hits, [1, 0, 1]);
}
