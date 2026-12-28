//! Writes the list of functions as a page of the documentation.

use super::registry::{FUNCTIONS, Field, Function, Gives, HANDED, Kind, Text, VALUES};
use std::fmt::Write;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    English,
    Chinese,
}

impl Language {
    pub(super) fn code(self) -> &'static str {
        self.pick(Text { en: "en", zh: "zh" })
    }

    fn pick(self, text: Text) -> &'static str {
        match self {
            Self::English => text.en,
            Self::Chinese => text.zh,
        }
    }
}

fn kind(kind: Kind, language: Language) -> &'static str {
    let (en, zh) = match kind {
        Kind::Number => ("number", "数字"),
        Kind::Size => ("number above 0", "大于 0 的数字"),
        Kind::Flag => ("true or false", "true 或 false"),
        Kind::Text | Kind::Material => ("text", "文字"),
        Kind::Numbers(_) => ("list of numbers", "一串数字"),
        Kind::Function => ("function", "函数"),
        Kind::Model | Kind::Files => ("text or table", "文字或表"),
        Kind::Table | Kind::Out => ("table", "表"),
        Kind::Anything => ("", ""),
        Kind::More => ("any values", "任意个值"),
        Kind::Object(name) => return name,
        Kind::Place => ("x, y and z", "x、y、z"),
        Kind::Texts => ("list of texts", "一串文字"),
        Kind::OneOf(_) => ("one word", "一个词"),
        Kind::SomeOf(_) => ("list of words", "一串词"),
    };
    language.pick(Text { en, zh })
}

/// How a function is called, with what may be left out in brackets.
pub fn signature(function: &Function) -> String {
    let mut text = function.path.to_owned();
    text.push('(');
    for (i, field) in function.takes.iter().enumerate() {
        let comma = if i > 0 { ", " } else { "" };
        match field.optional {
            true => write!(text, "[{comma}{}]", field.name),
            false => write!(text, "{comma}{}", field.name),
        }
        .expect("into memory");
    }
    text.push(')');
    text
}

/// Fields that go together, such as x, y and z, are explained at the first of them. `given` tells
/// what a plugin gets from what it passes.
fn table(out: &mut String, fields: &[Field], given: bool, language: Language) {
    let mut rows: Vec<(Vec<String>, &Field)> = vec![];
    for field in fields {
        let name = format!("`{}`", field.name);
        match rows.last_mut() {
            Some((names, first)) if field.text.en.is_empty() && first.kind == field.kind => {
                names.push(name);
            }
            _ => rows.push((vec![name], field)),
        }
    }
    out.push_str("| | | |\n|---|---|---|\n");
    let maybe = language.pick(if given {
        Text { en: ", not always there", zh: "，不一定有" }
    } else {
        Text { en: ", may be left out", zh: "，可以不写" }
    });
    for (names, field) in rows {
        let mut what = kind(field.kind, language).to_owned();
        if let Kind::OneOf(words) | Kind::SomeOf(words) = field.kind {
            let words: Vec<String> = words.iter().map(|word| format!("`{word}`")).collect();
            let [colon, comma] = [("：", "、"), (": ", ", ")].map(|(a, b)| [a, b])
                [usize::from(language == Language::English)];
            write!(what, "{colon}{}", words.join(comma)).expect("into memory");
        }
        let maybe = if field.optional { maybe } else { "" };
        let what = format!("{what}{maybe}");
        let what = what.trim_start_matches([',', ' ', '，']);
        let text = language.pick(field.text);
        writeln!(out, "| {} | {what} | {text} |", names.join(" ")).expect("into memory");
    }
    out.push('\n');
}

const TITLE: Text = Text {
    en: "# All functions for plugins

[README](../README.md) · [Plugins in Lua](script.md) · **All functions** · [中文](zh-CN/script-api.md)

Written by the engine from its own list, `crates/play/src/plugin/registry.rs`. [Plugins in Lua](script.md) explains how things work together.

",
    zh: "# 插件的全部函数

[README](../../README.zh-CN.md) · [Lua 插件](script.md) · **全部函数** · [English](../script-api.md)

这一页由引擎按自己的清单 `crates/play/src/plugin/registry.rs` 写出。怎样配合使用见 [Lua 插件](script.md)。

",
};

/// A table of these functions, which are called `each`, and then a section for each. The last column
/// says for which of them `marked` holds.
fn describe(
    out: &mut String,
    functions: &[Function],
    each: &str,
    (mark, marked): (&str, &dyn Fn(&Function) -> bool),
    language: Language,
) {
    let mut line = |text: std::fmt::Arguments| writeln!(out, "{text}").expect("into memory");
    let say = |en, zh| language.pick(Text { en, zh });
    let link = |f: &Function| f.path.replace([':', '.', '_'], "-");
    let (does, changes) = (say("Does", "作用"), say("Changes the game", "改变游戏"));
    line(format_args!("| {each} | {does} | {changes} | {mark} |\n|---|---|---|---|"));
    for function in functions {
        // The first sentence.
        let text = language.pick(function.text);
        let end = text.find(['.', '。', '：', ':']).unwrap_or(text.len());
        let text = text[..end].trim();
        let yes = |flag| if flag { say("yes", "是") } else { "" };
        let (changes, marked) = (yes(function.changes), yes(marked(function)));
        line(format_args!(
            "| [`{}`](#{}) | {text} | {changes} | {marked} |",
            signature(function),
            link(function)
        ));
    }
    line(format_args!(""));
    for function in functions {
        line(format_args!("<a id=\"{}\"></a>\n## `{}`\n", link(function), signature(function)));
        line(format_args!("{}\n", language.pick(function.text)));
        let mut told = String::new();
        if function.takes.iter().any(|f| !f.text.en.is_empty()) {
            table(&mut told, function.takes, false, language);
        }
        match function.gives {
            Gives::Nothing => {}
            Gives::One(what, text) => {
                let text = language.pick(text);
                let gives = say("Gives ", "返回");
                let name = match what {
                    Kind::Object(name) => format!("`{name}`"),
                    other => kind(other, language).to_owned(),
                };
                let stop = say(". ", "。");
                let line = match (name.is_empty(), text.is_empty()) {
                    (true, _) => format!("{}{}{text}", gives.trim_end(), say(": ", "：")),
                    (_, true) => format!("{gives}{name}{}", stop.trim_end()),
                    _ => format!("{gives}{name}{stop}{text}"),
                };
                told.push_str(&line);
                told.push('\n');
            }
            Gives::Fields(fields, text) => {
                let lead = say("Gives a table. ", "返回一张表。");
                let text = language.pick(text);
                writeln!(told, "{lead}{text}\n").expect("into memory");
                table(&mut told, fields, true, language);
            }
        }
        if !told.is_empty() {
            line(format_args!("{}\n", told.trim_end()));
        }
    }
}

/// All functions, in the order of the list, as a page of Markdown.
pub fn reference(language: Language) -> String {
    let mut out = language.pick(TITLE).to_owned();
    let say = |en, zh| language.pick(Text { en, zh });
    let agents = say("[For agents](ai-tools.md#call)", "[AI 能调用](ai-tools.md#call)");
    describe(
        &mut out,
        FUNCTIONS,
        say("Function", "函数"),
        (agents, &Function::is_question),
        language,
    );
    let mut after = String::new();
    for handed in HANDED {
        writeln!(after, "<a id=\"{0}\"></a>\n## `{0}`\n", handed.name).expect("into memory");
        writeln!(after, "{}\n", language.pick(handed.text)).expect("into memory");
        table(&mut after, handed.fields, true, language);
    }
    writeln!(after, "<a id=\"values\"></a>\n## {}\n", say("Values in `plugin`", "`plugin` 里的值"))
        .expect("into memory");
    table(&mut after, VALUES, false, language);
    out.push_str(after.trim_end());
    out.push('\n');
    out
}

/// The tools of agents as a page of Markdown. `title` is what comes before them, and `testing` tells
/// which of them the player allows only for tests.
pub fn tool_reference(
    tools: &[Function],
    title: Text,
    testing: &dyn Fn(&Function) -> bool,
    language: Language,
) -> String {
    let mut out = language.pick(title).to_owned();
    let mark = language.pick(Text { en: "Only for tests", zh: "只给测试权限" });
    let each = language.pick(Text { en: "Tool", zh: "工具" });
    describe(&mut out, tools, each, (mark, testing), language);
    format!("{}\n", out.trim_end())
}
