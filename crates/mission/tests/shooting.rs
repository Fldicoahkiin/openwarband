//! Bows, crossbows and thrown weapons: how they are drawn, how missiles fly, and what they do.

use glam::{Mat3, Vec2, Vec3};
use openwarband_assets as assets;
use openwarband_mission::{
    Able, Actions, AgentId, Arrival, Attack, Blow, Capsule, Clips, Figure, Footing, Frame, Gear,
    Ground, Handled, Hurts, Item, ItemKind, Kind, Law, Level, Mission, Origin, Rulebook, STEP,
    Side, Skeleton, Touch, Walk, Way, behavior,
};
use std::sync::Arc;

/// Movements as in `actions.txt`: `ready_` stays at its end, and the others run once.
const KEEPS: u32 = 0x0420_000a;
const ONCE: u32 = 0x0220_000a;
const LIST: [(&str, u32, f32); 21] = [
    ("stand_unarmed", 0, 1.0),
    ("run_forward", 0, 1.0),
    ("ready_bow", KEEPS, 1.5),
    ("release_bow", ONCE, 0.3),
    ("ready_crossbow", KEEPS, 1.5),
    ("release_crossbow", ONCE, 0.2),
    ("reload_crossbow", ONCE, 1.0),
    ("ready_javelin", KEEPS, 0.6),
    ("release_javelin", ONCE, 0.9),
    ("ready_slashright_onehanded", KEEPS, 0.35),
    ("release_slashright_onehanded", ONCE, 0.6),
    ("defend_shield", 0x0400_000e, 0.75),
    ("reload_crossbow_horseback", ONCE, 1.6),
    ("ready_musket", KEEPS, 1.5),
    ("release_musket", ONCE, 0.3),
    ("reload_musket", ONCE, 2.0),
    ("reload_musket_full", ONCE, 2.5),
    ("reload_musket_two_third", ONCE, 1.7),
    ("reload_musket_one_third", ONCE, 0.6),
    ("jump", ONCE, 1.0),
    ("strike_chest_front_stop", 0x0300_000f, 0.5),
];

/// A bow with 52 m/s and arrows, a crossbow and bolts, javelins, a sword, a shield, and a musket with 160 m/s and bullets.
const ITEMS: &str = "itemsfile version 3
9
 itm_bow Bow Bows 1 bow 0 8 4096 100 0 1.0 100 0 0 0 0 0 100 52 0 0 271 0 
 0
0
 itm_arrows Arrows Arrows 1 arrow 0 5 0 100 0 3.0 100 0 0 0 0 0 0 0 95 3 257 0 
 0
0
 itm_crossbow Crossbow Crossbows 1 crossbow 0 9 16384 100 0 3.0 100 0 0 0 0 0 100 66 0 1 305 0 
 0
0
 itm_bolts Bolts Bolts 1 bolt 0 6 0 100 0 2.0 100 0 0 0 0 0 0 0 63 5 257 0 
 0
0
 itm_javelin Javelins Javelins 1 javelin 0 10 262144 100 0 4.0 100 0 0 0 0 0 100 25 75 2 290 0 
 0
0
 itm_sword Sword Swords 1 sword 0 2 4 100 0 1.5 100 0 0 0 0 0 100 0 100 0 0 28 
 0
0
 itm_shield Shield Shields 1 shield 0 7 0 100 0 2.0 100 0 0 0 0 50 100 0 50 0 0 0 
 0
0
 itm_musket Musket Muskets 1 musket 0 17 549756338176 100 0 4.0 100 0 0 0 0 0 100 160 0 1 300 0 
 0
0
 itm_bullets Bullets Bullets 1 bullet 0 18 0 100 0 2.0 100 0 0 0 0 0 0 0 3 20 257 0 
 0
0
";
const BOW: u32 = 0;
const ARROWS: u32 = 1;
const CROSSBOW: u32 = 2;
const BOLTS: u32 = 3;
const JAVELINS: u32 = 4;
const SWORD: u32 = 5;
const SHIELD: u32 = 6;
const MUSKET: u32 = 7;
const BULLETS: u32 = 8;

/// The face of the shield looks ahead, and its upper end is up.
const SHIELD_ARM: Mat3 = Mat3::from_cols(
    Vec3::new(-std::f32::consts::FRAC_1_SQRT_2, 0.0, std::f32::consts::FRAC_1_SQRT_2),
    Vec3::new(std::f32::consts::FRAC_1_SQRT_2, 0.0, std::f32::consts::FRAC_1_SQRT_2),
    Vec3::Y,
);

fn rules() -> Rulebook {
    let mut text = format!("{}\n", LIST.len());
    for (name, flags, seconds) in LIST {
        text += &format!(" {name} 0 {flags}  1\n  {seconds} clip 0 30 0 0 0.0 0.0 0.0 0.0 \n");
    }
    let table = |file: &str, text: &str| openwarband_module::read(file, text.into()).unwrap();
    let actions = Actions::new(&table("actions.txt", &text)).unwrap();
    let mut rules = Rulebook::new(actions, ItemKind::all(&table("item_kinds1.txt", ITEMS)));
    // Everybody is a pole from his feet to his head.
    let bone = |n: usize| assets::Bone {
        name: format!("bone {n}"),
        parent: if n == 0 { None } else { Some(0) },
        // The arm holds a shield before him, and the head is up there.
        axes: match n {
            12 => SHIELD_ARM.to_cols_array(),
            // The chest and the head: their Y is up, and their Z ahead.
            8 | 9 => Mat3::from_cols(Vec3::NEG_X, Vec3::Z, Vec3::Y).to_cols_array(),
            _ => Mat3::IDENTITY.to_cols_array(),
        },
        position: match n {
            8 => [0.0, 0.0, 1.2],
            9 => [0.0, 0.0, 1.6],
            12 => [-0.14, 0.35, 1.3],
            _ => [0.0; 3],
        },
    };
    let skeleton = assets::Skeleton::new("skel_human".into(), (0..20).map(bone).collect()).unwrap();
    rules.figure = Some(Figure {
        skeleton: Skeleton::new(&skeleton),
        clips: Arc::new(Clips::default()),
        capsules: vec![Capsule { bone: 7, ends: [Vec3::ZERO, Vec3::Z * 1.8], radius: 0.25 }],
        items: [14, 19],
        foot: None,
        head: None,
    });
    rules
}

/// One with these things who looks along Y, and an enemy with others so far away.
fn field(far: f32, own: &[u32], theirs: &[u32]) -> Mission {
    let mut mission = Mission::new(Arc::new(rules()), 0, 0);
    for (team, things) in [own, theirs].into_iter().enumerate() {
        let mut gear = Gear::default();
        for (place, kind) in gear.items.iter_mut().zip(things) {
            *place = Some(Item::new(&mission.rules.items, *kind, 0));
        }
        let yaw = if team == 0 { 0.0 } else { std::f32::consts::PI };
        let team = team as i32;
        let who = Arrival {
            kind: Kind::Human,
            origin: Origin { troop: 1, party: -1, entry: 0, dna: 0 },
            able: Able { proficiencies: [100; 7], ..Able::default() },
            at: Frame::upright(Vec3::Y * far * team as f32, yaw),
            health: 1000.0,
            side: Side { team, group: team, ..Side::default() },
            gear,
            scale: 1.0,
        };
        let id = mission.arrive(who).unwrap();
        mission.agents.minds[id].steered = true;
        // Shots go where they are aimed.
        mission.agents.factors[id].accuracy = 1e6;
        mission.hold(id, Some(0));
    }
    mission
}

fn go(mission: &mut Mission, seconds: f32) -> Vec<Blow> {
    let mut out = vec![];
    for _ in 0..(seconds / STEP).round() as usize {
        mission.step(&Level);
        out.extend(mission.take_blows());
    }
    out
}

/// Draws, aims upwards by so much, and lets go.
fn shoot(mission: &mut Mission, id: AgentId, up: f32, draws: f32) {
    mission.agents.controls[id].look.y = up;
    mission.agents.controls[id].attack = Some(Way::Thrust);
    go(mission, draws);
    mission.agents.controls[id].attack = None;
}

#[test]
fn an_arrow_flies_when_the_string_is_let_go_and_not_before_it_is_drawn() {
    let mut mission = field(500.0, &[BOW, ARROWS], &[]);
    shoot(&mut mission, 0, 0.0, 0.5);
    // Drawing takes a second and a half, however early he lets go.
    go(&mut mission, 0.9);
    assert_eq!((mission.agents.doing[0].attack, mission.missiles.len()), (Attack::Readying, 0));
    go(&mut mission, 0.2);
    assert_eq!(mission.missiles.len(), 1);
    assert_eq!(mission.agents.gear[0].items[1].unwrap().ammo, 2);
    let shots = mission.take_shots();
    assert_eq!((shots.len(), shots[0].by, shots[0].weapon.kind), (1, 0, BOW));
    // 1.2 x 52 metres a second, from 0.15 metres before his head.
    let [at, flies] = shots[0].begins;
    assert!(at.distance(Vec3::new(0.0, 0.15, 1.6)) < 1e-3, "{at}");
    assert!(flies.distance(Vec3::Y * 62.4) < 1e-3, "{flies}");
}

#[test]
fn an_arrow_falls_is_slowed_by_the_air_and_lies_where_it_lands() {
    let mut mission = field(500.0, &[BOW, ARROWS], &[]);
    shoot(&mut mission, 0, 0.0, 1.6);
    go(&mut mission, 5.0);
    let landed = mission.missiles[0];
    assert!(landed.lies && landed.at.z.abs() < 0.01, "{}", landed.at);
    // 1.6 metres high, it flies for 27 points and a half, and its tip is 0.95 metres ahead. It goes in by 0.02 metres.
    assert!((landed.at.y - 34.453).abs() < 0.02, "{}", landed.at.y);
    let mut airless = field(500.0, &[BOW, ARROWS], &[]);
    airless.shooting.friction = 0.0;
    shoot(&mut airless, 0, 0.0, 1.6);
    go(&mut airless, 5.0);
    assert!((airless.missiles[0].at.y - 35.21).abs() < 0.02, "{}", airless.missiles[0].at.y);
}

#[test]
fn it_hits_the_first_enemy_on_its_way_with_bow_and_arrow_together() {
    let mut mission = field(15.0, &[BOW, ARROWS], &[]);
    shoot(&mut mission, 0, 0.0, 1.6);
    let blows = go(&mut mission, 1.0);
    let [blow] = blows[..] else { panic!("{} blows", blows.len()) };
    assert_eq!((blow.by, blow.to, blow.hurts), (0, 1, Hurts::Pierce));
    assert_eq!((blow.weapon.unwrap().kind, blow.missile.unwrap().kind), (BOW, ARROWS));
    // 15 of the bow and 1 of the arrow, and a little less for what the air has taken.
    assert!((15.0..16.0).contains(&blow.raw), "{}", blow.raw);
    assert!((blow.at.y - 14.7).abs() < 0.1, "{}", blow.at);
    assert!(mission.missiles.is_empty());
    // At friends it ends and does nothing to them, unless it is the player who shoots.
    for (is_player, hits) in [(false, 0), (true, 1)] {
        let mut mission = field(15.0, &[BOW, ARROWS], &[]);
        mission.set_relation(0, 1, 1);
        mission.player = is_player.then_some(0);
        shoot(&mut mission, 0, 0.0, 1.6);
        assert_eq!(go(&mut mission, 1.0).len(), hits);
        assert!(mission.missiles.is_empty());
    }
}

#[test]
fn power_draw_counts_up_to_four_levels_above_what_the_bow_asks_for() {
    let raw = |level: i32| {
        let mut mission = field(10.0, &[BOW, ARROWS], &[]);
        mission.agents.able[0].power_draw = level;
        shoot(&mut mission, 0, 0.0, 1.6);
        go(&mut mission, 1.0)[0].raw
    };
    // The air slows them from point to point, and a faster one passes fewer of them.
    assert!((raw(2) / raw(0) - 1.28).abs() < 1e-2);
    assert!((raw(4) / raw(0) - 1.56).abs() < 1e-2 && raw(9) == raw(4));
}

#[test]
fn a_crossbow_shoots_soon_after_it_was_raised_and_is_loaded_when_he_says_so() {
    let mut mission = field(500.0, &[CROSSBOW, BOLTS], &[]);
    shoot(&mut mission, 0, 0.3, 0.1);
    go(&mut mission, 0.15);
    assert_eq!(mission.missiles.len(), 0);
    // 0.2 of a second and a half.
    go(&mut mission, 0.1);
    assert_eq!(mission.missiles.len(), 1);
    go(&mut mission, 1.0);
    assert_eq!(mission.agents.doing[0].attack, Attack::None);
    assert!(mission.held(0).unwrap().is_empty);
    mission.agents.controls[0].attack = Some(Way::Thrust);
    go(&mut mission, 0.9);
    assert_eq!((mission.agents.doing[0].attack, mission.missiles.len()), (Attack::Reloading, 1));
    go(&mut mission, 0.2);
    assert_eq!(mission.agents.doing[0].attack, Attack::Readying);
    mission.agents.controls[0].attack = None;
    go(&mut mission, 0.4);
    assert_eq!(mission.missiles.len(), 2);

    let mut mission = field(500.0, &[CROSSBOW, ARROWS], &[]);
    shoot(&mut mission, 0, 0.0, 2.0);
    go(&mut mission, 1.0);
    assert!(mission.missiles.is_empty() && mission.agents.doing[0].attack == Attack::None);
}

/// Somebody whose crossbow or musket is empty, and who loads it for so many seconds.
fn loads(things: &[u32], seconds: f32) -> Mission {
    let mut mission = field(500.0, things, &[]);
    mission.agents.gear[0].items[0].as_mut().unwrap().is_empty = true;
    mission.agents.controls[0].attack = Some(Way::Thrust);
    go(&mut mission, seconds);
    mission.agents.controls[0].attack = None;
    assert_eq!(mission.agents.doing[0].attack, Attack::Reloading);
    mission
}

#[test]
fn whoever_goes_parries_or_jumps_has_to_begin_loading_anew() {
    // A crossbow takes a second, and after 0.8 of that it does not matter any more that he goes.
    let is_loaded = |seconds: f32, change: &dyn Fn(&mut Mission)| {
        let mut mission = loads(&[CROSSBOW, BOLTS], seconds);
        change(&mut mission);
        go(&mut mission, 1.0);
        !mission.held(0).unwrap().is_empty
    };
    let goes = |mission: &mut Mission| mission.agents.controls[0].go = Vec2::Y;
    assert_eq!([0.5, 0.85].map(|seconds| is_loaded(seconds, &goes)), [false, true]);
    assert!(is_loaded(0.5, &|_| ()));
    let parries = |mission: &mut Mission| mission.agents.controls[0].parry = Some(Way::Thrust);
    let jumps = |mission: &mut Mission| mission.agents.controls[0].jumps = true;
    assert!(!is_loaded(0.85, &parries) && !is_loaded(0.5, &jumps));
    // Nobody else is kept from it, and neither is the player with one that counts as a firearm.
    assert!(is_loaded(0.5, &|mission| {
        mission.agents.minds[0].steered = false;
        goes(mission);
    }));
    assert!(is_loaded(0.5, &|mission| {
        mission.shooting.as_firearm = true;
        goes(mission);
    }));
}

#[test]
fn a_firearm_that_is_loaded_in_parts_is_loaded_on_from_where_he_was_kept_from_it() {
    let needs = |seconds: f32, in_parts: bool| {
        let mut mission = field(500.0, &[MUSKET, BULLETS], &[]);
        mission.shooting.loads_in_parts = in_parts;
        mission.agents.gear[0].items[0].as_mut().unwrap().is_empty = true;
        mission.agents.controls[0].attack = Some(Way::Thrust);
        go(&mut mission, seconds);
        mission.agents.controls[0].parry = Some(Way::Thrust);
        go(&mut mission, 0.2);
        mission.agents.controls[0].parry = None;
        let mut steps = 0;
        while mission.held(0).unwrap().is_empty && steps < 300 {
            go(&mut mission, STEP);
            steps += 1;
        }
        (steps as f32 * STEP * 10.0).round() / 10.0
    };
    // 2.5 seconds for all of it, 1.7 for two thirds, and 0.6 for one. In one piece it is 2 seconds.
    assert_eq!([0.5, 1.0, 2.1].map(|seconds| needs(seconds, true)), [2.5, 1.7, 0.6]);
    assert_eq!(needs(1.0, false), 2.0);
}

#[test]
fn what_is_thrown_leaves_the_hand_a_little_after_he_has_let_go() {
    let mut mission = field(500.0, &[JAVELINS], &[]);
    shoot(&mut mission, 0, 0.2, 0.7);
    // A quarter of the 0.9 seconds of the throw.
    go(&mut mission, 0.2);
    assert_eq!((mission.agents.doing[0].attack, mission.missiles.len()), (Attack::Releasing, 0));
    go(&mut mission, 0.1);
    assert_eq!(mission.missiles.len(), 1);
}

#[test]
fn shots_go_astray_by_how_he_aims() {
    let mut mission = field(500.0, &[BOW, ARROWS], &[]);
    mission.agents.factors[0].accuracy = 1.0;
    mission.agents.controls[0].attack = Some(Way::Thrust);
    let strays = |mission: &Mission| mission.agents.strides[0].strays;
    // H is 70 + 8 x 15, and P is 100. A bow of this speed is drawn after 1.25 seconds, and steady for 0.3.
    go(&mut mission, 0.5);
    assert!(strays(&mission) > 0.3, "{}", strays(&mission));
    let rest = 0.00006 * 140.0 + 0.08 * 0.01;
    go(&mut mission, 7.5);
    let tired = 0.5 * 0.0006 * 190.0;
    assert!((strays(&mission) - rest - tired).abs() < 1e-4, "{}", strays(&mission));
    // Whoever lowers it is steady again little by little.
    mission.agents.controls[0].parry = Some(Way::Thrust);
    go(&mut mission, 1.0);
    assert!((strays(&mission) / (rest + tired) - (-1.0f32).exp()).abs() < 0.01);
    // Shots stay within that.
    let mut off = vec![];
    for seed in 0..40 {
        let mut mission = field(500.0, &[BOW, ARROWS], &[]);
        mission.seed = seed;
        mission.agents.factors[0].accuracy = 1.0;
        shoot(&mut mission, 0, 0.0, 2.5);
        let most = strays(&mission);
        go(&mut mission, 0.1);
        let [_, flies] = mission.take_shots()[0].begins;
        off.push(flies.angle_between(Vec3::Y) / most);
    }
    let widest = off.iter().copied().fold(0.0, f32::max);
    assert!((0.7..1.01).contains(&widest), "{off:?}");
}

#[test]
fn an_enemy_who_runs_into_him_keeps_him_from_aiming() {
    let upper = |yaw: f32, is_enemy: bool| {
        let mut mission = field(3.0, &[BOW, ARROWS], &[SWORD]);
        if !is_enemy {
            mission.set_relation(0, 1, 1);
        }
        (mission.agents.controls[0].look.x, mission.agents.bodies[0].yaw) = (yaw, yaw);
        mission.agents.controls[0].attack = Some(Way::Thrust);
        mission.agents.controls[1].go = Vec2::Y;
        go(&mut mission, 1.2);
        let upper = mission.agents.doing[0].channels[1].running(&mission.rules.actions);
        upper.unwrap().0.name.to_string()
    };
    assert_eq!(upper(0.0, true), "strike_chest_front_stop");
    // From behind it makes no difference, and a friend does not do that either.
    assert_eq!([upper(3.0, true), upper(0.0, false)], ["ready_bow", "ready_bow"]);
}

#[test]
fn nothing_is_left_of_a_bullet_and_an_arrow_stays_where_it_has_hit() {
    let left = |things: &[u32]| {
        let mut mission = field(500.0, things, &[]);
        shoot(&mut mission, 0, -0.1, 1.6);
        go(&mut mission, 1.0);
        (mission.take_lands().len(), mission.missiles.len())
    };
    assert_eq!((left(&[MUSKET, BULLETS]), left(&[BOW, ARROWS])), ((1, 0), (1, 1)));
}

#[test]
fn javelins_are_gone_when_the_last_one_is_thrown() {
    let mut mission = field(500.0, &[JAVELINS, SWORD], &[]);
    for left in [1, 0] {
        shoot(&mut mission, 0, 0.2, 0.7);
        go(&mut mission, 1.2);
        let item = mission.agents.gear[0].items[0];
        assert_eq!(item.map_or(0, |item| item.ammo), left);
    }
    assert_eq!((mission.agents.gear[0].items[0], mission.held(0)), (None, None));
    assert_eq!(mission.missiles.len(), 2);
}

#[test]
fn a_shield_stops_the_arrows_that_meet_it() {
    let blocked = |parry: bool, up: f32| {
        let mut mission = field(15.0, &[BOW, ARROWS], &[SWORD, SHIELD]);
        mission.agents.controls[1].parry = parry.then_some(Way::Thrust);
        shoot(&mut mission, 0, up, 1.6);
        let blows = go(&mut mission, 1.0);
        let [blow] = blows[..] else { panic!("{blows:?}") };
        assert_eq!(blow.blocked, blow.damage == 0.0);
        blow.blocked
    };
    // It hangs there whether he holds it up or not, but his legs are below it.
    assert!(blocked(true, 0.016) && blocked(false, 0.016) && !blocked(true, -0.054));
}

#[test]
fn a_shield_on_the_back_is_as_good_as_armor() {
    let damage = |carried: bool, yaw: f32| {
        let mut mission = field(15.0, &[BOW, ARROWS], &[SWORD, SHIELD]);
        let rules = Arc::make_mut(&mut mission.rules);
        // A large one that hangs on the back.
        let shield = &mut rules.items[SHIELD as usize];
        (shield.capabilities, shield.length, shield.body_armor) = (0x12 << 28, 90, 30);
        mission.agents.gear[1].held[1] = None;
        if !carried {
            mission.agents.gear[1].items[1] = None;
        }
        mission.agents.bodies[1].yaw = yaw;
        mission.agents.controls[1].look.x = yaw;
        mission.agents.factors[0].ranged_damage = 5.0;
        shoot(&mut mission, 0, 0.0, 1.6);
        go(&mut mission, 1.0)[0].damage
    };
    let from_behind = [damage(true, 0.0), damage(false, 0.0)];
    assert!(from_behind[0] < from_behind[1] - 10.0, "{from_behind:?}");
    // It does nothing for his face.
    assert_eq!(damage(true, std::f32::consts::PI), damage(false, std::f32::consts::PI));
}

#[test]
fn many_arrows_hit_the_same_people_on_one_core_and_on_many() {
    let hits = |cores: usize| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(cores).build().unwrap();
        pool.install(|| {
            let mut mission = field(15.0, &[BOW, ARROWS], &[SWORD]);
            let [bow, arrow] = [BOW, ARROWS].map(|kind| Item::new(&mission.rules.items, kind, 0));
            for n in 0..400 {
                // Some come later, since only the hardest hit of a step counts.
                let [across, along] = [n % 20, n / 20].map(|n| n as f32);
                let at = Vec3::new(across * 0.1 - 1.0, along * 0.6, 1.2);
                mission.add_missile(0, at, Vec3::Y * 50.0, bow, arrow).unwrap();
            }
            go(&mut mission, 1.0)
        })
    };
    let one = hits(1);
    assert!(one.len() > 5, "{}", one.len());
    assert_eq!([4, 8].map(hits), [one.clone(), one]);
}

/// A wall between both.
struct Wall;

impl Ground for Wall {
    fn walk(&self, walk: &Walk) -> Footing {
        Footing::level(walk.foot)
    }

    fn touches(&self, from: Vec3, to: Vec3) -> Option<Touch> {
        let share = (7.0 - from.y) / (to.y - from.y);
        let at = from.lerp(to, share);
        (0.0..=1.0).contains(&share).then_some(Touch { at, normal: Vec3::NEG_Y, thing: None })
    }

    fn terrain(&self, _: Vec2) -> Option<f32> {
        None
    }
}

#[test]
fn a_wall_stops_an_arrow() {
    let mut mission = field(15.0, &[BOW, ARROWS], &[]);
    shoot(&mut mission, 0, 0.0, 1.6);
    for _ in 0..60 {
        mission.step(&Wall);
    }
    assert!(mission.take_blows().is_empty());
    assert!(mission.missiles[0].lies && (mission.missiles[0].at.y - 7.02).abs() < 1e-3);
}

#[test]
fn an_archer_hits_somebody_who_runs_and_takes_his_sword_when_he_comes_close() {
    let mut mission = field(45.0, &[SWORD, BOW, ARROWS], &[]);
    mission.agents.gear[0].items[2].as_mut().unwrap().ammo = 100;
    mission.agents.minds[0].steered = false;
    // The other one runs to the side.
    mission.agents.controls[1].go = Vec2::new(1.0, 0.0);
    let blows = go(&mut mission, 9.0);
    assert_eq!(mission.held(0).unwrap().kind, BOW);
    assert_eq!(mission.agents.minds[0].behavior, behavior::RANGED);
    assert!(blows.len() >= 2, "{} blows", blows.len());
    let beside = mission.agents.bodies[0].at + Vec3::Y * 2.0;
    mission.agents.controls[1].go = Vec2::ZERO;
    mission.agents.put(1, Frame::upright(beside, 0.0));
    go(&mut mission, 1.0);
    assert_eq!(mission.held(0).unwrap().kind, SWORD);
    assert_eq!(mission.agents.minds[0].behavior, behavior::MELEE);
}

#[test]
fn orders_decide_which_weapon_somebody_takes() {
    let mut mission = field(30.0, &[SWORD, BOW, ARROWS], &[]);
    mission.agents.minds[0].steered = false;
    mission.order(0, 9, 15);
    go(&mut mission, 0.5);
    assert_eq!(mission.held(0).unwrap().kind, SWORD);
    mission.order(0, 9, 10);
    go(&mut mission, 1.0);
    assert_eq!(mission.held(0).unwrap().kind, BOW);
}

#[test]
fn a_game_may_have_its_own_rule_for_shots_and_there_is_an_end_to_missiles() {
    let mut mission = field(15.0, &[BOW, ARROWS], &[]);
    let mut rules = rules();
    rules.laws.shot = Law::new("magic", Arc::new(|_, _| (300.0, Hurts::Blunt)));
    mission.rules = Arc::new(rules);
    let bow = mission.held(0).unwrap();
    mission.add_missile(0, Vec3::new(0.0, 1.0, 1.0), Vec3::Y * 40.0, bow, bow).unwrap();
    let blows = go(&mut mission, 1.0);
    assert!(blows[0].raw > 280.0 && blows[0].hurts == Hurts::Blunt);
    let mut last = Ok(());
    for _ in 0..20_000 {
        last = mission.add_missile(0, Vec3::Z * 5.0, Vec3::Z, bow, bow);
    }
    assert!(last.unwrap_err().en.contains("no room for more"));
    // Those that lie around do not grow without end either.
    go(&mut mission, 3.0);
    assert!(mission.missiles.len() <= 512, "{}", mission.missiles.len());
}

#[test]
fn an_arrow_that_falls_into_the_water_is_told_of_once_and_flies_on() {
    let mut mission = field(500.0, &[BOW, ARROWS], &[]);
    mission.water = 0.5;
    shoot(&mut mission, 0, 0.0, 1.6);
    go(&mut mission, 5.0);
    let dives = mission.take_dives();
    let [arrow] = dives[..] else { panic!("{dives:?}") };
    assert!(arrow.at.distance(Vec3::new(0.0, 28.571, 0.5)) < 0.02, "{}", arrow.at);
    assert!(mission.missiles[0].lies && mission.missiles[0].at.y > 34.0);
}

#[test]
fn as_many_are_shot_in_a_step_as_may_fly_even_if_they_are_taken_away_at_once() {
    let mut mission = field(500.0, &[BOW, ARROWS], &[]);
    let [bow, arrow] = [BOW, ARROWS].map(|kind| Item::new(&mission.rules.items, kind, 0));
    let mut count = 0;
    while mission.add_missile(0, Vec3::Z, Vec3::Y, bow, arrow).is_ok() {
        mission.missiles.clear();
        count += 1;
        assert!(count < 100_000);
    }
    assert_eq!(mission.take_shots().len(), count);
    assert!(mission.add_missile(0, Vec3::Z, Vec3::Y, bow, arrow).is_ok());
}

#[test]
fn a_crossbow_that_was_put_away_is_as_empty_as_it_was() {
    let mut mission = field(500.0, &[CROSSBOW, BOLTS, CROSSBOW], &[]);
    shoot(&mut mission, 0, 0.3, 1.6);
    go(&mut mission, 0.4);
    let empty = |mission: &Mission| {
        [0, 2].map(|place| mission.agents.gear[0].items[place].unwrap().is_empty)
    };
    assert_eq!(empty(&mission), [true, false]);
    mission.wield(0, Some(2));
    go(&mut mission, 2.0);
    assert_eq!(empty(&mission), [true, false]);
    mission.wield(0, Some(0));
    assert_eq!(empty(&mission), [true, false]);
    // It is loaded once he has done all of it.
    mission.agents.controls[0].attack = Some(Way::Thrust);
    go(&mut mission, 0.5);
    assert_eq!((mission.agents.doing[0].attack, empty(&mission)[0]), (Attack::Reloading, true));
    go(&mut mission, 1.0);
    assert_eq!(empty(&mission), [false, false]);
}

#[test]
fn an_arrow_goes_through_as_many_as_a_script_says_and_lies_there_as_long() {
    let hits = |pierces: u32| {
        let mut mission = field(10.0, &[BOW, ARROWS], &[]);
        mission.agents.extras_mut(0).pierces = pierces;
        mission.agents.extras_mut(0).missiles = Some(2.0);
        shoot(&mut mission, 0, 0.0, 1.6);
        let blows = go(&mut mission, 1.5);
        let lies = mission.missiles.iter().filter(|missile| missile.lies).count();
        go(&mut mission, 2.0);
        (blows.len(), lies, mission.missiles.len())
    };
    // Nobody is hit twice by the same one.
    assert_eq!((hits(0), hits(3)), ((1, 0, 0), (1, 1, 0)));
}

#[test]
fn it_is_told_when_somebody_loads_his_weapon_and_when_he_is_kept_from_it() {
    let mut mission = field(500.0, &[CROSSBOW, BOLTS, SWORD], &[]);
    shoot(&mut mission, 0, 0.3, 1.6);
    go(&mut mission, 0.4);
    mission.agents.controls[0].attack = Some(Way::Thrust);
    go(&mut mission, 0.4);
    mission.agents.controls[0].attack = None;
    mission.wield(0, Some(2));
    go(&mut mission, 1.0);
    let loads = |mission: &mut Mission| -> Vec<Handled> {
        let all = mission.take_handled().into_iter().map(|(_, what)| what);
        all.filter(|what| matches!(what, Handled::Reloads(_))).collect()
    };
    assert_eq!(loads(&mut mission), [Handled::Reloads(true), Handled::Reloads(false)]);
    mission.wield(0, Some(0));
    mission.agents.controls[0].attack = Some(Way::Thrust);
    go(&mut mission, 2.0);
    assert_eq!(loads(&mut mission), [Handled::Reloads(true), Handled::Reloads(false)]);
}
