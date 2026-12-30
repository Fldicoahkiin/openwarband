//! Reads a table by its layout, and writes it.

use crate::{
    layout::{Count, Kind, Part, Test},
    shape::Shape,
    value::{Block, Real, Row, Text, Value},
};
use openwarband_table::Problem;
use openwarband_words::{Words, say};
use std::{borrow::Cow, collections::BTreeSet, io::Write, ops::Range};

pub type Result<T, E = Problem> = std::result::Result<T, E>;

fn is_space(byte: &u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r' | b'\n' | 0x0b | 0x0c)
}

fn trimmed(text: &[u8]) -> &[u8] {
    let start = text.iter().position(|b| !is_space(b)).unwrap_or(text.len());
    let end = text.iter().rposition(|b| !is_space(b)).map_or(start, |last| last + 1);
    &text[start..end]
}

/// The words of a text, and where they are.
fn words(text: &[u8]) -> impl Iterator<Item = Range<usize>> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let start = at + text[at..].iter().position(|b| !is_space(b))?;
        at = text[start..].iter().position(is_space).map_or(text.len(), |end| start + end);
        Some(start..at)
    })
}

/// A field of the whole table or a row of one of its lists: the smallest part that is written anew
/// when something in it has changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum What {
    /// A word that is the same in every file.
    Fixed,
    Field(&'static str),
    HowMany(&'static str),
    Row(&'static str, usize),
}

#[derive(Clone, Debug, PartialEq)]
struct Piece {
    what: What,
    /// From its first word to the end of its last one.
    place: Range<usize>,
}

/// Rows that a list may have at most. The largest one that is known, a map, has 60,000.
const MOST_ROWS: i64 = 10_000_000;

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
    /// Where the last word ended.
    end: usize,
    /// How many rows the lists have whose number was read, further out ones first.
    counts: Vec<(&'static str, usize)>,
}

impl<'a> Reader<'a> {
    fn problem(&self, at: usize, what: Words) -> Problem {
        let line =
            1 + self.bytes[..at.min(self.bytes.len())].iter().filter(|b| **b == b'\n').count();
        Problem::new(line as u32, what)
    }

    fn skip(&mut self) {
        let next = self.bytes[self.at..].iter().position(|b| !is_space(b));
        self.at = next.map_or(self.bytes.len(), |next| self.at + next);
    }

    fn word(&mut self, field: &str) -> Result<&'a [u8]> {
        self.skip();
        let rest = &self.bytes[self.at..];
        if rest.is_empty() {
            return Err(self.problem(
                self.at,
                say!(
                    "the file ends where `{field}` should be",
                    "文件在应该写 `{field}` 的地方结束了"
                ),
            ));
        }
        let word = &rest[..rest.iter().position(is_space).unwrap_or(rest.len())];
        self.at += word.len();
        self.end = self.at;
        Ok(word)
    }

    /// The rest of the line behind the one space that ends the word before.
    fn line(&mut self) -> &'a [u8] {
        if matches!(self.bytes.get(self.at), Some(b' ' | b'\t')) {
            self.at += 1;
        }
        let rest = &self.bytes[self.at..];
        let line = &rest[..rest.iter().position(|b| *b == b'\n').unwrap_or(rest.len())];
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        self.at += line.len();
        self.end = self.at;
        line
    }

    fn whole(&mut self, field: &str) -> Result<Value> {
        let word = self.word(field)?;
        let text = String::from_utf8_lossy(word);
        if let Ok(value) =
            text.parse().map(Value::Whole).or_else(|_| text.parse().map(Value::Large))
        {
            return Ok(value);
        }
        if text.trim_start_matches('-').bytes().all(|b| b.is_ascii_digit()) && text.len() > 1 {
            return Ok(Value::Text(Text(word.into())));
        }
        let place = self.at - word.len();
        let what =
            say!("`{field}` is {text}, and no whole number", "`{field}` 是 {text}，不是整数");
        Err(self.problem(place, what))
    }

    fn real(&mut self, field: &str) -> Result<Real> {
        let word = self.word(field)?;
        let text = String::from_utf8_lossy(word);
        let (number, power) = match text.split_once(['e', 'E']) {
            Some((number, power)) => (number, power.trim_start_matches(['+', '-']).len() as u8),
            None => (&*text, 0),
        };
        let digits = number.split_once('.').map_or(0, |(_, digits)| digits.len());
        match (text.parse(), u8::try_from(digits)) {
            (Ok(value), Ok(digits)) => Ok(Real { value, digits, power }),
            _ => {
                let place = self.at - word.len();
                let what =
                    say!("`{field}` is {text}, and no number", "`{field}` 是 {text}，不是数字");
                Err(self.problem(place, what))
            }
        }
    }

    /// A number of things that follow.
    fn count(&mut self, field: &str) -> Result<usize> {
        let place = self.at;
        match self.whole(field)? {
            Value::Whole(count @ 0..=MOST_ROWS) => Ok(count as usize),
            _ => Err(self.problem(
                place,
                say!("there cannot be so many `{field}`", "`{field}` 不可能有这么多"),
            )),
        }
    }

    fn block(&mut self, field: &str) -> Result<Block> {
        let mut block = Block::default();
        for _ in 0..self.count(field)? {
            let place = self.at;
            let code = match self.whole(field)? {
                Value::Whole(code) => u32::try_from(code).ok(),
                _ => None,
            };
            let code = code.ok_or_else(|| {
                let what = say!(
                    "`{field}` has an operation with no such code",
                    "`{field}` 里的操作号不对"
                );
                self.problem(place, what)
            })?;
            let count = self.count(field)?;
            let mut values = Vec::with_capacity(count.min(32));
            for _ in 0..count {
                values.push(match self.whole(field)? {
                    Value::Large(value) => value as i64,
                    Value::Whole(value) => value,
                    _ => {
                        let what = say!("a value of an operation is too large", "操作的参数太大");
                        return Err(self.problem(self.end, what));
                    }
                });
            }
            block.push(code, values);
        }
        Ok(block)
    }

    fn how_many(&self, name: &str) -> usize {
        let known = self.counts.iter().rev().find(|(known, _)| *known == name);
        known.unwrap_or_else(|| panic!("the layout does not say how many {name} there are")).1
    }

    /// Reads these parts into a row. The outermost ones also say where each piece is.
    fn parts(
        &mut self,
        parts: &'static [Part],
        row: &mut Row,
        mut pieces: Option<&mut Vec<Piece>>,
    ) -> Result<()> {
        for part in parts {
            self.skip_to(part);
            let start = self.at;
            let what = match part {
                Part::Space(_) => continue,
                Part::Fixed(text) => {
                    let word = self.word(text)?;
                    if word != text.as_bytes() {
                        let found = String::from_utf8_lossy(word);
                        let what = say!(
                            "here is {found} instead of {text}",
                            "这里是 {found}，应该是 {text}"
                        );
                        return Err(self.problem(start, what));
                    }
                    What::Fixed
                }
                Part::Field(name, kind) => {
                    row.0.push((name, self.field(name, *kind)?));
                    What::Field(name)
                }
                Part::HowMany(name) => {
                    let count = self.count(name)?;
                    self.counts.push((name, count));
                    What::HowMany(name)
                }
                Part::List { name, count, row: inner } => {
                    let count = match count {
                        Count::Told => self.how_many(name),
                        Count::Always(count) => *count,
                        Count::LikeOther(other) => {
                            let first = self.counts.iter().find(|(known, _)| known == other);
                            first.expect("the layout names a list further out").1
                        }
                        Count::ToTheEnd => usize::MAX,
                    };
                    // Rows that are lines may be empty.
                    let lines = matches!(inner.first(), Some(Part::Field(_, Kind::Rest)));
                    let mut rows = Vec::with_capacity(count.min(4096));
                    while rows.len() < count {
                        if !lines {
                            self.skip();
                        }
                        if count == usize::MAX && self.at >= self.bytes.len() {
                            break;
                        }
                        let (start, outside) = (self.at, self.counts.len());
                        let mut row = Row::default();
                        self.parts(inner, &mut row, None).map_err(|problem| {
                            let (number, name) =
                                (rows.len(), row.0.first().map(|(_, value)| value));
                            let name = match name {
                                Some(Value::Text(name)) => format!(" ({})", name.show()),
                                _ => String::new(),
                            };
                            within(problem, part_name(part), number, &name)
                        })?;
                        self.counts.truncate(outside);
                        if lines {
                            self.at +=
                                self.bytes[self.at..].iter().take_while(|b| **b == b'\r').count();
                            self.at += usize::from(self.bytes.get(self.at) == Some(&b'\n'));
                        }
                        if let Some(pieces) = &mut pieces {
                            let what = What::Row(name, rows.len());
                            pieces.push(Piece { what, place: start..self.end });
                        }
                        rows.push(row);
                    }
                    row.0.push((name, Value::Rows(rows)));
                    continue;
                }
                Part::If { field, count, test, then } => {
                    if holds(row, field, *count, *test, |name| Some(self.how_many(name))) {
                        self.parts(then, row, pieces.as_deref_mut())?;
                    }
                    continue;
                }
            };
            if let Some(pieces) = &mut pieces {
                pieces.push(Piece { what, place: start..self.end });
            }
        }
        Ok(())
    }

    /// Goes on to where this part begins. The rest of a line may be empty, and then what follows is not
    /// a part of it.
    fn skip_to(&mut self, part: &Part) {
        let lines = matches!(part, Part::List { count: Count::ToTheEnd, row, .. }
            if matches!(row.first(), Some(Part::Field(_, Kind::Rest))));
        if !lines && !matches!(part, Part::Space(_) | Part::Field(_, Kind::Rest)) {
            self.skip();
        }
    }

    fn field(&mut self, name: &str, kind: Kind) -> Result<Value> {
        Ok(match kind {
            Kind::Whole => self.whole(name)?,
            Kind::Real => Value::Real(self.real(name)?),
            Kind::Word => Value::Text(Text(self.word(name)?.into())),
            Kind::Rest => Value::Text(Text(self.line().into())),
            Kind::Block => Value::Block(self.block(name)?),
        })
    }
}

fn part_name(part: &Part) -> &'static str {
    match part {
        Part::List { name, .. } => name,
        _ => "",
    }
}

/// Says in which row of which list something is wrong.
fn within(mut problem: Problem, list: &str, number: usize, name: &str) -> Problem {
    let what = &problem.what;
    let told = say!("{list} {number}{name}: {what}", "{list} 第 {number} 项{name}：{what}");
    problem.what = told.to_string();
    problem
}

fn holds(
    row: &Row,
    field: &str,
    count: bool,
    test: Test,
    how_many: impl Fn(&str) -> Option<usize>,
) -> bool {
    let value = match count {
        true => how_many(field).map(|count| Value::Whole(count as i64)),
        false => row.get(field).cloned(),
    };
    match (test, value) {
        (Test::NotBelow(least), Some(Value::Whole(value))) => value >= least,
        (Test::Above(other), Some(Value::Whole(value))) => value > other,
        (Test::Digits(digits), Some(Value::Real(real))) => real.digits == digits,
        // Large numbers are above everything.
        (Test::NotBelow(_) | Test::Above(_), Some(Value::Large(_))) => true,
        _ => false,
    }
}

fn put(out: &mut Vec<u8>, text: std::fmt::Arguments) {
    out.write_fmt(text).expect("into memory");
}

/// Writes these parts from the values of a row alone.
fn render(parts: &[Part], row: &Row, out: &mut Vec<u8>) -> Result<()> {
    let lacks = |name: &str| {
        Problem::new(
            0,
            say!("`{name}` is missing, or is no such value", "缺少 `{name}`，或者它的种类不对"),
        )
    };
    for part in parts {
        match part {
            Part::Space(text) | Part::Fixed(text) => put(out, format_args!("{text}")),
            Part::HowMany(name) => put(out, format_args!("{}", row.rows(name).len())),
            Part::Field(name, kind) => {
                let value = row.get(name).ok_or_else(|| lacks(name))?;
                match (kind, value) {
                    (Kind::Whole, Value::Whole(value)) => put(out, format_args!("{value}")),
                    (Kind::Whole, Value::Large(value)) => put(out, format_args!("{value}")),
                    (Kind::Whole, Value::Text(text)) => out.extend_from_slice(&text.0),
                    (Kind::Real, Value::Real(real)) => put(out, format_args!("{real}")),
                    (Kind::Word | Kind::Rest, Value::Text(text)) => out.extend_from_slice(&text.0),
                    (Kind::Block, Value::Block(block)) => {
                        put(out, format_args!(" {} ", block.len()));
                        for (code, values) in block.iter() {
                            put(out, format_args!("{code} {} ", values.len()));
                            values.iter().for_each(|value| put(out, format_args!("{value} ")));
                        }
                    }
                    _ => return Err(lacks(name)),
                }
            }
            Part::List { name, count, row: inner } => {
                let Some(Value::Rows(rows)) = row.get(name) else { return Err(lacks(name)) };
                if let Count::Always(count) = count
                    && rows.len() != *count
                {
                    let found = rows.len();
                    let what = say!(
                        "there are always {count} {name}, not {found}",
                        "{name} 总是 {count} 项，不是 {found} 项"
                    );
                    return Err(Problem::new(0, what));
                }
                for row in rows {
                    render(inner, row, out)?;
                }
            }
            Part::If { field, count, test, then } => {
                if holds(row, field, *count, *test, |name| Some(row.rows(name).len())) {
                    render(then, row, out)?;
                }
            }
        }
    }
    Ok(())
}

/// Puts the text of a row behind another one, with what would be between two such rows.
fn put_behind(row: &[u8], text: &[u8], out: &mut Vec<u8>) {
    let before = row.len() - row.trim_ascii_start().len();
    let after = row.trim_ascii_end().len();
    out.extend_from_slice(&row[after..]);
    out.extend_from_slice(&row[..before]);
    out.extend_from_slice(text);
}

/// How a file differs from the one that its values alone would give.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Differences {
    /// Words that come out differently. Nothing in the layout or in the values accounts for them.
    pub words: usize,
    /// Places where something else stands between two words, such as two spaces instead of one.
    pub spaces: usize,
    /// Words behind the end of the table.
    pub beyond: usize,
    /// The line of the first difference, counted from 1.
    pub line: Option<u32>,
}

/// A table of a module.
#[derive(Clone, Debug)]
pub struct Table {
    layout: &'static [Part],
    bytes: Vec<u8>,
    /// Lines end as on Windows.
    windows: bool,
    all: Row,
    pieces: Vec<Piece>,
    /// Pieces that are not as they were.
    changed: BTreeSet<usize>,
    /// For lists whose rows are in another order, which row of the file each one is. Rows that are to be
    /// written anew are none.
    arranged: Vec<(&'static str, Vec<Option<usize>>)>,
}

impl Table {
    pub(crate) fn read(layout: &'static [Part], bytes: Vec<u8>) -> Result<Self> {
        // Some editors put this in front of a file.
        let start = if bytes.starts_with(b"\xef\xbb\xbf") { 3 } else { 0 };
        let mut reader = Reader { bytes: &bytes, at: start, end: start, counts: vec![] };
        let (mut all, mut pieces) = (Row::default(), vec![]);
        reader.parts(layout, &mut all, Some(&mut pieces))?;
        let lines = bytes.iter().filter(|b| **b == b'\n').count();
        let windows = bytes.windows(2).filter(|two| two == b"\r\n").count() * 2 > lines;
        Ok(Self { layout, bytes, windows, all, pieces, changed: BTreeSet::new(), arranged: vec![] })
    }

    /// All values, by the names in the layout.
    pub fn all(&self) -> &Row {
        &self.all
    }

    pub fn rows(&self, list: &str) -> &[Row] {
        self.all.rows(list)
    }

    /// What the table can have.
    pub fn shape(&self) -> Shape {
        Shape(self.layout)
    }

    /// A value of the whole table, which will be written anew.
    pub fn field_mut(&mut self, name: &str) -> Option<&mut Value> {
        let is_it = |piece: &Piece| matches!(piece.what, What::Field(own) if own == name);
        self.changed.extend(self.pieces.iter().position(is_it));
        self.all.get_mut(name)
    }

    /// The rows of a list, to change what is read from them and not what is written.
    pub(crate) fn rows_mut(&mut self, list: &str) -> &mut [Row] {
        match self.all.get_mut(list) {
            Some(Value::Rows(rows)) => rows,
            _ => &mut [],
        }
    }

    /// A row that will be written anew.
    pub fn row_mut(&mut self, list: &str, number: usize) -> Option<&mut Row> {
        let is_it = |piece: &Piece| matches!(piece.what, What::Row(name, at) if name == list && at == number);
        // Rows that were added have no piece yet, and are written in any case.
        self.changed.extend(self.pieces.iter().position(is_it));
        match self.all.get_mut(list)? {
            Value::Rows(rows) => rows.get_mut(number),
            _ => None,
        }
    }

    /// Adds a row at the end of a list. The number of a row is its place, and other tables refer to it,
    /// so there is no way to put one between others.
    pub fn append(&mut self, list: &str, row: Row) -> Result<usize> {
        let layout = self.layout.iter().find_map(|part| match part {
            Part::List { name, row, .. } if *name == list => Some(row),
            _ => None,
        });
        let no_list =
            || Problem::new(0, say!("there is no list `{list}`", "没有 `{list}` 这个列表"));
        render(layout.ok_or_else(no_list)?, &row, &mut vec![])?;
        let count = |piece: &Piece| matches!(piece.what, What::HowMany(name) if name == list);
        self.changed.extend(self.pieces.iter().position(count));
        let Some(Value::Rows(rows)) = self.all.get_mut(list) else { return Err(no_list()) };
        rows.push(row);
        Ok(rows.len() - 1)
    }

    /// Puts the rows of a list in this order, and drops those that are not in it. Only for lists whose rows
    /// nobody knows by their number, such as triggers and the lines of talks, and once for each of them, when
    /// all else has been changed.
    pub fn arrange(&mut self, list: &str, order: &[usize]) {
        let Some(Value::Rows(rows)) = self.all.get_mut(list) else { return };
        let mut old: Vec<_> = std::mem::take(rows).into_iter().map(Some).collect();
        let kept: Vec<_> =
            order.iter().filter(|at| old.get(**at).is_some_and(Option::is_some)).copied().collect();
        rows.extend(kept.iter().filter_map(|at| old[*at].take()));
        let as_it_was = |at: &usize| {
            let own = |piece: &Piece| matches!(piece.what, What::Row(name, row) if name == list && row == *at);
            let place = self.pieces.iter().position(own);
            place.filter(|place| !self.changed.contains(place)).map(|_| *at)
        };
        let from = kept.iter().map(as_it_was).collect();
        let count = |piece: &Piece| matches!(piece.what, What::HowMany(name) if name == list);
        self.changed.extend(self.pieces.iter().position(count));
        let name = self.layout.iter().find_map(|part| match part {
            Part::List { name, .. } if *name == list => Some(*name),
            _ => None,
        });
        self.arranged.extend(name.map(|name| (name, from)));
    }

    /// The same bytes that were read, but for what has changed since.
    pub fn write(&self) -> Result<Vec<u8>> {
        let mut out = Vec::with_capacity(self.bytes.len() + 1024);
        let mut at = 0;
        // How many rows each list had in the file.
        let mut had: Vec<(&str, usize)> = vec![];
        for piece in &self.pieces {
            if let What::Row(list, number) = piece.what {
                match had.last_mut() {
                    Some((last, count)) if *last == list => *count = number + 1,
                    _ => had.push((list, number + 1)),
                }
            }
        }
        for (i, piece) in self.pieces.iter().enumerate() {
            if let What::Row(list, number) = piece.what
                && let Some((_, from)) = self.arranged.iter().find(|(name, _)| *name == list)
            {
                if number == 0 {
                    out.extend_from_slice(&self.bytes[at..piece.place.start]);
                    self.write_arranged(list, from, &mut out)?;
                }
                at = piece.place.end;
                continue;
            }
            out.extend_from_slice(&self.bytes[at..piece.place.start]);
            at = piece.place.end;
            match self.changed.contains(&i) {
                false => out.extend_from_slice(&self.bytes[piece.place.clone()]),
                true => out.extend_from_slice(trimmed(&self.anew(piece.what)?)),
            }
            let (list, there) = match piece.what {
                What::HowMany(list) => (list, 0),
                What::Row(list, number) => (list, number + 1),
                _ => continue,
            };
            // Rows that were added come behind the last one that was there.
            if had.iter().find(|(name, _)| *name == list).map_or(0, |(_, count)| *count) != there {
                continue;
            }
            for number in there..self.rows(list).len() {
                let row = self.anew(What::Row(list, number))?;
                put_behind(&row, trimmed(&row), &mut out);
            }
        }
        out.extend_from_slice(&self.bytes[at..]);
        Ok(out)
    }

    /// Writes the rows of a list that are in another order than in the file.
    fn write_arranged(
        &self,
        list: &'static str,
        from: &[Option<usize>],
        out: &mut Vec<u8>,
    ) -> Result<()> {
        let places: Vec<_> = (self.pieces.iter())
            .filter(|piece| matches!(piece.what, What::Row(name, _) if name == list))
            .map(|piece| piece.place.clone())
            .collect();
        for (number, from) in from.iter().enumerate() {
            let row = self.anew(What::Row(list, number))?;
            let text = match from {
                Some(from) => &self.bytes[places[*from].clone()],
                None => trimmed(&row),
            };
            match number {
                0 => out.extend_from_slice(text),
                _ => put_behind(&row, text, out),
            }
        }
        Ok(())
    }

    fn anew(&self, what: What) -> Result<Vec<u8>> {
        let mut out = vec![];
        for part in self.layout {
            match (part, what) {
                (Part::Field(name, _), What::Field(wanted)) if *name == wanted => {
                    render(std::slice::from_ref(part), &self.all, &mut out)?;
                }
                (Part::HowMany(name), What::HowMany(wanted)) if *name == wanted => {
                    render(std::slice::from_ref(part), &self.all, &mut out)?;
                }
                (Part::List { name, row, .. }, What::Row(wanted, number)) if *name == wanted => {
                    render(row, &self.rows(name)[number], &mut out)?;
                }
                _ => {}
            }
        }
        Ok(self.lines(&out).into_owned())
    }

    /// Ends lines as the file does.
    fn lines<'a>(&self, text: &'a [u8]) -> Cow<'a, [u8]> {
        if !self.windows {
            return Cow::Borrowed(text);
        }
        let mut lines = Vec::with_capacity(text.len() + text.len() / 16);
        for byte in text {
            if *byte == b'\n' {
                lines.push(b'\r');
            }
            lines.push(*byte);
        }
        Cow::Owned(lines)
    }

    /// Compares the file with one that is written from the values alone. Without a difference, every word
    /// and every space of the file is understood.
    pub fn differences(&self) -> Result<Differences> {
        let mut text = vec![];
        render(self.layout, &self.all, &mut text)?;
        let text = self.lines(&text);
        let (mut mine, mut theirs) = (words(&text), words(&self.bytes));
        let mut found = Differences::default();
        let (mut mine_end, mut their_end) = (0, 0);
        loop {
            if found.line.is_none() && found != Differences::default() {
                let before = &self.bytes[..their_end];
                found.line = Some(1 + before.iter().filter(|b| **b == b'\n').count() as u32);
            }
            match (mine.next(), theirs.next()) {
                (Some(a), Some(b)) => {
                    found.words += usize::from(text[a.clone()] != self.bytes[b.clone()]);
                    found.spaces +=
                        usize::from(text[mine_end..a.start] != self.bytes[their_end..b.start]);
                    (mine_end, their_end) = (a.end, b.end);
                }
                (None, None) => break,
                (Some(_), None) => found.words += 1,
                (None, Some(_)) => found.beyond += 1,
            }
        }
        found.spaces +=
            usize::from(text[mine_end..] != self.bytes[their_end..] && found.beyond == 0);
        Ok(found)
    }
}
