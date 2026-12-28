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
        Kind::Model => ("text or table", "文字或表"),
        Kind::Out => ("table", "表"),
        Kind::Anything => ("", ""),
        Kind::More => ("any values", "任意个值"),
        Kind::Object(name) => return name,
    };
    language.pick(Text { en, zh })
}

fn call(function: &Function) -> String {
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

/// Fields that go together, such as x, y and z, are explained at the first of them.
fn table(out: &mut String, fields: &[Field], language: Language) {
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
    let maybe = language.pick(Text { en: ", may be left out", zh: "，可以不写" });
    for (names, field) in rows {
        let what = kind(field.kind, language);
        let maybe = if field.optional { maybe } else { "" };
        let what = format!("{what}{maybe}");
        let what = what.trim_start_matches([',', ' ', '，']);
        let text = language.pick(field.text);
        writeln!(out, "| {} | {what} | {text} |", names.join(" ")).expect("into memory");
    }
    out.push('\n');
}

/// All functions, in the order of the list, as Markdown without a title.
pub fn reference(language: Language) -> String {
    let mut out = String::new();
    let mut line = |text: std::fmt::Arguments| writeln!(out, "{text}").expect("into memory");
    let say = |en, zh| language.pick(Text { en, zh });
    let link = |f: &Function| f.path.replace([':', '.', '_'], "-");
    line(format_args!("| | |\n|---|---|"));
    for function in FUNCTIONS {
        // The first sentence.
        let text = language.pick(function.text);
        let end = text.find(['.', '。', '：', ':']).unwrap_or(text.len());
        let text = text[..end].trim();
        line(format_args!("| [`{}`](#{}) | {text} |", call(function), link(function)));
    }
    line(format_args!(""));
    for function in FUNCTIONS {
        line(format_args!("<a id=\"{}\"></a>\n### `{}`\n", link(function), call(function)));
        line(format_args!("{}\n", language.pick(function.text)));
        let mut told = String::new();
        if function.takes.iter().any(|f| !f.text.en.is_empty()) {
            table(&mut told, function.takes, language);
        }
        match function.gives {
            Gives::Nothing => {}
            Gives::One(what, text) => {
                let text = language.pick(text);
                let gives = say("Gives", "返回");
                let name = match what {
                    Kind::Object(name) => format!("`{name}`"),
                    other => kind(other, language).to_owned(),
                };
                let stop = say(". ", "。");
                let line = match (name.is_empty(), text.is_empty()) {
                    (true, _) => format!("{gives}{}{text}", say(": ", "：")),
                    (_, true) => format!("{gives} {name}{}", stop.trim_end()),
                    _ => format!("{gives} {name}{stop}{text}"),
                };
                told.push_str(&line);
                told.push('\n');
            }
            Gives::Fields(fields, text) => {
                let lead = say("Gives a table, ", "返回一张表，");
                let text = language.pick(text);
                writeln!(told, "{lead}{text}\n").expect("into memory");
                table(&mut told, fields, language);
            }
        }
        if !told.is_empty() {
            line(format_args!("{}\n", told.trim_end()));
        }
    }
    let mut after = String::new();
    for handed in HANDED {
        writeln!(after, "<a id=\"{0}\"></a>\n### `{0}`\n", handed.name).expect("into memory");
        table(&mut after, handed.fields, language);
    }
    writeln!(
        after,
        "<a id=\"values\"></a>\n### {}\n",
        say("Values in `plugin`", "`plugin` 里的值")
    )
    .expect("into memory");
    table(&mut after, VALUES, language);
    out.push_str(after.trim_end());
    out.push('\n');
    out
}
