//! What the readers of text files share.

use crate::{Error, LossKind, Losses, Source, Space};

/// The words of a file one after the other, and the line that each is in.
pub struct Words<'a> {
    format: &'static str,
    lines: std::slice::Split<'a, u8, fn(&u8) -> bool>,
    whole: &'a [u8],
    /// What is left of the line.
    line: &'a [u8],
    number: usize,
}

impl<'a> Words<'a> {
    pub fn new(format: &'static str, bytes: &'a [u8]) -> Self {
        let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
        Self { format, lines: bytes.split(|b| *b == b'\n'), whole: b"", line: b"", number: 0 }
    }

    pub fn damaged(&self, what: impl std::fmt::Display) -> Error {
        let what = format!("line {}: {what}", self.number);
        Error::Damaged { format: self.format, what, at: None }
    }

    /// The line, with the words that were taken from it.
    pub fn whole(&self) -> &'a [u8] {
        self.whole.trim_ascii()
    }

    /// The rest of the line, which is not used after this.
    pub fn rest(&mut self) -> &'a [u8] {
        std::mem::take(&mut self.line).trim_ascii()
    }

    /// Goes on to the next line. False at the end of the file.
    pub fn next_line(&mut self) -> bool {
        self.number += 1;
        match self.lines.next() {
            Some(line) => {
                (self.whole, self.line) = (line, line);
                true
            }
            None => false,
        }
    }

    /// The next word of this line.
    pub fn here(&mut self) -> Option<&'a [u8]> {
        let line = self.line.trim_ascii_start();
        let end = line.iter().position(u8::is_ascii_whitespace).unwrap_or(line.len());
        let (word, rest) = line.split_at(end);
        self.line = rest;
        (!word.is_empty()).then_some(word)
    }

    /// The next word of this line or a later one.
    pub fn word(&mut self) -> Option<&'a [u8]> {
        loop {
            if let Some(word) = self.here() {
                return Some(word);
            }
            if !self.next_line() {
                return None;
            }
        }
    }

    /// The next word has to be this, in capitals or not.
    pub fn expect(&mut self, wanted: &str) -> Result<(), Error> {
        let found = self.word().unwrap_or(b"the end of the file");
        if found.eq_ignore_ascii_case(wanted.as_bytes()) {
            return Ok(());
        }
        Err(self.damaged(format!("`{wanted}` is missing before `{}`", show(found))))
    }

    pub fn number(&mut self) -> Result<f32, Error> {
        let word = self.word();
        self.parse(word)
    }

    pub fn parse(&self, word: Option<&[u8]>) -> Result<f32, Error> {
        let word = word.ok_or_else(|| self.damaged("a number is missing"))?;
        let text = std::str::from_utf8(word).unwrap_or_default();
        // Some programs write a comma, and some a number that is none.
        let number = text.parse().or_else(|_| text.replace(',', ".").parse::<f32>());
        number.map_err(|_| self.damaged(format!("`{}` is no number", show(word))))
    }

    pub fn count(&mut self) -> Result<usize, Error> {
        let word = self.word().unwrap_or_default();
        let number = std::str::from_utf8(word).ok().and_then(|text| text.parse().ok());
        number.ok_or_else(|| self.damaged(format!("`{}` is no count", show(word))))
    }
}

/// The start of a piece of the file, for a message.
pub fn show(bytes: &[u8]) -> String {
    let start = &bytes[..bytes.len().min(40)];
    String::from_utf8_lossy(start).into_owned()
}

/// A guess at the axes and the unit of a skeleton whose file does not say.
pub struct Guess {
    pub front: (usize, f32),
    pub up: (usize, f32),
    /// Metres that one unit may be. The size of a person decides.
    pub units: &'static [f32],
}

/// The longest way along the bones of a person, which goes from a hand to a foot.
const PERSON: f32 = 2.1;

impl Guess {
    /// `size` is that of the skeleton, by [`extent`]. What the caller assumes comes first.
    pub fn space(&self, source: &Source, losses: &mut Losses, size: f32) -> Result<Space, Error> {
        let far = |unit: &f32| (size * unit / PERSON).ln().abs();
        let nearest = self.units.iter().copied().min_by(|a, b| far(a).total_cmp(&far(b)));
        let unit = source.assume.unit.or(nearest).unwrap_or(1.0);
        if source.assume.unit.is_none() {
            losses.add(
                LossKind::Changed,
                format_args!("a file without a unit; one is taken for {unit} m"),
                format_args!("The longest way along the bones is {:.2} m.", size * unit),
                "Name the unit when opening the file if that is wrong.",
            );
        }
        let (front, up) = (source.assume.front, source.assume.up);
        let space = Space::facing(front.unwrap_or(self.front), up.unwrap_or(self.up), unit);
        space.ok_or_else(|| Error::Damaged {
            format: "text",
            what: "front and up are taken to be along the same axis".into(),
            at: None,
        })
    }
}

/// The longest way along bones between any two ends, which stays the same in every pose. For each
/// bone, parents before children, the parent and the distance to it. Where a tree starts does not
/// count.
pub fn extent(
    bones: impl DoubleEndedIterator<Item = (usize, Option<usize>, f32)>,
    count: usize,
) -> f32 {
    let mut down = vec![0.0f32; count];
    let mut longest = 0.0f32;
    for (bone, parent, distance) in bones.rev() {
        let Some(parent) = parent else { continue };
        let way = down[bone] + distance;
        longest = longest.max(down[parent] + way);
        down[parent] = down[parent].max(way);
    }
    longest
}
