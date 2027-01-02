//! The rules of fights against what the program of the original makes of the same numbers.
//!
//! The examples come from the game, so they are not here: `OPENWARBAND_REFERENCE` names the folder that has them as
//! `rules/damage.jsonl` and so on, one file for each page of rules and one example in each line.

mod damage;
mod melee;
mod ranged;
mod walking;

use glam::{Vec2, Vec3};
use openwarband_mission::{ItemType, Way};
use serde_json::Value;
use std::{collections::BTreeMap, fs::File, io::BufRead, io::BufReader, path::PathBuf};

/// One example: what went in, what came out, and how far off an answer may be, as a share.
pub struct Example {
    given: Value,
    got: Value,
    near: f64,
}

/// What a rule of the engine makes of an example.
pub type Answer = fn(&Example) -> Value;

impl Example {
    pub fn of(&self, name: &str) -> &Value {
        self.given.get(name).unwrap_or_else(|| panic!("no {name}"))
    }

    pub fn real(&self, name: &str) -> f32 {
        number(self.of(name))
    }

    pub fn whole(&self, name: &str) -> i32 {
        self.of(name).as_i64().unwrap_or_else(|| panic!("{name} is {}", self.of(name))) as i32
    }

    /// Nothing that there is counts as false.
    pub fn is(&self, name: &str) -> bool {
        let value = self.of(name);
        value.as_bool().unwrap_or_else(|| value.as_f64().is_some_and(|value| value != 0.0))
    }

    pub fn reals(&self, name: &str) -> Vec<f32> {
        self.of(name).as_array().unwrap().iter().map(number).collect()
    }

    pub fn place(&self, name: &str) -> Vec3 {
        Vec3::from_slice(&self.reals(name))
    }

    pub fn flat(&self, name: &str) -> Vec2 {
        Vec2::from_slice(&self.reals(name))
    }

    pub fn way(&self, name: &str) -> Way {
        Way::of(self.whole(name).into()).unwrap()
    }

    /// The kind of an item. None is for bare hands.
    pub fn kind(&self, name: &str) -> Option<ItemType> {
        self.of(name).as_i64().map(kind)
    }

    /// Chance, from the seed of the example.
    pub fn chance(&self) -> Chance {
        Chance(self.of("seed").as_u64().unwrap() as u32)
    }

    /// What the program makes of it, if that is one number.
    pub fn only(&self) -> f32 {
        number(&self.got)
    }

    /// Whether an answer is as near to that of the program as it has to be.
    pub fn agrees(&self, answer: &Value) -> bool {
        let (own, theirs) = (numbers(answer), numbers(&self.got));
        let near = |(own, theirs): (&f64, &f64)| {
            own == theirs || (own - theirs).abs() <= self.near * theirs.abs().max(1.0)
        };
        own.len() == theirs.len() && own.iter().zip(&theirs).all(near)
    }
}

pub fn number(value: &Value) -> f32 {
    value.as_f64().unwrap_or_else(|| panic!("{value} is no number")) as f32
}

pub fn kind(number: i64) -> ItemType {
    match number {
        2 => ItemType::OneHanded,
        3 => ItemType::TwoHanded,
        4 => ItemType::Polearm,
        7 => ItemType::Shield,
        8 => ItemType::Bow,
        9 => ItemType::Crossbow,
        10 => ItemType::Thrown,
        16 => ItemType::Pistol,
        17 => ItemType::Musket,
        other => panic!("kind {other}"),
    }
}

/// All numbers of a value, one after the other. Nothing is one that no number is equal to, but another nothing.
fn numbers(value: &Value) -> Vec<f64> {
    match value {
        Value::Array(all) => all.iter().flat_map(numbers).collect(),
        Value::Object(all) => all.values().flat_map(numbers).collect(),
        Value::Bool(is) => vec![f64::from(u8::from(*is))],
        Value::Null => vec![f64::MIN],
        value => vec![value.as_f64().unwrap_or_else(|| panic!("{value} is no number"))],
    }
}

/// The numbers that the program of the original gets by chance.
pub struct Chance(pub u32);

impl Chance {
    pub fn draw(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(214_013).wrapping_add(2_531_011);
        (self.0 >> 16 & 0x7fff) as f32 % 15_817.0 / 15_817.0
    }
}

/// One number by chance that is known.
pub fn drawn(value: i32) -> impl FnMut() -> f32 {
    move || value as f32 / 15_817.0
}

/// The examples of some rules of a page, by the names of the rules.
pub fn examples(page: &str, rules: &[&str]) -> BTreeMap<String, Vec<Example>> {
    let folder = std::env::var_os("OPENWARBAND_REFERENCE").expect("OPENWARBAND_REFERENCE");
    let path = PathBuf::from(folder).join("rules").join(format!("{page}.jsonl"));
    let file = BufReader::new(File::open(&path).unwrap_or_else(|why| panic!("{path:?}: {why}")));
    let mut all: BTreeMap<String, Vec<Example>> = BTreeMap::new();
    for line in file.lines() {
        let line = line.unwrap();
        // Most lines are of other rules, and all of them are long.
        let is_wanted = |rule: &&str| line.contains(&format!("\"rule\": \"{rule}\""));
        let Some(rule) = rules.iter().copied().find(is_wanted) else { continue };
        let mut value: Value = serde_json::from_str(&line).unwrap();
        let (given, got) = (value["given"].take(), value["got"].take());
        let near = value["near"].as_f64().unwrap();
        all.entry(rule.into()).or_default().push(Example { given, got, near });
    }
    for rule in rules {
        assert!(all.contains_key(*rule), "there are no examples of {rule}");
    }
    all
}

/// Compares the answers to all examples of a rule with those of the program.
pub fn compare(rule: &str, all: &[Example], answer: impl Fn(&Example) -> Value) {
    let different: Vec<_> = all
        .iter()
        .map(|example| (example, answer(example)))
        .filter(|(example, answer)| !example.agrees(answer))
        .collect();
    println!("{rule}: {} examples, {} different", all.len(), different.len());
    for (example, answer) in different.iter().take(4) {
        println!("  the program has {}, and the rule {answer}: {}", example.got, example.given);
    }
    assert!(different.is_empty(), "{rule}");
}
