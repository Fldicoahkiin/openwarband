//! Values of the engine that modules, plugins and players may change while it runs.
//!
//! Every part of the engine lists its own in a constant:
//!
//! ```
//! use openwarband_table::{By, Origin, Parameter, Parameters, say};
//!
//! static PARAMETERS: [Parameter; 2] = [
//!     Parameter::switch("rain.sound", true, Origin::Measured, || {
//!         say!("Whether rain can be heard.", "雨有没有声音。")
//!     }),
//!     Parameter::number("rain.speed", 9.0, [1.0, 20.0], Origin::Engine, || {
//!         say!("How fast it falls, in metres a second.", "下落的速度，米每秒。")
//!     }),
//! ];
//!
//! let mut parameters = Parameters::of(&PARAMETERS);
//! assert_eq!(parameters.set(By::Player, "rain.speed", 50.0), Ok(20.0.into()));
//! // The player has the last word.
//! parameters.set(By::Module("Native".into()), "rain.speed", 5.0).unwrap();
//! assert_eq!(parameters.value("rain.speed"), 20.0);
//! parameters.take_back(|by| *by == By::Player);
//! assert_eq!(parameters.value("rain.speed"), 5.0);
//! ```

use crate::{Words, meant, say};
use std::{collections::BTreeMap, fmt};

/// One of them. What is on or off is 1 or 0.
#[derive(Clone, Copy, Debug)]
pub struct Parameter {
    /// The part of the engine, a dot, and what it is.
    pub name: &'static str,
    /// What it is as long as nobody changes it.
    pub start: f64,
    /// The least and the most that it can be.
    pub limits: [f64; 2],
    pub form: Form,
    /// Where `start` comes from.
    pub origin: Origin,
    text: fn() -> Words,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Switch,
    /// A number without a fraction.
    Whole,
    Number,
}

/// Where the first value of a parameter comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// With it, people and things behave as was measured in the original, see `docs/measurements.md`.
    Measured,
    /// A file of the original and the name in it. A module that has the file brings a value of its own.
    File(&'static str, &'static str),
    /// It was decided here.
    Engine,
    /// The original has something like it, but nobody has found out what it is yet.
    Unknown,
}

impl Origin {
    pub fn text(self) -> Words {
        match self {
            Self::Measured => {
                say!("set after measurements of the original", "照原版量出来的结果定的")
            }
            Self::File(file, name) => {
                say!("`{name}` in `{file}` of the original", "原版 `{file}` 里的 `{name}`")
            }
            Self::Engine => say!("chosen for this engine", "引擎自己定的"),
            Self::Unknown => {
                say!("a guess, the original is not known yet", "先这样写，还不知道原版是多少")
            }
        }
    }
}

/// Who has changed a parameter. Of several, the one farther down counts, and of two plugins the one who
/// did it last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum By {
    /// The files of this module.
    Module(String),
    /// A plugin, and a number that is another one each time it is loaded.
    Plugin(String, u32),
    /// The player, or somebody who plays for him.
    Player,
}

impl By {
    fn rank(&self) -> u8 {
        match self {
            Self::Module(_) => 0,
            Self::Plugin(..) => 1,
            Self::Player => 2,
        }
    }

    pub fn text(&self) -> Words {
        match self {
            Self::Module(name) => say!("module {name}", "模组 {name}"),
            Self::Plugin(id, _) => say!("plugin {id}", "插件 {id}"),
            Self::Player => say!("player", "玩家"),
        }
    }
}

/// A value as people write it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Given {
    Flag(bool),
    Number(f64),
}

impl From<bool> for Given {
    fn from(on: bool) -> Self {
        Self::Flag(on)
    }
}

impl From<f64> for Given {
    fn from(number: f64) -> Self {
        Self::Number(number)
    }
}

impl fmt::Display for Given {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Flag(on) => on.fmt(f),
            Self::Number(number) => number.fmt(f),
        }
    }
}

impl Parameter {
    pub const fn switch(name: &'static str, on: bool, origin: Origin, text: fn() -> Words) -> Self {
        let start = if on { 1.0 } else { 0.0 };
        Self { name, start, limits: [0.0, 1.0], form: Form::Switch, origin, text }
    }

    pub const fn whole(
        name: &'static str,
        start: f64,
        limits: [f64; 2],
        origin: Origin,
        text: fn() -> Words,
    ) -> Self {
        Self { name, start, limits, form: Form::Whole, origin, text }
    }

    pub const fn number(
        name: &'static str,
        start: f64,
        limits: [f64; 2],
        origin: Origin,
        text: fn() -> Words,
    ) -> Self {
        Self { name, start, limits, form: Form::Number, origin, text }
    }

    /// What it does.
    pub fn text(&self) -> Words {
        (self.text)()
    }

    /// One of its values as people write it.
    pub fn given(&self, value: f64) -> Given {
        match self.form {
            Form::Switch => Given::Flag(value > 0.5),
            Form::Whole | Form::Number => Given::Number(value),
        }
    }

    /// The nearest value that it can have.
    pub fn fit(&self, given: Given) -> Result<f64, Words> {
        let name = self.name;
        match (given, self.form) {
            (Given::Flag(on), Form::Switch) => Ok(if on { 1.0 } else { 0.0 }),
            (_, Form::Switch) => {
                Err(say!("{name} is true or false", "{name} 只能是 true 或 false"))
            }
            (Given::Number(number), form) if !number.is_nan() => {
                let number = number.clamp(self.limits[0], self.limits[1]);
                Ok(if form == Form::Whole { number.round() } else { number })
            }
            _ => Err(say!("{name} takes a number", "{name} 要数字")),
        }
    }
}

#[derive(Clone, Debug)]
struct Known {
    parameter: &'static Parameter,
    /// By whom it has been changed, the one who counts at the end.
    set: Vec<(By, f64)>,
}

impl Known {
    fn value(&self) -> f64 {
        self.set.last().map_or(self.parameter.start, |(_, value)| *value)
    }
}

/// A parameter as it is at present.
#[derive(Clone, Copy, Debug)]
pub struct Present<'a> {
    pub parameter: &'static Parameter,
    pub value: f64,
    /// Whose value it is. Nobody has changed it if there is none.
    pub by: Option<&'a By>,
}

impl Present<'_> {
    pub fn given(&self) -> Given {
        self.parameter.given(self.value)
    }
}

/// All parameters that a game knows, and what has become of them.
#[derive(Clone, Debug, Default)]
pub struct Parameters {
    known: BTreeMap<&'static str, Known>,
    changes: u64,
}

impl Parameters {
    pub fn of(list: &'static [Parameter]) -> Self {
        let mut out = Self::default();
        out.add(list);
        out
    }

    /// Takes in those of another part of the engine.
    ///
    /// # Panics
    ///
    /// If there is one of the same name already.
    pub fn add(&mut self, list: &'static [Parameter]) {
        for parameter in list {
            let known = Known { parameter, set: vec![] };
            let before = self.known.insert(parameter.name, known);
            assert!(before.is_none(), "two parameters are named {}", parameter.name);
        }
        self.changes += 1;
    }

    /// By their names.
    pub fn iter(&self) -> impl Iterator<Item = Present<'_>> {
        self.known.values().map(|known| Present {
            parameter: known.parameter,
            value: known.value(),
            by: known.set.last().map(|(by, _)| by),
        })
    }

    pub fn find(&self, name: &str) -> Option<&'static Parameter> {
        self.known.get(name).map(|known| known.parameter)
    }

    /// What one is at present.
    ///
    /// # Panics
    ///
    /// If there is none of this name. Whoever has it from a file or from somebody else looks with
    /// [`Self::find`] first.
    pub fn value(&self, name: &str) -> f64 {
        let known = self.known.get(name);
        known.unwrap_or_else(|| panic!("there is no parameter {name}")).value()
    }

    /// The same for one that is on or off.
    pub fn is_on(&self, name: &str) -> bool {
        self.value(name) > 0.5
    }

    /// Changes one, and gives the value that he has got: the nearest that is allowed. It counts unless
    /// somebody who comes later has set another one.
    pub fn set(&mut self, by: By, name: &str, value: impl Into<Given>) -> Result<Given, Words> {
        let Some(known) = self.known.get_mut(name) else {
            let hint = meant(name, self.known.keys().copied());
            return Err(say!(
                "there is no parameter {name:?}. {hint}",
                "没有叫 {name:?} 的参数。{hint}"
            ));
        };
        let value = known.parameter.fit(value.into())?;
        let before = known.value();
        known.set.retain(|(other, _)| *other != by);
        let place = known.set.partition_point(|(other, _)| other.rank() <= by.rank());
        known.set.insert(place, (by, value));
        if known.value() != before {
            self.changes += 1;
        }
        Ok(known.parameter.given(value))
    }

    /// Takes back what some have changed.
    pub fn take_back(&mut self, whose: impl Fn(&By) -> bool) {
        for known in self.known.values_mut() {
            let before = known.value();
            known.set.retain(|(by, _)| !whose(by));
            if known.value() != before {
                self.changes += 1;
            }
        }
    }

    /// Another number after each change of a value, so that whoever keeps some of them knows when to look
    /// again.
    pub fn changes(&self) -> u64 {
        self.changes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static SOME: [Parameter; 3] = [
        Parameter::switch("fire.smoke", true, Origin::Engine, || say!("Smoke.", "烟。")),
        Parameter::whole("fire.logs", 3.0, [1.0, 9.0], Origin::Measured, || {
            say!("Logs.", "木头。")
        }),
        Parameter::number(
            "fire.heat",
            0.5,
            [0.0, 2.0],
            Origin::File("module.ini", "fire_heat"),
            || say!("Heat.", "热度。"),
        ),
    ];

    fn plugin(id: &str) -> By {
        By::Plugin(id.into(), 1)
    }

    #[test]
    fn the_player_counts_before_plugins_and_these_before_the_module() {
        let mut all = Parameters::of(&SOME);
        let whose = |all: &Parameters| {
            let one = all.iter().find(|one| one.parameter.name == "fire.heat").unwrap();
            (one.value, one.by.cloned())
        };
        assert_eq!(whose(&all), (0.5, None));
        all.set(By::Player, "fire.heat", 1.0).unwrap();
        all.set(plugin("a"), "fire.heat", 1.1).unwrap();
        all.set(By::Module("Native".into()), "fire.heat", 1.2).unwrap();
        assert_eq!(whose(&all), (1.0, Some(By::Player)));
        all.take_back(|by| *by == By::Player);
        all.set(plugin("b"), "fire.heat", 1.3).unwrap();
        assert_eq!(whose(&all), (1.3, Some(plugin("b"))));
        // Of two plugins, the one who did it last.
        all.set(plugin("a"), "fire.heat", 1.4).unwrap();
        assert_eq!(whose(&all), (1.4, Some(plugin("a"))));
        all.take_back(|by| *by == plugin("a"));
        assert_eq!(whose(&all), (1.3, Some(plugin("b"))));
        all.take_back(|by| matches!(by, By::Plugin(..)));
        assert_eq!(whose(&all), (1.2, Some(By::Module("Native".into()))));
    }

    #[test]
    fn a_value_is_brought_within_the_limits_or_refused() {
        let mut all = Parameters::of(&SOME);
        assert_eq!(all.set(By::Player, "fire.logs", 4.6), Ok(5.0.into()));
        assert_eq!(all.set(By::Player, "fire.logs", 1e9), Ok(9.0.into()));
        assert_eq!(all.set(By::Player, "fire.smoke", false), Ok(false.into()));
        assert!(!all.is_on("fire.smoke"));
        let refused = [
            all.set(By::Player, "fire.smoke", 1.0),
            all.set(By::Player, "fire.heat", true),
            all.set(By::Player, "fire.heat", f64::NAN),
            all.set(By::Player, "fire.haet", 1.0),
        ];
        let refused = refused.map(|why| why.unwrap_err().en);
        assert_eq!(refused[0], "fire.smoke is true or false");
        assert_eq!(refused[1..3], ["fire.heat takes a number", "fire.heat takes a number"]);
        assert!(refused[3].starts_with("there is no parameter \"fire.haet\""), "{}", refused[3]);
        assert!(refused[3].contains("`fire.heat`"), "{}", refused[3]);
        assert_eq!(all.value("fire.heat"), 0.5);
    }

    #[test]
    fn whoever_keeps_values_learns_when_one_has_changed() {
        let mut all = Parameters::of(&SOME);
        let before = all.changes();
        all.set(By::Player, "fire.heat", 0.5).unwrap();
        assert_eq!(all.changes(), before);
        all.set(By::Player, "fire.heat", 0.6).unwrap();
        // What does not count changes nothing.
        all.set(plugin("a"), "fire.heat", 0.7).unwrap();
        assert_eq!(all.changes(), before + 1);
        all.take_back(|by| *by == By::Player);
        assert_eq!((all.changes(), all.value("fire.heat")), (before + 2, 0.7));
    }

    #[test]
    #[should_panic(expected = "two parameters are named fire.smoke")]
    fn no_two_have_the_same_name() {
        Parameters::of(&SOME).add(&SOME);
    }
}
