//! What is wrong with a file, and where.

use openwarband_words::{Words, say};
use std::fmt;

/// A mistake in a file, in the language that the program speaks when it is found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Problem {
    /// As the player knows it. Whoever read the file fills it in.
    pub file: String,
    /// Counted from 1. It is 0 if the whole file is meant.
    pub line: u32,
    pub what: String,
    /// How it is usually put right.
    pub hint: String,
}

/// What can be said about a mistake: a text in both languages, or in one.
pub trait Said {
    fn said(self) -> String;
}

impl Said for Words {
    fn said(self) -> String {
        self.to_string()
    }
}

impl Said for String {
    fn said(self) -> String {
        self
    }
}

impl Said for &str {
    fn said(self) -> String {
        self.to_owned()
    }
}

impl Problem {
    pub fn new(line: u32, what: impl Said) -> Self {
        Self { line, what: what.said(), ..Self::default() }
    }

    pub fn hint(mut self, hint: impl Said) -> Self {
        self.hint = hint.said();
        self
    }

    pub fn in_file(mut self, file: impl Into<String>) -> Self {
        self.file = file.into();
        self
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let Self { file, line, what, hint } = self;
        match (file.is_empty(), line) {
            (true, 0) => write!(f, "{what}")?,
            (true, _) => write!(f, "{}{what}", say!("line {line}: ", "第 {line} 行："))?,
            (false, 0) => write!(f, "{file}: {what}")?,
            (false, _) => write!(f, "{file}:{line}: {what}")?,
        }
        if hint.is_empty() { Ok(()) } else { write!(f, "\n    {hint}") }
    }
}

/// A text from a file, cut to a length that fits a message.
pub fn short(text: &str) -> String {
    const MOST: usize = 40;
    let line = text.lines().next().unwrap_or("");
    if line.len() == text.len() && line.chars().count() <= MOST {
        return line.to_owned();
    }
    line.chars().take(MOST).chain(['…']).collect()
}

/// The names that may stand somewhere, for the hint of a message about one that may not: the one that
/// looks most like it, or else the first of all of them. No more than 1000 are compared.
pub fn meant<'a>(name: &str, names: impl IntoIterator<Item = &'a str>) -> String {
    let names: Vec<&str> = names.into_iter().filter(|n| !n.is_empty()).take(1000).collect();
    let near = names.iter().map(|n| (apart(name, n), *n)).min();
    let hint = match near {
        Some((far, near)) if far <= 1 + name.chars().count() / 4 => {
            say!("Did you mean `{near}`?", "是不是想写 `{near}`？")
        }
        _ if names.is_empty() => say!("There are none.", "现在一个也没有。"),
        _ => {
            const MOST: usize = 24;
            let more = if names.len() > MOST { ", …" } else { "" };
            let some = names[..names.len().min(MOST)].join(", ");
            say!("There are: {some}{more}.", "可以写：{some}{more}。")
        }
    };
    hint.to_string()
}

/// How many letters have to be added, taken away or changed to get from one name to another. Long
/// names are compared by their start.
fn apart(a: &str, b: &str) -> usize {
    let letters = |s: &str| s.chars().take(40).flat_map(char::to_lowercase).collect::<Vec<_>>();
    let (a, b) = (letters(a), letters(b));
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut corner = std::mem::replace(&mut row[0], i + 1);
        for (j, y) in b.iter().enumerate() {
            let changed = corner + usize::from(x != y);
            corner = row[j + 1];
            row[j + 1] = changed.min(corner + 1).min(row[j] + 1);
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_that_looks_like_another_is_suggested() {
        let meant = |name, names: &[&'static str]| meant(name, names.iter().copied());
        assert_eq!(meant("wlak", &["stand", "walk"]), "Did you mean `walk`?");
        assert_eq!(meant("Upperarm", &["upperarm.R", "forearm"]), "Did you mean `upperarm.R`?");
        assert_eq!(meant("fly", &["stand", "walk"]), "There are: stand, walk.");
        assert_eq!(meant("fly", &[]), "There are none.");
    }

    #[test]
    fn texts_from_a_file_are_cut_to_one_short_line() {
        assert_eq!(short("stand"), "stand");
        assert_eq!(short("two\nlines"), "two…");
        assert_eq!(short(&"é".repeat(1000)).chars().count(), 41);
    }

    #[test]
    fn a_problem_without_a_file_still_names_its_line() {
        assert_eq!(Problem::new(3, "wrong").to_string(), "line 3: wrong");
    }

    #[test]
    fn a_problem_of_a_whole_file_names_no_line() {
        let problem = Problem::new(0, "missing");
        assert_eq!(problem.to_string(), "missing");
        assert_eq!(problem.in_file("quests.txt").to_string(), "quests.txt: missing");
    }
}
