//! Examples of the page on melee.

use crate::{Answer, Example, compare, drawn, examples, number};
use glam::{Affine3A, Mat3, Quat, Vec2, Vec3};
use openwarband_mission::{
    Hurts, Item, ItemKind, ItemType, Way, damage,
    melee::{self, Breaks, Chooses, Comes, Guard, Handling, Heft, Readies, Shield, Stops, Weight},
};
use serde_json::{Value, json};
use std::f32::consts::PI;

const USUAL: [f32; 2] = [0.2, 0.9];

fn speed(of: &Example) -> Value {
    let Some(what) = of.kind("kind") else { return json!(1.0) };
    let left = of.is("left");
    let which = match what {
        ItemType::OneHanded => 0,
        ItemType::TwoHanded => usize::from(!left),
        ItemType::Polearm => 2,
        ItemType::Bow => 3,
        ItemType::Crossbow => 4,
        ItemType::Thrown => 5,
        _ => 6,
    };
    let setting = of.whole("setting");
    json!(melee::speed(&Handling {
        what,
        speed: of.whole("rating"),
        two_handed: of.is("both"),
        proficiency: of.reals("prof")[which].floor() as i32,
        shield: of.whole("skill"),
        other_hand: left || of.is("horse"),
        // What makes others slower does not make the player slower.
        tempo: if of.is("mine") { setting.max(2) } else { setting },
    }))
}

fn block(of: &Example) -> Value {
    let (mid, aside) = (of.real("mid"), (of.real("turned") + PI).rem_euclid(2.0 * PI) - PI);
    let comes = Comes {
        way: of.way("way"),
        armed: of.is("armed"),
        couched: of.is("lance"),
        upper_stab: of.is("stab"),
    };
    let (tool, side) = (of.of("tool").as_str().unwrap(), of.of("side").as_str().unwrap());
    // `defend_right` is against what comes from the left.
    let guard = match (tool, side) {
        ("shield", _) => Guard::Shield,
        ("fist", _) => Guard::Hands,
        (_, "right") => Guard::Against(Way::Left),
        (_, "left") => Guard::Against(Way::Right),
        (_, "up") => Guard::Against(Way::Over),
        _ => Guard::Against(Way::Thrust),
    };
    let speed = (guard != Guard::Hands).then(|| of.whole("rating"));
    let raises = match of.of("mode").as_str().unwrap() {
        "ready" => {
            let has_shield = guard == Guard::Shield;
            let meets = melee::meets(of.way("striking"), mid, &comes, aside, has_shield);
            return json!(if meets { 7 } else { 0 });
        }
        "none" => return json!(0),
        "raise" => Some(mid),
        _ => None,
    };
    let holds =
        of.real("stands") >= melee::guards_after(speed) && melee::guards(guard, &comes, aside);
    json!(match Stops::by(guard, comes.goes(), raises) {
        _ if !holds => 0,
        Stops::Raised => 6,
        _ => 5,
    })
}

fn can_hit(of: &Example) -> Value {
    json!(melee::can_hit(of.way("way"), of.is("spear"), of.real("progress"), USUAL))
}

/// What a strike has met, by the numbers of the original.
fn stops(of: &Example) -> Stops {
    match of.reals("caught")[0] as i32 {
        6 => Stops::Raised,
        7 => Stops::Strike,
        _ => Stops::Held,
    }
}

fn stuns(of: &Example) -> Value {
    let off_balance = of.reals("caught")[1];
    let seconds = melee::stuns(stops(of), of.way("way"), of.is("spear"), off_balance);
    json!(seconds.max(of.real("before")))
}

fn stopped(of: &Example) -> Value {
    json!(of.whole(if stops(of) == Stops::Raised { "parried" } else { "blocked" }))
}

fn readies(of: &Example) -> Readies {
    let way = |number: i32| match number {
        220 => Way::Right,
        225 => Way::Left,
        230 => Way::Thrust,
        235 => Way::Over,
        other => panic!("{other}"),
    };
    let wants = of.is("keys").then(|| way(of.whole("other")));
    melee::readies(way(of.whole("number")), wants, of.real("progress"), of.real("since"))
}

fn lets_go(of: &Example) -> Value {
    match readies(of) {
        Readies::Turns(_) => json!([of.whole("other"), 1]),
        Readies::LetsGo => json!([of.whole("number") + 1, 2]),
        _ => json!([null, 1]),
    }
}

fn holds(of: &Example) -> Value {
    json!(if readies(of) == Readies::Holds { of.real("held") + 0.01 } else { 0.0 })
}

fn recovers(of: &Example) -> Value {
    let strike = Weight {
        with: of.kind("cls").map(|what| Heft { what, weight: of.real("w"), speed: 100 }),
        way: of.way("way"),
        upper_stab: of.is("stab"),
        hurts: Hurts::of(of.whole("cut").into()),
        left: of.real("f"),
        held: of.real("held"),
    };
    let with = of.kind("tool").map(|what| {
        let speed = of.whole(if what == ItemType::Shield { "width" } else { "rating" });
        Heft { what, weight: of.real("w2"), speed }
    });
    // It does not count against somebody who is just raising his guard.
    let heavy = of.is("up") && of.whole("how") == 5 && melee::is_heavy(&strike, with);
    let base = of.whole("base");
    // Each guard has five movements, one behind the other.
    let first = if base < 319 { 310 } else { 319 + (base - 319) / 5 * 5 };
    // It is rounded in the example.
    let seconds = (f64::from(melee::RECOVERS[usize::from(heavy)]) * 10_000.0).round() / 10_000.0;
    json!([first + if heavy { 4 } else { 2 }, seconds])
}

fn crushes(of: &Example) -> Value {
    let with = of.kind("tool").map(|what| (what, of.real("w2")));
    let own = (of.kind("cls").unwrap(), of.real("w"));
    let hurts = Hurts::of(of.whole("cut").into());
    let (hit, limit) = (of.real("hit"), of.real("limit"));
    json!(of.is("crush") && melee::crushes(hit, hurts, of.way("way"), own, with, limit))
}

fn shield_meets(of: &Example) -> Value {
    let yaw = of.real("angle");
    let turn = Quat::from_rotation_z(yaw);
    let feet = of.of("feet").as_array().unwrap();
    let feet = [0, 1].map(|at| {
        let own: Vec<f32> = feet[at].as_array().unwrap().iter().map(number).collect();
        turn * Vec3::from_slice(&own)
    });
    let arm = Affine3A::from_mat3_translation(
        Mat3::from_cols(of.place("S"), of.place("F"), of.place("U")),
        turn * of.place("arm"),
    );
    let shield = Shield {
        width: of.real("w") / 100.0,
        height: of.real("h") / 100.0,
        skill: of.whole("skill"),
        raised: of.is("raised"),
    };
    let body = melee::trunk(feet, turn * of.place("head"), 1.0);
    let ahead = Vec2::new(-yaw.sin(), yaw.cos());
    let holds =
        melee::shield_meets([of.place("first"), of.place("last")], body, &arm, ahead, &shield);
    json!(if holds { 5 } else { 0 })
}

fn shield_loses(of: &Example) -> Value {
    let kinds =
        [ItemKind { what: ItemType::Shield, body_armor: of.whole("armor"), ..ItemKind::default() }];
    let armor =
        Item { modifier: of.whole("mod"), ..Item::default() }.armor(&kinds, damage::Cover::Body);
    let left = of.whole("have") - melee::shield_loses(of.real("blow"), armor, of.whole("skill"));
    if left > 0 { json!([7, left]) } else { json!([-1, 0]) }
}

fn shield_breaks(of: &Example) -> Value {
    let counts = of.is("battle") && of.is("mine") && of.is("kept");
    let breaks = melee::breaks(of.whole("mod"), &mut drawn(of.whole("value")));
    match breaks.filter(|_| counts) {
        None => json!([390]),
        Some(Breaks::Lost) => json!([390, -1, 0]),
        Some(Breaks::Cracked) => json!([390, 7, 1]),
        Some(Breaks::Battered) => json!([390, 7, 5]),
    }
}

fn trunk(of: &Example) -> Value {
    let at = of.place("at");
    let point = |bone: &str| {
        let own: Vec<f32> = of.of("points")[bone].as_array().unwrap().iter().map(number).collect();
        Vec3::from_slice(&own)
    };
    let (ends, radius) = match of.is("horse") {
        true => melee::TRUNK_OF_HORSE,
        false => melee::trunk([point("3"), point("6")], point("9"), of.real("size")),
    };
    json!([ends.map(|end| (end + at).to_array()).as_flattened(), [radius]])
}

fn kick(of: &Example) -> Value {
    let feet = of.place("off");
    let meets =
        of.of("kind") == "enemy" && melee::kick_meets(feet, of.real("steep"), of.is("wall"), 0.16);
    let hard = damage::kick(&Default::default(), of.whole("strength"), of.real("script"));
    // It is rounded in the example.
    let hard = (f64::from(hard) * 1000.0).round() / 1000.0;
    if meets { json!([1, hard, 2, 1, 1]) } else { json!([]) }
}

fn chooses(of: &Example) -> Value {
    let mouse = of.flat("mouse");
    let down = of.real("y_scale") * if of.is("invert") { -1.0 } else { 1.0 };
    let by = match of.whole("way") {
        0 => Chooses::ByPlace {
            at: Vec2::new(of.real("x"), of.real("y")),
            rides: of.is("rider").then(|| (of.real("fast"), of.real("view"))),
        },
        3 => Chooses::ByKey(of.whole("key") as u8),
        way => Chooses::ByMouse { went: mouse * Vec2::new(1.0, down), turned: way == 1 },
    };
    json!(melee::chooses(by) as u8)
}

#[test]
#[ignore = "needs examples from the original"]
fn strikes_and_guards_are_as_in_the_original() {
    let rules: [(&str, Answer); 17] = [
        ("speed of weapons", speed),
        ("blocks", block),
        ("blocks being raised", block),
        ("strike against strike", block),
        ("part of a strike that can hit", can_hit),
        ("stun of the attacker", stuns),
        ("animation of the attacker", stopped),
        ("from ready to release", lets_go),
        ("time held", holds),
        ("defender after a block", recovers),
        ("crushing through", crushes),
        ("shield against a missile", shield_meets),
        ("shield that is hit", shield_loses),
        ("shield that breaks", shield_breaks),
        ("capsule of the body", trunk),
        ("kick", kick),
        ("direction of a strike", chooses),
    ];
    let all = examples("melee", &rules.map(|(rule, _)| rule));
    for (rule, answer) in rules {
        compare(rule, &all[rule], answer);
    }
}
