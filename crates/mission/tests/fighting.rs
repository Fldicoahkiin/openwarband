//! Strikes, parries, and what comes of a blow.

use glam::{Mat3, Vec2, Vec3};
use openwarband_assets as assets;
use openwarband_mission::{
    Able, Act, Actions, AgentId, Arrival, Attack, Blow, Capsule, Clips, Defence, Effect, Figure,
    Frame, Gear, Hurts, Item, ItemKind, Kind, Law, Level, Mission, Origin, Rulebook, STEP, Side,
    Skeleton, Status, Way, behavior,
};
use std::sync::Arc;

/// Movements with their flags and seconds as in `actions.txt`: `ready_` stays at its end, `release_` goes on
/// to the next one, and the others run once.
const KEEPS: u32 = 0x0420_000a;
const RELEASES: u32 = 0x8220_000a;
const ONCE: u32 = 0x0200_000f;
const LIST: [(&str, u32, f32); 24] = [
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
    ("defend_right_onehanded", 0x0200_000e, 0.75),
    ("defend_right_onehanded_keep", 0x0400_000e, 2.0),
    ("defend_right_onehanded_parry_1", ONCE, 0.6),
    ("defend_shield", 0x0200_000e, 0.75),
    ("defend_shield_keep", 0x0400_000e, 2.0),
    ("defend_shield_parry_1", ONCE, 0.6),
    ("strike2_chest_front", 0x0a00_0050, 0.55),
    ("strike2_chest_back", 0x0a00_0050, 0.55),
    ("fall_chest_front", 0x0400_005f, 1.0),
    ("fall_abdomen_hold_front", 0x0400_005f, 2.0),
    ("fall_right_front", 0x0400_005f, 1.0),
    ("fall_body_back", 0x0400_005f, 2.0),
];

/// A sword for one hand, one for both, a shield, and a shirt of mail.
const ITEMS: &str = "itemsfile version 3
4
 itm_sword Sword Swords 1 sword 0 2 14 100 0 1.5 100 0 0 0 0 0 100 0 100 0 280 28 
 0
0
 itm_long Sword Swords 1 sword 0 2097155 64 100 0 2.5 100 0 0 0 0 0 100 0 120 0 280 40 
 0
0
 itm_shield Shield Shields 1 shield 0 7 0 100 0 2.0 100 0 0 0 0 50 100 0 50 0 0 0 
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

/// One metre above the ground, everybody has a ball for a chest. He holds his weapon straight ahead of it.
fn figure() -> Figure {
    let bone = |n: usize| assets::Bone {
        name: format!("bone {n}"),
        parent: if n == 0 { None } else { Some(0) },
        axes: Mat3::IDENTITY.to_cols_array(),
        position: if n == 0 { [0.0, 0.0, 1.0] } else { [0.0; 3] },
    };
    let skeleton = assets::Skeleton::new("skel_human".into(), (0..20).map(bone).collect()).unwrap();
    Figure {
        skeleton: Skeleton::new(&skeleton),
        clips: Arc::new(Clips::default()),
        capsules: vec![Capsule { bone: 8, ends: [Vec3::ZERO; 2], radius: 0.25 }],
        item: 19,
        hands: [13, 18],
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
            let effect = mission.strike(&blow, blow.damage);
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
    assert_eq!((blow.by, blow.to, blow.damage, blow.hurts), (0, 1, 28.0, Hurts::Cut));
    assert_eq!((blow.bone, blow.blocked, effect), (8, false, Effect::default()));
    assert!((blow.at.z - 1.0).abs() < 0.01 && blow.from.distance(Vec3::NEG_Y) < 0.01);
    assert_eq!(mission.agents.lives[1].health, 22.0);
    assert_eq!(does(&mission, 1), "strike2_chest_front");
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
    // It takes 28 of its 50 with each blow.
    assert_eq!(mission.shield(1).unwrap().hit_points, 22);
    strike(&mut mission, 0);
    assert!(mission.shield(1).is_none());

    // From behind it is of no use.
    let mut mission = duel(1.0, &[SWORD], &[SWORD, SHIELD]);
    mission.agents.bodies[1].yaw = 0.0;
    mission.agents.controls[1].look.x = 0.0;
    mission.agents.controls[1].parry = Some(Way::Thrust);
    let blows = strike(&mut mission, 0);
    assert!(!blows[0].0.blocked && mission.agents.lives[1].health == 22.0);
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
    assert_eq!(parries, "defend_right_onehanded_parry_1");
    assert!(!blocked(Way::Over).0);
    // It does not hold for ever.
    let mut mission = duel(1.0, &[SWORD], &[SWORD]);
    mission.agents.controls[1].parry = Some(Way::Right);
    go(&mut mission, 0.5);
    assert_eq!(mission.agents.doing[1].defence, Defence::Parrying);
    go(&mut mission, 0.5);
    assert_eq!(mission.agents.doing[1].defence, Defence::None);
    // Once he has let go of it, he can begin anew.
    mission.agents.controls[1].parry = None;
    go(&mut mission, 0.1);
    assert_eq!((does(&mission, 1), mission.agents.doing[1].direction), ("", -1));
    mission.agents.controls[1].parry = Some(Way::Right);
    go(&mut mission, 0.1);
    assert_eq!(mission.agents.doing[1].defence, Defence::Parrying);
}

#[test]
fn armor_takes_off_a_part_and_makes_the_rest_less() {
    let mut mission = duel(1.0, &[SWORD], &[SWORD, MAIL]);
    let blows = strike(&mut mission, 0);
    // 20 points against a cut: 28 less 0.8 for each, and what is left by 20 hundredths.
    assert!((blows[0].0.damage - 9.6).abs() < 0.01, "{}", blows[0].0.damage);
    assert_eq!(blows[0].0.raw, 28.0);
}

#[test]
fn power_strike_adds_eight_hundredths_for_each_level() {
    let mut mission = duel(1.0, &[SWORD], &[]);
    mission.agents.able[0].power_strike = 5;
    let blows = strike(&mut mission, 0);
    assert!((blows[0].0.raw - 28.0 * 1.4).abs() < 1e-3, "{}", blows[0].0.raw);
}

#[test]
fn whoever_falls_does_so_as_the_list_says_and_is_counted() {
    let mut mission = duel(1.0, &[SWORD], &[]);
    mission.agents.lives[1].health = 20.0;
    let blows = strike(&mut mission, 0);
    assert_eq!(blows[0].1, Effect { falls: true, dies: true, down: false });
    assert_eq!(mission.agents.lives[1].status, Status::Dead);
    let legs = mission.agents.doing[1].channels[0].running(&mission.rules.actions).unwrap();
    assert_eq!(legs.0.name, "fall_chest_front");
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
    let near = |own: f32, wanted: f32| assert!((own - wanted).abs() < 1e-3, "{own}, not {wanted}");
    near(raw(|_| ()), 28.0);
    near(raw(|mission| mission.agents.able[0].strength = 15), 31.0);
    near(raw(|mission| mission.agents.able[0].proficiencies = [0; 7]), 28.0 * 0.85);
    near(raw(|mission| mission.agents.able[0].proficiencies[0] = 200), 28.0 * 1.15);
    // The clips of this test do not move, so a strike has no speed of its own that could be compared.
    near(raw(|mission| mission.agents.controls[1].go.y = 1.0), 28.0);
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
