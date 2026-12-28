//! What is wrong with a file, and where.

use std::fmt;

/// A mistake in a file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Problem {
    /// As the player knows it. Whoever read the file fills it in.
    pub file: String,
    /// Counted from 1.
    pub line: u32,
    pub what: String,
    /// How it is usually put right.
    pub hint: String,
}

impl Problem {
    pub fn new(line: u32, what: impl Into<String>) -> Self {
        Self { line, what: what.into(), ..Self::default() }
    }

    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = hint.into();
        self
    }

    pub fn in_file(mut self, file: impl Into<String>) -> Self {
        self.file = file.into();
        self
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if self.file.is_empty() {
            write!(f, "line {}: {}", self.line, self.what)?;
        } else {
            write!(f, "{}:{}: {}", self.file, self.line, self.what)?;
        }
        if self.hint.is_empty() { Ok(()) } else { write!(f, "\n    {}", self.hint) }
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
    match near {
        Some((far, near)) if far <= 1 + name.chars().count() / 4 => {
            format!("Did you mean `{near}`?")
        }
        _ if names.is_empty() => "There are none.".into(),
        _ => {
            const MOST: usize = 24;
            let more = if names.len() > MOST { ", …" } else { "" };
            format!("There are: {}{more}.", names[..names.len().min(MOST)].join(", "))
        }
    }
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
        assert_eq!(meant("wlak", ["stand", "walk"]), "Did you mean `walk`?");
        assert_eq!(meant("Upperarm", ["upperarm.R", "forearm"]), "Did you mean `upperarm.R`?");
        assert_eq!(meant("fly", ["stand", "walk"]), "There are: stand, walk.");
        assert_eq!(meant("fly", []), "There are none.");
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
}
