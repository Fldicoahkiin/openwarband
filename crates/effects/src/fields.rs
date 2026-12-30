//! Reads the entries of a table. Every name that somebody asks for is known afterwards, so what is
//! left over is a mistake, and the message can say which names there are.

use crate::amount::{Amount, Between, Curve, MOST_POINTS};
use openwarband_table::{Kind, Problem, Table, Value, meant, short};
use std::{
    cell::{Cell, RefCell},
    ops::RangeInclusive,
};

pub type Answer<T> = Result<T, Problem>;

/// Names of the values that an effect takes.
pub type Takes<'a> = &'a [&'a str];

pub struct Fields<'a> {
    table: &'a Table,
    /// What the table is, for messages.
    what: String,
    line: u32,
    asked: RefCell<Vec<&'static str>>,
    /// Names that some line of this kind has.
    known: Cell<&'static [&'static str]>,
    takes: Takes<'a>,
}

/// Limits of what can be any number.
pub const ANY: RangeInclusive<f32> = -1e6..=1e6;

/// A number that has to be in this range. Whoever tunes the file gets to know about the range.
pub fn number(value: &Value, what: &str, range: &RangeInclusive<f32>) -> Answer<f32> {
    let number = within(value, what, range)?;
    if *range != ANY {
        // As people write them: 0.95, and not the nearest number that 32 bits have.
        let wide = |v: &f32| v.to_string().parse().unwrap_or(f64::from(*v));
        value.limits.set(Some([wide(range.start()), wide(range.end())]));
    }
    Ok(number)
}

fn within(value: &Value, what: &str, range: &RangeInclusive<f32>) -> Answer<f32> {
    let Kind::Number(number) = value.kind else {
        let what = format!("{what} has to be a number, and is {}", value.what());
        return Err(Problem::new(value.line, what));
    };
    let number = number as f32;
    if !range.contains(&number) {
        let (least, most) = (range.start(), range.end());
        let what = format!("{what} is {number}, and has to be from {least} to {most}");
        return Err(Problem::new(value.line, what));
    }
    Ok(number)
}

/// A colour, and what takes its place over the life of a particle.
type Colors = (Amount<[f32; 3]>, Option<Curve<[f32; 3]>>);

/// Reads one point of a curve, or a value that is no curve.
type One<'f, T> = &'f dyn Fn(&Value, &str) -> Answer<T>;

impl<'a> Fields<'a> {
    pub fn new(value: &'a Value, what: impl Into<String>, takes: Takes<'a>) -> Answer<Self> {
        let what = what.into();
        match &value.kind {
            Kind::Table(table) => Ok(Self::of(table, what, value.line, takes)),
            _ => Err(Problem::new(
                value.line,
                format!("{what} has to be a table, and is {}", value.what()),
            )),
        }
    }

    pub fn of(table: &'a Table, what: String, line: u32, takes: Takes<'a>) -> Self {
        Self { table, what, line, asked: RefCell::default(), known: Cell::default(), takes }
    }

    pub fn line(&self) -> u32 {
        self.line
    }

    pub fn has(&self, name: &str) -> bool {
        self.table.get(name).is_some()
    }

    /// Entries without a name.
    pub fn listed(&self) -> &'a [Value] {
        &self.table.listed
    }

    pub fn named(&self) -> &'a [(String, Value)] {
        &self.table.named
    }

    pub fn get(&self, name: &'static str) -> Option<&'a Value> {
        self.asked.borrow_mut().push(name);
        self.table.get(name).filter(|value| value.kind != Kind::Nothing)
    }

    pub fn need(&self, name: &str) -> Problem {
        Problem::new(self.line, format!("{} needs `{name}`", self.what))
    }

    /// Every name is one of these. Said first, since a wrong name also leaves the right one missing.
    pub fn check(&self, names: &'static [&'static str]) -> Answer<()> {
        self.known.set(names);
        match self.table.named.iter().find(|(name, _)| !names.contains(&&**name)) {
            Some((name, value)) => {
                let what = format!("{} has no `{}`", self.what, short(name));
                Err(Problem::new(value.line, what).hint(meant(name, names.iter().copied())))
            }
            None => Ok(()),
        }
    }

    /// Everything has been asked for. What nobody wanted is a mistake.
    pub fn finish(self) -> Answer<()> {
        let asked = self.asked.into_inner();
        if let Some((name, value)) = self.table.named.iter().find(|(n, _)| !asked.contains(&&**n)) {
            let what = if self.known.get().contains(&&**name) {
                format!("`{name}` means nothing next to the rest of {}", self.what)
            } else {
                format!("{} has no `{}`", self.what, short(name))
            };
            return Err(Problem::new(value.line, what).hint(meant(name, asked)));
        }
        match self.table.listed.first() {
            Some(value) => {
                let what = format!("{} stands without a name in {}", value.what(), self.what);
                Err(Problem::new(value.line, what).hint("Write `name = value`."))
            }
            None => Ok(()),
        }
    }

    pub fn number(
        &self,
        name: &'static str,
        range: RangeInclusive<f32>,
        other: f32,
    ) -> Answer<f32> {
        self.get(name).map_or(Ok(other), |value| number(value, name, &range))
    }

    pub fn flag(&self, name: &'static str) -> Answer<bool> {
        self.flag_or(name, false)
    }

    pub fn flag_or(&self, name: &'static str, other: bool) -> Answer<bool> {
        match self.get(name) {
            None => Ok(other),
            Some(Value { kind: Kind::Truth(truth), .. }) => Ok(*truth),
            Some(value) => {
                let what = format!("{name} has to be true or false, and is {}", value.what());
                Err(Problem::new(value.line, what))
            }
        }
    }

    pub fn text(&self, name: &'static str) -> Answer<Option<&'a str>> {
        match self.get(name) {
            None => Ok(None),
            Some(Value { kind: Kind::Text(text), .. }) => Ok(Some(text)),
            Some(value) => {
                let what = format!("{name} has to be a text, and is {}", value.what());
                Err(Problem::new(value.line, what))
            }
        }
    }

    /// One of some words.
    pub fn choice<T: Copy>(
        &self,
        name: &'static str,
        choices: &[(&'static str, T)],
        other: T,
    ) -> Answer<T> {
        let Some(text) = self.text(name)? else { return Ok(other) };
        let found = choices.iter().find(|(word, _)| *word == text);
        found.map(|(_, choice)| *choice).ok_or_else(|| {
            let line = self.table.get(name).map_or(self.line, |value| value.line);
            Problem::new(line, format!("{name} cannot be \"{}\"", short(text)))
                .hint(meant(text, choices.iter().map(|(word, _)| *word)))
        })
    }

    /// A table with `by` is a curve. `age` is how far a particle is on its way, from 0 to 1.
    fn curve<T: Between>(
        &self,
        value: &'a Value,
        name: &str,
        one: One<T>,
    ) -> Answer<Option<(&'a str, u32, Curve<T>)>> {
        let Kind::Table(table) = &value.kind else { return Ok(None) };
        let Some(by) = table.get("by") else { return Ok(None) };
        let Kind::Text(follows) = &by.kind else {
            let what = format!("`by` names what {name} follows, and is {}", by.what());
            return Err(Problem::new(by.line, what));
        };
        if let Some((other, value)) = table.named.iter().find(|(name, _)| name != "by") {
            let what = format!("a curve has no `{}`", short(other));
            return Err(
                Problem::new(value.line, what).hint("It has `by` and points, such as { 8, 0.74 }.")
            );
        }
        let count = table.listed.len();
        if !(1..=MOST_POINTS).contains(&count) {
            let what = format!(
                "the curve of {name} has {count} points, and has to have 1 to {MOST_POINTS}"
            );
            return Err(Problem::new(value.line, what));
        }
        let mut points: Vec<(f32, T)> = Vec::with_capacity(count);
        for point in &table.listed {
            let pair = match &point.kind {
                Kind::Table(pair) if pair.named.is_empty() => &pair.listed[..],
                _ => &[],
            };
            let [x, y] = pair else {
                let what = format!("a point of the curve of {name} is {}", point.what());
                return Err(Problem::new(point.line, what).hint(format!(
                    "Write two values, `{follows}` first and then {name}, such as {{ 8, 0.74 }}."
                )));
            };
            let x = within(x, follows, &ANY)?;
            if points.last().is_some_and(|(before, _)| *before >= x) {
                let what =
                    format!("the points of the curve of {name} have to go up, and {x} does not");
                return Err(Problem::new(point.line, what));
            }
            points.push((x, one(y, name)?));
        }
        Ok(Some((follows, by.line, Curve(points))))
    }

    /// A value, or a curve along one that the effect takes.
    fn amount_of<T: Between>(
        &self,
        name: &'static str,
        one: One<T>,
        other: Option<T>,
    ) -> Answer<Amount<T>> {
        let Some(value) = self.get(name) else {
            return other.map(Amount::Fixed).ok_or_else(|| self.need(name));
        };
        let Some((follows, line, curve)) = self.curve(value, name, one)? else {
            return one(value, name).map(Amount::Fixed);
        };
        match self.takes.iter().position(|take| *take == follows) {
            Some(take) => Ok(Amount::Along { take, curve }),
            None => Err(Problem::new(
                line,
                format!("{name} follows `{}`, which the effect does not take", short(follows)),
            )
            .hint(meant(follows, self.takes.iter().copied()))),
        }
    }

    /// A number, or a curve. It has to be there if there is no other.
    pub fn amount(
        &self,
        name: &'static str,
        range: RangeInclusive<f32>,
        other: Option<f32>,
    ) -> Answer<Amount> {
        self.amount_of(name, &|value, name| number(value, name, &range), other)
    }

    /// A number, or two, between which each particle gets its own.
    pub fn span(
        &self,
        name: &'static str,
        range: RangeInclusive<f32>,
        other: Option<[f32; 2]>,
    ) -> Answer<Amount<[f32; 2]>> {
        self.amount_of(name, &|value, name| span(value, name, &range), other)
    }

    /// Red, green and blue as in a paint program, or a curve.
    pub fn color(&self, name: &'static str, other: [f32; 3]) -> Answer<Amount<[f32; 3]>> {
        self.amount_of(name, &color, Some(other))
    }

    /// The same, or a curve by `age`, which is the second answer.
    pub fn colors(&self, name: &'static str, other: [f32; 3]) -> Answer<Colors> {
        if let Some(value) = self.get(name)
            && let Some(("age", _, curve)) = self.curve(value, name, &color)?
        {
            return Ok((Amount::Fixed(other), Some(curve)));
        }
        Ok((self.color(name, other)?, None))
    }

    /// How something changes over the life of a particle: a curve by `age`. A single number is where
    /// it ends, from 1 on.
    pub fn over_life(
        &self,
        name: &'static str,
        range: RangeInclusive<f32>,
        other: &[(f32, f32)],
    ) -> Answer<Curve<f32>> {
        let Some(value) = self.get(name) else { return Ok(Curve(other.to_vec())) };
        match self.curve(value, name, &|value, name| number(value, name, &range))? {
            Some(("age", _, curve)) => Ok(curve),
            Some((follows, line, _)) => {
                let what = format!("{name} follows `{}`", short(follows));
                Err(Problem::new(line, what).hint(
                    "It can only follow `age`, from 0 at the start of a particle to 1 at its end.",
                ))
            }
            None => Ok(Curve(vec![(0.0, 1.0), (1.0, number(value, name, &range)?)])),
        }
    }
}

pub fn span(value: &Value, name: &str, range: &RangeInclusive<f32>) -> Answer<[f32; 2]> {
    let Kind::Table(table) = &value.kind else {
        return number(value, name, range).map(|number| [number; 2]);
    };
    let ([low, high], true) = (&table.listed[..], table.named.is_empty()) else {
        let what = format!("{name} has to be a number or two of them");
        return Err(Problem::new(value.line, what)
            .hint("Such as { 0.94, 1.06 }, with the smaller one first."));
    };
    let (low, high) = (number(low, name, range)?, number(high, name, range)?);
    if low > high {
        let what = format!("{name} goes from {low} to {high}");
        return Err(Problem::new(value.line, what).hint("Put the smaller one first."));
    }
    Ok([low, high])
}

fn color(value: &Value, name: &str) -> Answer<[f32; 3]> {
    let parts = match &value.kind {
        Kind::Table(table) if table.named.is_empty() => &table.listed[..],
        _ => &[],
    };
    let [r, g, b] = parts else {
        let what = format!("{name} has to be three numbers, and is {}", value.what());
        return Err(Problem::new(value.line, what)
            .hint("Red, green and blue from 0 to 1, such as { 0.62, 0.55, 0.46 }."));
    };
    let part = |value| number(value, name, &(0.0..=1.0));
    Ok([part(r)?, part(g)?, part(b)?])
}
