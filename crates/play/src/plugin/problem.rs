//! Something that went wrong in a plugin, told so that its author can mend it.

use mlua::Table;
use openwarband_words::{Language, say};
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

/// What a message has in it, in either language, and what usually helps. LuaJIT only speaks English.
type Fix = (&'static [&'static str], &'static str, &'static str);

const FIXES: &[Fix] = &[
    (
        &["took too long", "用时太长"],
        "Look for a loop here whose condition never ends, or do less in one step.",
        "看看这里有没有停不下来的循环，或者一步里少做一些。",
    ),
    (
        &["stack overflow"],
        "A function here calls itself without an end. Give it a condition under which it returns.",
        "这里有函数没完没了地调用自己。给它加上返回的条件。",
    ),
    (
        &["not enough memory"],
        "Something grows without an end, such as a list or a text that is added to in a loop.",
        "有东西一直在变大，例如循环里不断加长的表或文字。",
    ),
    (
        &["(a nil value)"],
        "The name before it has no value here: check its spelling, and that it is set before.",
        "前面那个名称在这里没有值。看看有没有写错，用之前有没有赋值。",
    ),
    (
        &["is not a finite number", "不是有限的数字", "is NaN", "是 NaN", "0/0 "],
        "Look for a division by zero or the root of a negative number in what is passed.",
        "传进来的数里，找找有没有除以零，或者对负数开方。",
    ),
    (
        &["is inf", "是 inf"],
        "Look for a division by zero in what is passed.",
        "传进来的数里，找找有没有除以零。",
    ),
    (
        &["which is no direction", "这不是方向"],
        "Give a bone that is not turned the numbers 0 0 0 1.",
        "没有转动的骨头，旋转写 0 0 0 1。",
    ),
    (
        &["bones take", "根骨头要"],
        "Pass ten numbers for each bone of the model, in the order of body.bones, all in one list.",
        "模型的每根骨头传十个数，按 body.bones 的顺序，全部放在一张表里。",
    ),
    (
        &["' expected"],
        "The line, or one before it, is not complete: look for a missing end, bracket or quote.",
        "这一行或前面某一行没有写完：看看是不是少了 end、括号或引号。",
    ),
    (
        &["unexpected symbol"],
        "The line, or one before it, is not complete or has a stray sign.",
        "这一行或前面某一行没有写完，或者多了一个符号。",
    ),
    (
        &["unfinished string"],
        "A quote is missing at the end of a text.",
        "一段文字的末尾少了引号。",
    ),
];

impl Problem {
    pub(super) fn of(plugin: &str, what: impl fmt::Display) -> Self {
        let what = what.to_string();
        let fix = FIXES.iter().find(|(words, ..)| words.iter().any(|word| what.contains(word)));
        let fix = fix.map(|(_, en, zh)| match Language::spoken() {
            Language::English => *en,
            Language::Chinese => *zh,
        });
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
        let seconds = limit.as_secs_f64();
        let what = say!(
            "took too long: it was stopped after {seconds:.1} seconds",
            "用时太长：运行 {seconds:.1} 秒后被中断"
        );
        return what.to_string();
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
