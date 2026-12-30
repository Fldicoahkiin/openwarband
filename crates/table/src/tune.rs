//! Numbers of a file that somebody may change while the game runs.
//!
//! Whoever reads a table notes the limits of each number. Afterwards every number with limits has a name,
//! made from the names around it. A change is written into the text, which is then read again like any
//! other. So the same limits hold, and what was tried out can go back into the file with all its comments.

use crate::{Kind, Table, Value};
use std::ops::Range;

/// A number in a file.
#[derive(Clone, Debug, PartialEq)]
pub struct Number {
    /// Such as `dust.speed[2]`, `crack.radius@8`.
    pub name: String,
    pub value: f64,
    pub limits: [f64; 2],
    pub line: u32,
    /// Where it is written, in bytes.
    pub at: Range<usize>,
}

/// All numbers in a value that somebody has read with their limits. `name` is that of the value.
pub fn numbers(value: &Value, name: &str, out: &mut Vec<Number>) {
    match &value.kind {
        Kind::Number(number) => {
            if let Some(limits) = value.limits.get() {
                let (name, at) = (name.to_owned(), value.at.clone());
                out.push(Number { name, value: *number, limits, line: value.line, at });
            }
        }
        Kind::Table(table) => inside(table, name, out),
        _ => {}
    }
}

fn inside(table: &Table, name: &str, out: &mut Vec<Number>) {
    let dot = if name.is_empty() { "" } else { "." };
    for (own, value) in &table.named {
        numbers(value, &format!("{name}{dot}{own}"), out);
    }
    // A curve: its points are named after where they are on it.
    let curve = table.get("by").is_some();
    for (n, value) in (1..).zip(&table.listed) {
        match &value.kind {
            Kind::Table(Table { listed, .. }) if curve && listed.len() == 2 => {
                if let Kind::Number(x) = listed[0].kind {
                    numbers(&listed[1], &format!("{name}@{x}"), out);
                }
            }
            _ => numbers(value, &format!("{name}[{n}]"), out),
        }
    }
}

/// The text with other numbers in it. They are given by where they are written, in any order.
pub fn changed(text: &str, changes: &[(Range<usize>, f64)]) -> String {
    let mut sorted: Vec<_> =
        changes.iter().filter(|(at, _)| text.get(at.clone()).is_some()).collect();
    sorted.sort_by_key(|(at, _)| at.start);
    let (mut out, mut end) = (String::with_capacity(text.len()), 0);
    for (at, value) in sorted {
        if at.start < end {
            continue;
        }
        out += &text[end..at.start];
        out += &value.to_string();
        end = at.end;
    }
    out + &text[end..]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;

    /// Notes the same limits for every number.
    fn read(value: &Value) {
        value.limits.set(Some([-100.0, 100.0]));
        if let Kind::Table(table) = &value.kind {
            table.named.iter().map(|(_, value)| value).chain(&table.listed).for_each(read);
        }
    }

    fn all(text: &str) -> Vec<Number> {
        let table = parse(text).unwrap();
        table.named.iter().map(|(_, value)| value).chain(&table.listed).for_each(read);
        let mut out = vec![];
        inside(&table, "", &mut out);
        out
    }

    const DUST: &str = "return {\n\tspeed = { 2, -5.5 }, -- slow\n\tradius = { by = \"drop\", { 8, 0.74 }, { 40, { 1, 40 / 20 } } },\n\tdrag = ( 3 + 1 ) * 2,\n}";

    #[test]
    fn numbers_are_named_after_where_they_are() {
        let found = all(DUST);
        let names: Vec<_> =
            found.iter().map(|n| (&*n.name, n.value, &DUST[n.at.clone()])).collect();
        assert_eq!(
            names,
            [
                ("speed[1]", 2.0, "2"),
                ("speed[2]", -5.5, "-5.5"),
                ("radius@8", 0.74, "0.74"),
                ("radius@40[1]", 1.0, "1"),
                ("radius@40[2]", 2.0, "40 / 20"),
                ("drag", 8.0, "( 3 + 1 ) * 2"),
            ]
        );
    }

    #[test]
    fn a_change_leaves_the_rest_of_the_text_as_it_is() {
        let found = all(DUST);
        let changes = [(found[4].at.clone(), 1.25), (found[1].at.clone(), 0.1 + 0.2)];
        let text = changed(DUST, &changes);
        assert_eq!(text, DUST.replace("-5.5", "0.30000000000000004").replace("40 / 20", "1.25"));
        assert_eq!(all(&text)[1].value, 0.1 + 0.2);
    }

    #[test]
    fn a_mark_of_the_encoding_moves_nothing() {
        let marked = format!("\u{feff}{DUST}");
        let found = all(&marked);
        assert_eq!(&marked[found[0].at.clone()], "2");
    }
}
