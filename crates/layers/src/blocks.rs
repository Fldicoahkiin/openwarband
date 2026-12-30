//! Operations as authors write them: `{ "troop_add_gold", "trp_player", 100 }`, in the names of the module
//! system.

use crate::{
    change::{Done, plain, spoken},
    tables::Tables,
    things::{self, QUICK_STRINGS},
};
use openwarband_module::{Block, Row, Text, Value as Cell};
use openwarband_script::{Operation, named, operation, operations};
use openwarband_table::{Kind, Problem, Table, Value, meant};
use openwarband_words::say;
use std::collections::BTreeMap;

pub const NOT: u32 = 0x8000_0000;
pub const OR: u32 = 0x4000_0000;

const REGISTER: u8 = 1;
const GLOBAL: u8 = 2;
const LOCAL: u8 = 17;

const VARIABLES: [&str; 3] = ["variables.txt", "variables", "name"];

/// Values of one operation. The files have room for no more.
const MOST_VALUES: usize = 16;

fn tagged(tag: u8, number: usize) -> i64 {
    i64::from(tag) << 56 | number as i64
}

fn tag(value: i64) -> u8 {
    (value >> 56) as u8
}

fn number(value: i64) -> i64 {
    value & 0x00ff_ffff_ffff_ffff
}

/// The local variables of the operations that somebody puts into a block.
#[derive(Default)]
pub struct Locals {
    names: BTreeMap<String, Local>,
    /// How many the block has already.
    first: usize,
}

struct Local {
    number: usize,
    /// It gets a value somewhere.
    written: bool,
    /// Where it is read first.
    read: Option<u32>,
}

impl Locals {
    /// Behind those that a block has.
    pub fn behind(block: &Block) -> Self {
        let used =
            block.iter().flat_map(|(_, values)| values).filter(|value| tag(**value) == LOCAL);
        let first = used.map(|value| number(*value) as usize + 1).max().unwrap_or(0);
        Self { names: BTreeMap::new(), first }
    }

    fn place(&mut self, name: &str, written: bool, line: u32) -> i64 {
        let next = self.first + self.names.len();
        let new = || Local { number: next, written: false, read: None };
        let local = self.names.entry(name.to_owned()).or_insert_with(new);
        local.written |= written;
        if !written {
            local.read.get_or_insert(line);
        }
        tagged(LOCAL, local.number)
    }

    /// A local variable that never gets a value is a slip.
    pub fn check(&self) -> Result<(), Problem> {
        let lost = self.names.iter().find(|(_, local)| !local.written && local.read.is_some());
        let Some((name, local)) = lost else { return Ok(()) };
        let known = self.names.iter().filter(|(_, local)| local.written).map(|(name, _)| &**name);
        let what = say!(
            "the local variable `:{name}` never gets a value",
            "局部变量 `:{name}` 一直没有得到值"
        );
        Err(Problem::new(local.read.unwrap_or(0), what).hint(meant(name, known)))
    }
}

/// Reads a list of operations. Those that come between others have to end all that they begin. A whole script need
/// not: the engine ends what is open, and there are modules that count on it.
pub fn read(
    tables: &mut Tables,
    list: &[Value],
    whole: bool,
    locals: &mut Locals,
    done: &mut Done,
) -> Result<Block, Problem> {
    let mut block = Block::default();
    let mut open: Vec<u32> = vec![];
    for value in list {
        let (line, head, values) = match &value.kind {
            Kind::Text(name) => (value.line, name, &[][..]),
            Kind::Table(table) if table.named.is_empty() => match table.listed.split_first() {
                Some((Value { line, kind: Kind::Text(name), .. }, values)) => (*line, name, values),
                _ => return Err(no_operation(value)),
            },
            _ => return Err(no_operation(value)),
        };
        let (code, known) = head_of(head, line)?;
        match known.name {
            "try_begin" => open.push(line),
            name if name.starts_with("try_for_") => open.push(line),
            "try_end" if open.pop().is_none() => {
                let what = say!("this `try_end` ends nothing", "这个 `try_end` 前面没有开头");
                let problem = Problem::new(line, what);
                if !whole {
                    return Err(problem);
                }
                done.notes.push(problem.to_string());
            }
            _ => {}
        }
        let needed = known.takes.iter().filter(|taken| !taken.optional).count();
        let count = values.len();
        if count < needed || count > MOST_VALUES {
            let (name, takes) = (known.name, usage(known));
            let what = say!(
                "`{name}` takes other values than these {count}",
                "`{name}` 要的参数和这 {count} 个对不上"
            );
            let hint = say!("Write `{takes}`.", "写成 `{takes}`。");
            let problem = Problem::new(line, what).hint(hint);
            if count > MOST_VALUES {
                return Err(problem);
            }
            // The original's own scripts leave some out here and there, and the engine takes that.
            done.notes.push(problem.to_string());
        }
        let mut read = Vec::with_capacity(count);
        for (at, value) in values.iter().enumerate() {
            let written = known.takes.get(at).is_some_and(|taken| taken.written);
            read.push(operand(tables, value, written, locals, done)?);
        }
        block.push(code, read);
    }
    match open.pop() {
        None => Ok(block),
        Some(line) => {
            let what = say!("this never ends", "这里开了头，没有结束");
            let hint = say!("Put `\"try_end\"` behind it.", "在后面加上 `\"try_end\"`。");
            let problem = Problem::new(line, what).hint(hint);
            if !whole {
                return Err(problem);
            }
            done.notes.push(problem.to_string());
            Ok(block)
        }
    }
}

fn no_operation(value: &Value) -> Problem {
    let what = value.what();
    let what = say!("{what} is no operation", "{what}不是操作");
    Problem::new(value.line, what).hint(say!(
        "Write it like `{{ \"troop_add_gold\", \"trp_player\", 100 }}`.",
        "写成 `{{ \"troop_add_gold\", \"trp_player\", 100 }}` 这样。"
    ))
}

/// What an operation takes, as somebody would write it.
fn usage(operation: &Operation) -> String {
    let taken: Vec<_> = (operation.takes.iter())
        .map(|taken| if taken.optional { format!("[{}]", taken.name) } else { taken.name.into() })
        .collect();
    let mut all = vec![format!("\"{}\"", operation.name)];
    all.extend(taken);
    format!("{{ {} }}", all.join(", "))
}

/// The code of an operation with the signs in front of it, such as `neg|eq`.
fn head_of(text: &str, line: u32) -> Result<(u32, &'static Operation), Problem> {
    let mut parts = text.split('|').map(str::trim).rev();
    let name = parts.next().unwrap_or_default();
    let known = named(name).ok_or_else(|| {
        let what = say!("there is no operation `{name}`", "没有叫 `{name}` 的操作");
        // The nearest of all of them, since `meant` looks at a thousand names.
        let start: String = name.chars().take(3).collect();
        let near = operations().iter().map(|known| known.name).filter(|n| n.contains(&start));
        Problem::new(line, what).hint(meant(name, near))
    })?;
    let mut code = known.code;
    for sign in parts {
        code |= match sign {
            "neg" => NOT,
            "this_or_next" => OR,
            _ => {
                let what = say!(
                    "only `neg` and `this_or_next` can stand in front of an operation, not `{sign}`",
                    "操作前面只能写 `neg` 和 `this_or_next`，不能写 `{sign}`"
                );
                return Err(Problem::new(line, what));
            }
        };
    }
    Ok((code, known))
}

fn operand(
    tables: &mut Tables,
    value: &Value,
    written: bool,
    locals: &mut Locals,
    done: &mut Done,
) -> Result<i64, Problem> {
    let line = value.line;
    let text = match &value.kind {
        Kind::Text(text) => text,
        Kind::Truth(truth) => return Ok((*truth).into()),
        Kind::Number(number) if number.fract() == 0.0 && number.abs() < 9e15 => {
            return Ok(*number as i64);
        }
        Kind::Number(number) => {
            let what = say!(
                "scripts only know whole numbers, not {number}",
                "脚本只认整数，不认 {number}"
            );
            return Err(Problem::new(line, what).hint(say!(
                "Multiply it by the fixed point multiplier, which is mostly 100. Write a very large one between quotes.",
                "先乘上 fixed point multiplier，通常是 100。很大的数写在引号里。"
            )));
        }
        Kind::Table(table) if table.listed.is_empty() && !table.named.is_empty() => {
            // Each may have the sign that a text alone has.
            let bare = |text: String| text.strip_prefix('@').map(str::to_owned).unwrap_or(text);
            let texts: Vec<_> = (languages(value, table)?.into_iter())
                .map(|(language, text)| (language, bare(text)))
                .collect();
            let usual = texts.iter().find(|(language, _)| language == "en").unwrap_or(&texts[0]);
            let (number, id) = quick_string(tables, &usual.1)?;
            for (language, text) in &texts {
                done.texts.push((Some(language.clone()), id.clone(), text.clone()));
            }
            return Ok(number);
        }
        _ => {
            let what = value.what();
            return Err(Problem::new(line, say!("{what} is no value", "{what}不能当参数")));
        }
    };
    let name_of = |rest: &str| match rest.trim().is_empty() || rest.contains(char::is_whitespace) {
        true => Err(Problem::new(line, say!("`{text}` is no name", "`{text}` 不是名称"))),
        false => Ok(rest.to_owned()),
    };
    if let Some(name) = text.strip_prefix(':') {
        return Ok(locals.place(&name_of(name)?, written, line));
    }
    if let Some(name) = text.strip_prefix('$') {
        // A module may have odd names. New ones may not.
        let [file, list, field] = VARIABLES;
        let known = tables.table(file)?.rows(list).iter();
        if !known.filter_map(|row| row.text(field)).any(|own| own.is(name)) {
            name_of(name)?;
        }
        let (at, new) = variable(tables, name)?;
        if new {
            let note = say!("`${name}` is a new global variable", "`${name}` 是新的全局变量");
            done.notes.push(note.to_string());
        }
        return Ok(tagged(GLOBAL, at));
    }
    if let Some(text) = text.strip_prefix('@') {
        return Ok(quick_string(tables, text)?.0);
    }
    let after = |start: &str| text.strip_prefix(start)?.parse::<u8>().ok().map(usize::from);
    if let Some(at) = after("reg") {
        return Ok(tagged(REGISTER, at));
    }
    if let Some(at) = after("pos").or_else(|| after("s")).or_else(|| after("fp")) {
        return Ok(at as i64);
    }
    if let Some((kind, at)) = thing(tables, text, line)? {
        return Ok(tagged(kind.tag, at));
    }
    expression(tables, text, line).and_then(|number| {
        i64::try_from(number)
            .or_else(|_| u64::try_from(number).map(|bits| bits as i64))
            .map_err(|_| Problem::new(line, say!("`{text}` is too large", "`{text}` 太大")))
    })
}

/// A text in several languages: the names of their folders in `languages`, and what it says.
pub fn languages(value: &Value, table: &Table) -> Result<Vec<(String, String)>, Problem> {
    let mut texts = vec![];
    for (language, value) in &table.named {
        let good = |c: char| c.is_ascii_lowercase() || c == '_';
        if language.is_empty() || language.len() > 8 || !language.chars().all(good) {
            let what = say!("`{language}` is no language", "`{language}` 不是语言");
            return Err(Problem::new(value.line, what).hint(say!(
                "Write the name of a folder in `languages`, such as `en` or `de`, or `zh`.",
                "写 `languages` 里文件夹的名称，例如 `en`、`de`，中文写 `zh`。"
            )));
        }
        let Kind::Text(text) = &value.kind else {
            let is = value.what();
            let what = say!("this has to be a text, not {is}", "这里要文字，不能是{is}");
            return Err(Problem::new(value.line, what));
        };
        // The folder of the game for Chinese.
        let folder = if language == "zh" { "cns" } else { language };
        texts.push((folder.to_owned(), spoken(&plain(text))));
    }
    if texts.is_empty() {
        let what = say!("no text is there", "没有写文字");
        return Err(Problem::new(value.line, what).hint(say!(
            "Write `{{ en = \"Sword\", zh = \"剑\" }}`.",
            "写成 `{{ en = \"Sword\", zh = \"剑\" }}`。"
        )));
    }
    Ok(texts)
}

/// The place of a global variable. True if it was not there.
pub fn variable(tables: &mut Tables, name: &str) -> Result<(usize, bool), Problem> {
    let (at, new) = tables.line(VARIABLES, name)?;
    if new && tables.has("variable_uses.txt") {
        let row = Row(vec![("uses", Cell::Whole(1))]);
        tables.append("variable_uses.txt", "variables", row)?;
    }
    Ok((at, new))
}

/// A thing by its name, if the text begins like one.
pub fn thing(
    tables: &mut Tables,
    name: &str,
    line: u32,
) -> Result<Option<(&'static things::Kind, usize)>, Problem> {
    if name.contains('|') || things::constant(name).is_some() {
        return Ok(None);
    }
    let mut wrong = None;
    for kind in things::kinds_of(name) {
        let id = kind.written(name).expect("it is one of them");
        if let Some(at) = tables.find(kind, &id)? {
            return Ok(Some((kind, at)));
        }
        wrong = Some(kind);
    }
    let Some(kind) = wrong else { return Ok(None) };
    Err(missing(tables, kind, name, line)?)
}

/// What to say about a name that the module does not have.
pub fn missing(
    tables: &mut Tables,
    kind: &'static things::Kind,
    name: &str,
    line: u32,
) -> Result<Problem, Problem> {
    let file = kind.file;
    let what =
        say!("there is no `{name}` in `{file}` of the module", "模组的 `{file}` 里没有 `{name}`");
    let names = tables.names(kind)?;
    // Those that share a part of the name, since only a thousand are compared.
    let bare = name.strip_prefix(kind.prefix).unwrap_or(name);
    let part: String = bare.chars().take(4).collect();
    let mut near: Vec<_> = names.iter().map(String::as_str).filter(|n| n.contains(&part)).collect();
    if near.is_empty() {
        near = names.iter().map(String::as_str).collect();
    }
    Ok(Problem::new(line, what).hint(meant(name, near)))
}

/// Numbers and names with `|` between them, for flags.
pub fn expression(tables: &mut Tables, text: &str, line: u32) -> Result<i128, Problem> {
    let mut all: Option<i128> = None;
    for part in text.split('|').map(str::trim) {
        let number = match things::whole(part).or_else(|| things::constant(part)) {
            Some(number) => number,
            None => match thing(tables, part, line)? {
                Some((_, at)) => at as i128,
                None => {
                    let what = say!("nothing is called `{part}`", "没有叫 `{part}` 的东西");
                    let start: String = part.chars().take(6).collect();
                    let near = things::constants().filter(|name| name.starts_with(&start));
                    let mut near: Vec<_> = near.collect();
                    near.sort_unstable();
                    let hint = match near.is_empty() {
                        true => say!(
                            "Names begin with what they are, such as `itm_` and `trp_`.",
                            "名称开头写明是哪一类，例如 `itm_` 和 `trp_`。"
                        )
                        .to_string(),
                        false => meant(part, near),
                    };
                    return Err(Problem::new(line, what).hint(hint));
                }
            },
        };
        all = Some(match all {
            None => number,
            Some(all) if all >= 0 && number >= 0 => all | number,
            Some(_) => {
                let what = say!(
                    "`{text}` joins a negative number with another one",
                    "`{text}` 把负数和别的数合在一起了"
                );
                return Err(Problem::new(line, what));
            }
        });
    }
    Ok(all.unwrap_or(0))
}

/// A text for one operation. The module system gives it a name of up to its first 20 letters, and of more if
/// another text has that already. The answer is its value and its name.
fn quick_string(tables: &mut Tables, text: &str) -> Result<(i64, String), Problem> {
    let text = plain(text);
    let name: String = (text.chars())
        .filter(|c| !matches!(c, ',' | '|'))
        .map(|c| if matches!(c, '\'' | '`' | '(' | ')' | '-') { '_' } else { c })
        .collect();
    let kind = QUICK_STRINGS;
    let length = name.chars().count();
    let ends = (20.min(length)..=length).map(|end| name.chars().take(end).collect::<String>());
    let more = (1..).map(|number| format!("{name}{number}"));
    for name in ends.chain(more) {
        let id = format!("qstr_{name}");
        match tables.find(kind, &id)? {
            Some(at) => {
                let row = tables.row(kind.file, kind.list, at)?;
                if row.text("text").is_some_and(|own| own.is(&text)) {
                    return Ok((tagged(kind.tag, at), id));
                }
            }
            None => {
                let row = Row(vec![
                    ("id", Cell::Text(Text::from(&*id))),
                    ("text", Cell::Text(Text::from(&*text))),
                ]);
                return Ok((tagged(kind.tag, tables.append(kind.file, kind.list, row)?), id));
            }
        }
    }
    unreachable!("there is always another number")
}

/// Operations as text, one after the other, in the way in which authors write them.
pub fn show(tables: &mut Tables, block: &Block) -> Vec<String> {
    let line = |(code, values): (u32, &[i64])| {
        let mut name = String::new();
        if code & OR != 0 {
            name += "this_or_next|";
        }
        if code & NOT != 0 {
            name += "neg|";
        }
        let bare = code & !(NOT | OR);
        match operation(bare) {
            Some(known) => name += known.name,
            None => name += &bare.to_string(),
        }
        if values.is_empty() {
            return format!("\"{name}\"");
        }
        let values: Vec<_> = values.iter().map(|value| value_of(tables, *value)).collect();
        format!("{{ \"{name}\", {} }}", values.join(", "))
    };
    block.iter().map(line).collect()
}

fn value_of(tables: &mut Tables, value: i64) -> String {
    let (tag, at) = (tag(value), number(value));
    let known = match tag {
        REGISTER => Some(format!("reg{at}")),
        LOCAL => Some(format!(":{at}")),
        GLOBAL => {
            let [file, list, field] = VARIABLES;
            let row = tables.table(file).ok().and_then(|table| table.rows(list).get(at as usize));
            row.and_then(|row| row.text(field)).map(|name| format!("${}", name.show()))
        }
        _ if tag == QUICK_STRINGS.tag => {
            let kind = QUICK_STRINGS;
            let row = tables.table(kind.file).ok();
            let row = row.and_then(|table| table.rows(kind.list).get(at as usize));
            row.and_then(|row| row.text("text")).map(|text| format!("@{}", text.show()))
        }
        _ => things::of_tag(tag).and_then(|kind| tables.name(kind, at)),
    };
    match known {
        Some(name) => format!("{name:?}"),
        // Beyond this, numbers in the files of authors are not exact.
        None if value.unsigned_abs() >= 1 << 53 => format!("\"{value}\""),
        None => value.to_string(),
    }
}
