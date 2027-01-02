//! Speed, turning and stairs.

use crate::{Answer, Example, compare, examples, number};
use glam::Vec2;
use openwarband_mission::{
    ItemType,
    walking::{self, Effort, Floor, Going, Hands, Limits, Turn, Turner},
};
use serde_json::{Value, json};

fn speed(of: &Example) -> Value {
    let what = of.of("what").as_str().unwrap();
    let hands = match (what, of.kind("kind")) {
        ("aim", Some(ItemType::Bow)) => Hands::Draws(of.real("progress")),
        ("aim", Some(ItemType::Thrown)) => Hands::Throws,
        ("aim", _) => Hands::Aims,
        ("reload", _) => Hands::Loads,
        _ => Hands::Free,
    };
    let sprints = if of.is("sprints") { walking::sprint(of.real("since") + 2.0) } else { 1.0 };
    let flees = if of.is("flees") { walking::FLEES } else { 1.0 };
    let own = Effort {
        go: Vec2::new(of.real("aside"), of.real("ahead")),
        walks: of.is("slow"),
        hands,
        proficiency: of.real("prof") as i32,
        loads_on_the_way: of.is("moving"),
        hurry: sprints * flees * of.real("script"),
    };
    let floor = match of.whole("ground") {
        0 => Floor::Prop,
        0x10 => Floor::Terrain,
        _ => Floor::Ladder,
    };
    let normal = of.place("normal");
    let way = walking::on_map(of.real("angle"), walking::wanted(&own));
    let way = if way == Vec2::ZERO { walking::on_map(of.real("angle"), Vec2::Y) } else { way };
    let rise = walking::rise(way, normal);
    let going = Going {
        wet: walking::wet(of.real("deep"), of.whole("rain") == 1),
        steep: walking::slope(rise, normal.z, floor) * walking::stairs(of.real("step")),
    };
    let weapon = of
        .kind("kind")
        .map_or(0.0, |_| walking::in_hand(of.real("w"), of.whole("length") as f32 / 100.0));
    let load = of.real("load") + weapon;
    let full =
        walking::full_speed(of.whole("agility"), of.whole("athletics"), load, of.is("faster"));
    json!(walking::speed(&own, going, full).to_array())
}

fn sprints(of: &Example) -> Value {
    let leaps = (3..=6).contains(&of.whole("lower"));
    let go = Vec2::Y * of.real("ahead");
    let runs = walking::sprints(go, of.is("slow"), of.whole("upper") == -1, leaps, of.is("horse"));
    // Two seconds from now on, in hundred thousandths of a second.
    let begins = runs && !of.is("before");
    json!([runs, if begins { 1_200_000 } else { 100_000 }])
}

fn turned(of: &Example) -> Value {
    let who = Turn {
        is_player: of.whole("who") == 2,
        sees_as_he: of.is("first"),
        is_busy: !of.of("acts").as_str().unwrap().is_empty(),
        is_held: !of.of("state").as_str().unwrap().is_empty(),
    };
    let look = Vec2::new(of.real("look"), of.real("height"));
    let yaw = walking::turned(of.real("angle"), look, &who, of.real("dt"));
    json!([-yaw.sin(), yaw.cos()])
}

fn turned_online(of: &Example) -> Value {
    let strikes = of.of("strike").as_array().map(|own| {
        let most = number(&own[1]);
        (most != 0.0, most == 14.0)
    });
    let who = Turner {
        is_other: of.whole("side") == 1 && !of.is("mine"),
        is_computer: of.whole("who") == 1,
        floats: of.is("air"),
        kicks: of.is("kicks"),
        strikes,
        is_tight: of.is("tight"),
        speed: of.flat("speed").length(),
    };
    let before = Limits { most: of.real("limit0"), held_back: of.real("damping") };
    let (turns, limits) = who.turns(of.real("look") - of.real("angle"), before, of.real("dt"));
    // By how much it differs from what the program does, and one more.
    let off = 1.0 + f64::from(turns) - of.of("turn").as_f64().unwrap();
    let sum = of.real("sum_") * (1.0 - 4.0 * of.real("dt")) + turns;
    json!([off, limits.most, limits.held_back, sum])
}

fn settles(of: &Example) -> Value {
    json!(walking::settles(of.real("c"), of.real("dt")))
}

#[test]
#[ignore = "needs examples from the original"]
fn people_walk_and_turn_as_in_the_original() {
    let rules: [(&str, Answer); 5] = [
        ("speed", speed),
        ("sprinting", sprints),
        ("turning", turned),
        ("turning in multiplayer", turned_online),
        ("offset of a step", settles),
    ];
    let names = rules.map(|(rule, _)| rule);
    let all = examples("walking", &names);
    for (rule, answer) in rules {
        compare(rule, &all[rule], answer);
    }
}
