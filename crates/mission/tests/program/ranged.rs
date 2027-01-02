//! How fast shots begin, how far they go astray, and how they fly.

use crate::{Answer, Example, compare, examples, number};
use glam::{Quat, Vec2, Vec3};
use openwarband_mission::{
    ItemType,
    aiming::{self, Aim, Air, Errs, Moment, Shooter, Spread, Throw},
    melee::{self, Handling},
};
use serde_json::{Value, json};

const HORSE_ARCHERY: &str = "23";
const RIDING: &str = "24";
const POWER_DRAW: &str = "33";
const POWER_THROW: &str = "34";

fn who<'e>(of: &'e Example, name: &str) -> &'e Value {
    &of.of("who")[name]
}

fn skill(of: &Example, name: &str) -> i32 {
    who(of, "skills")[name].as_i64().unwrap() as i32
}

fn rides(of: &Example) -> bool {
    who(of, "horse").as_bool().unwrap()
}

fn launched(of: &Example) -> f32 {
    aiming::launches(&Throw {
        what: of.kind("kind").unwrap(),
        shoots: of.whole("shoot"),
        difficulty: of.whole("need"),
        power_draw: skill(of, POWER_DRAW),
        power_throw: skill(of, POWER_THROW),
        rides: rides(of).then(|| skill(of, HORSE_ARCHERY)),
        rains: of.whole("rain") == 1,
    })
}

fn speed(of: &Example) -> Value {
    json!(launched(of))
}

fn begins(of: &Example) -> Value {
    json!(aiming::begins(of.place("d"), launched(of), of.place("V")).to_array())
}

fn starts(of: &Example) -> Value {
    let (neck, front) = (of.place("neck"), of.place("front"));
    let head = neck + front * aiming::BEFORE_HEAD * of.real("size");
    let turn = Quat::from_rotation_z(number(who(of, "angle")));
    json!((turn * head).to_array())
}

/// Where somebody shoots who errs as far as he does, and where he aims then.
fn shot(of: &Example) -> [Vec3; 2] {
    let mut chance = of.chance();
    let mut aim = of.place("aim");
    if of.is("computer") {
        let wrong = aiming::errs(&Errs {
            proficiency: number(who(of, "prof")) as i32,
            ease: of.whole("easy"),
            to: of.place("place"),
            moves: of.place("vb") - of.place("va"),
            fog: of.real("fog"),
            hour: of.real("hour"),
        });
        aim = aiming::wrong(aim, wrong, &mut || chance.draw());
    }
    [aim, aiming::strays(aim, of.real("S"), &mut || chance.draw())]
}

fn angle(of: &Example) -> Value {
    let [aim, way] = shot(of);
    json!(aim.cross(way).length().atan2(aim.dot(way)))
}

fn side(of: &Example) -> Value {
    let [aim, way] = shot(of);
    let side = aim.cross(Vec3::Z).normalize();
    let up = side.cross(aim);
    json!(Vec2::new(way.dot(side), way.dot(up)).normalize().to_array())
}

/// The spread and the sway of somebody after a while. `by_player` is what a firearm counts for if he plays alone.
///
/// The examples do not say what both were before. They say what they were going to, and what share of the way was left.
fn aims(of: &Example, by_player: f32, sways: bool) -> Spread {
    let what = of.kind("kind").unwrap();
    let proficiency = number(who(of, "prof")) as i32;
    let as_firearm = of.is("fire");
    let alone = as_firearm && of.is("mine") && !of.is("multi");
    let quick = melee::speed(&Handling {
        what,
        speed: of.whole("fast"),
        proficiency,
        tempo: 2,
        ..Handling::default()
    });
    let own = Aim {
        what,
        damage: of.whole("damage"),
        difficulty: of.whole("need"),
        accuracy: of.whole("exact"),
        quick,
        proficiency,
        power: skill(of, if what == ItemType::Bow { POWER_DRAW } else { POWER_THROW }),
        riding: skill(of, RIDING),
        horse_archery: skill(of, HORSE_ARCHERY),
        rides: rides(of),
        steady: of.real("steady"),
        as_firearm,
        by_weapon: match alone && !matches!(what, ItemType::Bow | ItemType::Thrown) {
            true => by_player,
            false => aiming::by_weapon(what, as_firearm, Shooter::Anybody),
        },
    };
    let moves = Vec2::from_slice(
        &who(of, "speed").as_array().unwrap().iter().map(number).collect::<Vec<_>>(),
    );
    let now = Moment {
        since: of.real("now"),
        speed: if own.rides { moves.y.abs() } else { moves.length() },
        floats: of.is("air"),
        turned: of.real("turned"),
        is_empty: !of.is("loaded"),
        noise: [of.real("N"), of.real("M")],
    };
    let wanted = if of.is("aiming") { aiming::spread(&own, &now) } else { Spread::default() };
    let (share, came_to) = (of.real("share"), of.only());
    let before = |wanted: &str| match share < 1.0 {
        true => (came_to - of.real(wanted) * share) / (1.0 - share),
        false => 0.0,
    };
    // The sway gets larger and smaller with the spread, whose own way was twice as fast if it grew.
    let grew = share > of.real("dt") * if of.is("aiming") { 5.5 } else { 1.1 };
    let strays = match sways {
        true => of.real("S") + if grew { -1.0 } else { 1.0 },
        false => before("S"),
    };
    let before = Spread { strays, sways: if sways { before("W") } else { 0.0 } };
    before.goes_to(wanted, of.is("aiming"), of.real("dt"))
}

/// What the original has there, and WSE2 a little more.
const FOR_A_PLAYER: f32 = 0.064;

fn strays(of: &Example) -> Value {
    json!(aims(of, FOR_A_PLAYER, false).strays)
}

fn sways(of: &Example) -> Value {
    json!(aims(of, FOR_A_PLAYER, true).sways)
}

fn flies(of: &Example) -> Value {
    let flags = of.of("flags").as_i64().unwrap();
    let (floats, goes_on) = (flags & 1 << 47 != 0, flags & 1 << 48 != 0);
    let drag = of.reals("drag");
    let bullet = of.of("kind").as_i64() == Some(18);
    let air = Air {
        friction: if goes_on { 0.0 } else { drag[usize::from(bullet)] },
        gravity: if floats { 0.0 } else { 9.8 },
    };
    let begins = [of.place("place"), of.place("d") * of.real("fast")];
    let mut way = vec![begins];
    for _ in 1..500 {
        way.push(aiming::flies_on(*way.last().unwrap(), &air));
    }
    json!([1, 10, 24, 25, 100, 499].map(|point: usize| way[point][0].to_array()))
}

#[test]
#[ignore = "needs examples from the original"]
fn shots_go_as_in_the_original() {
    let rules: [(&str, Answer); 12] = [
        ("speed of a shot", speed),
        ("start of a missile", begins),
        ("place where a missile starts", starts),
        ("angle between aim and shot", angle),
        ("side to which a shot errs", side),
        ("bow in the aim", strays),
        ("bow, sway", sways),
        ("crossbow and firearm in the aim", strays),
        ("crossbow and firearm, sway", sways),
        ("throwing weapon in the aim", strays),
        ("throwing weapon, sway", sways),
        ("flight", flies),
    ];
    let names = rules.map(|(rule, _)| rule);
    let all = examples("ranged", &names);
    for (rule, answer) in rules {
        compare(rule, &all[rule], answer);
    }
    // WSE2 counts what the weapon is not exact in for a little more, if a player alone shoots with a firearm.
    let rule = "crossbow and firearm in the aim";
    let by_wse2 = aiming::by_weapon(ItemType::Musket, true, Shooter::Alone);
    let own = |of: &Example| json!(aims(of, by_wse2, false).strays);
    let different: Vec<_> = all[rule].iter().filter(|of| !of.agrees(&own(of))).collect();
    println!("{rule}, by WSE2: {} different", different.len());
    assert!(different.iter().all(|of| of.is("fire") && of.is("mine") && !of.is("multi")));
}
