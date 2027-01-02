//! What a module writes into its `module.ini` changes what comes of a blow, and how people and horses get on.

use glam::{Vec2, Vec3};
use openwarband_mission::{
    Fighting, Horses, Hurts, ItemType, Shooting, Walking, Way,
    aiming::{self, Aim, Moment},
    damage::{self, Flying, Hit, Impact, Skill, Stroke},
    melee, parameters,
    walking::{self, Effort, Hands, Limits, Turner},
};
use openwarband_module::Settings;
use openwarband_table::{By, Origin, Parameters};
use std::path::PathBuf;

const INI: &str = "module.ini";

fn all() -> Parameters {
    let mut all = Parameters::default();
    parameters().into_iter().for_each(|list| all.add(list));
    all
}

fn value(parameters: &Parameters, name: &str) -> f32 {
    parameters.value(name) as f32
}

const SKILL: Skill = Skill { strength: 12, proficiency: 150, power_strike: 3, grip: 1.0 };

/// A strike at somebody who comes towards it.
fn strike(parameters: &Parameters) -> f32 {
    let stroke = Stroke {
        weapon: Some((30.0, SKILL)),
        strength: 12,
        way: Way::Right,
        spear: false,
        left: 1.0,
        held: 0.0,
        pace: 1.3,
        factor: 1.0,
    };
    damage::strike(&Fighting::of(parameters), &stroke)
}

fn arrow(parameters: &Parameters) -> f32 {
    let flying = Flying {
        what: ItemType::Bow,
        points: 30.0,
        speed: 0.8,
        left: 1.0,
        factor: 1.0,
        strength: 12,
        proficiency: 150,
        power: 3,
        difficulty: 1,
        rides: None,
        rain: false,
    };
    let rules = Shooting::of(parameters);
    let powers = [rules.speed_power, rules.power_draw, rules.power_throw];
    damage::shot(&Fighting::of(parameters), &flying, powers)
}

/// What is left of a hit of 60 points behind 40 points of armor, with the same chance each time.
fn behind(parameters: &Parameters, hurts: Hurts, deep: bool) -> f32 {
    let rules = Fighting::of(parameters);
    let extra = if deep { rules.extra } else { [1.0; 2] };
    let which = hurts as usize;
    let factors = [rules.soak[which] * extra[0], rules.reduces[which] * extra[1]];
    damage::behind_armor(60.0, 40.0, factors, &mut || 0.5)
}

fn lance(parameters: &Parameters) -> f32 {
    let factors = (value(parameters, "horse.couched"), 1.0);
    let meets = Vec3::Y * 9.0;
    damage::couched(&Fighting::of(parameters), (25.0, &SKILL), Vec3::Y, meets, factors)
}

fn horse(parameters: &Parameters) -> f32 {
    damage::charge(20, 9.0, 9.0, value(parameters, "horse.charge"))
}

/// Whether a cut that costs four points makes somebody stumble.
fn stumbles(least: f32) -> f32 {
    let impact = Impact {
        hit: 20.0,
        damage: 4.0,
        hurts: Hurts::Cut,
        what: Some(ItemType::OneHanded),
        weight: 1.5,
        knocks: false,
        charges: false,
        horse: false,
        kick: false,
        crushed: false,
        always: false,
        along: Vec3::Y,
    };
    let who =
        Hit { strength: 10, yaw: 0.0, rides: false, falls: false, floats: false, crouches: false };
    f32::from(damage::reaction(&impact, &who, least, &mut || 0.9).upper.is_some())
}

/// How hard a blow of an axe has to be to go through a sword.
fn crushes(parameters: &Parameters) -> f32 {
    let limit = Fighting::of(parameters).crush_through;
    let axe = (ItemType::TwoHanded, 6.0);
    let goes = |hit: &f32| {
        let with = Some((ItemType::OneHanded, 1.5));
        melee::crushes(*hit, Hurts::Cut, Way::Over, axe, with, limit)
    };
    (1..1000).map(|hit| hit as f32).find(goes).unwrap_or(f32::INFINITY)
}

/// How hard a shot has to be to go through a shield with this armor.
fn pierces(parameters: &Parameters) -> f32 {
    let rules = Shooting::of(parameters);
    rules.penetrates + 8.0 * rules.penetrates_by_shield
}

type Comes = fn(&Parameters) -> f32;

/// Each setting of `module.ini` that says something about blows, another value for it, and something that comes of it.
/// Metres a second of somebody with 20 points of agility and five of athletics who carries 15 kilograms.
fn runs(parameters: &Parameters) -> f32 {
    walking::full_speed(20, 5, 15.0, Walking::of(parameters).runs_by_skills)
}

/// The share of his speed that somebody has on his way who aims.
fn aims(parameters: &Parameters) -> f32 {
    let loads_on_the_way = Walking::of(parameters).loads_on_the_way;
    let effort = Effort {
        go: Vec2::Y,
        walks: false,
        hands: Hands::Aims,
        proficiency: 0,
        loads_on_the_way,
        hurry: 1.0,
    };
    walking::wanted(&effort).length()
}

/// The damage of somebody who comes down upright at 12 metres a second.
fn falls(parameters: &Parameters) -> f32 {
    walking::lands(12.0, -10.0, 1.0, false, Walking::of(parameters).falls)
}

/// How far somebody turns in a tenth of a second who thrusts in multiplayer.
fn turns(parameters: &Parameters) -> f32 {
    let is_tight = Walking::of(parameters).turns_less_online;
    let who = Turner { strikes: Some((false, false)), is_tight, ..Turner::default() };
    who.turns(3.0, Limits::default(), 0.1).0
}

/// How far shots with a crossbow go astray for somebody who walks.
fn strays(parameters: &Parameters) -> f32 {
    let aim = Aim {
        what: ItemType::Crossbow,
        damage: 40,
        difficulty: 0,
        accuracy: 90,
        quick: 1.0,
        proficiency: 50,
        power: 0,
        riding: 0,
        horse_archery: 0,
        rides: false,
        steady: 1.0,
        as_firearm: Shooting::of(parameters).as_firearm,
        by_weapon: 0.08,
    };
    aiming::spread(&aim, &Moment { since: 9.0, speed: 3.0, ..Moment::default() }).strays
}

const CHANGES: [(&str, f64, Comes); 28] = [
    ("melee_damage_speed_power", 1.4, strike),
    ("missile_damage_speed_power", 1.2, arrow),
    ("armor_soak_factor_against_cut", 0.9, |own| behind(own, Hurts::Cut, false)),
    ("armor_soak_factor_against_pierce", 0.75, |own| behind(own, Hurts::Pierce, false)),
    ("armor_soak_factor_against_blunt", 0.7, |own| behind(own, Hurts::Blunt, false)),
    ("armor_reduction_factor_against_cut", 0.5, |own| behind(own, Hurts::Cut, false)),
    ("armor_reduction_factor_against_pierce", 1.2, |own| behind(own, Hurts::Pierce, false)),
    ("armor_reduction_factor_against_blunt", 1.5, |own| behind(own, Hurts::Blunt, false)),
    ("extra_penetration_factor_soak", 0.5, |own| behind(own, Hurts::Cut, true)),
    ("extra_penetration_factor_reduction", 0.5, |own| behind(own, Hurts::Cut, true)),
    ("couched_lance_damage_multiplier", 1.0, lance),
    ("horse_charge_damage_multiplier", 3.5, horse),
    ("damage_interrupt_attack_threshold", 5.0, |own| stumbles(Fighting::of(own).interrupts)),
    ("damage_interrupt_attack_treshold", 5.0, |own| stumbles(Fighting::of(own).interrupts)),
    ("damage_interrupt_attack_threshold_mp", 5.0, |own| {
        stumbles(Fighting::of(own).interrupts_online)
    }),
    ("crush_through_treshold", 3.0, crushes),
    ("crush_through_threshold", 3.0, crushes),
    ("shield_penetration_offset", 20.0, pierces),
    ("shield_penetration_factor", 2.0, pierces),
    ("can_run_faster_with_skills", 1.0, runs),
    ("can_reload_while_moving", 1.0, aims),
    ("fall_damage_multiplier", 2.0, falls),
    ("restrict_attacks_more_in_multiplayer", 1.0, turns),
    ("horses_rear_with_attack", 0.0, |own| f32::from(u8::from(Horses::of(own).rears))),
    ("lance_pike_effect_speed", 5.0, |own| Horses::of(own).stopped_from),
    ("use_crossbow_as_firearm", 1.0, strays),
    ("use_phased_reload", 1.0, |own| f32::from(u8::from(Shooting::of(own).loads_in_parts))),
    ("shorter_pistol_aiming", 1.0, |own| f32::from(u8::from(Shooting::of(own).pistol_at_once))),
];

#[test]
fn each_setting_changes_what_comes_of_it() {
    for (name, other, comes) in CHANGES {
        let mut changed = all();
        let text = format!("{name} = {other}\n");
        let problems = Settings::read(text.as_bytes()).tune(INI, "Mine", &mut changed);
        assert!(problems.is_empty(), "{name}: {problems:?}");
        let [usual, changed] = [&all(), &changed].map(comes);
        assert!((usual - changed).abs() > 0.1, "{name}: {usual} and {changed}");
    }
    let mut changed = all();
    Settings::read(b"disable_attack_while_jumping = 1").tune(INI, "Mine", &mut changed);
    assert!(Fighting::of(&changed).not_in_the_air && !Fighting::of(&all()).not_in_the_air);
}

#[test]
fn the_speed_counts_by_no_more_than_its_square() {
    let arrow_with = |power: &str| {
        let mut own = all();
        let text = format!("missile_damage_speed_power = {power}");
        Settings::read(text.as_bytes()).tune(INI, "Mine", &mut own);
        arrow(&own)
    };
    assert_eq!(arrow_with("6"), arrow_with("2"));
}

#[test]
#[ignore = "needs OPENWARBAND_MODULES, a folder with a folder for each module"]
fn everything_goes_by_the_settings_of_each_module() {
    let folder: PathBuf =
        std::env::var_os("OPENWARBAND_MODULES").expect("OPENWARBAND_MODULES").into();
    let modules = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
    let mut modules: Vec<PathBuf> = modules.filter(|module| module.join(INI).is_file()).collect();
    modules.sort();
    assert!(!modules.is_empty());
    for module in modules {
        let name = module.file_name().unwrap().to_string_lossy().into_owned();
        let settings = Settings::read(&std::fs::read(module.join(INI)).unwrap());
        let mut own = all();
        assert!(settings.tune(INI, &name, &mut own).is_empty(), "{name}");
        // Whatever the file says is there, within the limits of the original, and all else as it was.
        for present in all().iter() {
            let Origin::File(INI, key) = present.parameter.origin else { continue };
            let (parameter, usual) = (&present.parameter.name, present.value);
            let written = settings.get(key).map(|text| text.show().parse::<f64>().unwrap());
            let [least, most] = present.parameter.limits;
            let wanted = written.map_or(usual, |value| value.clamp(least, most));
            assert_eq!(own.value(parameter), wanted, "{name}: {key}");
        }
        let results = CHANGES.map(|(key, other, comes)| {
            let mut changed = own.clone();
            let parameter = all()
                .iter()
                .find(|present| present.parameter.origin == Origin::File(INI, key))
                .map(|present| present.parameter.name.clone());
            if let Some(parameter) = parameter {
                // One of these is another value than that of the module, and far enough from it.
                let is = comes(&own);
                let changes = [other, other * 0.5, 1.0, 0.0].into_iter().any(|other| {
                    changed.set(By::Module("another".into()), &parameter, other).unwrap();
                    (comes(&changed) - is).abs() > 1e-3
                });
                assert!(changes, "{name}, {key}: {is}");
            }
            comes(&own)
        });
        println!("{name}: {results:?}");
    }
}
