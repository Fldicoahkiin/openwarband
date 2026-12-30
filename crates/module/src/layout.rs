//! How a table is laid out: which words it has, in which order, and what stands between them.
//!
//! A layout is a text that looks like the file, with names in the place of values:
//!
//! | | |
//! |---|---|
//! | `{level}` | A whole number |
//! | `{weight~}` | A number with digits behind the point |
//! | `{name$}` | A word |
//! | `{text$$}` | The rest of the line, spaces included |
//! | `{do!}` | Operations: how many, and each with its code, how many values it has, and the values |
//! | `{#items}` | How many rows the list `items` has |
//! | `[items: … ]` | The rows of this list, one after the other |
//! | `[items=64: … ]` | Always so many |
//! | `[ranks=#factions: … ]` | As many as another list has that began further out |
//! | `[lines=*: … ]` | As many as there are to the end of the file |
//! | `(troop>=0? … )` | Only there if the number that was read as `troop` is not below 0 |
//! | `(x~6? … )` | Only there if `x` was written with six digits behind the point |
//!
//! All else stands in the file as it does here. Files are read word by word, whatever is between the
//! words. What the layout has between them counts when a file or a row of it is written anew.

/// What a value is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Whole,
    /// With digits behind the point.
    Real,
    Word,
    /// The rest of a line.
    Rest,
    /// Operations.
    Block,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Count {
    /// As the file says before.
    Told,
    Always(usize),
    /// As many as the rows of another list.
    LikeOther(&'static str),
    ToTheEnd,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Test {
    NotBelow(i64),
    Above(i64),
    Digits(u8),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Part {
    Space(&'static str),
    /// A word that is the same in every file.
    Fixed(&'static str),
    Field(&'static str, Kind),
    HowMany(&'static str),
    List {
        name: &'static str,
        count: Count,
        row: Vec<Part>,
    },
    If {
        field: &'static str,
        count: bool,
        test: Test,
        then: Vec<Part>,
    },
}

struct Text {
    whole: &'static str,
    at: usize,
}

impl Text {
    fn rest(&self) -> &'static str {
        &self.whole[self.at..]
    }

    /// Everything before this sign, which is left out.
    fn until(&mut self, sign: char) -> &'static str {
        let rest = self.rest();
        let end = rest.find(sign).unwrap_or_else(|| panic!("no {sign} after {:?}", self.near()));
        self.at += end + sign.len_utf8();
        &rest[..end]
    }

    fn near(&self) -> &'static str {
        &self.rest()[..self.rest().len().min(30)]
    }

    fn parts(&mut self, end: Option<char>) -> Vec<Part> {
        let mut parts = vec![];
        loop {
            let Some(next) = self.rest().chars().next() else {
                if let Some(end) = end {
                    panic!("{end:?} is missing at the end of a layout");
                }
                return parts;
            };
            if Some(next) == end {
                self.at += 1;
                return parts;
            }
            parts.push(match next {
                '{' => self.field(),
                '[' => self.list(),
                '(' => self.condition(),
                _ => {
                    let space = next.is_whitespace();
                    let rest = self.rest();
                    let stop = |c: char| c.is_whitespace() != space || "{}[]()".contains(c);
                    let text = &rest[..rest.find(stop).unwrap_or(rest.len())];
                    assert!(!text.is_empty(), "nothing opens {:?}", self.near());
                    self.at += text.len();
                    if space { Part::Space(text) } else { Part::Fixed(text) }
                }
            });
        }
    }

    fn field(&mut self) -> Part {
        self.at += 1;
        let text = self.until('}');
        if let Some(name) = text.strip_prefix('#') {
            return Part::HowMany(name);
        }
        for (end, kind) in
            [("$$", Kind::Rest), ("$", Kind::Word), ("~", Kind::Real), ("!", Kind::Block)]
        {
            if let Some(name) = text.strip_suffix(end) {
                return Part::Field(name, kind);
            }
        }
        Part::Field(text, Kind::Whole)
    }

    fn list(&mut self) -> Part {
        self.at += 1;
        let head = self.until(':');
        let (name, count) = match head.split_once('=') {
            None => (head, Count::Told),
            Some((name, "*")) => (name, Count::ToTheEnd),
            Some((name, count)) => (
                name,
                match count.strip_prefix('#') {
                    Some(other) => Count::LikeOther(other),
                    None => Count::Always(count.parse().expect("how many rows a list has")),
                },
            ),
        };
        Part::List { name, count, row: self.parts(Some(']')) }
    }

    fn condition(&mut self) -> Part {
        self.at += 1;
        let head = self.until('?');
        let number = |text: &str| text.parse().expect("a number to compare with");
        let (field, test) = if let Some((field, digits)) = head.split_once('~') {
            (field, Test::Digits(digits.parse().expect("how many digits")))
        } else if let Some((field, least)) = head.split_once(">=") {
            (field, Test::NotBelow(number(least)))
        } else {
            let (field, above) = head.split_once('>').expect("a comparison");
            (field, Test::Above(number(above)))
        };
        let (field, count) = match field.strip_prefix('#') {
            Some(list) => (list, true),
            None => (field, false),
        };
        Part::If { field, count, test, then: self.parts(Some(')')) }
    }
}

/// Reads a layout. One that makes no sense is a mistake in the program.
pub(crate) fn parse(whole: &'static str) -> Vec<Part> {
    Text { whole, at: 0 }.parts(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layout_has_all_its_parts() {
        let parts = parse("file 1\n{#rows}\n[rows:{id$} {x~}(x~6? )[more=2: {a}](#rows>0?{b})\n]");
        let Part::List { name: "rows", count: Count::Told, row } = &parts[6] else {
            panic!("{parts:?}")
        };
        assert_eq!((&parts[2], &parts[4]), (&Part::Fixed("1"), &Part::HowMany("rows")));
        assert_eq!(row[0], Part::Field("id", Kind::Word));
        assert_eq!(row[2], Part::Field("x", Kind::Real));
        let wide = Part::If {
            field: "x",
            count: false,
            test: Test::Digits(6),
            then: vec![Part::Space(" ")],
        };
        assert_eq!(row[3], wide);
        assert!(matches!(&row[4], Part::List { count: Count::Always(2), .. }));
        assert!(matches!(&row[5], Part::If { count: true, test: Test::Above(0), .. }));
        assert_eq!(row[6], Part::Space("\n"));
    }

    #[test]
    #[should_panic = "']' is missing"]
    fn a_list_without_an_end_is_a_mistake() {
        parse("[rows:{id$}");
    }
}
