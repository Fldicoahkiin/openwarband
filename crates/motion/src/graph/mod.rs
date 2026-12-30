//! Animation graphs: what a figure does when, read from a text file.
//!
//! `docs/motion.md` describes the file. Everything in it is checked against the figure once, so what
//! runs has no names to look up and nothing left to go wrong.

mod adds;
mod condition;

pub use adds::{Add, Added};
pub use condition::{Condition, FACTS, Fact, Facts};

use crate::Figure;
use openwarband_table::{Kind, Problem, Said, Table, Value, Words, meant, parse, say, short};
use std::collections::HashMap;

/// Mistakes that are listed for one file.
const MOST_PROBLEMS: usize = 20;
/// Numbers that mean what the game makes of them go from the negative of this to it.
const LARGEST: f32 = 1e6;
const MOST_STATES: usize = 1000;
const MOST_RULES: usize = 2000;
const MOST_TAKES: usize = 100;
const MOST_LAYERS: usize = 16;
/// Movements that one state mixes, and points of one curve.
const MOST_POINTS: usize = 100;
/// Bones that one state strikes with.
const MOST_WITH: usize = 32;
/// Radians a second at which a figure turns whose graph does not say it.
const TURNS: f32 = 9.0;

/// A value that the game sets.
#[derive(Clone, Debug, PartialEq)]
pub struct Take {
    pub name: String,
    pub from: f32,
    pub to: f32,
    pub start: f32,
    /// How much it may change in a second. What the game sets is reached at this pace.
    pub change: Option<f32>,
    pub unit: String,
    pub about: String,
}

/// A number, or one that follows a value of the graph.
#[derive(Clone, Debug, PartialEq)]
pub enum Amount {
    Fixed(f32),
    /// Straight lines between the points, and the same beyond the first and the last.
    Along {
        take: usize,
        points: Vec<[f32; 2]>,
    },
}

impl Amount {
    pub fn at(&self, takes: &[f32]) -> f32 {
        match self {
            Self::Fixed(number) => *number,
            Self::Along { take, points } => {
                let x = takes[*take];
                let next = points.partition_point(|p| p[0] <= x);
                match (next.checked_sub(1).map(|n| points[n]), points.get(next)) {
                    (Some(a), Some(b)) => a[1] + (b[1] - a[1]) * ((x - a[0]) / (b[0] - a[0])),
                    (Some(a), None) => a[1],
                    (None, Some(b)) => b[1],
                    (None, None) => 0.0,
                }
            }
        }
    }
}

/// Which movements a state plays.
#[derive(Clone, Debug, PartialEq)]
pub enum Play {
    /// Stays in the pose it began with.
    Nothing,
    One(usize),
    /// Mixes the two movements on both sides of a value.
    Along {
        take: usize,
        points: Vec<(f32, usize)>,
    },
    /// The same for a direction in radians, where the last goes over into the first.
    Around {
        take: usize,
        points: Vec<(f32, usize)>,
    },
    /// One for a body that lies on its front, one for its back.
    Lying {
        front: usize,
        back: usize,
    },
}

impl Play {
    pub fn movements(&self) -> Vec<usize> {
        match self {
            Self::Nothing => vec![],
            Self::One(one) => vec![*one],
            Self::Along { points, .. } | Self::Around { points, .. } => {
                points.iter().map(|(_, movement)| *movement).collect()
            }
            Self::Lying { front, back } => vec![*front, *back],
        }
    }
}

/// When a blow counts.
#[derive(Clone, Debug, PartialEq)]
pub enum At {
    /// As the model file says for the movement.
    File,
    Times(Vec<[f32; 2]>),
}

/// How the body goes on when physics takes it over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loose {
    /// Goes on with the speed that every part had.
    pub keeps_speed: bool,
    /// The pose that the muscles pull towards.
    pub towards: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub name: String,
    pub play: Play,
    /// The movements are walks. Their pace follows `speed`, and their steps fall together.
    pub in_step: bool,
    /// Feet that stand keep their place, on whatever ground there is.
    pub ground: bool,
    pub at: Option<At>,
    /// The bones that a blow strikes with. Empty for the weapon, or the hands and feet of somebody who
    /// has none.
    pub with: Vec<usize>,
    /// Seconds after which the next state of the same layer may begin.
    pub next_from: Option<Amount>,
    pub layer: Option<usize>,
    /// Carried as far as the blow says, in its direction.
    pub push: bool,
    pub loose: Option<Loose>,
    /// How fast it plays.
    pub rate: Amount,
    pub line: u32,
}

/// A way from one state to another.
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    /// Any state if there is none.
    pub from: Option<Vec<usize>>,
    /// The state that it leads to. Without one, it only adds something, and the event is there for the
    /// rules after it as well.
    pub to: Option<usize>,
    /// Which of the additions it begins.
    pub add: Option<usize>,
    /// Whether layers go on that it would stop.
    pub stays: bool,
    pub when: Option<Condition>,
    /// The event it waits for.
    pub on: Option<String>,
    /// Seconds for which an event that comes too early is kept.
    pub keep: f32,
    /// Seconds until nothing is left of the movement before.
    pub over: Option<Amount>,
}

/// Bones that play a state of their own.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub name: String,
    shares: Vec<Amount>,
    /// For each bone of the figure, which of `shares` it has, counted from 1.
    of_bone: Vec<u32>,
    pub over: Option<Amount>,
}

impl Layer {
    /// How much of a bone belongs to the layer.
    pub fn share(&self, bone: usize, takes: &[f32]) -> f32 {
        let share = (self.of_bone[bone] as usize).checked_sub(1);
        share.map_or(0.0, |share| self.shares[share].at(takes))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Graph {
    pub takes: Vec<Take>,
    pub states: Vec<State>,
    pub rules: Vec<Rule>,
    pub layers: Vec<Layer>,
    pub adds: Vec<Add>,
    pub start: usize,
    /// The value that says how fast the figure goes, if a state walks.
    pub speed: Option<usize>,
    /// Radians a second at which it turns at most.
    pub turns: Amount,
    by_name: HashMap<String, usize>,
}

impl Graph {
    pub fn state(&self, name: &str) -> Option<usize> {
        self.by_name.get(name).copied()
    }

    pub fn take(&self, name: &str) -> Option<usize> {
        self.takes.iter().position(|take| take.name == name)
    }

    pub fn layer(&self, name: &str) -> Option<usize> {
        self.layers.iter().position(|layer| layer.name == name)
    }

    /// The events that its rules wait for, in the order of the alphabet.
    pub fn events(&self) -> Vec<&str> {
        let mut events: Vec<&str> = self.rules.iter().filter_map(|r| r.on.as_deref()).collect();
        events.sort_unstable();
        events.dedup();
        events
    }

    /// The model that a graph is made for, as its file names it.
    pub fn model(text: &str) -> Result<Option<String>, Problem> {
        let table = parse(text)?;
        match table.get("model").map(|value| (&value.kind, value.line)) {
            Some((Kind::Text(model), _)) => Ok(Some(model.clone())),
            Some((_, line)) => {
                Err(Problem::new(line, say!("`model` is no text", "`model` 不是文字")))
            }
            None => Ok(None),
        }
    }

    /// Reads a graph for a figure. `file` is only named in what is wrong.
    pub fn read(text: &str, file: &str, figure: &Figure) -> Result<Self, Vec<Problem>> {
        let mut checker =
            Checker { figure, takes: vec![], states: HashMap::new(), problems: vec![] };
        let graph = parse(text)
            .map_err(|problem| checker.problems.push(problem))
            .and_then(|table| checker.graph(&table));
        checker.problems.iter_mut().for_each(|problem| problem.file = file.to_owned());
        match graph {
            Ok(graph) if checker.problems.is_empty() => Ok(graph),
            _ => Err(checker.problems),
        }
    }
}

/// Puts a graph together and notes everything that does not fit.
struct Checker<'a> {
    figure: &'a Figure,
    takes: Vec<Take>,
    states: HashMap<String, usize>,
    problems: Vec<Problem>,
}

/// Notes the problem of something that could not be read.
type Checked<T> = Result<T, ()>;

impl Checker<'_> {
    fn note(&mut self, problem: Problem) {
        if self.problems.len() < MOST_PROBLEMS {
            self.problems.push(problem);
        }
    }

    /// Names that may stand somewhere, as long as anyone is told about them.
    fn meant<'n>(&self, name: &str, names: impl IntoIterator<Item = &'n str>) -> String {
        if self.problems.len() >= MOST_PROBLEMS {
            return String::new();
        }
        #[cfg(test)]
        tests::COMPARED.with(|compared| compared.set(compared.get() + 1));
        meant(name, names)
    }

    fn refuse<T>(&mut self, line: u32, what: Words, hint: impl Said) -> Checked<T> {
        self.note(Problem::new(line, what).hint(hint));
        Err(())
    }

    /// Only these names may stand in a table.
    fn names(&mut self, table: &Table, place: &Words, known: &[&str]) {
        for (name, value) in &table.named {
            if !known.contains(&name.as_str()) {
                let hint = self.meant(name, known.iter().copied());
                let name = short(name);
                let what = say!("{place} has no `{name}`", "{place}没有 `{name}`", place = *place);
                self.note(Problem::new(value.line, what).hint(hint));
            }
        }
    }

    fn table<'v>(&mut self, value: &'v Value, name: &str) -> Checked<&'v Table> {
        match &value.kind {
            Kind::Table(table) => Ok(table),
            _ => {
                let is = value.what();
                let what = say!("`{name}` is {is}, not a table", "`{name}` 是{is}，不是表");
                self.refuse(value.line, what, "")
            }
        }
    }

    fn text<'v>(&mut self, value: &'v Value, name: &str) -> Checked<&'v str> {
        match &value.kind {
            Kind::Text(text) => Ok(text),
            _ => {
                let hint = say!(
                    "Write it between quotes: `{name} = \"…\"`.",
                    "写在引号里：`{name} = \"…\"`。"
                );
                let is = value.what();
                let what = say!("`{name}` is {is}, not a text", "`{name}` 是{is}，不是文字");
                self.refuse(value.line, what, hint)
            }
        }
    }

    fn truth(&mut self, table: &Table, name: &str) -> Checked<bool> {
        match table.get(name).map(|value| (&value.kind, value)) {
            None | Some((Kind::Nothing, _)) => Ok(false),
            Some((Kind::Truth(truth), _)) => Ok(*truth),
            Some((_, value)) => {
                let is = value.what();
                let what = say!(
                    "`{name}` is {is}, not true or false",
                    "`{name}` 是{is}，不是 true 或 false"
                );
                self.refuse(value.line, what, "")
            }
        }
    }

    fn number(&mut self, value: &Value, name: &str, least: f32, most: f32) -> Checked<f32> {
        let Kind::Number(number) = value.kind else {
            let is = value.what();
            let what = say!("`{name}` is {is}, not a number", "`{name}` 是{is}，不是数字");
            return self.refuse(value.line, what, "");
        };
        let number = number as f32;
        if (least..=most).contains(&number) {
            return Ok(number);
        }
        let hint = say!("It goes from {least} to {most}.", "范围是 {least} 到 {most}。");
        self.refuse(value.line, say!("`{name}` is {number}", "`{name}` 是 {number}"), hint)
    }

    /// A number, or `{ by = "…", { x, y }, … }`.
    fn amount(&mut self, value: &Value, name: &str, least: f32, most: f32) -> Checked<Amount> {
        let Kind::Table(table) = &value.kind else {
            return self.number(value, name, least, most).map(Amount::Fixed);
        };
        self.names(table, &say!("the curve of `{name}`", "`{name}` 的曲线"), &["by"]);
        let take = self.taken(value.line, table, "by")?;
        let mut points: Vec<[f32; 2]> = vec![];
        for point in table.listed.iter().take(MOST_POINTS) {
            let hint = say!(
                "Each point is two numbers: `{{ value, result }}`.",
                "每个点是两个数字：`{{ 参数的值, 结果 }}`。"
            );
            let Kind::Table(Table { listed, .. }) = &point.kind else {
                let is = point.what();
                let what = say!("a point is {is}", "一个点是{is}");
                return self.refuse(point.line, what, hint);
            };
            let [x, y] = &listed[..] else {
                let parts = listed.len();
                let what = say!("a point has {parts} parts", "一个点有 {parts} 个值");
                return self.refuse(point.line, what, hint);
            };
            let x = self.number(x, name, -LARGEST, LARGEST)?;
            points.push([x, self.number(y, name, least, most)?]);
        }
        self.rising(value.line, points.iter().map(|p| p[0]), name)?;
        Ok(Amount::Along { take, points })
    }

    fn rising(&mut self, line: u32, points: impl Iterator<Item = f32>, name: &str) -> Checked<()> {
        let points: Vec<f32> = points.collect();
        if points.is_empty() {
            let what = say!("`{name}` has no points", "`{name}` 一个点也没有");
            return self.refuse(line, what, "");
        }
        if points.windows(2).any(|p| p[0] >= p[1]) {
            let hint = say!(
                "Every point comes at a larger value than the one before.",
                "每个点的值都要比前一个大。"
            );
            let what = say!("the points of `{name}` are out of order", "`{name}` 的点顺序不对");
            return self.refuse(line, what, hint);
        }
        Ok(())
    }

    /// The value of the graph that an entry names.
    fn taken(&mut self, line: u32, table: &Table, name: &str) -> Checked<usize> {
        let Some(value) = table.get(name) else {
            let hint = say!("It names one of `takes`.", "它写的是 `takes` 里的一个名字。");
            return self.refuse(line, say!("`{name}` is missing", "缺少 `{name}`"), hint);
        };
        let text = self.text(value, name)?;
        match self.takes.iter().position(|take| take.name == text) {
            Some(take) => Ok(take),
            None => {
                let hint = self.meant(text, self.takes.iter().map(|take| take.name.as_str()));
                let text = short(text);
                let what = say!("`takes` has no `{text}`", "`takes` 里没有 `{text}`");
                self.refuse(value.line, what, hint)
            }
        }
    }

    fn movement(&mut self, value: &Value) -> Checked<usize> {
        let name = self.text(value, "play")?;
        if let Some(movement) = self.figure.movement(name) {
            return Ok(movement);
        }
        let hint = self.meant(name, self.figure.movements.iter().map(|m| m.name.as_str()));
        let name = short(name);
        let what = say!("the model has no movement `{name}`", "模型没有动作 `{name}`");
        self.refuse(value.line, what, hint)
    }

    fn state_named(&mut self, value: &Value, name: &str) -> Checked<usize> {
        let text = self.text(value, name)?;
        if let Some(state) = self.states.get(text) {
            return Ok(*state);
        }
        let mut names: Vec<&str> = self.states.keys().map(String::as_str).collect();
        names.sort_unstable();
        let hint = self.meant(text, names);
        let text = short(text);
        self.refuse(value.line, say!("there is no state `{text}`", "没有状态 `{text}`"), hint)
    }

    fn bone(&mut self, line: u32, name: &str) -> Checked<usize> {
        if let Some(bone) = self.figure.bone(name) {
            return Ok(bone);
        }
        let hint = self.meant(name, self.figure.bones.iter().take(500).map(|b| b.name.as_str()));
        let name = short(name);
        self.refuse(line, say!("the model has no bone `{name}`", "模型没有骨头 `{name}`"), hint)
    }

    fn few(&mut self, line: u32, what: Words, count: usize, most: usize) -> Checked<()> {
        if count <= most {
            return Ok(());
        }
        let hint = say!("At most {most} are read.", "最多读 {most} 个。");
        self.refuse(line, say!("{count} {what}", "{count} 个{what}", what = what), hint)
    }

    fn graph(&mut self, table: &Table) -> Checked<Graph> {
        let known = ["model", "takes", "turns", "start", "states", "go", "layers", "adds"];
        self.names(table, &say!("a graph", "动画图"), &known);
        if let Some(value) = table.listed.first() {
            let hint = say!("Every part of a graph has a name.", "动画图的每一部分都有名字。");
            let what = say!("a value without a name", "有一个值没有名字");
            self.note(Problem::new(value.line, what).hint(hint));
        }
        if let Some(value) = table.get("takes") {
            let takes = self.table(value, "takes")?;
            self.few(value.line, say!("values", "参数"), takes.named.len(), MOST_TAKES)?;
            for (name, value) in &takes.named {
                if let Ok(take) = self.take(name, value) {
                    self.takes.push(take);
                }
            }
        }
        let turns = match table.get("turns") {
            Some(value) => self.amount(value, "turns", 0.0, 1000.0).unwrap_or(Amount::Fixed(TURNS)),
            None => Amount::Fixed(TURNS),
        };
        let layers = match table.get("layers") {
            Some(value) => self.layers(value)?,
            None => vec![],
        };
        let mut adds = match table.get("adds") {
            Some(value) => self.adds(value)?,
            None => vec![],
        };
        let lines: Vec<u32> = match table.get("adds").map(|value| &value.kind) {
            Some(Kind::Table(table)) => table.named.iter().map(|(_, value)| value.line).collect(),
            _ => vec![],
        };
        let Some(states) = table.get("states") else {
            let hint = say!("A graph has at least one state.", "动画图至少有一个状态。");
            return self.refuse(1, say!("`states` is missing", "缺少 `states`"), hint);
        };
        let line = states.line;
        let named = &self.table(states, "states")?.named;
        self.few(line, say!("states", "状态"), named.len(), MOST_STATES)?;
        self.states = named.iter().enumerate().map(|(n, (name, _))| (name.clone(), n)).collect();
        let mut states = vec![];
        for (name, value) in named {
            if let Ok(state) = self.state(name, value, &layers) {
                states.push(state);
            }
        }
        let start = match table.get("start") {
            Some(value) => self.state_named(value, "start").unwrap_or(0),
            None => {
                let hint = say!(
                    "Name the state that everyone begins in: `start = \"stand\"`.",
                    "写出一开始的状态：`start = \"stand\"`。"
                );
                self.refuse(1, say!("`start` is missing", "缺少 `start`"), hint).unwrap_or(0)
            }
        };
        if states.get(start).is_some_and(|state: &State| state.layer.is_some()) {
            let hint = say!(
                "The state that everyone begins in moves the whole body.",
                "一开始的状态要管全身。"
            );
            let what = say!("`start` is a state of a layer", "`start` 是某一层的状态");
            self.note(Problem::new(line, what).hint(hint));
        }
        // One that could not be read leaves a gap, and the numbers of the others are wrong.
        let known = if states.len() == self.states.len() { &states[..] } else { &[] };
        let named = adds.iter().enumerate().map(|(n, add)| (add.name.clone(), n)).collect();
        let mut rules = vec![];
        if let Some(value) = table.get("go") {
            let list = self.table(value, "go")?;
            self.few(value.line, say!("rules", "规则"), list.listed.len(), MOST_RULES)?;
            for value in &list.listed {
                if let Ok(rule) = self.rule(value, known, &named) {
                    rules.push(rule);
                }
            }
        }
        let speed = self.takes.iter().position(|take| take.name == "speed");
        if speed.is_none()
            && let Some(state) = states.iter().find(|state| state.in_step)
        {
            let hint = say!(
                "`in_step` follows it: `takes = {{ speed = {{ from = 0, to = 6, start = 0 }} }}`.",
                "`in_step` 跟着它走：`takes = {{ speed = {{ from = 0, to = 6, start = 0 }} }}`。"
            );
            let what = say!("`takes` has no `speed`", "`takes` 里没有 `speed`");
            self.note(Problem::new(state.line, what).hint(hint));
        }
        if !self.problems.is_empty() || states.len() != self.states.len() {
            return Err(());
        }
        adds::begin(self, &mut adds, &rules, &lines);
        if !self.problems.is_empty() {
            return Err(());
        }
        Ok(Graph {
            takes: std::mem::take(&mut self.takes),
            states,
            rules,
            layers,
            adds,
            start,
            speed,
            turns,
            by_name: std::mem::take(&mut self.states),
        })
    }

    fn take(&mut self, name: &str, value: &Value) -> Checked<Take> {
        let table = self.table(value, name)?;
        self.names(
            table,
            &say!("a value", "参数"),
            &["from", "to", "start", "change", "unit", "about"],
        );
        if FACTS.iter().any(|(fact, _, _)| *fact == name) || ["and", "or", "not"].contains(&name) {
            let hint =
                say!("Conditions use this name for something else.", "这个名字在条件里另有意思。");
            let what = say!("a value cannot be called `{name}`", "参数不能叫 `{name}`");
            return self.refuse(value.line, what, hint);
        }
        let mut read = |field: &str, other: f32| match table.get(field) {
            Some(value) => self.number(value, field, -LARGEST, LARGEST),
            None => Ok(other),
        };
        let (from, to) = (read("from", 0.0)?, read("to", 1.0)?);
        let start = read("start", from.max(0.0).min(to))?;
        if !(from < to && (from..=to).contains(&start)) {
            let what = say!(
                "`{name}` goes from {from} to {to} and starts at {start}",
                "`{name}` 从 {from} 到 {to}，却从 {start} 开始"
            );
            let hint =
                say!("`start` lies between `from` and `to`.", "`start` 要在 `from` 和 `to` 之间。");
            return self.refuse(value.line, what, hint);
        }
        let change = match table.get("change") {
            Some(value) => Some(self.number(value, "change", 1e-3, 1e6)?),
            None => None,
        };
        let mut words = |field: &str| match table.get(field) {
            Some(value) => self.text(value, field).map(str::to_owned),
            None => Ok(String::new()),
        };
        let (unit, about) = (words("unit")?, words("about")?);
        Ok(Take { name: name.to_owned(), from, to, start, change, unit, about })
    }

    fn state(&mut self, name: &str, value: &Value, layers: &[Layer]) -> Checked<State> {
        let line = value.line;
        let table = self.table(value, name)?;
        self.names(
            table,
            &say!("the state `{name}`", "状态 `{name}`", name = Words::same(short(name))),
            &[
                "play",
                "in_step",
                "feet",
                "at",
                "with",
                "next_from",
                "layer",
                "push",
                "bones",
                "keeps_speed",
                "towards",
                "rate",
            ],
        );
        let loose = match table.get("bones") {
            None => None,
            Some(value) => match self.text(value, "bones")? {
                "physics" => Some(Loose {
                    keeps_speed: self.truth(table, "keeps_speed")?,
                    towards: match table.get("towards") {
                        Some(value) => Some(self.movement(value)?),
                        None => None,
                    },
                }),
                "movement" => None,
                other => {
                    let other = short(other);
                    let hint = say!(
                        "It is \"movement\" or \"physics\".",
                        "只能是 \"movement\" 或 \"physics\"。"
                    );
                    let what = say!("`bones` is \"{other}\"", "`bones` 是 \"{other}\"");
                    return self.refuse(value.line, what, hint);
                }
            },
        };
        if loose.is_none()
            && let Some(value) = table.get("towards").or(table.get("keeps_speed"))
        {
            let hint = say!(
                "They say how a body goes on that has `bones = \"physics\"`.",
                "它们只对 `bones = \"physics\"` 的身体有用。"
            );
            let what = say!(
                "`towards` and `keeps_speed` do nothing",
                "`towards` 和 `keeps_speed` 在这里没有作用"
            );
            self.note(Problem::new(value.line, what).hint(hint));
        }
        let play = match table.get("play") {
            Some(value) => self.play(value)?,
            None if loose.is_some() => Play::Nothing,
            None => {
                let hint = say!(
                    "`play = \"walk\"` names a movement of the model.",
                    "`play = \"walk\"` 写的是模型里的一个动作。"
                );
                let name = short(name);
                let what = say!("the state `{name}` plays nothing", "状态 `{name}` 没有动作");
                return self.refuse(line, what, hint);
            }
        };
        let ground = match table.get("feet") {
            None => None,
            Some(value) => match self.text(value, "feet")? {
                "ground" => Some(true),
                "free" => Some(false),
                other => {
                    let other = short(other);
                    let hint =
                        say!("It is \"ground\" or \"free\".", "只能是 \"ground\" 或 \"free\"。");
                    let what = say!("`feet` is \"{other}\"", "`feet` 是 \"{other}\"");
                    return self.refuse(value.line, what, hint);
                }
            },
        };
        let at = match table.get("at") {
            None => None,
            Some(value) => Some(self.times(value)?),
        };
        let with = match table.get("with") {
            None => vec![],
            Some(value) => {
                if at.is_none() {
                    let hint = say!(
                        "`at = {{ 0.3, 0.5 }}` says from when until when a blow counts.",
                        "`at = {{ 0.3, 0.5 }}` 写明从什么时候到什么时候算打中。"
                    );
                    let what =
                        say!("`with` does nothing without `at`", "没有 `at`，`with` 不起作用");
                    self.note(Problem::new(value.line, what).hint(hint));
                }
                self.striking(value)?
            }
        };
        let next_from = match table.get("next_from") {
            Some(value) => Some(self.amount(value, "next_from", 0.0, 1e4)?),
            None => None,
        };
        let layer = match table.get("layer") {
            None => None,
            Some(value) => {
                let text = self.text(value, "layer")?;
                match layers.iter().position(|layer| layer.name == text) {
                    Some(layer) => Some(layer),
                    None => {
                        let hint = self.meant(text, layers.iter().map(|layer| layer.name.as_str()));
                        let text = short(text);
                        let what = say!("`layers` has no `{text}`", "`layers` 里没有 `{text}`");
                        return self.refuse(value.line, what, hint);
                    }
                }
            }
        };
        if let (Some(_), Some(_)) = (&loose, layer) {
            let hint = say!("Physics moves the whole body.", "物理管的是全身。");
            let what = say!(
                "a layer cannot have `bones = \"physics\"`",
                "层里的状态不能写 `bones = \"physics\"`"
            );
            return self.refuse(line, what, hint);
        }
        let rate = match table.get("rate") {
            Some(value) => self.amount(value, "rate", 0.0, 100.0)?,
            None => Amount::Fixed(1.0),
        };
        Ok(State {
            name: name.to_owned(),
            play,
            in_step: self.truth(table, "in_step")?,
            ground: ground.unwrap_or(loose.is_none()),
            at,
            with,
            next_from,
            layer,
            push: self.truth(table, "push")?,
            loose,
            rate,
            line,
        })
    }

    /// The bones that a blow strikes with: one name, or several.
    fn striking(&mut self, value: &Value) -> Checked<Vec<usize>> {
        let Kind::Table(table) = &value.kind else {
            let name = self.text(value, "with")?;
            return Ok(vec![self.bone(value.line, name)?]);
        };
        self.names(table, &Words::same("`with`"), &[]);
        self.few(
            value.line,
            say!("bones in `with`", "用来打的骨头"),
            table.listed.len(),
            MOST_WITH,
        )?;
        let mut bones = vec![];
        for entry in &table.listed {
            let name = self.text(entry, "with")?;
            bones.push(self.bone(entry.line, name)?);
        }
        Ok(bones)
    }

    fn times(&mut self, value: &Value) -> Checked<At> {
        let hint = say!(
            "It is \"file\", or `{{ from, until }}` in seconds, or several of these.",
            "写 \"file\"，或以秒计的 `{{ 开始, 结束 }}`，或几段这样的时间。"
        );
        if let Kind::Text(text) = &value.kind {
            if text == "file" {
                return Ok(At::File);
            }
            let text = short(text);
            return self.refuse(value.line, say!("`at` is \"{text}\"", "`at` 是 \"{text}\""), hint);
        }
        let table = self.table(value, "at")?;
        let mut pair = |table: &Table| -> Checked<[f32; 2]> {
            let [from, until] = &table.listed[..] else {
                let what = say!("`at` has something other than two times", "`at` 里不是两个时间");
                return self.refuse(value.line, what, hint.clone());
            };
            let from = self.number(from, "at", 0.0, 1e4)?;
            Ok([from, self.number(until, "at", from, 1e4)?])
        };
        if table.listed.first().is_some_and(|first| matches!(first.kind, Kind::Number(_))) {
            return Ok(At::Times(vec![pair(table)?]));
        }
        let mut times = vec![];
        for entry in table.listed.iter().take(MOST_POINTS) {
            let empty = Table::default();
            times.push(pair(if let Kind::Table(table) = &entry.kind { table } else { &empty })?);
        }
        Ok(At::Times(times))
    }

    fn play(&mut self, value: &Value) -> Checked<Play> {
        let Kind::Table(table) = &value.kind else {
            return self.movement(value).map(Play::One);
        };
        if table.get("front").is_some() || table.get("back").is_some() {
            self.names(table, &Words::same("`play`"), &["front", "back"]);
            let (Some(front), Some(back)) = (table.get("front"), table.get("back")) else {
                let hint = say!(
                    "A body may lie either way: `{{ front = \"…\", back = \"…\" }}`.",
                    "身体可能趴着也可能躺着：`{{ front = \"…\", back = \"…\" }}`。"
                );
                let what = say!("`front` or `back` is missing", "缺少 `front` 或 `back`");
                return self.refuse(value.line, what, hint);
            };
            return Ok(Play::Lying { front: self.movement(front)?, back: self.movement(back)? });
        }
        self.names(table, &Words::same("`play`"), &["by", "round", "front", "back"]);
        let around = table.get("round").is_some();
        if around == table.get("by").is_some() {
            let hint = say!(
                "`by = \"speed\"` mixes along a value, `round = \"toward\"` by a direction.",
                "`by = \"speed\"` 按一个参数混合，`round = \"toward\"` 按方向混合。"
            );
            let what =
                say!("`play` needs either `by` or `round`", "`play` 要写 `by` 或 `round` 中的一个");
            return self.refuse(value.line, what, hint);
        }
        let take = self.taken(value.line, table, if around { "round" } else { "by" })?;
        self.few(value.line, say!("movements", "动作"), table.listed.len(), MOST_POINTS)?;
        let mut points = vec![];
        for point in &table.listed {
            let hint = say!(
                "Each is a value and a movement: `{{ 1.4, \"walk\" }}`.",
                "每一项是一个值和一个动作：`{{ 1.4, \"walk\" }}`。"
            );
            let parts = match &point.kind {
                Kind::Table(table) => &table.listed[..],
                _ => &[],
            };
            let [at, movement] = parts else {
                let what = say!("a movement without its value", "有一个动作没有写对应的值");
                return self.refuse(point.line, what, hint);
            };
            let at = self.number(at, "play", -LARGEST, LARGEST)?;
            points.push((at, self.movement(movement)?));
        }
        if around {
            points.iter_mut().for_each(|(at, _)| *at = crate::rigid::wrap(*at));
            points.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        self.rising(value.line, points.iter().map(|(at, _)| *at), "play")?;
        Ok(if around { Play::Around { take, points } } else { Play::Along { take, points } })
    }

    fn rule(
        &mut self,
        value: &Value,
        states: &[State],
        adds: &HashMap<String, usize>,
    ) -> Checked<Rule> {
        let table = self.table(value, "go")?;
        let known = ["from", "to", "add", "layers", "when", "on", "keep", "over"];
        self.names(table, &say!("a rule", "规则"), &known);
        let line = value.line;
        let add = match table.get("add") {
            Some(value) => Some(self.add_named(value, adds)?),
            None => None,
        };
        let to = match table.get("to") {
            Some(to) => self.state_named(to, "to").map(Some),
            None if add.is_some() => {
                for name in ["over", "keep", "layers"] {
                    if let Some(value) = table.get(name) {
                        let what = say!(
                            "`{name}` does nothing without `to`",
                            "没有 `to`，`{name}` 不起作用"
                        );
                        self.note(Problem::new(value.line, what));
                    }
                }
                Ok(None)
            }
            None => {
                let hint = say!(
                    "`to` names the state to go to, `add` one of `adds`.",
                    "`to` 写要去的状态，`add` 写 `adds` 里的一个。"
                );
                let what = say!("a rule without `to` or `add`", "规则缺少 `to` 或 `add`");
                return self.refuse(line, what, hint);
            }
        };
        let from = match table.get("from") {
            None => {
                let hint = say!(
                    "It names one state, several as `{{ \"stand\", \"walk\" }}`, or \"any\".",
                    "写一个状态，或几个 `{{ \"stand\", \"walk\" }}`，或 \"any\"。"
                );
                return self.refuse(line, say!("a rule without `from`", "规则缺少 `from`"), hint);
            }
            Some(Value { kind: Kind::Text(text), .. }) if text == "any" => Ok(None),
            Some(Value { kind: Kind::Table(list), .. }) => {
                let states = list.listed.iter().take(MOST_STATES);
                states
                    .map(|value| self.state_named(value, "from"))
                    .collect::<Checked<_>>()
                    .map(Some)
            }
            Some(value) => self.state_named(value, "from").map(|state| Some(vec![state])),
        };
        let on = match table.get("on") {
            Some(value) => Some(self.text(value, "on")?.to_owned()),
            None => None,
        };
        let when = match table.get("when") {
            None => None,
            Some(value) => {
                let text = self.text(value, "when")?;
                let takes: Vec<&str> = self.takes.iter().map(|take| take.name.as_str()).collect();
                match Condition::parse(text, &takes, on.is_some(), value.line) {
                    Ok(condition) => Some(condition),
                    Err(problem) => {
                        self.note(problem);
                        return Err(());
                    }
                }
            }
        };
        if on.is_none() && when.is_none() {
            let hint = say!(
                "`on` waits for an event, `when` for a condition.",
                "`on` 等一个事件，`when` 等一个条件。"
            );
            let what = say!("a rule that never waits for anything", "规则没有写在等什么");
            return self.refuse(line, what, hint);
        }
        let keep = match table.get("keep") {
            Some(value) => self.number(value, "keep", 0.0, 10.0)?,
            None => 0.0,
        };
        let over = match table.get("over") {
            Some(value) => Some(self.amount(value, "over", 0.0, 5.0)?),
            None => None,
        };
        let (from, to) = (from?, to?);
        let stays = match to.and_then(|to| states.get(to)) {
            Some(state) if state.loose.is_some() => self.stays(table, None)?,
            Some(state) => {
                let stops = state.layer.is_none() && (state.push || from.is_none());
                self.stays(table, Some(stops))?
            }
            None => false,
        };
        Ok(Rule { from, to, add, stays, when, on, keep, over })
    }

    fn layers(&mut self, value: &Value) -> Checked<Vec<Layer>> {
        let table = self.table(value, "layers")?;
        self.few(value.line, say!("layers", "层"), table.named.len(), MOST_LAYERS)?;
        let mut out = vec![];
        for (name, value) in &table.named {
            let table = self.table(value, name)?;
            let place = say!("the layer `{name}`", "层 `{name}`", name = Words::same(short(name)));
            self.names(table, &place, &["from", "share", "over"]);
            // From the bone that is named down, until another one is.
            let mut named: HashMap<usize, Amount> = HashMap::new();
            if let Some(value) = table.get("from") {
                let text = self.text(value, "from")?;
                named.insert(self.bone(value.line, text)?, Amount::Fixed(1.0));
            }
            if let Some(value) = table.get("share") {
                for (bone, share) in &self.table(value, "share")?.named {
                    let share = self.amount(share, bone, 0.0, 1.0)?;
                    named.insert(self.bone(value.line, bone)?, share);
                }
            }
            if named.is_empty() {
                let hint = say!(
                    "`from = \"spine1\"` gives it this bone and all that hang on it.",
                    "`from = \"spine1\"` 表示这根骨头和挂在它上面的全部骨头。"
                );
                let name = short(name);
                let what = say!("the layer `{name}` has no bones", "层 `{name}` 没有骨头");
                return self.refuse(value.line, what, hint);
            }
            let mut shares = vec![];
            let mut of_bone: Vec<u32> = Vec::with_capacity(self.figure.bones.len());
            for (n, bone) in self.figure.bones.iter().enumerate() {
                if let Some(share) = named.remove(&n) {
                    shares.push(share);
                    of_bone.push(shares.len() as u32);
                } else {
                    of_bone.push(bone.parent.map_or(0, |parent| of_bone[parent]));
                }
            }
            let over = match table.get("over") {
                Some(value) => Some(self.amount(value, "over", 0.0, 5.0)?),
                None => None,
            };
            out.push(Layer { name: name.clone(), shares, of_bone, over });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openwarband_model::{Model, Node};
    use std::cell::Cell;

    thread_local! {
        /// How often a wrong name was compared with all that are there.
        pub static COMPARED: Cell<usize> = const { Cell::new(0) };
    }

    #[test]
    fn not_all_of_a_thousand_mistakes_are_told_and_none_is_looked_into_after_that() {
        let nodes = vec![Node { name: "bone".into(), ..Node::default() }];
        let figure = Figure::new(Model { nodes, ..Model::default() }, vec![]).unwrap();
        let rule = "{ from = \"nowhere\", to = \"nothing\", on = \"x\", when = \"sped > 1\" },";
        let state = "a = { bones = \"physics\" }";
        let text = format!(
            "return {{ start = \"a\", states = {{ {state} }}, go = {{ {} }} }}",
            rule.repeat(1500)
        );
        COMPARED.set(0);
        let problems = Graph::read(&text, "test.lua", &figure).unwrap_err();
        assert_eq!(problems.len(), MOST_PROBLEMS);
        let compared = COMPARED.get();
        assert!((1..=MOST_PROBLEMS).contains(&compared), "{compared} names");
    }
}
