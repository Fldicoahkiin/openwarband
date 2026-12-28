//! Something that went wrong in a plugin, told so that its author can mend it.

use mlua::Table;
use std::{fmt, time::Duration};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Problem {
    pub plugin: String,
    /// `<plugin>/<path>`
    pub file: Option<String>,
    pub line: Option<u32>,
    pub what: String,
    /// How to mend it, where that can be said.
    pub fix: Option<&'static str>,
    /// What the engine does about it.
    pub note: Option<String>,
    /// The functions that were running.
    pub trace: String,
    /// How often in a row the same function has failed.
    pub errors: u32,
}

/// Words in a message of Lua, and what usually helps.
const FIXES: &[(&str, &str)] = &[
    ("took too long", "Look for a loop here whose condition never ends, or do less in one step."),
    (
        "stack overflow",
        "A function here calls itself without an end. Give it a condition under which it returns.",
    ),
    (
        "not enough memory",
        "Something grows without an end, such as a list or a text that is added to in a loop.",
    ),
    (
        "(a nil value)",
        "The name before it has no value here: check its spelling, and that it is set before.",
    ),
    (
        "is not a finite number",
        "Look for a division by zero or the root of a negative number in what is passed.",
    ),
    ("is NaN", "Look for a division by zero or the root of a negative number in what is passed."),
    ("is inf", "Look for a division by zero in what is passed."),
    ("0/0 or similar", "Look for a division by zero or the root of a negative number before it."),
    ("which is no direction", "Give a bone that is not turned the numbers 0 0 0 1."),
    (
        "bones take",
        "Pass ten numbers for each bone of the model, in the order of body.bones, all in one list.",
    ),
    (
        "' expected",
        "The line, or one before it, is not complete: look for a missing end, bracket or quote.",
    ),
    ("unexpected symbol", "The line, or one before it, is not complete or has a stray sign."),
    ("unfinished string", "A quote is missing at the end of a text."),
];

impl Problem {
    pub(super) fn of(plugin: &str, what: impl Into<String>) -> Self {
        let what = what.into();
        let fix = FIXES.iter().find(|(words, _)| what.contains(words)).map(|(_, fix)| *fix);
        Self { plugin: plugin.to_owned(), what, fix, ..Self::default() }
    }

    /// From the table that `report` in `prelude.lua` makes.
    pub(super) fn read(plugin: &str, table: &Table, limit: Duration) -> Self {
        let text = |key: &str| {
            let value = table.raw_get::<Option<mlua::LuaString>>(key).ok().flatten();
            value.map(|v| v.to_string_lossy())
        };
        Self {
            file: text("file"),
            line: table.raw_get("line").ok(),
            trace: text("trace").unwrap_or_default(),
            errors: table.raw_get("errors").unwrap_or_default(),
            ..Self::of(plugin, plain(&text("text").unwrap_or_default(), limit))
        }
    }

    /// Whether Lua had no memory left. The words are its own, and functions of the engine put some
    /// before them.
    pub(super) fn is_of_memory(&self) -> bool {
        let first = self.what.lines().next().unwrap_or_default();
        first.trim_start_matches("memory error: ").starts_with("not enough memory")
    }

    /// From an error that got past `report`, which needs some stack and memory itself.
    pub(super) fn outside(plugin: &str, error: &mlua::Error, limit: Duration) -> Self {
        let whole = error.to_string();
        let first = whole.lines().next().unwrap_or_default();
        let first = first.split_once("error: ").map_or(first, |(_, rest)| rest);
        let start = format!("{plugin}/");
        let mut problem = Self::of(plugin, plain(first, limit));
        // `<plugin>/<path>:<line>: <what>`
        if let Some(rest) = first.strip_prefix(&start)
            && let Some((path, rest)) = rest.split_once(':')
            && let Some((line, what)) = rest.split_once(": ")
            && let Ok(line) = line.parse()
        {
            problem = Self::of(plugin, plain(what, limit));
            problem.file = Some(format!("{plugin}/{path}"));
            problem.line = Some(line);
        }
        problem.trace = whole;
        problem
    }
}

/// A message without words that only make sense inside the engine.
fn plain(text: &str, limit: Duration) -> String {
    if text.contains("took too long") {
        return format!("took too long: it was stopped after {:.1} seconds", limit.as_secs_f64());
    }
    text.to_owned()
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match (&self.file, self.line) {
            (Some(file), Some(line)) => write!(f, "{file}:{line}: ")?,
            (Some(file), None) => write!(f, "{file}: ")?,
            _ => write!(f, "{}: ", self.plugin)?,
        }
        f.write_str(&self.what)?;
        for more in self.fix.iter().copied().chain(self.note.as_deref()) {
            write!(f, "\n    {more}")?;
        }
        Ok(())
    }
}
