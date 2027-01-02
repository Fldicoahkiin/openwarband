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
//!
//! Some have other values at other times, such as at night or in rooms. Their names get an `@` and a
//! [moment](MOMENTS), and in between one value passes into the other:
//!
//! ```
//! # use openwarband_table::{By, Origin, Parameter, Parameters, Weights, say};
//! static LIGHT: [Parameter; 1] = [
//!     Parameter::number("light.lamps", 1.0, [0.0, 4.0], Origin::Engine, || say!("Lamps.", "灯。")).varying(),
//! ];
//! let mut parameters = Parameters::of(&LIGHT);
//! parameters.set(By::Player, "light.lamps@night", 2.0).unwrap();
//! let dusk = Weights { night: 0.5, ..Weights::default() };
//! assert_eq!(parameters.value_at("light.lamps", &dusk), 1.5);
//! ```

use crate::{Words, meant, say};
use std::{borrow::Cow, collections::BTreeMap, fmt};

/// Times for which a parameter can have a value of its own. Without any of them it has the one of a clear day.
pub const MOMENTS: [&str; 5] = ["dawn", "night", "clouds", "fog", "room"];

/// How much each of the [`MOMENTS`] there is at present, from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Weights {
    /// Morning and evening.
    pub dawn: f64,
    pub night: f64,
    pub clouds: f64,
    pub fog: f64,
    pub room: f64,
}

/// What a parameter does, in the words of the engine or of somebody who has brought it along.
#[derive(Clone, Debug)]
enum Text {
    Engine(fn() -> Words),
    Own(Words),
}

/// One of them. What is on or off is 1 or 0.
#[derive(Clone, Debug)]
pub struct Parameter {
    /// The part of the engine, a dot, and what it is.
    pub name: Cow<'static, str>,
    /// What it is as long as nobody changes it.
    pub start: f64,
    /// The least and the most that it can be.
    pub limits: [f64; 2],
    pub form: Form,
    /// Where `start` comes from.
    pub origin: Origin,
    /// It can have other values at other times.
    pub varies: bool,
    text: Text,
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
    /// It was measured in the original, see `docs/measurements.md`. That covers only what was measured: the rule of the
    /// original has to take its place.
    Measured,
    /// A file of the original and the name in it. A module that has the file brings a value of its own.
    File(&'static str, &'static str),
    /// The program of the original works with this number.
    Program,
    /// It was decided here.
    Engine,
    /// A pack that changes the picture has brought it along.
    Pack,
    /// The original has something like it, and nobody has compared the two yet.
    Unknown,
}

impl Origin {
    pub fn text(self) -> Words {
        match self {
            Self::Measured => {
                say!("measured, its rule is still missing", "量出来的，还没有换成规则")
            }
            Self::File(file, name) => {
                say!("`{name}` in `{file}` of the original", "原版 `{file}` 里的 `{name}`")
            }
            Self::Program => {
                say!("fixed in the program of the original", "原版程序里写死的")
            }
            Self::Engine => say!("chosen for this engine", "引擎自己定的"),
            Self::Pack => say!("chosen by a visual pack", "画面包定的"),
            Self::Unknown => {
                say!("not compared with the original yet", "还没有照原版核对")
            }
        }
    }
}

/// Who has changed a parameter. Of several, the one farther down counts, and of two plugins the one who
/// did it last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum By {
    /// A set of values that somebody has put together for the picture.
    Preset(String),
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
            Self::Preset(_) => 0,
            Self::Module(_) => 1,
            Self::Plugin(..) => 2,
            Self::Player => 3,
        }
    }

    pub fn text(&self) -> Words {
        match self {
            Self::Preset(name) => say!("preset {name}", "预设 {name}"),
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
        Self::engine(name, start, [0.0, 1.0], Form::Switch, origin, text)
    }

    const fn engine(
        name: &'static str,
        start: f64,
        limits: [f64; 2],
        form: Form,
        origin: Origin,
        text: fn() -> Words,
    ) -> Self {
        let (name, text) = (Cow::Borrowed(name), Text::Engine(text));
        Self { name, start, limits, form, origin, varies: false, text }
    }

    /// One that a file has brought along, such as a value of an effect.
    pub fn own(name: String, start: f64, limits: [f64; 2], form: Form, text: Words) -> Self {
        let (name, text) = (Cow::Owned(name), Text::Own(text));
        Self { name, start, limits, form, origin: Origin::Pack, varies: false, text }
    }

    /// The same, with other values at other times if somebody wants it.
    pub const fn varying(mut self) -> Self {
        self.varies = true;
        self
    }

    pub const fn whole(
        name: &'static str,
        start: f64,
        limits: [f64; 2],
        origin: Origin,
        text: fn() -> Words,
    ) -> Self {
        Self::engine(name, start, limits, Form::Whole, origin, text)
    }

    pub const fn number(
        name: &'static str,
        start: f64,
        limits: [f64; 2],
        origin: Origin,
        text: fn() -> Words,
    ) -> Self {
        Self::engine(name, start, limits, Form::Number, origin, text)
    }

    /// What it does.
    pub fn text(&self) -> Words {
        match &self.text {
            Text::Engine(text) => text(),
            Text::Own(words) => words.clone(),
        }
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
        let name = &self.name;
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

/// By whom a value has been changed, the one who counts at the end.
type Set = Vec<(By, f64)>;

#[derive(Clone, Debug)]
struct Known {
    parameter: Cow<'static, Parameter>,
    set: Set,
    /// The same for each of the [`MOMENTS`].
    moments: [Set; MOMENTS.len()],
}

impl Known {
    fn new(parameter: Cow<'static, Parameter>) -> Self {
        Self { parameter, set: vec![], moments: Default::default() }
    }

    fn value(&self) -> f64 {
        self.set.last().map_or(self.parameter.start, |(_, value)| *value)
    }

    fn at(&self, moment: Option<usize>) -> Option<f64> {
        match moment {
            None => Some(self.value()),
            Some(n) => self.moments[n].last().map(|(_, value)| *value),
        }
    }

    fn all_sets(&mut self) -> impl Iterator<Item = &mut Set> {
        [&mut self.set].into_iter().chain(&mut self.moments)
    }
}

/// A name without its moment, and which one that is.
fn split(name: &str) -> Result<(&str, Option<usize>), Words> {
    let Some((name, moment)) = name.split_once('@') else { return Ok((name, None)) };
    let found = MOMENTS.iter().position(|known| *known == moment);
    found.map(|n| (name, Some(n))).ok_or_else(|| {
        let hint = meant(moment, MOMENTS);
        say!(
            "nothing is called {moment:?} after an @. {hint}",
            "@ 后面没有叫 {moment:?} 的时候。{hint}"
        )
    })
}

/// A parameter as it is at present.
#[derive(Clone, Copy, Debug)]
pub struct Present<'a> {
    pub parameter: &'a Parameter,
    /// The time for which it has this value, if it is not the usual one.
    pub moment: Option<&'static str>,
    pub value: f64,
    /// Whose value it is. Nobody has changed it if there is none.
    pub by: Option<&'a By>,
}

impl Present<'_> {
    pub fn given(&self) -> Given {
        self.parameter.given(self.value)
    }

    /// The name by which [`Parameters::set`] changes this value.
    pub fn name(&self) -> String {
        match self.moment {
            Some(moment) => format!("{}@{moment}", self.parameter.name),
            None => self.parameter.name.to_string(),
        }
    }
}

/// All parameters that a game knows, and what has become of them.
#[derive(Clone, Debug, Default)]
pub struct Parameters {
    known: BTreeMap<Cow<'static, str>, Known>,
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
            let known = Known::new(Cow::Borrowed(parameter));
            let before = self.known.insert(parameter.name.clone(), known);
            assert!(before.is_none(), "two parameters are named {}", parameter.name);
        }
        self.changes += 1;
    }

    /// Takes in those that files have brought along, in place of all whose names begin with the same text. One that
    /// is there again keeps what people have set.
    pub fn renew(&mut self, begins: &str, list: Vec<Parameter>) {
        let mut before = BTreeMap::new();
        self.known.retain(|name, known| {
            let goes = name.starts_with(begins);
            if goes {
                before.insert(name.clone(), std::mem::take(&mut known.set));
                let moments = std::mem::take(&mut known.moments);
                before.extend((0..).zip(moments).map(|(n, set)| {
                    let n: usize = n;
                    (Cow::Owned(format!("{name}@{}", MOMENTS[n])), set)
                }));
            }
            !goes
        });
        for parameter in list.into_iter().filter(|parameter| parameter.name.starts_with(begins)) {
            let (name, limits) = (parameter.name.clone(), parameter.limits);
            let mut known = Known::new(Cow::Owned(parameter));
            let names = [name.to_string()].into_iter();
            let names = names.chain(MOMENTS.iter().map(|moment| format!("{name}@{moment}")));
            for (set, name) in known.all_sets().zip(names) {
                *set = before.remove(&*name).unwrap_or_default();
                set.iter_mut().for_each(|(_, value)| *value = value.clamp(limits[0], limits[1]));
            }
            self.known.insert(name, known);
        }
        self.changes += 1;
    }

    /// By their names, each with the values that somebody has set for other times behind it.
    pub fn iter(&self) -> impl Iterator<Item = Present<'_>> {
        self.known.values().flat_map(|known| {
            let parameter = &*known.parameter;
            let by = known.set.last().map(|(by, _)| by);
            let usual = Present { parameter, moment: None, value: known.value(), by };
            let others = known.moments.iter().zip(MOMENTS).filter_map(move |(set, moment)| {
                let (by, value) = set.last()?;
                Some(Present { parameter, moment: Some(moment), value: *value, by: Some(by) })
            });
            [usual].into_iter().chain(others)
        })
    }

    /// `name` may have a moment.
    pub fn find(&self, name: &str) -> Option<&Parameter> {
        let (name, _) = split(name).ok()?;
        self.known.get(name).map(|known| &*known.parameter)
    }

    /// What one is at present.
    ///
    /// # Panics
    ///
    /// If there is none of this name. Whoever has it from a file or from somebody else looks with
    /// [`Self::find`] first.
    pub fn value(&self, name: &str) -> f64 {
        self.value_at(name, &Weights::default())
    }

    /// What one is at a certain time.
    ///
    /// # Panics
    ///
    /// As [`Self::value`].
    pub fn value_at(&self, name: &str, weights: &Weights) -> f64 {
        let known = self.known.get(name);
        let known = known.unwrap_or_else(|| panic!("there is no parameter {name}"));
        let Weights { dawn, night, clouds, fog, room } = *weights;
        // The later ones cover those before them: in a room nobody sees the weather.
        let shares = [dawn, night, clouds, fog, room].into_iter().enumerate();
        shares.fold(known.value(), |value, (n, share)| match known.at(Some(n)) {
            Some(other) => value + (other - value) * share.clamp(0.0, 1.0),
            None => value,
        })
    }

    /// The same for one that is on or off.
    pub fn is_on(&self, name: &str) -> bool {
        self.value(name) > 0.5
    }

    /// Changes one, and gives the value that he has got: the nearest that is allowed. It counts unless
    /// somebody who comes later has set another one.
    pub fn set(&mut self, by: By, name: &str, value: impl Into<Given>) -> Result<Given, Words> {
        let (name, moment) = split(name)?;
        let Some(known) = self.known.get_mut(name) else {
            let hint = meant(name, self.known.keys().map(|name| &**name));
            return Err(say!(
                "there is no parameter {name:?}. {hint}",
                "没有叫 {name:?} 的参数。{hint}"
            ));
        };
        if moment.is_some() && !known.parameter.varies {
            return Err(say!(
                "{name} is the same at all times",
                "{name} 任何时候都一样，后面不能写 @"
            ));
        }
        let value = known.parameter.fit(value.into())?;
        let before = known.at(moment);
        let set = match moment {
            None => &mut known.set,
            Some(n) => &mut known.moments[n],
        };
        set.retain(|(other, _)| *other != by);
        let place = set.partition_point(|(other, _)| other.rank() <= by.rank());
        set.insert(place, (by, value));
        if known.at(moment) != before {
            self.changes += 1;
        }
        Ok(known.parameter.given(value))
    }

    /// Takes back what some have changed.
    pub fn take_back(&mut self, whose: impl Fn(&By) -> bool) {
        for known in self.known.values_mut() {
            let now = |known: &Known| {
                [None, Some(0), Some(1), Some(2), Some(3), Some(4)].map(|n| known.at(n))
            };
            let before = now(known);
            known.all_sets().for_each(|set| set.retain(|(by, _)| !whose(by)));
            if now(known) != before {
                self.changes += 1;
            }
        }
    }

    /// Takes back one value of somebody.
    pub fn take_back_one(&mut self, by: &By, name: &str) {
        let Ok((name, moment)) = split(name) else { return };
        let Some(known) = self.known.get_mut(name) else { return };
        let before = known.at(moment);
        let set = match moment {
            None => &mut known.set,
            Some(n) => &mut known.moments[n],
        };
        set.retain(|(other, _)| other != by);
        if known.at(moment) != before {
            self.changes += 1;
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
    fn a_value_passes_from_one_time_into_another() {
        static LIGHT: [Parameter; 2] = [
            Parameter::number("light.sky", 1.0, [0.0, 10.0], Origin::Engine, || {
                say!("Sky.", "天。")
            })
            .varying(),
            Parameter::number("light.moon", 1.0, [0.0, 10.0], Origin::Engine, || {
                say!("Moon.", "月。")
            }),
        ];
        let mut all = Parameters::of(&LIGHT);
        all.set(By::Preset("a".into()), "light.sky@night", 3.0).unwrap();
        all.set(By::Preset("a".into()), "light.sky@room", 5.0).unwrap();
        let at = |all: &Parameters, night, room| {
            all.value_at("light.sky", &Weights { night, room, ..Weights::default() })
        };
        assert_eq!([at(&all, 0.0, 0.0), at(&all, 0.25, 0.0), at(&all, 1.0, 0.0)], [1.0, 1.5, 3.0]);
        assert_eq!(at(&all, 1.0, 1.0), 5.0);
        all.set(By::Player, "light.sky@night", 4.0).unwrap();
        assert_eq!(at(&all, 1.0, 0.0), 4.0);
        let names: Vec<_> = all.iter().map(|one| (one.name(), one.value)).collect();
        assert_eq!(
            names,
            [
                ("light.moon".into(), 1.0),
                ("light.sky".into(), 1.0),
                ("light.sky@night".into(), 4.0),
                ("light.sky@room".into(), 5.0),
            ]
        );
        all.take_back_one(&By::Player, "light.sky@night");
        assert_eq!(at(&all, 1.0, 0.0), 3.0);
        let refused = all.set(By::Player, "light.moon@night", 1.0).unwrap_err();
        assert_eq!(refused.en, "light.moon is the same at all times");
        let refused = all.set(By::Player, "light.sky@nihgt", 1.0).unwrap_err();
        assert!(refused.en.contains("`night`"), "{}", refused.en);
    }

    #[test]
    fn what_a_file_brings_along_can_change_and_keeps_what_was_set() {
        let own = |name: &str, most: f64| {
            Parameter::own(name.into(), 0.5, [0.0, most], Form::Number, Words::default()).varying()
        };
        let mut all = Parameters::of(&SOME);
        all.renew("pack.", vec![own("pack.glow", 1.0), own("pack.haze", 1.0)]);
        all.set(By::Player, "pack.glow", 0.9).unwrap();
        all.set(By::Player, "pack.glow@night", 0.8).unwrap();
        all.renew("pack.", vec![own("pack.glow", 0.85), own("pack.edge", 1.0)]);
        assert_eq!((all.value("pack.glow"), all.value("pack.edge")), (0.85, 0.5));
        assert_eq!(all.value_at("pack.glow", &Weights { night: 1.0, ..Weights::default() }), 0.8);
        assert!(all.find("pack.haze").is_none() && all.find("fire.heat").is_some());
        all.renew("pack.", vec![]);
        assert!(all.find("pack.glow").is_none());
    }

    #[test]
    #[should_panic(expected = "two parameters are named fire.smoke")]
    fn no_two_have_the_same_name() {
        Parameters::of(&SOME).add(&SOME);
    }
}
