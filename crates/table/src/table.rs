//! From text to tables.

use crate::{Problem, short};
use std::collections::HashSet;

/// Bytes that a file may have.
pub const MOST_BYTES: usize = 1 << 20;
/// Tables within tables, and brackets within brackets.
pub const MOST_DEPTH: usize = 32;

#[derive(Clone, Debug, PartialEq)]
pub struct Value {
    pub line: u32,
    pub kind: Kind,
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
    /// What it is, for a message.
    pub fn what(&self) -> String {
        match &self.kind {
            Kind::Nothing => "nil".into(),
            Kind::Truth(truth) => truth.to_string(),
            Kind::Number(number) => format!("the number {number}"),
            Kind::Text(text) => format!("the text \"{}\"", short(text)),
            Kind::Table(_) => "a table".into(),
        }
    }
}

/// Reads the table of a file. The problem names no file.
pub fn parse(text: &str) -> Result<Table, Problem> {
    if text.len() > MOST_BYTES {
        return Err(Problem::new(1, format!("the file has {} bytes", text.len()))
            .hint(format!("At most {MOST_BYTES} are read.")));
    }
    // Some editors put a mark of the encoding at the start.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut reader = Reader { rest: text, line: 1, token: Token::End, at: 1 };
    reader.next()?;
    if reader.token == Token::Name("return") {
        reader.next()?;
    }
    if reader.token != Token::Sign('{') {
        return Err(reader.wrong("a table", "The file starts with `return {`."));
    }
    let table = reader.table(0)?;
    if reader.token != Token::End {
        return Err(reader.wrong("the end of the file", "Only one table is read."));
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
}

impl<'a> Reader<'a> {
    fn wrong(&self, wanted: &str, hint: &str) -> Problem {
        let found = match &self.token {
            Token::Name(name) => format!("`{}`", short(name)),
            Token::Text(text) => format!("\"{}\"", short(text)),
            Token::Number(number) => number.to_string(),
            Token::Sign(sign) => format!("`{sign}`"),
            Token::End => "the end of the file".into(),
        };
        Problem::new(self.at, format!("expected {wanted}, found {found}")).hint(hint)
    }

    /// Goes past some bytes and counts their lines.
    fn skip(&mut self, bytes: usize) -> &'a str {
        let (passed, rest) = self.rest.split_at(bytes);
        self.line += passed.bytes().filter(|b| *b == b'\n').count() as u32;
        self.rest = rest;
        passed
    }

    /// The length of an opening long bracket, `[[` or `[==[`, that the rest starts with.
    fn long(&self) -> Option<usize> {
        let equals = self.rest.strip_prefix('[')?.bytes().take_while(|b| *b == b'=').count();
        (self.rest.as_bytes().get(equals + 1) == Some(&b'[')).then_some(equals + 2)
    }

    /// Text in long brackets.
    fn long_text(&mut self, open: usize) -> Result<&'a str, Problem> {
        let start = self.line;
        let close = format!("]{}]", "=".repeat(open - 2));
        self.skip(open);
        let Some(length) = self.rest.find(&close) else {
            return Err(Problem::new(start, "a long bracket is never closed")
                .hint(format!("Close it with `{close}`.")));
        };
        let text = self.skip(length);
        self.skip(close.len());
        Ok(text)
    }

    fn next(&mut self) -> Result<(), Problem> {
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
            None => Err(Problem::new(self.at, format!("`{}` is no number", short(text)))),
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
                        return Err(Problem::new(self.at, format!("a text has `\\{what}` in it"))
                            .hint("Write a backslash as `\\\\`, or folders with `/`."));
                    }
                },
                c if c == quote => {
                    self.skip(at + 1);
                    return Ok(Token::Text(out));
                }
                c => out.push(c),
            }
        }
        Err(Problem::new(self.at, "a text is never closed").hint(format!("It ends with {quote}.")))
    }

    /// The entries up to the closing brace.
    fn table(&mut self, depth: usize) -> Result<Table, Problem> {
        let start = self.at;
        if depth >= MOST_DEPTH {
            return Err(Problem::new(
                start,
                format!("more than {MOST_DEPTH} tables in each other"),
            ));
        }
        self.next()?;
        let mut table = Table::default();
        let mut names = HashSet::new();
        while self.token != Token::Sign('}') {
            if self.token == Token::End {
                return Err(Problem::new(start, "a table is never closed")
                    .hint("Each `{` needs a `}`. The line is that of the `{`."));
            }
            let line = self.at;
            let name = self.key(depth)?;
            let value = self.sum(depth)?;
            match name {
                Some(name) if !names.insert(name.clone()) => {
                    return Err(Problem::new(line, format!("`{}` is there twice", short(&name)))
                        .hint("Keep one of them."));
                }
                Some(name) => table.named.push((name, value)),
                None => table.listed.push(value),
            }
            match self.token {
                Token::Sign(',' | ';') => self.next()?,
                Token::Sign('}') | Token::End => {}
                _ => return Err(self.wrong("a comma or `}`", "Entries are separated by commas.")),
            }
        }
        self.next()?;
        Ok(table)
    }

    /// `name =` or `["name"] =`, if the next entry has one.
    fn key(&mut self, depth: usize) -> Result<Option<String>, Problem> {
        let hint = "A name is followed by `=` and a value.";
        if let Token::Name(name) = self.token
            && !matches!(name, "true" | "false" | "nil")
        {
            self.next()?;
            if self.token != Token::Sign('=') {
                let what = format!("`{}` stands alone", short(name));
                return Err(Problem::new(self.at, what)
                    .hint("Write `name = value`, or put a text between quotes."));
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
            return Err(Problem::new(key.line, format!("{} is no name", key.what())));
        };
        for sign in [']', '='] {
            if self.token != Token::Sign(sign) {
                return Err(self.wrong(&format!("`{sign}`"), hint));
            }
            self.next()?;
        }
        Ok(Some(name))
    }

    fn sum(&mut self, depth: usize) -> Result<Value, Problem> {
        let mut left = self.product(depth)?;
        while let Token::Sign(sign @ ('+' | '-')) = self.token {
            self.next()?;
            let right = self.product(depth)?;
            left = calculate(left, sign, &right)?;
        }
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
                format!("more than {MOST_DEPTH} brackets in each other"),
            ));
        }
        let kind = match std::mem::replace(&mut self.token, Token::End) {
            Token::Number(number) => Kind::Number(number),
            Token::Text(text) => Kind::Text(text),
            Token::Name("true") => Kind::Truth(true),
            Token::Name("false") => Kind::Truth(false),
            Token::Name("nil") => Kind::Nothing,
            Token::Sign('{') => {
                return Ok(Value { line, kind: Kind::Table(self.table(depth + 1)?) });
            }
            Token::Sign('-') => {
                self.next()?;
                let value = self.single(depth + 1)?;
                return calculate(Value { line, kind: Kind::Number(0.0) }, '-', &value);
            }
            Token::Sign('(') => {
                self.next()?;
                let value = self.sum(depth + 1)?;
                if self.token != Token::Sign(')') {
                    return Err(self.wrong("`)`", "Each `(` needs a `)`."));
                }
                self.next()?;
                return Ok(value);
            }
            token => {
                self.token = token;
                let hint = "A value is a number, a text between quotes, true, false or a table.";
                return Err(self.wrong("a value", hint));
            }
        };
        self.next()?;
        Ok(Value { line, kind })
    }
}

fn calculate(left: Value, sign: char, right: &Value) -> Result<Value, Problem> {
    let number = |value: &Value| match value.kind {
        Kind::Number(number) => Ok(number),
        _ => Err(Problem::new(value.line, format!("cannot calculate with {}", value.what()))),
    };
    let (a, b) = (number(&left)?, number(right)?);
    let out = match sign {
        '+' => a + b,
        '-' => a - b,
        '*' => a * b,
        _ => a / b,
    };
    if !out.is_finite() {
        return Err(Problem::new(right.line, format!("{a} {sign} {b} is no number")));
    }
    Ok(Value { line: left.line, kind: Kind::Number(out) })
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
            let start = std::time::Instant::now();
            assert!(parse(&text).is_err());
            assert!(start.elapsed().as_secs() < 2, "{}", short(&text));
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
