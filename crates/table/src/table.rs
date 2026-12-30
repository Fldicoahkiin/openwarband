//! From text to tables.

use crate::{Problem, short};
use openwarband_words::{Words, say};
use std::{cell::Cell, collections::HashSet, ops::Range};

/// Bytes that a file may have.
pub const MOST_BYTES: usize = 1 << 20;
/// Tables within tables, and brackets within brackets.
pub const MOST_DEPTH: usize = 32;

#[derive(Clone, Debug, PartialEq)]
pub struct Value {
    pub line: u32,
    pub kind: Kind,
    /// Where it is written, in bytes. A sum is one value.
    pub at: Range<usize>,
    /// The least and the most that a number may be, once somebody has read it who knows.
    pub limits: Cell<Option<[f64; 2]>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Nothing,
    Truth(bool),
    Number(f64),
    Text(String),
    Table(Table),
}

/// Entries with a name, in the order of the file, and those without one. No name is there twice.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub named: Vec<(String, Value)>,
    pub listed: Vec<Value>,
}

impl Table {
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.named.iter().find(|(n, _)| n == name).map(|(_, value)| value)
    }
}

impl Value {
    fn new(line: u32, kind: Kind) -> Self {
        Self { line, kind, at: 0..0, limits: Cell::new(None) }
    }

    /// What it is, for a message.
    pub fn what(&self) -> String {
        let what = match &self.kind {
            Kind::Nothing => Words::same("nil"),
            Kind::Truth(truth) => Words::same(truth),
            Kind::Number(number) => say!("the number {number}", "数字 {number}"),
            Kind::Text(text) => {
                let text = short(text);
                say!("the text \"{text}\"", "文字 \"{text}\"")
            }
            Kind::Table(_) => say!("a table", "表"),
        };
        what.to_string()
    }
}

/// Reads the table of a file. The problem names no file.
pub fn parse(text: &str) -> Result<Table, Problem> {
    if text.len() > MOST_BYTES {
        let bytes = text.len();
        return Err(Problem::new(1, say!("the file has {bytes} bytes", "文件有 {bytes} 个字节"))
            .hint(say!("At most {MOST_BYTES} are read.", "最多读 {MOST_BYTES} 个。")));
    }
    // Some editors put a mark of the encoding at the start.
    let whole = text.len();
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut reader =
        Reader { rest: text, line: 1, token: Token::End, at: 1, whole, begins: 0, ended: 0 };
    reader.next()?;
    if reader.token == Token::Name("return") {
        reader.next()?;
    }
    if reader.token != Token::Sign('{') {
        let hint = say!("The file starts with `return {{`.", "文件以 `return {{` 开头。");
        return Err(reader.wrong(say!("a table", "表"), hint));
    }
    let table = reader.table(0)?;
    if reader.token != Token::End {
        let hint = say!("Only one table is read.", "一个文件只有一个表。");
        return Err(reader.wrong(say!("the end of the file", "文件结束"), hint));
    }
    Ok(table)
}

#[derive(Clone, Debug, PartialEq)]
enum Token<'a> {
    Name(&'a str),
    Text(String),
    Number(f64),
    Sign(char),
    End,
}

struct Reader<'a> {
    rest: &'a str,
    /// The line that `rest` starts on, and the one of `token`.
    line: u32,
    at: u32,
    token: Token<'a>,
    /// Bytes of the file, up to `token`, and up to the end of the token before it.
    whole: usize,
    begins: usize,
    ended: usize,
}

impl<'a> Reader<'a> {
    fn wrong(&self, wanted: Words, hint: Words) -> Problem {
        let found = match &self.token {
            Token::Name(name) => Words::same(format_args!("`{}`", short(name))),
            Token::Text(text) => Words::same(format_args!("\"{}\"", short(text))),
            Token::Number(number) => Words::same(number),
            Token::Sign(sign) => Words::same(format_args!("`{sign}`")),
            Token::End => say!("the end of the file", "文件结束"),
        };
        let what = say!(
            "expected {wanted}, found {found}",
            "这里应该是{wanted}，读到的是 {found}",
            wanted = wanted,
            found = found
        );
        Problem::new(self.at, what).hint(hint)
    }

    /// Goes past some bytes and counts their lines.
    fn skip(&mut self, bytes: usize) -> &'a str {
        note(bytes);
        let (passed, rest) = self.rest.split_at(bytes);
        self.line += passed.bytes().filter(|b| *b == b'\n').count() as u32;
        self.rest = rest;
        passed
    }

    /// The length of an opening long bracket, `[[` or `[==[`, that the rest starts with.
    fn long(&self) -> Option<usize> {
        let equals = self.rest.strip_prefix('[')?.bytes().take_while(|b| *b == b'=').count();
        note(equals);
        (self.rest.as_bytes().get(equals + 1) == Some(&b'[')).then_some(equals + 2)
    }

    /// Text in long brackets.
    fn long_text(&mut self, open: usize) -> Result<&'a str, Problem> {
        let start = self.line;
        let close = format!("]{}]", "=".repeat(open - 2));
        self.skip(open);
        let found = self.rest.find(&close);
        note(found.unwrap_or(self.rest.len()));
        let Some(length) = found else {
            let what = say!("a long bracket is never closed", "长括号没有结束");
            return Err(Problem::new(start, what)
                .hint(say!("Close it with `{close}`.", "用 `{close}` 结束它。")));
        };
        let text = self.skip(length);
        self.skip(close.len());
        Ok(text)
    }

    fn next(&mut self) -> Result<(), Problem> {
        self.ended = self.whole - self.rest.len();
        loop {
            let blank = self.rest.len() - self.rest.trim_start().len();
            self.skip(blank);
            if !self.rest.starts_with("--") {
                break;
            }
            self.skip(2);
            match self.long() {
                Some(open) => _ = self.long_text(open)?,
                None => _ = self.skip(self.rest.find('\n').unwrap_or(self.rest.len())),
            }
        }
        self.at = self.line;
        self.begins = self.whole - self.rest.len();
        let Some(first) = self.rest.chars().next() else {
            self.token = Token::End;
            return Ok(());
        };
        self.token = if first.is_ascii_digit()
            || first == '.' && self.rest[1..].starts_with(|c: char| c.is_ascii_digit())
        {
            self.number()?
        } else if first.is_alphabetic() || first == '_' {
            let end = self.rest.find(|c: char| !c.is_alphanumeric() && c != '_');
            Token::Name(self.skip(end.unwrap_or(self.rest.len())))
        } else if first == '"' || first == '\'' {
            self.text(first)?
        } else if let Some(open) = self.long() {
            let text = self.long_text(open)?;
            Token::Text(text.strip_prefix('\n').unwrap_or(text).to_owned())
        } else {
            self.skip(first.len_utf8());
            Token::Sign(first)
        };
        Ok(())
    }

    fn number(&mut self) -> Result<Token<'a>, Problem> {
        let hex = self.rest.starts_with("0x") || self.rest.starts_with("0X");
        let bytes = self.rest.as_bytes();
        let mut end = if hex { 2 } else { 0 };
        while let Some(b) = bytes.get(end) {
            let sign = !hex && matches!(b, b'+' | b'-') && matches!(bytes[end - 1], b'e' | b'E');
            if !(b.is_ascii_alphanumeric() || *b == b'.' || sign) {
                break;
            }
            end += 1;
        }
        let text = self.skip(end);
        let number = if hex {
            u64::from_str_radix(&text[2..], 16).ok().map(|n| n as f64)
        } else {
            text.parse::<f64>().ok()
        };
        match number.filter(|n| n.is_finite()) {
            Some(number) => Ok(Token::Number(number)),
            None => {
                let text = short(text);
                Err(Problem::new(self.at, say!("`{text}` is no number", "`{text}` 不是数字")))
            }
        }
    }

    fn text(&mut self, quote: char) -> Result<Token<'a>, Problem> {
        let mut out = String::new();
        let mut chars = self.rest.char_indices().skip(1);
        while let Some((at, c)) = chars.next() {
            match c {
                '\n' => break,
                '\\' => match chars.next().map(|(_, c)| c) {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some(c @ ('\\' | '"' | '\'')) => out.push(c),
                    other => {
                        let what = other.map_or(String::new(), |c| c.to_string());
                        let what = say!("a text has `\\{what}` in it", "文字里有 `\\{what}`");
                        return Err(Problem::new(self.at, what).hint(say!(
                            "Write a backslash as `\\\\`, or folders with `/`.",
                            "反斜杠写成 `\\\\`，文件夹用 `/` 隔开。"
                        )));
                    }
                },
                c if c == quote => {
                    self.skip(at + 1);
                    return Ok(Token::Text(out));
                }
                c => out.push(c),
            }
        }
        Err(Problem::new(self.at, say!("a text is never closed", "文字没有结束"))
            .hint(say!("It ends with {quote}.", "它以 {quote} 结束。")))
    }

    /// The entries up to the closing brace.
    fn table(&mut self, depth: usize) -> Result<Table, Problem> {
        let start = self.at;
        if depth >= MOST_DEPTH {
            return Err(Problem::new(
                start,
                say!("more than {MOST_DEPTH} tables in each other", "表套了超过 {MOST_DEPTH} 层"),
            ));
        }
        self.next()?;
        let mut table = Table::default();
        let mut names = HashSet::new();
        while self.token != Token::Sign('}') {
            if self.token == Token::End {
                return Err(Problem::new(start, say!("a table is never closed", "表没有结束"))
                    .hint(say!(
                        "Each `{{` needs a `}}`. The line is that of the `{{`.",
                        "每个 `{{` 都要有一个 `}}`。这里写的是 `{{` 所在的行。"
                    )));
            }
            let line = self.at;
            let name = self.key(depth)?;
            let value = self.sum(depth)?;
            match name {
                Some(name) if !names.insert(name.clone()) => {
                    let name = short(&name);
                    return Err(Problem::new(
                        line,
                        say!("`{name}` is there twice", "`{name}` 写了两次"),
                    )
                    .hint(say!("Keep one of them.", "留下一个。")));
                }
                Some(name) => table.named.push((name, value)),
                None => table.listed.push(value),
            }
            match self.token {
                Token::Sign(',' | ';') => self.next()?,
                Token::Sign('}') | Token::End => {}
                _ => {
                    let hint = say!("Entries are separated by commas.", "每一项之间用逗号隔开。");
                    return Err(self.wrong(say!("a comma or `}}`", "逗号或 `}}`"), hint));
                }
            }
        }
        self.next()?;
        Ok(table)
    }

    /// `name =` or `["name"] =`, if the next entry has one.
    fn key(&mut self, depth: usize) -> Result<Option<String>, Problem> {
        let hint = say!("A name is followed by `=` and a value.", "名字后面是 `=` 和一个值。");
        if let Token::Name(name) = self.token
            && !matches!(name, "true" | "false" | "nil")
        {
            self.next()?;
            if self.token != Token::Sign('=') {
                let name = short(name);
                let what = say!("`{name}` stands alone", "`{name}` 单独写在那里");
                return Err(Problem::new(self.at, what).hint(say!(
                    "Write `name = value`, or put a text between quotes.",
                    "写成 `名字 = 值`，文字要放在引号里。"
                )));
            }
            self.next()?;
            return Ok(Some(name.to_owned()));
        }
        if self.token != Token::Sign('[') {
            return Ok(None);
        }
        self.next()?;
        let key = self.sum(depth + 1)?;
        let Kind::Text(name) = key.kind else {
            let key_is = key.what();
            let what = say!("{key_is} is no name", "{key_is}不能当名字");
            return Err(Problem::new(key.line, what));
        };
        for sign in [']', '='] {
            if self.token != Token::Sign(sign) {
                return Err(self.wrong(Words::same(format_args!("`{sign}`")), hint));
            }
            self.next()?;
        }
        Ok(Some(name))
    }

    fn sum(&mut self, depth: usize) -> Result<Value, Problem> {
        let begins = self.begins;
        let mut left = self.product(depth)?;
        while let Token::Sign(sign @ ('+' | '-')) = self.token {
            self.next()?;
            let right = self.product(depth)?;
            left = calculate(left, sign, &right)?;
        }
        left.at = begins..self.ended;
        Ok(left)
    }

    fn product(&mut self, depth: usize) -> Result<Value, Problem> {
        let mut left = self.single(depth)?;
        while let Token::Sign(sign @ ('*' | '/')) = self.token {
            self.next()?;
            let right = self.single(depth)?;
            left = calculate(left, sign, &right)?;
        }
        Ok(left)
    }

    fn single(&mut self, depth: usize) -> Result<Value, Problem> {
        let line = self.at;
        if depth >= MOST_DEPTH {
            return Err(Problem::new(
                line,
                say!(
                    "more than {MOST_DEPTH} brackets in each other",
                    "括号套了超过 {MOST_DEPTH} 层"
                ),
            ));
        }
        let kind = match std::mem::replace(&mut self.token, Token::End) {
            Token::Number(number) => Kind::Number(number),
            Token::Text(text) => Kind::Text(text),
            Token::Name("true") => Kind::Truth(true),
            Token::Name("false") => Kind::Truth(false),
            Token::Name("nil") => Kind::Nothing,
            Token::Sign('{') => {
                return Ok(Value::new(line, Kind::Table(self.table(depth + 1)?)));
            }
            Token::Sign('-') => {
                self.next()?;
                let value = self.single(depth + 1)?;
                return calculate(Value::new(line, Kind::Number(0.0)), '-', &value);
            }
            Token::Sign('(') => {
                self.next()?;
                let value = self.sum(depth + 1)?;
                if self.token != Token::Sign(')') {
                    let hint = say!("Each `(` needs a `)`.", "每个 `(` 都要有一个 `)`。");
                    return Err(self.wrong(Words::same("`)`"), hint));
                }
                self.next()?;
                return Ok(value);
            }
            token => {
                self.token = token;
                let hint = say!(
                    "A value is a number, a text between quotes, true, false or a table.",
                    "值是数字、引号里的文字、true、false 或表。"
                );
                return Err(self.wrong(say!("a value", "值"), hint));
            }
        };
        self.next()?;
        Ok(Value::new(line, kind))
    }
}

#[cfg(test)]
thread_local! {
    /// Bytes that have been looked at, some of them more than once.
    static LOOKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Takes note of how many bytes are looked at. Only tests want to know.
fn note(bytes: usize) {
    #[cfg(test)]
    LOOKED.set(LOOKED.get() + bytes);
    #[cfg(not(test))]
    let _ = bytes;
}

fn calculate(left: Value, sign: char, right: &Value) -> Result<Value, Problem> {
    let number = |value: &Value| match value.kind {
        Kind::Number(number) => Ok(number),
        _ => {
            let what = value.what();
            Err(Problem::new(
                value.line,
                say!("cannot calculate with {what}", "不能用{what}来计算"),
            ))
        }
    };
    let (a, b) = (number(&left)?, number(right)?);
    let out = match sign {
        '+' => a + b,
        '-' => a - b,
        '*' => a * b,
        _ => a / b,
    };
    if !out.is_finite() {
        let what = say!("{a} {sign} {b} is no number", "{a} {sign} {b} 算不出数字");
        return Err(Problem::new(right.line, what));
    }
    Ok(Value::new(left.line, Kind::Number(out)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(text: &str) -> f64 {
        let table = parse(&format!("return {{ x = {text} }}")).unwrap();
        let Kind::Number(number) = table.get("x").unwrap().kind else { panic!("{text}") };
        number
    }

    fn error(text: &str) -> (u32, String) {
        let problem = parse(text).unwrap_err();
        (problem.line, problem.what)
    }

    #[test]
    fn values_have_their_kind_and_line() {
        let text = "-- first\nreturn {\n\ta = 'x', [\"b c\"] = true;\n\t{ 1, 2 }, --[[ two\nlines ]] nil,\n}";
        let table = parse(text).unwrap();
        assert_eq!(table.get("a").unwrap().kind, Kind::Text("x".into()));
        assert_eq!((table.get("b c").unwrap().line, table.listed[0].line), (3, 4));
        assert_eq!((table.listed.len(), table.listed[1].line), (2, 5));
        assert!(parse("\u{feff}return {}\r\n").is_ok());
    }

    #[test]
    fn numbers_can_be_calculated() {
        assert_eq!(number("40 / 60"), 40.0 / 60.0);
        assert_eq!(number("-(1 + 2) * 3 - -4"), -5.0);
        assert_eq!(number("1.5e-3 + .5 + 0x10"), 16.5015);
    }

    #[test]
    fn mistakes_name_their_line() {
        assert_eq!(error("return {\n\ta = 1\n\tb = 2\n}").0, 3);
        assert_eq!(error("return { a = 1,\n a = 2 }"), (2, "`a` is there twice".into()));
        assert_eq!(error("return { x = 1 / 0 }").1, "1 / 0 is no number");
        assert_eq!(error("return { play = walk }").1, "expected a value, found `walk`");
        assert_eq!(error("return { x = f(1) }").0, 1);
        assert_eq!(error("").1, "expected a table, found the end of the file");
    }

    #[test]
    fn what_is_never_closed_is_found_at_its_start() {
        assert_eq!(error("return {\n\n{ 1, 2 }"), (1, "a table is never closed".into()));
        assert_eq!(error("return {\n x = \"open\n}"), (2, "a text is never closed".into()));
        assert_eq!(
            error("return {\n [==[ ]] ]=]\n}"),
            (2, "a long bracket is never closed".into())
        );
        assert_eq!(error("return {\n --[[ }"), (2, "a long bracket is never closed".into()));
        assert_eq!(error("return { x = (1 + 2 }").1, "expected `)`, found `}`");
    }

    #[test]
    fn depth_and_length_have_an_end() {
        let endless = [
            "{".repeat(500_000),
            format!("return {{ x = {}", "(".repeat(500_000)),
            format!("return {{ x = {} 1 }}", "- ".repeat(500_000)),
            format!("return {{ {}", "[".repeat(500_000)),
            format!("return {{ {}", "[(".repeat(250_000)),
            "[=".repeat(300_000),
            "[====".repeat(200_000),
            format!("return {{ x = {}", "1 + ".repeat(200_000)),
            format!("return {{ x = '{}", "\\'".repeat(400_000)),
        ];
        for text in endless {
            LOOKED.set(0);
            assert!(parse(&text).is_err());
            assert!(LOOKED.get() <= 3 * text.len(), "{}: {}", short(&text), LOOKED.get());
        }
        assert!(error(&" ".repeat(MOST_BYTES + 1)).1.contains("bytes"));
    }

    #[test]
    fn a_long_file_is_read_whole() {
        let table = parse(&format!("return {{ {} }}", "{ 1, 'a' },\n".repeat(80_000))).unwrap();
        assert_eq!((table.listed.len(), table.listed[79_999].line), (80_000, 80_000));
    }

    #[test]
    fn random_damage_gives_a_table_or_a_problem() {
        let whole = "return { a = 1.5e3, b = { 'x', \"y\\n\", [[ z ]] }, ['c d'] = -(2 / 3) * .5, -- é\n e = nil; }";
        let signs: Vec<char> = "{}[]()=,;-'\"\\\n0x.eé/ ".chars().collect();
        let mut random = 1u64;
        let mut next = |most: usize| {
            random = random
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (random >> 33) as usize % most
        };
        for _ in 0..50_000 {
            let mut text: Vec<char> = whole.chars().collect();
            for _ in 0..=next(4) {
                let at = next(text.len());
                match next(3) {
                    0 => _ = text.remove(at),
                    1 => text.insert(at, signs[next(signs.len())]),
                    _ => text[at] = signs[next(signs.len())],
                }
            }
            let lines = text.iter().filter(|c| **c == '\n').count() as u32 + 1;
            if let Err(problem) = parse(&text.iter().collect::<String>()) {
                assert!((1..=lines).contains(&problem.line), "{problem}");
            }
        }
    }
}
