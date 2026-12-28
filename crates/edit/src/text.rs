//! Commands as lines of text.
//!
//! A line that was written gives the same command when it is read, down to the last bit of every
//! number.

use crate::{
    Angles, Area, Command, Ground, Height, ObjectId, Problem, Result, Shape, Spot, Turn, What,
    command::{Cells, Target},
};
use std::{fmt, iter::Peekable, str::FromStr, str::SplitWhitespace};
use wse3_assets::ObjectKind;
use wse3_words::{Words, say};

/// A line of a script that is not empty.
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    /// What follows belongs together, up to the next of these.
    Step(String),
    Command(Command),
}

const KINDS: [(&str, ObjectKind); 4] = [
    ("prop", ObjectKind::Prop),
    ("item", ObjectKind::Item),
    ("plant", ObjectKind::Plant),
    ("unused", ObjectKind::Unused),
];

/// The most values that a single line can stand for.
pub(crate) const MOST_VALUES: usize = 4096;
const MOST_POINTS: usize = 1000;

/// The rest of a line, word by word.
struct Tokens<'a>(Peekable<SplitWhitespace<'a>>);

fn expected(what: Words, found: Option<&str>) -> Problem {
    let found = match found {
        Some(word) => say!("and not {word}", "而不是 {word}"),
        None => say!("and the line ends", "这一行却结束了"),
    };
    Problem::new(
        "bad_command",
        say!(
            "here should be {what}, {found}",
            "这里应该是{what}，{found}",
            what = what,
            found = found
        ),
        say!("docs/editing.md has all commands", "全部命令见 docs/zh-CN/editing.md"),
    )
}

impl<'a> Tokens<'a> {
    fn next(&mut self, what: impl Fn() -> Words) -> Result<&'a str> {
        self.0.next().ok_or_else(|| expected(what(), None))
    }

    /// Takes the next word if it is this one.
    fn is(&mut self, word: &str) -> bool {
        self.0.next_if_eq(&word).is_some()
    }

    fn word(&mut self, word: &'static str) -> Result<()> {
        let what = || say!("\"{word}\"", "“{word}”");
        let next = self.next(what)?;
        if next == word { Ok(()) } else { Err(expected(what(), Some(next))) }
    }

    fn number<T: FromStr>(&mut self) -> Result<T> {
        let what = || say!("a number", "一个数字");
        let word = self.next(what)?;
        word.parse().map_err(|_| expected(what(), Some(word)))
    }

    /// Whether a number comes next.
    fn more(&mut self) -> bool {
        self.0.peek().is_some_and(|word| word.parse::<f64>().is_ok())
    }

    fn three(&mut self) -> Result<[f32; 3]> {
        Ok([self.number()?, self.number()?, self.number()?])
    }

    /// One number for all three, or three.
    fn scale(&mut self) -> Result<[f32; 3]> {
        let first = self.number()?;
        if !self.more() {
            return Ok([first; 3]);
        }
        Ok([first, self.number()?, self.number()?])
    }

    fn id(&mut self) -> Result<ObjectId> {
        let what = || say!("the number of an object, such as #12", "物件的编号，例如 #12");
        let word = self.next(what)?;
        let number = word.strip_prefix('#').and_then(|number| number.parse().ok());
        number.map(ObjectId).ok_or_else(|| expected(what(), Some(word)))
    }

    /// An object and maybe its name, up to one of these words or the end.
    fn target(&mut self, before: &[&str]) -> Result<Target> {
        let id = self.id()?;
        let name = self.0.next_if(|word| !before.contains(word)).map(str::to_owned);
        Ok(Target { id, name })
    }

    fn what(&mut self) -> Result<What> {
        let what = || {
            say!("a name, such as spr_barrel or entry:5", "一个名称，例如 spr_barrel 或 entry:5")
        };
        let word = self.next(what)?;
        let Some((kind, name)) = word.split_once(':') else {
            return Ok(What::Named(None, word.to_owned()));
        };
        let wrong = || expected(what(), Some(word));
        match kind {
            "entry" => name.parse().map(What::Entry).map_err(|_| wrong()),
            "passage" => name.parse().map(What::Passage).map_err(|_| wrong()),
            _ => {
                let known = KINDS.iter().find(|(known, _)| *known == kind).ok_or_else(wrong)?;
                Ok(What::Named(Some(known.1), name.to_owned()))
            }
        }
    }

    fn spot(&mut self) -> Result<Spot> {
        let (x, y) = (self.number()?, self.number()?);
        let Some(word) = self.0.next_if(|word| word.starts_with("ground")) else {
            return Ok(Spot { x, y, z: Height::At(self.number()?) });
        };
        let above = &word["ground".len()..];
        let number = above.parse().ok().filter(|_| above.starts_with(['+', '-']));
        let z = if above.is_empty() { Some(0.0) } else { number };
        let what = || say!("ground, or ground+0.5", "ground，或者 ground+0.5");
        let z = z.map(Height::Ground).ok_or_else(|| expected(what(), Some(word)))?;
        Ok(Spot { x, y, z })
    }

    fn angles(&mut self) -> Result<Angles> {
        let yaw = self.number()?;
        if !self.more() {
            return Ok(Angles { yaw, ..Angles::default() });
        }
        Ok(Angles { yaw, pitch: self.number()?, roll: self.number()? })
    }

    fn turn(&mut self) -> Result<Turn> {
        if self.is("axes") {
            return Ok(Turn::Axes([self.three()?, self.three()?, self.three()?]));
        }
        self.angles().map(Turn::To)
    }

    fn area(&mut self) -> Result<Area> {
        let shape = if self.is("along") {
            let mut points = vec![];
            while self.more() {
                points.push([self.number()?, self.number()?]);
            }
            if !(2..=MOST_POINTS).contains(&points.len()) {
                let what = say!("2 to {MOST_POINTS} points", "2 到 {MOST_POINTS} 个点");
                return Err(expected(what, self.0.next()));
            }
            Shape::Path(points)
        } else {
            self.word("at")?;
            Shape::Spot([self.number()?, self.number()?])
        };
        self.word("radius")?;
        let radius = self.number()?;
        let soft = if self.is("soft") { self.number()? } else { 0.0 };
        Ok(Area { shape, radius, soft })
    }

    fn color(&mut self) -> Result<u32> {
        let what = || say!("a colour such as ffe0c080", "一个颜色，例如 ffe0c080");
        let word = self.next(what)?;
        let value = u32::from_str_radix(word, 16).ok().filter(|_| word.len() == 8);
        value.ok_or_else(|| expected(what(), Some(word)))
    }

    /// Values up to the end, where `7*3` stands for `7 7 7`.
    fn values<T: Copy>(&mut self, read: impl Fn(&str) -> Option<T>) -> Result<Vec<T>> {
        let mut values = vec![];
        for word in self.0.by_ref() {
            let (value, count) = word.split_once('*').unwrap_or((word, "1"));
            let count: Option<usize> = count.parse().ok().filter(|count| *count <= MOST_VALUES);
            let (Some(value), Some(count)) = (read(value), count) else {
                let what = say!(
                    "a value, or a value and how often, such as 255*8",
                    "一个值，或者值和次数，例如 255*8"
                );
                return Err(expected(what, Some(word)));
            };
            values.resize(values.len() + count, value);
            if values.len() > MOST_VALUES {
                let what = say!("at most {MOST_VALUES} values", "最多 {MOST_VALUES} 个值");
                return Err(expected(what, Some(word)));
            }
        }
        Ok(values)
    }

    fn place(&mut self) -> Result<Command> {
        let what = self.what()?;
        self.word("at")?;
        let at = self.spot()?;
        let (mut turn, mut scale, mut vars) = (Turn::default(), [1.0; 3], [0; 2]);
        let (mut id, mut before) = (None, None);
        while let Some(word) = self.0.next() {
            match word {
                "turned" => turn = self.turn()?,
                "scaled" => scale = self.scale()?,
                "var1" => vars[0] = self.number()?,
                "var2" => vars[1] = self.number()?,
                "as" => id = Some(self.id()?),
                "before" => before = Some(self.id()?),
                _ => {
                    let what = say!(
                        "turned, scaled, var1, var2, as or before",
                        "turned、scaled、var1、var2、as 或 before"
                    );
                    return Err(expected(what, Some(word)));
                }
            }
        }
        Ok(Command::Place { what, at, turn, scale, vars, id, before })
    }

    fn set(&mut self) -> Result<Command> {
        let object = self.target(&["var1", "var2"])?;
        let mut vars = [None; 2];
        for (var, name) in vars.iter_mut().zip(["var1", "var2"]) {
            if self.is(name) {
                *var = Some(self.number()?);
            }
        }
        if vars == [None; 2] {
            return Err(expected(say!("var1 or var2", "var1 或 var2"), self.0.next()));
        }
        Ok(Command::Set { object, vars })
    }

    fn cells(&mut self) -> Result<Command> {
        let name = self.next(|| say!("a layer of the ground", "地面的一层"))?;
        let (column, row) = (self.number()?, self.number()?);
        let (layer, values) = match name {
            "heights" => (Ground::Heights, Cells::Heights(self.values(|w| w.parse().ok())?)),
            "colors" => {
                let read = |word: &str| u32::from_str_radix(word, 16).ok();
                (Ground::Colors, Cells::Colors(self.values(read)?))
            }
            _ => {
                let kind = Ground::Kind(name.to_owned());
                (kind, Cells::Shares(self.values(|w| w.parse().ok())?))
            }
        };
        Ok(Command::Cells { layer, column, row, values })
    }

    fn command(&mut self) -> Result<Command> {
        let what = || {
            say!("a command, such as place, move or delete", "一条命令，例如 place、move、delete")
        };
        let word = self.next(what)?;
        Ok(match word {
            "place" => self.place()?,
            "move" => {
                let object = self.target(&["to", "by"])?;
                if self.is("by") {
                    Command::MoveBy { object, by: self.three()? }
                } else {
                    self.word("to")?;
                    Command::Move { object, to: self.spot()? }
                }
            }
            "turn" => {
                let object = self.target(&["to", "by"])?;
                if self.is("by") {
                    Command::TurnBy { object, by: self.angles()? }
                } else {
                    self.word("to")?;
                    Command::Turn { object, to: self.turn()? }
                }
            }
            "scale" => {
                let object = self.target(&["to", "by"])?;
                if self.is("by") {
                    Command::ScaleBy { object, by: self.scale()? }
                } else {
                    self.word("to")?;
                    Command::Scale { object, to: self.scale()? }
                }
            }
            "replace" => {
                let object = self.target(&["with"])?;
                self.word("with")?;
                Command::Replace { object, with: self.what()? }
            }
            "set" => self.set()?,
            "delete" => Command::Delete { object: self.target(&[])? },
            "paint" => {
                let kind = self.next(|| say!("a kind of ground", "一种地面"))?.to_owned();
                let area = self.area()?;
                let share = if self.is("share") { self.number()? } else { 255 };
                Command::Paint { kind, area, share }
            }
            "raise" => {
                let area = self.area()?;
                self.word("by")?;
                Command::Raise { area, by: self.number()? }
            }
            "color" => {
                let area = self.area()?;
                self.word("to")?;
                Command::Color { area, to: self.color()? }
            }
            "cells" => self.cells()?,
            "upgrade" => Command::Upgrade,
            _ => return Err(expected(what(), Some(word))),
        })
    }
}

/// Reads one line. Nothing for one that is empty or only has a remark, which begins with `//`.
pub fn parse_line(line: &str) -> Result<Option<Line>> {
    let line = line.split("//").next().unwrap_or_default().trim();
    if line.is_empty() {
        return Ok(None);
    }
    if let Some(title) = line.strip_prefix("step ") {
        return Ok(Some(Line::Step(title.trim().to_owned())));
    }
    let mut tokens = Tokens(line.split_whitespace().peekable());
    let command = tokens.command()?;
    match tokens.0.next() {
        None => Ok(Some(Line::Command(command))),
        Some(word) => Err(expected(say!("the end of the line", "这一行的结尾"), Some(word))),
    }
}

/// Reads a script. Each line comes with its number, from 1.
pub fn parse(text: &str) -> Result<Vec<(usize, Line)>> {
    let text = text.trim_start_matches('\u{feff}');
    let lines = text.lines().enumerate().map(|(i, line)| {
        let line = parse_line(line).map_err(|problem| problem.at(i + 1))?;
        Ok(line.map(|line| (i + 1, line)))
    });
    lines.filter_map(Result::transpose).collect()
}

/// A script of these lines.
pub fn write<'a>(lines: impl IntoIterator<Item = &'a Line>) -> String {
    lines.into_iter().map(|line| format!("{line}\n")).collect()
}

impl fmt::Display for Line {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Step(title) => {
                // A title is one line, without a remark.
                let words: Vec<&str> = title.split_whitespace().collect();
                write!(f, "step {}", words.join(" ").replace("//", "/"))
            }
            Self::Command(command) => command.fmt(f),
        }
    }
}

impl fmt::Display for What {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Entry(number) => write!(f, "entry:{number}"),
            Self::Passage(number) => write!(f, "passage:{number}"),
            Self::Named(None, name) => f.write_str(name),
            Self::Named(Some(kind), name) => {
                let known = KINDS.iter().find(|(_, known)| known == kind);
                write!(f, "{}:{name}", known.map_or("unused", |(name, _)| name))
            }
        }
    }
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.id.fmt(f)?;
        self.name.as_ref().map_or(Ok(()), |name| write!(f, " {name}"))
    }
}

impl fmt::Display for Spot {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let Self { x, y, z } = self;
        match z {
            Height::At(z) => write!(f, "{x} {y} {z}"),
            Height::Ground(0.0) => write!(f, "{x} {y} ground"),
            Height::Ground(above) => write!(f, "{x} {y} ground{above:+}"),
        }
    }
}

impl fmt::Display for Angles {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let Self { yaw, pitch, roll } = self;
        if *pitch == 0.0 && *roll == 0.0 {
            return write!(f, "{yaw}");
        }
        write!(f, "{yaw} {pitch} {roll}")
    }
}

impl fmt::Display for Turn {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::To(angles) => angles.fmt(f),
            Self::Axes(axes) => {
                f.write_str("axes")?;
                axes.as_flattened().iter().try_for_each(|v| write!(f, " {v}"))
            }
        }
    }
}

impl fmt::Display for Area {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match &self.shape {
            Shape::Spot([x, y]) => write!(f, "at {x} {y}")?,
            Shape::Path(points) => {
                f.write_str("along")?;
                points.iter().flatten().try_for_each(|v| write!(f, " {v}"))?;
            }
        }
        write!(f, " radius {}", self.radius)?;
        if self.soft != 0.0 { write!(f, " soft {}", self.soft) } else { Ok(()) }
    }
}

struct Scale<'a>(&'a [f32; 3]);

impl fmt::Display for Scale<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let [x, y, z] = self.0;
        if x.to_bits() == y.to_bits() && y.to_bits() == z.to_bits() {
            return write!(f, "{x}");
        }
        write!(f, "{x} {y} {z}")
    }
}

/// Values with the same ones put together.
fn runs<T>(
    f: &mut fmt::Formatter,
    values: &[T],
    same: impl Fn(&T, &T) -> bool,
    text: impl Fn(&T) -> String,
) -> fmt::Result {
    values.chunk_by(same).try_for_each(|run| match run.len() {
        1 => write!(f, " {}", text(&run[0])),
        count => write!(f, " {}*{count}", text(&run[0])),
    })
}

fn vars(f: &mut fmt::Formatter, vars: [Option<u32>; 2]) -> fmt::Result {
    let named = ["var1", "var2"].into_iter().zip(vars);
    named
        .filter_map(|(name, var)| Some((name, var?)))
        .try_for_each(|(name, var)| write!(f, " {name} {var}"))
}

impl fmt::Display for Command {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Place { what, at, turn, scale, vars: numbers, id, before } => {
                write!(f, "place {what} at {at}")?;
                if *turn != Turn::default() {
                    write!(f, " turned {turn}")?;
                }
                if *scale != [1.0; 3] {
                    write!(f, " scaled {}", Scale(scale))?;
                }
                vars(f, numbers.map(|var| Some(var).filter(|var| *var != 0)))?;
                if let Some(id) = id {
                    write!(f, " as {id}")?;
                }
                before.map_or(Ok(()), |id| write!(f, " before {id}"))
            }
            Self::Move { object, to } => write!(f, "move {object} to {to}"),
            Self::MoveBy { object, by: [x, y, z] } => write!(f, "move {object} by {x} {y} {z}"),
            Self::Turn { object, to } => write!(f, "turn {object} to {to}"),
            Self::TurnBy { object, by } => write!(f, "turn {object} by {by}"),
            Self::Scale { object, to } => write!(f, "scale {object} to {}", Scale(to)),
            Self::ScaleBy { object, by } => write!(f, "scale {object} by {}", Scale(by)),
            Self::Replace { object, with } => write!(f, "replace {object} with {with}"),
            Self::Set { object, vars: numbers } => {
                write!(f, "set {object}")?;
                vars(f, *numbers)
            }
            Self::Delete { object } => write!(f, "delete {object}"),
            Self::Paint { kind, area, share } => {
                write!(f, "paint {kind} {area}")?;
                if *share != 255 { write!(f, " share {share}") } else { Ok(()) }
            }
            Self::Raise { area, by } => write!(f, "raise {area} by {by}"),
            Self::Color { area, to } => write!(f, "color {area} to {to:08x}"),
            Self::Cells { layer, column, row, values } => {
                let name = match layer {
                    Ground::Heights => "heights",
                    Ground::Colors => "colors",
                    Ground::Kind(name) => name,
                };
                write!(f, "cells {name} {column} {row}")?;
                match values {
                    Cells::Shares(v) => runs(f, v, |a, b| a == b, u8::to_string),
                    Cells::Heights(v) => {
                        runs(f, v, |a, b| a.to_bits() == b.to_bits(), f32::to_string)
                    }
                    Cells::Colors(v) => runs(f, v, |a, b| a == b, |v| format!("{v:08x}")),
                }
            }
            Self::Upgrade => f.write_str("upgrade"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_comes_back_from_its_text() {
        let script = "\
step a ring of tents
place spr_tent at 164.5 -244.8 ground turned 35 scaled 1.2
place entry:5 at 1 2 3.25 turned 10 -5 0.5 as #900 before #12
place prop:spr_old at 0 0 ground-0.25 turned axes 1 0 0 0 1 0 0 0 1 scaled 1 -1 1 var1 2 var2 3
place passage:3 at 0 0 0
move #12 spr_barrel to 10 20 ground+0.5
move #12 by 0 0 -0.1
turn #12 to 90
turn #12 entry:5 by 0 0 180
scale #12 to 0.33333334
scale #12 by 1 2 1
replace #12 spr_barrel with spr_tent
set #12 var2 7
delete #12 spr_barrel
paint path along 1 2 3 4 5 6 radius 2.5 soft 0.25 share 128
paint turf at 1 2 radius 3
raise at 10 20 radius 8 soft 1 by -1.5
color at 10 20 radius 8 to ffe0c080
cells path 3 4 0 255*12 7
cells heights 0 0 0.1*3 -0 0.0000001
cells colors 0 0 00000000 ff112233*2
upgrade
";
        let lines = parse(script).unwrap();
        assert_eq!(lines.len(), script.lines().count());
        assert_eq!(write(lines.iter().map(|(_, line)| line)), script);
    }

    #[test]
    fn remarks_and_empty_lines_say_nothing() {
        let lines = parse("\u{feff}// a remark\n\n  delete #3  // the broken one\n").unwrap();
        assert_eq!(lines, [(3, Line::Command(Command::Delete { object: ObjectId(3).into() }))]);
    }

    #[test]
    fn a_mistake_is_told_with_its_line_and_what_should_be_there() {
        let told = parse("delete #1\nmove #2 spr_barrel 1 2 3").unwrap_err().words();
        assert!(told.en.starts_with("line 2: here should be \"to\", and not 1"), "{told:?}");
        assert!(told.zh.starts_with("第 2 行：这里应该是“to”，而不是 1"), "{told:?}");
        for text in [
            "plaice spr_barrel at 0 0 0",
            "place spr_barrel at 0 0",
            "place spr_barrel at 0 0 0 turned",
            "place castle:5 at 0 0 0",
            "place spr_barrel at 0 0 groundx",
            "place spr_barrel at 0 0 ground5",
            "move 12 to 0 0 0",
            "set #1 spr_barrel",
            "delete #1 spr_barrel now",
            "paint path along 1 2 radius 3",
            "color at 0 0 radius 1 to red",
            "cells path 0 0 256",
            "cells path 0 0 1*99999999999",
        ] {
            assert_eq!(parse_line(text).unwrap_err().code, "bad_command", "{text}");
        }
    }
}
