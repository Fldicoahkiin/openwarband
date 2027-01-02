//! Examples of the page on damage.

use crate::{Answer, Example, compare, drawn, examples, number};
use glam::Vec3;
use openwarband_mission::{
    Able, Actions, Arrival, Eases, Fighting, Frame, Gear, Hurts, ItemType, Kind, Mission, Origin,
    Rulebook, Side,
    damage::{self, Falls, Flying, Hit, HorseSuffers, Impact, Skill, Stroke, Stumbles},
};
use serde_json::{Value, json};
use std::sync::Arc;

const POWER_STRIKE: &str = "35";
const POWER_THROW: &str = "34";
const POWER_DRAW: &str = "33";
const RIDING_BOW: &str = "23";

fn level(who: &Value, skill: &str) -> i32 {
    who["skills"][skill].as_i64().unwrap() as i32
}

fn proficiency(who: &Value, which: usize) -> i32 {
    number(&who["prof"][which]).floor() as i32
}

/// Which proficiency counts for a weapon. Something in the left hand makes one for two hands one for one hand.
fn which(what: ItemType, left: bool) -> usize {
    match what {
        ItemType::OneHanded => 0,
        ItemType::TwoHanded => usize::from(!left),
        ItemType::Polearm => 2,
        ItemType::Bow => 3,
        ItemType::Crossbow => 4,
        ItemType::Thrown => 5,
        _ => 6,
    }
}

fn skill(of: &Example, what: ItemType, rides: bool) -> Skill {
    let (who, left) = (of.of("who"), of.is("left"));
    Skill {
        strength: who["strength"].as_i64().unwrap() as i32,
        proficiency: proficiency(who, which(what, left)),
        power_strike: level(who, POWER_STRIKE),
        grip: damage::one_handed(what, of.is("both"), left || rides),
    }
}

fn velocities(of: &Example) -> [Vec3; 2] {
    let all = of.of("v").as_array().unwrap();
    [0, 1].map(|at| {
        let own: Vec<f32> = all[at].as_array().unwrap().iter().map(number).collect();
        Vec3::from_slice(&own)
    })
}

fn force(of: &Example) -> Value {
    let rules = Fighting::default();
    let (way, spear, what) = (of.way("way"), of.is("stab"), of.kind("kind"));
    let (by_rides, to_rides) = (of.is("a"), of.is("b"));
    let yaw = of.reals("angles")[0];
    let facing =
        of.place("place").with_z(0.0).normalize().dot(Vec3::new(-yaw.sin(), yaw.cos(), 0.0));
    let power = damage::swing_power(way, spear, (!by_rides).then_some(facing), of.real("progress"));
    let heads = damage::heading(way, spear, of.place("along"));
    let [by, to] = velocities(of);
    let speed = if what.is_some() { of.real("speed") } else { 100.0 };
    let pace = damage::pace(way, power, heads.dot(by - to), speed, by_rides || to_rides);
    let points = if damage::stabs(way, spear) { of.real("thrust") } else { of.real("swing") };
    let stroke = Stroke {
        weapon: what.map(|what| (points, skill(of, what, by_rides))),
        strength: of.of("who")["strength"].as_i64().unwrap() as i32,
        way,
        spear,
        left: of.real("f"),
        held: of.real("held"),
        pace,
        factor: of.real("script"),
    };
    json!(damage::strike(&rules, &stroke))
}

fn couched(of: &Example) -> Value {
    let [by, to] = velocities(of);
    // The lance as whoever holds it sees it.
    let lance = glam::Quat::from_rotation_z(of.reals("angles")[0]) * of.place("lance");
    let skill = skill(of, ItemType::Polearm, of.is("a"));
    let own = (of.real("thrust"), &skill);
    json!(damage::couched(&Fighting::default(), own, lance, by - to, (of.real("many"), 1.0)))
}

fn shot(of: &Example) -> Value {
    let (who, what) = (of.of("who"), of.kind("kind").unwrap());
    let [_, to] = velocities(of);
    let flying = Flying {
        what,
        points: of.real("damage"),
        speed: of.place("fly").distance(to) / of.real("fast"),
        left: of.real("f"),
        factor: of.real("script"),
        strength: who["strength"].as_i64().unwrap() as i32,
        proficiency: proficiency(who, which(what, false)),
        power: level(who, if what == ItemType::Bow { POWER_DRAW } else { POWER_THROW }),
        difficulty: of.whole("need"),
        rides: of.is("a").then(|| level(who, RIDING_BOW)),
        rain: of.is("rain"),
    };
    json!(damage::shot(&Fighting::default(), &flying, [1.9, 0.14, 0.1]))
}

fn behind_armor(of: &Example) -> Value {
    let (hurts, bone, is_horse) =
        (of.whole("kind") as usize, of.whole("bone") as usize, of.is("horse"));
    // The fourth kind is that of a fall, which armor does not help against.
    let factor = |name: &str| of.reals(name).get(hurts).copied().unwrap_or(0.0);
    let has = of.whole("weapon") >= 0;
    let [soak, reduces] = match has && of.is("deep") {
        true => [factor("soak") * 0.7, factor("reduce") * 0.4],
        false => [factor("soak"), factor("reduce")],
    };
    let armor = of.reals("armor");
    let armor = match damage::Cover::of(bone) {
        _ if is_horse => armor[1],
        damage::Cover::Head => armor[0],
        damage::Cover::Body => armor[1],
        damage::Cover::Legs => armor[2],
    };
    let mut chance = of.chance();
    let left = damage::behind_armor(of.real("hit"), armor, [soak, reduces], &mut || chance.draw());
    let flies = has && of.kind("cls").unwrap().is_ranged();
    json!(damage::at_bone(left, bone, is_horse, flies))
}

/// What was played in a channel, as numbers.
fn played(what: &Value) -> i32 {
    match what.as_str().unwrap() {
        "light" | "rider" => 1,
        "strong" => 2,
        "down" => 3,
        other => panic!("{other}"),
    }
}

fn hurts(of: &Example) -> Hurts {
    Hurts::of(of.whole("cut").into())
}

/// The reaction of the program in the form in which ours is compared with it: that of both halves of the body, and the push.
fn reacted(example: &Example) -> Example {
    let own = example.got.as_array().unwrap();
    let mut both = [0, 0];
    for pair in own[0].as_array().unwrap() {
        both[pair[0].as_u64().unwrap() as usize] = played(&pair[1]);
    }
    let got = json!([both, own[1..]]);
    Example { given: example.given.clone(), got, near: example.near }
}

fn reacts(of: &Example) -> Value {
    let what = of.kind("kind");
    let impact = Impact {
        hit: of.real("hit"),
        damage: of.real("damage"),
        hurts: hurts(of),
        what,
        weight: of.real("weight"),
        knocks: of.is("knocks"),
        charges: of.is("charge"),
        horse: of.is("horse"),
        kick: of.is("kick"),
        crushed: of.is("through"),
        always: of.is("always"),
        along: of.place("along"),
    };
    let who = Hit {
        strength: of.whole("strength"),
        yaw: of.real("angle"),
        rides: of.is("rider"),
        falls: of.is("falling"),
        floats: !of.is("standing") && of.real("wait") > 0.0,
        crouches: of.is("crouch"),
    };
    let (least, mut chance) = (if of.is("mode") { 1.0 } else { 3.0 }, of.chance());
    let own = damage::reaction(&impact, &who, least, &mut || chance.draw());
    let number = |does: Option<Stumbles>| match does {
        None => 0,
        Some(Stumbles::Lightly) => 1,
        Some(Stumbles::Badly) => 2,
        Some(Stumbles::Falls) => 3,
    };
    json!([number(own.lower), number(own.upper), own.push.unwrap_or_default().to_array()])
}

/// Whether what is only likely happens, with a number that is just below the edge or just at it.
fn edge(of: &Example) -> Value {
    let (case, weight) = (of.of("case").as_str().unwrap(), of.real("weight"));
    let what = match case {
        "hands" => None,
        "knock" | "stagger" => Some(ItemType::OneHanded),
        "pole" => Some(ItemType::Polearm),
        "thrown" => Some(ItemType::Thrown),
        _ => Some(ItemType::Bow),
    };
    let impact = Impact {
        hit: of.real("hit"),
        damage: 10.0,
        hurts: if case == "stagger" { Hurts::Cut } else { Hurts::Blunt },
        what,
        weight,
        knocks: case == "knock",
        charges: false,
        horse: false,
        kick: false,
        crushed: false,
        always: false,
        along: Vec3::NEG_Y,
    };
    let who =
        Hit { strength: 10, yaw: 0.0, rides: false, falls: false, floats: false, crouches: false };
    let mut value = drawn(of.whole("value"));
    // That a blow does not knock him down is drawn before that it makes him stumble.
    let mut first = case == "stagger";
    let own = damage::reaction(&impact, &who, 3.0, &mut || {
        if std::mem::take(&mut first) { 0.99 } else { value() }
    });
    json!(match case {
        "knock" | "hands" => own.lower == Some(Stumbles::Falls),
        "stagger" => own.push.is_some(),
        _ => own.lower == Some(Stumbles::Badly),
    })
}

/// By the factor for whoever has done it: the player, a hero or a soldier.
fn experience_by(of: &Example, rule: impl Fn(f32) -> i64) -> i64 {
    let which = match (of.is("player"), of.is("hero")) {
        (true, _) => 0,
        (_, true) => 1,
        _ => 2,
    };
    rule(of.reals("k")[which])
}

fn experience(of: &Example) -> Value {
    let (level, arena) = (of.whole("level"), of.is("arena"));
    let all = experience_by(of, |factor| damage::experience(level, arena, factor));
    json!(if of.is("lethal") { all } else { 0 })
}

fn practice(of: &Example) -> Value {
    let (q, what) = (of.real("q"), of.kind("kind").unwrap());
    let meets = of.flat("vb") - of.flat("va");
    let hard = match what.is_ranged() {
        true => damage::difficulty(of.flat("place"), meets),
        false => 1.0,
    };
    let limit = (60 + 40 * of.whole("master")) as f32;
    let level = (of.whole("level"), of.is("arena"));
    let gets = match of.is("hero") {
        true => damage::practice(q, limit, of.real("damage"), level, hard),
        false => 0.0,
    };
    let mut all = [q; 7];
    all[which(what, of.is("shield"))] = (q + gets).min(1000.0);
    json!(all)
}

fn dies(of: &Example) -> Value {
    let flags = of.whole("flags");
    let falls = match flags {
        _ if flags & 0x80 != 0 => Falls::Dead,
        _ if flags & 0x10 != 0 => Falls::Hero,
        _ => Falls::Soldier,
    };
    let hurts = if of.is("blunt") { Hurts::Blunt } else { Hurts::Cut };
    // The skill of a party, with what it has besides for a high level.
    let surgery = of.is("friend").then(|| of.whole("effects"));
    let dies = damage::dies(falls, of.is("arena"), hurts, surgery, &mut drawn(of.whole("value")));
    json!(if dies { 5 } else { 4 })
}

fn horse(of: &Example) -> Value {
    let modifier = of.whole("mod");
    let suffers = damage::horse_suffers(modifier, &mut drawn(of.whole("value")));
    let counts = of.is("mine") && of.is("battle") && !of.is("unique");
    match suffers.filter(|_| counts) {
        None => json!([9, modifier]),
        Some(HorseSuffers::Lame) => json!([9, 30]),
        Some(HorseSuffers::Lost) => json!([-1, modifier]),
    }
}

/// The damage that the player has chosen for himself and for his party.
/// What a hit costs the player, somebody of his party, or somebody else, who may ride the horse that is hit.
fn eased(of: &Example) -> Value {
    let table = openwarband_module::read("actions.txt", "0\n".into()).unwrap();
    let rules = Rulebook::new(Actions::new(&table).unwrap(), vec![]);
    let mut mission = Mission::new(Arc::new(rules), 0, 0);
    let chosen = |which: [f32; 3], name: &str| which[of.whole(name) as usize];
    mission.eases = Eases {
        player: chosen([0.25, 0.5, 1.0], "own"),
        party: chosen([0.5, 0.75, 1.0], "others"),
    };
    let side = of.of("side").as_str().unwrap();
    let mut come = |kind: Kind, party: i64| {
        let who = Arrival {
            kind,
            origin: Origin { troop: 0, party, entry: 0, dna: 0 },
            able: Able::default(),
            at: Frame::default(),
            health: 50.0,
            side: Side::default(),
            gear: Gear::default(),
            scale: 1.0,
        };
        mission.arrive(who).unwrap()
    };
    let [player, other] =
        [0, if side == "party" { 0 } else { 3 }].map(|party| come(Kind::Human, party));
    let horse = come(Kind::Horse, -1);
    mission.player = Some(player);
    let who = if side == "player" { player } else { other };
    let hit = if of.is("horse") { horse } else { who };
    mission.agents.mount(who, of.is("horse").then_some(horse));
    json!(of.real("damage") * mission.eased(hit))
}

#[test]
#[ignore = "needs examples from the original"]
fn a_hit_does_what_it_does_in_the_original() {
    let rules: [(&str, Answer); 10] = [
        ("force in melee", force),
        ("couched lance", couched),
        ("force of a missile", shot),
        ("damage after armor", behind_armor),
        ("edges of the chances", edge),
        ("difficulty", eased),
        ("proficiency from hits", practice),
        ("killed or unconscious", dies),
        ("horse of the player", horse),
        ("experience for a victim", experience),
    ];
    let names = rules.map(|(rule, _)| rule);
    let mut all = examples("damage", &names);
    for (rule, answer) in rules {
        match rule {
            // In an arena, WSE2 rounds only what comes of it in the end.
            "experience for a victim" => {
                let (arena, others): (Vec<_>, Vec<_>) =
                    all.remove(rule).unwrap().into_iter().partition(|own| own.is("arena"));
                compare(rule, &others, answer);
                // The original does so before the factor as well, and that is all that is different.
                let twice = |own: &Example| {
                    let plain = json!(damage::experience(own.whole("level"), false, 1.0));
                    let tenth = (number(&plain) * 0.1).floor();
                    let all = experience_by(own, |factor| (tenth * factor).floor() as i64);
                    json!(if own.is("lethal") { all } else { 0 })
                };
                compare("the same, rounded twice", &arena, twice);
                let different = arena.iter().filter(|own| !own.agrees(&answer(own))).count();
                println!("{rule}, in an arena: {} examples, {different} different", arena.len());
            }
            _ => compare(rule, &all[rule], answer),
        }
    }
}

#[test]
#[ignore = "needs examples from the original"]
fn somebody_who_is_hit_does_what_he_does_in_the_original() {
    let rules = [
        "thrown, shot and polearm",
        "reaction on horseback",
        "blunt weapons and light staggers",
        "couched with itp_can_knock_down",
        "kick",
        "charge of a horse",
    ];
    for (rule, all) in examples("damage", &rules) {
        let all: Vec<_> = all.iter().map(reacted).collect();
        compare(&rule, &all, reacts);
    }
}
