//! Surfaces that authors write in a few lines of WGSL: how a surface swells, and how it meets the light.
//!
//! A file is checked in full before a graphics card sees it. What an author wrote is compiled with
//! nothing but the names that [`author.wgsl`](author.wgsl) describes, so it cannot come to rely
//! on anything else of the engine, and a mistake is named with the author's own line. Everything that an
//! author declares gets a prefix then, so that it never meets a name of the engine.
//!
//! The text is split into words twice, here and by naga. Whatever only one of the two takes for a comment or
//! for a space would get past every check, so signs on which they could differ are refused. What naga has
//! found in the author's part is looked at once more, by its place in the text and not by its name.
//!
//! WGSL allows loops that never end, and a graphics card that is busy for two seconds is reset with
//! everything on it. So each loop counts what it costs, and all of them stop once the allowance of a
//! point is used up. How much code there is without loops has a limit of its own, since every call
//! becomes a copy of what it calls.

use naga::{
    AddressSpace, Arena, BinaryOperator, Block, Expression, Function, GlobalVariable, Handle,
    Literal, Module, SampleLevel, Scalar, Span, Statement, Type, TypeInner, WithSpan,
    valid::{Capabilities, ModuleInfo, ValidationError, ValidationFlags, Validator},
};
use openwarband_words::{Words, say};
use std::{collections::BTreeSet, ops::Range};

const AUTHOR: &str = include_str!("author.wgsl");

/// Bytes of a file.
pub const MOST_BYTES: usize = 64 << 10;
/// Values that a file declares, and numbers in all of them.
pub const MOST_PARAMETERS: usize = 32;
const MOST_NUMBERS: usize = 64;
/// Letters of a name.
pub const LONGEST: usize = 40;
/// Words and signs of a statement.
const MOST_WORDS: usize = 2000;
/// Blocks within blocks.
const MOST_DEEP: usize = 100;
/// Steps of a shader for a point, without what loops repeat.
pub const MOST_CODE: u64 = 20_000;
/// Steps that all loops of a point take together. At this price a surface that fills a picture of
/// 1920 x 1080 keeps a small graphics card busy for a tenth of a second, and not for ever.
const MOST_STEPS: u32 = 60_000;
/// Metres that `displace` may move anything, unless the file says something else, and at most.
const REACH: f32 = 0.1;
const MOST_REACH: f32 = 10.0;
/// In front of every name that an author declares.
pub const PREFIX: &str = "my_";

/// A mistake in the file of a surface.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SurfaceProblem {
    /// Counted from 1. 0 for one of the whole file.
    pub line: u32,
    pub what: Words,
    pub hint: Words,
}

impl SurfaceProblem {
    pub fn new(line: u32, what: Words) -> Self {
        Self { line, what, hint: Words::default() }
    }

    pub fn hint(self, hint: Words) -> Self {
        Self { hint, ..self }
    }
}

pub type Answer<T> = Result<T, SurfaceProblem>;

/// Checks a module as every interface of the engine wants it.
pub fn validate(module: &Module) -> Result<ModuleInfo, Box<WithSpan<ValidationError>>> {
    Validator::new(ValidationFlags::all(), Capabilities::empty()).validate(module)
}

/// A value that every body with a surface has for itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Parameter {
    pub name: String,
    /// One to four numbers. Three may be a colour.
    pub start: Vec<f32>,
    /// The least and the most that each number should be.
    pub range: [f32; 2],
    /// It is `yes` or `no`, which are 1 and 0.
    pub switch: bool,
    pub text: Words,
    pub line: u32,
    /// Where each number of `start` is written in the file, in bytes.
    pub at: Vec<Range<usize>>,
}

impl Parameter {
    /// The type that it has for the author.
    pub fn kind(&self) -> &'static str {
        match self.switch {
            true => "bool",
            false => ["f32", "vec2f", "vec3f", "vec4f"][self.start.len() - 1],
        }
    }

    /// What reads it from vectors of four numbers, where its own begin at a place among all of them.
    pub fn read(&self, place: usize, vector: impl Fn(usize) -> String) -> String {
        let one = |n: usize| format!("{}.{}", vector(n / 4), ["x", "y", "z", "w"][n % 4]);
        let parts: Vec<String> = (place..place + self.start.len()).map(one).collect();
        match self.switch {
            true => format!("{} > 0.5", parts[0]),
            false => format!("{}({})", self.kind(), parts.join(", ")),
        }
    }
}

/// The file of a surface, read and checked.
#[derive(Clone, Debug)]
pub struct SurfaceFile {
    pub name: String,
    pub parameters: Vec<Parameter>,
    /// Metres that `displace` may move anything.
    pub reach: f32,
    /// It has a `displace`.
    pub displaces: bool,
    paints: bool,
    /// It decides on what is covered.
    pub holes: bool,
    /// The author's text with names of its own.
    text: String,
}

/// A piece of WGSL.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Token {
    Name,
    Number,
    /// One character that is none of the others.
    Sign(u8),
}

/// A piece with its place.
pub type Piece = (Token, Range<usize>);
/// A place, and what is wrong there.
pub type Wrong = (usize, Words);

/// The first sign that WGSL and an editor may read differently, and what to say about it.
///
/// WGSL ends a line, and a comment with it, at seven signs. Only a line feed is one for everybody.
fn doubtful(text: &str) -> Option<Wrong> {
    let mut signs = text.char_indices().peekable();
    while let Some((place, sign)) = signs.next() {
        let windows = sign == '\r' && signs.peek().is_some_and(|(_, next)| *next == '\n');
        let ends = matches!(sign, '\u{b}'..='\r' | '\u{85}' | '\u{2028}' | '\u{2029}');
        if ends && !windows {
            let code = sign as u32;
            return Some((
                place,
                say!(
                    "U+{code:04X} ends a line where most editors show none",
                    "U+{code:04X} 会让一行在这里结束，而多数编辑器里看不出来"
                ),
            ));
        }
    }
    None
}

/// Pieces of a text with their places, without spaces and comments. If there is something that is neither,
/// its place and what to say about it.
pub fn tokens(text: &str) -> Result<Vec<Piece>, Wrong> {
    if let Some(found) = doubtful(text) {
        return Err(found);
    }
    let bytes = text.as_bytes();
    let at = |i: usize| bytes.get(i).copied().unwrap_or(0);
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80;
    // Some signs beyond ASCII are spaces for WGSL and have no width. One word would be two.
    let letters = |range: Range<usize>| {
        let strange = |(_, c): &(usize, char)| !c.is_ascii() && !c.is_alphanumeric();
        let found = text[range.clone()].char_indices().find(strange);
        found.map_or(Ok(()), |(n, c)| {
            let code = c as u32;
            Err((
                range.start + n,
                say!(
                    "U+{code:04X} is no letter and can only be in a comment",
                    "U+{code:04X} 不是文字，只能写在注释里"
                ),
            ))
        })
    };
    let (mut out, mut i) = (vec![], 0);
    while i < bytes.len() {
        let start = i;
        match (at(i), at(i + 1)) {
            (b'/', b'/') => {
                while i < bytes.len() && at(i) != b'\n' {
                    i += 1;
                }
            }
            (b'/', b'*') => {
                // Comments within comments count.
                let mut depth = 0u32;
                loop {
                    match (at(i), at(i + 1)) {
                        _ if i >= bytes.len() => {
                            return Err((
                                start,
                                say!("a comment has no end", "有一处注释没有结束"),
                            ));
                        }
                        (b'/', b'*') => (depth, i) = (depth + 1, i + 2),
                        (b'*', b'/') => (depth, i) = (depth - 1, i + 2),
                        _ => i += 1,
                    }
                    if depth == 0 {
                        break;
                    }
                }
            }
            (b, _) if b.is_ascii_whitespace() => i += 1,
            (b, next) if b.is_ascii_digit() || b == b'.' && next.is_ascii_digit() => {
                // 1.5e-3f, 0x1fu
                while word(at(i))
                    || at(i) == b'.'
                    || matches!(at(i), b'+' | b'-')
                        && matches!(at(i - 1), b'e' | b'E')
                        && !text[start..i].starts_with("0x")
                {
                    i += 1;
                }
                letters(start..i)?;
                out.push((Token::Number, start..i));
            }
            (b, _) if word(b) => {
                while word(at(i)) {
                    i += 1;
                }
                letters(start..i)?;
                out.push((Token::Name, start..i));
            }
            (b'"', _) => {
                let what = say!("text in quotation marks has no place here", "这里不能写引号");
                return Err((start, what));
            }
            (b, _) => {
                i += 1;
                out.push((Token::Sign(b), start..i));
            }
        }
    }
    Ok(out)
}

/// The first place where a text goes deeper than a thread with an ordinary stack can follow.
///
/// Compilers go down one call for each link of `a + b + c`, `a.x.x` and `else if`, and a stack that is used
/// up ends the program. They count brackets by themselves.
pub fn too_deep(text: &str, tokens: &[Piece]) -> Option<Wrong> {
    let (mut words, mut within) = (0, vec![]);
    // How many blocks this one lies in, and how many `else` this `if` has had.
    let (mut deep, mut chain) = (0, 0);
    for (n, (token, range)) in tokens.iter().enumerate() {
        words += 1;
        let other =
            |n: usize| tokens.get(n).is_some_and(|(_, range)| &text[range.clone()] == "else");
        match token {
            Token::Sign(b';') => words = 0,
            Token::Sign(b'{') => {
                within.push((deep, chain));
                (words, deep, chain) = (0, deep + chain + 1, 0);
            }
            Token::Sign(b'}') => {
                (deep, chain) = within.pop().unwrap_or_default();
                words = 0;
                if !other(n + 1) {
                    chain = 0;
                }
            }
            Token::Name if other(n) => chain += 1,
            _ => {}
        }
        if words > MOST_WORDS {
            let what = say!(
                "a statement has more than {MOST_WORDS} words and signs",
                "一条语句超过了 {MOST_WORDS} 个词和符号"
            );
            return Some((range.start, what));
        }
        if deep + chain > MOST_DEEP {
            let what = say!(
                "more than {MOST_DEEP} blocks lie within each other, and each `else if` counts as one",
                "超过 {MOST_DEEP} 层语句块套在一起，每个 `else if` 也算一层"
            );
            return Some((range.start, what));
        }
    }
    None
}

pub fn line_of(text: &str, place: usize) -> u32 {
    text.as_bytes()[..place].iter().filter(|b| **b == b'\n').count() as u32 + 1
}

/// The number that a text begins with, and what follows it. Two dots belong to a range.
fn number(text: &str) -> Option<(f32, &str)> {
    let digits = |text: &str| text.bytes().take_while(u8::is_ascii_digit).count();
    let mut end = usize::from(text.starts_with(['-', '+']));
    let whole = digits(&text[end..]);
    end += whole;
    let mut parts = 0;
    if text[end..].starts_with('.') && !text[end..].starts_with("..") {
        parts = digits(&text[end + 1..]);
        end += 1 + parts;
    }
    if whole + parts == 0 {
        return None;
    }
    if let Some(rest) = text[end..].strip_prefix(['e', 'E']) {
        let sign = usize::from(rest.starts_with(['-', '+']));
        let count = digits(&rest[sign..]);
        end += if count > 0 { 1 + sign + count } else { 0 };
    }
    let value = text[..end].parse::<f32>().ok().filter(|value| value.is_finite())?;
    Some((value, text[end..].trim_start()))
}

/// `name = 0.0, 0.0 .. 1.0   what it does | 它的作用`
/// `place` is where the text begins in the file.
pub fn parameter(line: u32, text: &str, place: usize) -> Answer<Option<Parameter>> {
    let whole = text;
    let Some((name, rest)) = text.split_once('=') else { return Ok(None) };
    let name = name.trim();
    let fits = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    if name.is_empty() || !name.bytes().all(fits) || name.as_bytes()[0].is_ascii_digit() {
        // An equals sign in a sentence.
        return Ok(None);
    }
    let no = |what: Words| SurfaceProblem::new(line, what);
    if name.len() > LONGEST {
        return Err(no(say!("a name has at most {LONGEST} letters", "名称最多 {LONGEST} 个字母")));
    }
    let example = say!(
        "Write `name = start, least .. most   what it does`, such as `charge = 0, 0 .. 1   how far it is wound up`. For something that is on or off, `yes` or `no` is enough.",
        "写成 `名称 = 开始的值, 最小 .. 最大   作用`，例如 `charge = 0, 0 .. 1   蓄力到什么程度`。只有开和关的，写 `yes` 或 `no` 就行。"
    );
    let read = |text| {
        number(text).ok_or_else(|| {
            let text: String = text.trim_end().chars().take(LONGEST).collect();
            no(say!("{name}: \"{text}\" is no number", "{name}：“{text}”不是数字"))
                .hint(example.clone())
        })
    };
    let (mut start, mut at, mut range) = (vec![], vec![], None);
    let mut rest = rest.trim_start();
    let word = rest.split(|c: char| !c.is_ascii_alphanumeric()).next().unwrap_or_default();
    let switch = matches!(word, "yes" | "no");
    if switch {
        let begins = place + whole.len() - rest.len();
        start.push(if word == "yes" { 1.0 } else { 0.0 });
        at.push(begins..begins + word.len());
        rest = rest[word.len()..].trim_start();
    }
    if !switch {
        loop {
            let begins = place + whole.len() - rest.len();
            let (value, after) = read(rest)?;
            let length = rest[..rest.len() - after.len()].trim_end().len();
            rest = after;
            if let Some(after) = rest.strip_prefix("..") {
                let (most, after) = read(after.trim_start())?;
                (range, rest) = (Some([value, most]), after);
                break;
            }
            start.push(value);
            at.push(begins..begins + length);
            match rest.strip_prefix(',') {
                Some(after) => rest = after.trim_start(),
                None => break,
            }
        }
    }
    if !(1..=4).contains(&start.len()) {
        let count = start.len();
        return Err(no(say!(
            "{name} starts with {count} numbers, and 1 to 4 are possible",
            "{name} 开始时有 {count} 个数，只能是 1 到 4 个"
        ))
        .hint(example));
    }
    // Colours and shares, if nobody says.
    let range = range.unwrap_or_else(|| {
        [start.iter().copied().fold(0.0, f32::min), start.iter().copied().fold(1.0, f32::max)]
    });
    let [least, most] = range;
    if least > most || start.iter().any(|v| !(least..=most).contains(v)) {
        return Err(no(say!(
            "{name} starts outside of {least} to {most}",
            "{name} 开始的值不在 {least} 到 {most} 之间"
        )));
    }
    let short = |text: &str| text.trim().chars().take(200).collect::<String>();
    let text = match rest.split_once('|') {
        Some((en, zh)) => Words { en: short(en), zh: short(zh) },
        None => Words::same(short(rest)),
    };
    Ok(Some(Parameter { name: name.to_owned(), start, range, switch, text, line, at }))
}

/// Words with which a declaration begins that nobody but the engine may make.
const ENGINES: [&str; 5] = ["override", "enable", "requires", "diagnostic", "const_assert"];

impl SurfaceFile {
    /// Reads the text of a file. Everything that can be wrong with it is found here.
    pub fn parse(name: &str, text: &str) -> Answer<Self> {
        let whole = |what: Words| SurfaceProblem::new(0, what);
        if text.len() > MOST_BYTES {
            let (size, most) = (text.len(), MOST_BYTES);
            return Err(whole(say!(
                "the file has {size} bytes, and {most} are the most",
                "文件有 {size} 字节，最多 {most}"
            )));
        }
        // Some editors put a mark of the encoding at the start.
        let all = text;
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        // Where a piece of the text lies in the file.
        let place = |part: &str| part.as_ptr() as usize - all.as_ptr() as usize;
        if let Some(place) = text.bytes().position(|b| b == 0) {
            let line = line_of(text, place);
            return Err(SurfaceProblem::new(line, say!("a zero byte", "有一个零字节")));
        }

        let (mut parameters, mut reach) = (Vec::<Parameter>::new(), REACH);
        for (n, line) in (1..).zip(text.lines()) {
            let Some(rest) = line.trim_start().strip_prefix("//!") else { continue };
            let Some(new) = parameter(n, rest, place(rest))? else { continue };
            if new.name == "reach" {
                reach = new.start[0];
                if !(0.0..=MOST_REACH).contains(&reach) {
                    return Err(SurfaceProblem::new(
                        n,
                        say!(
                            "reach is {reach}, and has to be from 0 to {MOST_REACH} metres",
                            "reach 是 {reach}，只能是 0 到 {MOST_REACH} 米"
                        ),
                    ));
                }
                continue;
            }
            if let Some(old) = parameters.iter().find(|old| old.name == new.name) {
                let (name, first) = (&new.name, old.line);
                return Err(SurfaceProblem::new(
                    n,
                    say!("{name} is there in line {first} already", "第 {first} 行已经有 {name}"),
                ));
            }
            parameters.push(new);
            let numbers: usize = parameters.iter().map(|p| p.start.len()).sum();
            if parameters.len() > MOST_PARAMETERS || numbers > MOST_NUMBERS {
                return Err(SurfaceProblem::new(
                    n,
                    say!(
                        "a surface has at most {MOST_PARAMETERS} values with {MOST_NUMBERS} numbers",
                        "一个表面最多 {MOST_PARAMETERS} 个数值、{MOST_NUMBERS} 个数字"
                    ),
                ));
            }
        }

        let tokens =
            tokens(text).map_err(|(at, what)| SurfaceProblem::new(line_of(text, at), what))?;
        if let Some((at, what)) = too_deep(text, &tokens) {
            return Err(SurfaceProblem::new(line_of(text, at), what));
        }
        let declared = declared(text, &tokens)?;
        for parameter in &parameters {
            if let Some((name, line)) = declared.iter().find(|(name, _)| *name == parameter.name) {
                let first = parameter.line;
                return Err(SurfaceProblem::new(
                    *line,
                    say!(
                        "{name} is the value from line {first}, and cannot be declared again",
                        "{name} 是第 {first} 行的数值，不能再声明一次"
                    ),
                ));
            }
        }
        let has = |wanted: &str| declared.iter().any(|(name, _)| *name == wanted);
        let (displaces, paints) = (has("displace"), has("surface"));
        let words = tokens.windows(2).filter(|pair| pair[0].0 == Token::Name);
        let mut words = words.map(|pair| (&text[pair[0].1.clone()], pair[1].0));
        let makes =
            |(word, next)| word == "alpha" || word == "Surface" && next == Token::Sign(b'(');
        let holes = paints && words.any(makes);
        if !displaces && !paints {
            return Err(whole(say!(
                "the file has neither `fn displace` nor `fn surface`",
                "文件里既没有 `fn displace`，也没有 `fn surface`"
            ))
            .hint(say!(
                "Start with `fn surface(p: Point) -> Surface {{ var s = p.material; return s; }}`.",
                "从 `fn surface(p: Point) -> Surface {{ var s = p.material; return s; }}` 开始写。"
            )));
        }
        let mine: BTreeSet<&str> = declared.iter().map(|(name, _)| *name).collect();
        let values: BTreeSet<&str> = parameters.iter().map(|p| p.name.as_str()).collect();
        let file = Self {
            name: name.to_owned(),
            reach,
            displaces,
            paints,
            holes,
            text: renamed(text, &tokens, |name| mine.contains(name) || values.contains(name)),
            parameters,
        };
        file.check()?;
        Ok(file)
    }

    /// Compiles the author's part on its own.
    fn check(&self) -> Answer<()> {
        let before = [AUTHOR, &self.declarations()].concat();
        let first = line_of(&before, before.len()) - 1;
        let source = [&before, self.text.as_str(), &self.calls()].concat();
        let last = self.text.matches('\n').count() as u32 + 1;
        // Lines of the author, and names without the prefix.
        let place = |span: Option<Span>| {
            let line = span.and_then(|span| span.to_range()).map(|r| line_of(&source, r.start));
            line.filter(|line| (first + 1..=first + last).contains(line)).map_or(0, |l| l - first)
        };
        let told = |line, parts: Vec<String>| {
            let text = plain(&parts.join(": "));
            SurfaceProblem::new(line, Words::same(text))
        };
        let module = naga::front::wgsl::parse_str(&source).map_err(|error| {
            let labels: Vec<(Span, String)> =
                error.labels().map(|(span, text)| (span, text.to_owned())).collect();
            let line = labels.iter().map(|(span, _)| place(Some(*span))).find(|line| *line > 0);
            let labels = labels.into_iter().map(|(_, text)| text).filter(|text| !text.is_empty());
            let known = |text: &String| !error.message().contains(text.as_str());
            let parts =
                [error.message().to_owned()].into_iter().chain(labels.filter(known).take(1));
            told(line.unwrap_or(0), parts.collect())
        })?;
        let own = before.len()..before.len() + self.text.len();
        if let Some(span) = not_renamed(&module, &own) {
            return Err(SurfaceProblem::new(
                place(Some(span)),
                say!(
                    "something is declared here that the engine cannot tell from its own",
                    "这里声明的东西，引擎分不清是不是自己的"
                ),
            ));
        }
        self.takes_what_it_should(&module)?;
        validate(&module).map_err(|error| {
            let spans: Vec<Span> = error.spans().map(|(span, _)| *span).collect();
            let line = spans.into_iter().map(|span| place(Some(span))).find(|line| *line > 0);
            // The innermost cause says the most.
            let mut parts = vec![];
            let mut cause: Option<&dyn std::error::Error> = Some(error.as_inner());
            while let Some(this) = cause {
                parts.push(this.to_string());
                cause = this.source();
            }
            let tail = parts.split_off(parts.len().saturating_sub(2));
            told(line.unwrap_or(0), tail)
        })?;
        if let Some((span, what)) = slope_where_none_is(&module) {
            return Err(SurfaceProblem::new(place(Some(span)), what).hint(say!(
                "Take the difference of two places instead: `noise(p + step) - noise(p)`.",
                "改用两个位置相减：`noise(p + step) - noise(p)`。"
            )));
        }
        let costs = Costs::of(&module);
        for ((handle, function), cost) in module.functions.iter().zip(&costs.functions) {
            let name = function.name.as_deref().unwrap_or_default();
            if within(module.functions.get_span(handle), &own) && *cost > MOST_CODE {
                let name = plain(name);
                return Err(SurfaceProblem::new(
                    0,
                    say!(
                        "{name} has {cost} steps with everything that it calls, and {MOST_CODE} are the most",
                        "{name} 连同它调用的一共 {cost} 步，最多 {MOST_CODE} 步"
                    ),
                )
                .hint(say!(
                    "Every call counts in full. Call things less often, or keep what they return.",
                    "每次调用都算全部的步数。少调用几次，或者把结果存下来再用。"
                )));
            }
        }
        Ok(())
    }

    /// Whether both functions take and give what the engine expects.
    fn takes_what_it_should(&self, module: &Module) -> Answer<()> {
        for (name, wanted, takes, gives) in [
            ("displace", "fn displace(v: Vertex) -> vec3f", "Vertex", None),
            ("surface", "fn surface(p: Point) -> Surface", "Point", Some("Surface")),
        ] {
            let full = format!("{PREFIX}{name}");
            let found = module.functions.iter().find(|(_, f)| f.name.as_deref() == Some(&*full));
            let Some((_, function)) = found else { continue };
            let is = |ty: Handle<Type>, name: &str| module.types[ty].name.as_deref() == Some(name);
            let three = |ty: Handle<Type>| {
                let size = naga::VectorSize::Tri;
                module.types[ty].inner == TypeInner::Vector { size, scalar: Scalar::F32 }
            };
            let [argument] = &function.arguments[..] else {
                return Err(self.wants(name, wanted));
            };
            let result = function.result.as_ref().map(|result| result.ty);
            let right =
                result.is_some_and(|ty| gives.map_or_else(|| three(ty), |gives| is(ty, gives)));
            if !is(argument.ty, takes) || !right {
                return Err(self.wants(name, wanted));
            }
        }
        Ok(())
    }

    fn wants(&self, name: &str, wanted: &str) -> SurfaceProblem {
        let full = format!("fn {PREFIX}{name}");
        let line = self.text.find(&full).map_or(0, |place| line_of(&self.text, place));
        SurfaceProblem::new(
            line,
            say!("{name} takes or gives something else", "{name} 的参数或结果不对"),
        )
        .hint(say!("Write `{wanted}`.", "写成 `{wanted}`。"))
    }

    /// Variables with the values of a body, which the author's functions find under their names.
    fn declarations(&self) -> String {
        let one = |p: &Parameter| format!("var<private> {PREFIX}{}: {};\n", p.name, p.kind());
        self.parameters.iter().map(one).collect()
    }

    /// What the engine calls. Without a function of the author it does nothing.
    fn calls(&self) -> String {
        let displace = if self.displaces {
            format!("return {PREFIX}displace(v);")
        } else {
            "return vec3f(0.0);".into()
        };
        let surface = if self.paints {
            format!("return {PREFIX}surface(p);")
        } else {
            "return p.material;".into()
        };
        format!(
            "\nconst DISPLACES: bool = {};\nconst HOLES: bool = {};\nconst REACH: f32 = {:?};\n\
             const GROUPS: u32 = {}u;\n\
             fn author_displace(v: Vertex) -> vec3f {{ {displace} }}\n\
             fn author_surface(p: Point) -> Surface {{ {surface} }}\n",
            self.displaces,
            self.holes,
            self.reach,
            self.groups()
        )
    }

    /// Reads the values of a body from a buffer into the variables.
    fn load(&self) -> String {
        let mut text = String::from("fn load_values(first: u32) {\n");
        let mut place = 0;
        for parameter in &self.parameters {
            let value = parameter.read(place, |n| format!("values[first + {n}u]"));
            text += &format!("    {PREFIX}{} = {value};\n", parameter.name);
            place += parameter.start.len();
        }
        text + "}\n"
    }

    /// Numbers of all values, four to a group.
    pub fn groups(&self) -> usize {
        self.parameters.iter().map(|p| p.start.len()).sum::<usize>().div_ceil(4)
    }

    /// Where a value lies among the numbers of a body.
    pub fn place(&self, name: &str) -> Option<Range<usize>> {
        let mut at = 0;
        for parameter in &self.parameters {
            let end = at + parameter.start.len();
            if parameter.name == name {
                return Some(at..end);
            }
            at = end;
        }
        None
    }

    /// The numbers that a body has if nobody says anything.
    pub fn start(&self) -> Vec<[f32; 4]> {
        let numbers: Vec<f32> = self.parameters.iter().flat_map(|p| p.start.clone()).collect();
        let group = |part: &[f32]| std::array::from_fn(|n| part.get(n).copied().unwrap_or(0.0));
        numbers.chunks(4).map(group).collect()
    }

    /// The file as a part of a larger shader. It has what [`author.wgsl`](author.wgsl) declares, and then
    ///
    /// ```wgsl
    /// const DISPLACES: bool;       // `author_displace` moves anything
    /// const HOLES: bool;           // `author_surface` decides on what is covered
    /// const REACH: f32;            // metres that anything may move
    /// const GROUPS: u32;           // vectors with the values of a body
    /// fn author_displace(v: Vertex) -> vec3f
    /// fn author_surface(p: Point) -> Surface
    /// fn load_values(first: u32)   // reads them from `values: array<vec4f>`, which comes later
    /// ```
    pub fn source(&self) -> String {
        [AUTHOR, &self.declarations(), &self.text, &self.calls(), &self.load()].concat()
    }

    /// Where the author's text lies in [`source`](Self::source), in bytes.
    pub fn own(&self) -> Range<usize> {
        let start = AUTHOR.len() + self.declarations().len();
        start..start + self.text.len()
    }
}

/// Names of everything that a text declares outside of functions, with their lines.
pub fn declared<'t>(text: &'t str, tokens: &[Piece]) -> Answer<Vec<(&'t str, u32)>> {
    let word = |n: usize| tokens.get(n).map_or("", |(_, range)| &text[range.clone()]);
    let line = |n: usize| tokens.get(n).map_or(0, |(_, range)| line_of(text, range.start));
    let (mut out, mut depth) = (vec![], 0u32);
    for (n, (token, _)) in tokens.iter().enumerate() {
        match token {
            Token::Sign(b'{') => depth += 1,
            Token::Sign(b'}') => depth = depth.saturating_sub(1),
            Token::Sign(b'@') => {
                return Err(SurfaceProblem::new(
                    line(n),
                    say!(
                        "attributes such as @group or @vertex are for the engine alone",
                        "@group、@vertex 这样的标记只能由引擎写"
                    ),
                )
                .hint(say!(
                    "The engine binds textures and buffers, and calls the functions of the file.",
                    "贴图和缓冲区由引擎绑定，文件里的函数由引擎调用。"
                )));
            }
            Token::Name if depth == 0 => match word(n) {
                "fn" | "struct" | "const" | "alias" => out.push((word(n + 1), line(n + 1))),
                "var" => {
                    let private = (1..=3).map(|i| word(n + i)).eq(["<", "private", ">"]);
                    if !private {
                        return Err(SurfaceProblem::new(
                            line(n),
                            say!(
                                "a variable outside of functions has to be var<private>",
                                "函数外面的变量只能写成 var<private>"
                            ),
                        ));
                    }
                    out.push((word(n + 4), line(n + 4)));
                }
                name if ENGINES.contains(&name) => {
                    return Err(SurfaceProblem::new(
                        line(n),
                        say!("`{name}` cannot be used here", "这里不能用 `{name}`"),
                    ));
                }
                _ => {}
            },
            _ => {}
        }
    }
    out.retain(|(name, _)| !name.is_empty());
    Ok(out)
}

/// The text with a prefix in front of names. Members of structures keep theirs, where they are declared
/// and after a dot.
pub fn renamed(text: &str, tokens: &[Piece], mine: impl Fn(&str) -> bool) -> String {
    let mut out = String::with_capacity(text.len() + tokens.len());
    let (mut copied, mut before, mut inside) = (0, None, false);
    for (n, (token, range)) in tokens.iter().enumerate() {
        let word = &text[range.clone()];
        match token {
            Token::Name if word == "struct" => inside = true,
            Token::Sign(b'}') => inside = false,
            _ => {}
        }
        let next = tokens.get(n + 1).map(|(token, _)| *token);
        let declared = inside && next == Some(Token::Sign(b':'));
        let member = before == Some(Token::Sign(b'.')) || declared;
        if *token == Token::Name && !member && mine(word) {
            out.push_str(&text[copied..range.start]);
            out.push_str(PREFIX);
            copied = range.start;
        }
        before = Some(*token);
    }
    out + &text[copied..]
}

/// Whether something was written in a part of the text. What has no known place counts as well.
pub fn within(span: Span, part: &Range<usize>) -> bool {
    span.to_range().is_none_or(|at| at.start < part.end && part.start < at.end)
}

/// Something that naga has found in the author's part, and that has no prefix or that no author may declare.
pub fn not_renamed(module: &Module, own: &Range<usize>) -> Option<Span> {
    let named = |name: &Option<String>| name.as_deref().is_some_and(|n| n.starts_with(PREFIX));
    let functions = module
        .functions
        .iter()
        .map(|(handle, function)| (module.functions.get_span(handle), named(&function.name)));
    let constants = module
        .constants
        .iter()
        .map(|(handle, constant)| (module.constants.get_span(handle), named(&constant.name)));
    let variables = module.global_variables.iter().map(|(handle, variable)| {
        let private = variable.space == AddressSpace::Private && variable.binding.is_none();
        (module.global_variables.get_span(handle), named(&variable.name) && private)
    });
    // Neither the author nor what stands around him here has any of these.
    let overrides = module.overrides.iter().map(|(handle, _)| module.overrides.get_span(handle));
    let entries = module.entry_points.iter().map(|_| Span::UNDEFINED);
    let never = overrides.chain(entries);
    let mut all = functions.chain(constants).chain(variables);
    let first = all.find(|(span, fine)| !fine && within(*span, own)).map(|(span, _)| span);
    first.or_else(|| never.into_iter().next())
}

/// A message with the names as the author wrote them.
pub fn plain(text: &str) -> String {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    let (mut out, mut within) = (String::with_capacity(text.len()), false);
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if !within && let Some(after) = rest.strip_prefix(PREFIX) {
            rest = after;
            within = true;
            continue;
        }
        within = part(c);
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// Where an author asks how something changes from pixel to pixel and there is no answer: for corners,
/// which have no neighbours, and in loops, which neighbours may leave at different times.
pub fn slope_where_none_is(module: &Module) -> Option<(Span, Words)> {
    // A picture that is read without a level takes the one that fits how fast the place changes.
    let asks = |expression: &Expression| match expression {
        Expression::Derivative { .. } => true,
        Expression::ImageSample { level, .. } => {
            matches!(level, SampleLevel::Auto | SampleLevel::Bias(_))
        }
        _ => false,
    };
    let slope = |function: &Function, statement: &Statement| match statement {
        Statement::Emit(range) => range.clone().find_map(|handle| {
            let found = asks(&function.expressions[handle]);
            found.then(|| function.expressions.get_span(handle))
        }),
        _ => None,
    };
    /// Finds something in a statement that may be in a loop.
    type Look<'l> = &'l mut dyn FnMut(&Statement, bool) -> Option<(Span, bool)>;
    // The first one that a block has or calls, and whether it is in a loop.
    fn find(block: &Block, looped: bool, look: Look) -> Option<(Span, bool)> {
        block.iter().find_map(|statement| {
            let inner = match statement {
                Statement::Block(block) => find(block, looped, look),
                Statement::If { accept, reject, .. } => {
                    find(accept, looped, look).or_else(|| find(reject, looped, look))
                }
                Statement::Switch { cases, .. } => {
                    cases.iter().find_map(|case| find(&case.body, looped, look))
                }
                Statement::Loop { body, continuing, .. } => {
                    find(body, true, look).or_else(|| find(continuing, true, look))
                }
                _ => None,
            };
            inner.or_else(|| look(statement, looped))
        })
    }
    // A function comes after those that it calls.
    let mut with: Vec<Option<Span>> = vec![];
    for (_, function) in module.functions.iter() {
        let any = &mut |statement: &Statement, looped: bool| {
            let called = match statement {
                Statement::Call { function, .. } => with[function.index()],
                _ => None,
            };
            slope(function, statement).or(called).map(|span| (span, looped))
        };
        let looped = &mut |statement: &Statement, looped| any(statement, looped).filter(|f| f.1);
        let name = function.name.as_deref().unwrap_or_default();
        if let Some((span, _)) = find(&function.body, false, looped) {
            return Some((
                span,
                say!(
                    "within a loop nobody knows how something changes from pixel to pixel",
                    "循环里不能问一个值在相邻像素之间怎样变"
                ),
            ));
        }
        let found = find(&function.body, false, any).map(|(span, _)| span);
        if let Some(span) = found
            && name == format!("{PREFIX}displace")
        {
            return Some((
                span,
                say!(
                    "`displace` moves corners, which have no neighbouring pixels",
                    "`displace` 移动的是顶点，没有相邻像素"
                ),
            ));
        }
        with.push(found);
    }
    None
}

/// How many steps functions take, with everything that they call, and with each loop once.
pub struct Costs {
    pub functions: Vec<u64>,
}

impl Costs {
    pub fn of(module: &Module) -> Self {
        let mut costs = Self { functions: vec![] };
        // A function comes after those that it calls.
        for (_, function) in module.functions.iter() {
            let cost = costs.of_block(&function.body);
            costs.functions.push(cost);
        }
        costs
    }

    fn of_block(&self, block: &Block) -> u64 {
        let one = |statement: &Statement| match statement {
            Statement::Emit(range) => range.clone().count() as u64,
            Statement::Block(block) => self.of_block(block),
            Statement::If { accept, reject, .. } => {
                1 + self.of_block(accept) + self.of_block(reject)
            }
            Statement::Switch { cases, .. } => {
                cases.iter().fold(1, |sum, case| sum + self.of_block(&case.body))
            }
            Statement::Loop { body, continuing, .. } => {
                1 + self.of_block(body) + self.of_block(continuing)
            }
            Statement::Call { function, .. } => {
                1 + self.functions.get(function.index()).copied().unwrap_or(0)
            }
            _ => 1,
        };
        block.iter().map(one).fold(0, u64::saturating_add)
    }
}

/// Makes every loop of the author count its steps, and all of them stop after [`MOST_STEPS`]. `own` is where
/// his text lies in the text of the module, see [`SurfaceFile::own`].
pub fn bound(module: &mut Module, own: &Range<usize>) {
    bound_to(MOST_STEPS, module, own);
}

/// The same with another number of steps.
pub fn bound_to(most: u32, module: &mut Module, own: &Range<usize>) {
    let costs = Costs::of(module).functions;
    let number = Type { name: None, inner: TypeInner::Scalar(Scalar::U32) };
    let ty = module.types.insert(number, Span::UNDEFINED);
    let steps = GlobalVariable {
        name: Some("steps_of_loops".into()),
        space: AddressSpace::Private,
        binding: None,
        ty,
        init: None,
        memory_decorations: Default::default(),
    };
    let steps = module.global_variables.append(steps, Span::UNDEFINED);
    let mut functions = std::mem::take(&mut module.functions);
    let handles = functions.iter().map(|(handle, _)| handle);
    let foreign: Vec<_> = handles.filter(|h| within(functions.get_span(*h), own)).collect();
    for handle in foreign {
        let Function { body, expressions, .. } = functions.get_mut(handle);
        bound_block(body, expressions, (steps, most), &costs);
    }
    module.functions = functions;
}

fn bound_block(
    block: &mut Block,
    expressions: &mut Arena<Expression>,
    limit: (Handle<GlobalVariable>, u32),
    costs: &[u64],
) {
    let (steps, most) = limit;
    for statement in block.iter_mut() {
        match statement {
            Statement::Block(block) => bound_block(block, expressions, limit, costs),
            Statement::If { accept, reject, .. } => {
                bound_block(accept, expressions, limit, costs);
                bound_block(reject, expressions, limit, costs);
            }
            Statement::Switch { cases, .. } => {
                for case in cases {
                    bound_block(&mut case.body, expressions, limit, costs);
                }
            }
            Statement::Loop { body, continuing, .. } => {
                bound_block(body, expressions, limit, costs);
                bound_block(continuing, expressions, limit, costs);
                let cost = 1 + cost_of(body, costs) + cost_of(continuing, costs);
                let cost = u32::try_from(cost).unwrap_or(most).min(most);
                let mut add = |expression| expressions.append(expression, Span::UNDEFINED);
                let pointer = add(Expression::GlobalVariable(steps));
                let cost = add(Expression::Literal(Literal::U32(cost)));
                let most = add(Expression::Literal(Literal::U32(most)));
                let old = add(Expression::Load { pointer });
                let op = BinaryOperator::Add;
                let new = add(Expression::Binary { op, left: old, right: cost });
                let op = BinaryOperator::Greater;
                let over = add(Expression::Binary { op, left: new, right: most });
                let start = Block::from_vec(vec![
                    Statement::Emit(naga::Range::new_from_bounds(old, over)),
                    Statement::Store { pointer, value: new },
                    Statement::If {
                        condition: over,
                        accept: Block::from_vec(vec![Statement::Break]),
                        reject: Block::new(),
                    },
                ]);
                body.splice(0..0, start);
            }
            _ => {}
        }
    }
}

/// As [`Costs::of_block`], for a function that is being changed.
fn cost_of(block: &Block, costs: &[u64]) -> u64 {
    let one = |statement: &Statement| match statement {
        Statement::Emit(range) => range.clone().count() as u64,
        Statement::Block(block) => cost_of(block, costs),
        Statement::If { accept, reject, .. } => 1 + cost_of(accept, costs) + cost_of(reject, costs),
        Statement::Switch { cases, .. } => {
            cases.iter().fold(1, |sum, case| sum + cost_of(&case.body, costs))
        }
        Statement::Loop { body, continuing, .. } => {
            1 + cost_of(body, costs) + cost_of(continuing, costs)
        }
        Statement::Call { function, .. } => 1 + costs.get(function.index()).copied().unwrap_or(0),
        _ => 1,
    };
    block.iter().map(one).fold(0, u64::saturating_add)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Black skin that swells and glows while it is wound up.
    const EMBER: &str = include_str!("../../../examples/plugins/ember/surfaces/ember.wgsl");

    fn problem(text: &str) -> SurfaceProblem {
        SurfaceFile::parse("test", text).unwrap_err()
    }

    #[test]
    fn a_file_says_which_values_a_body_has() {
        let file = SurfaceFile::parse("ember", EMBER).unwrap();
        let names: Vec<_> =
            file.parameters.iter().map(|p| (&*p.name, &*p.start, p.range)).collect();
        assert_eq!(
            names,
            [
                ("charge", &[0.0][..], [0.0, 1.0]),
                ("ember", &[1.0, 0.25, 0.02], [0.0, 1.0]),
                ("swell", &[0.05], [0.0, 0.15]),
            ]
        );
        assert_eq!(file.parameters[0].text.en, "how far it is wound up");
        assert_eq!(file.parameters[0].text.zh, "蓄力到什么程度");
        assert_eq!((file.reach, file.groups()), (0.15, 2));
        assert_eq!(file.place("ember"), Some(1..4));
        assert_eq!(file.start(), [[0.0, 1.0, 0.25, 0.02], [0.05, 0.0, 0.0, 0.0]]);
        let written: Vec<&str> =
            file.parameters[1].at.iter().map(|at| &EMBER[at.clone()]).collect();
        assert_eq!(written, ["1.0", "0.25", "0.02"]);
    }

    #[test]
    fn every_surface_in_the_documentation_works() {
        let pages = [
            include_str!("../../../docs/surfaces.md"),
            include_str!("../../../docs/zh-CN/surfaces.md"),
        ];
        let whole = |page: &'static str| {
            let blocks =
                page.split("```wgsl\n").skip(1).filter_map(|rest| rest.split("```").next());
            let whole: Vec<_> = blocks.filter(|block| block.contains("fn surface(")).collect();
            whole.iter().for_each(|text| _ = SurfaceFile::parse("page", text).unwrap());
            whole.len()
        };
        assert_eq!(pages.map(whole), [5, 5]);
    }

    #[test]
    fn mistakes_name_the_line_of_the_author() {
        let no_end = problem(
            "fn surface(p: Point) -> Surface {\n    var s = p.material;\n    s.colour = vec3f(1.0);\n    return s;\n}",
        );
        assert_eq!(no_end.line, 3, "{no_end:?}");
        assert!(no_end.what.en.contains("colour"), "{no_end:?}");
        let unknown = problem(
            "fn surface(p: Point) -> Surface {\n    return p.material;\n}\n\nfn wave(x: f32) -> f32 {\n    return wobble(x);\n}",
        );
        assert_eq!(unknown.line, 6, "{unknown:?}");
        assert!(unknown.what.en.contains("wobble"), "{unknown:?}");
        let kinds = problem("fn displace(v: Vertex) -> vec3f {\n    return v.uv;\n}");
        assert_eq!(kinds.line, 2, "{kinds:?}");
        let taken = problem(
            "//! charge = 0\n\nfn charge() -> f32 { return 1.0; }\nfn surface(p: Point) -> Surface { return p.material; }",
        );
        assert_eq!(
            (taken.line, taken.what.en.as_str()),
            (3, "charge is the value from line 1, and cannot be declared again")
        );
        let range = problem(
            "//! charge = 2, 0 .. 1\nfn surface(p: Point) -> Surface { return p.material; }",
        );
        assert_eq!((range.line, range.what.zh.as_str()), (1, "charge 开始的值不在 0 到 1 之间"));
    }

    #[test]
    fn an_author_gets_at_nothing_of_the_engine() {
        let with = |line: &str| {
            problem(&format!("fn surface(p: Point) -> Surface {{ return p.material; }}\n{line}"))
        };
        assert!(
            with("@group(0) @binding(0) var<uniform> mine: vec4f;").what.en.contains("attributes")
        );
        assert!(with("var<workgroup> mine: f32;").what.en.contains("var<private>"));
        assert!(with("fn mine() -> f32 { return frame.eye.x; }").what.en.contains("frame"));
        assert!(with("fn mine() -> vec4f { return material.color; }").what.en.contains("material"));
        // A name that the engine has as well is the author's own.
        let same = "fn linear(x: f32) -> f32 { return x; }\nstruct Light { linear: f32 }\n\
             fn surface(p: Point) -> Surface { var s = p.material; let l = Light(0.5); s.roughness = linear(l.linear); return s; }";
        SurfaceFile::parse("same", same).unwrap();
    }

    /// A function that never ends, which `surface` calls. `hidden` puts it where nobody should look.
    fn endless(hidden: impl Fn(&str) -> String) -> String {
        let endless =
            "evil(x: f32) -> f32 { var y = x; loop { y += 0.1; if y < 0.0 { break; } } return y; }";
        let surface = "fn surface(p: Point) -> Surface { var s = p.material; s.roughness = evil(1.0); return s; }";
        format!("{}\n{surface}\n", hidden(endless))
    }

    #[test]
    fn no_line_ends_where_only_the_compiler_sees_it() {
        // Everything that ends a line for WGSL, and none of it does in an editor that shows one line.
        for end in ['\r', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}'] {
            let text = endless(|evil| format!("\n// a comment{end}fn {evil}"));
            assert_eq!(problem(&text).line, 2, "{end:?}");
        }
        // Lines as Windows ends them are fine.
        SurfaceFile::parse("windows", &EMBER.replace('\n', "\r\n")).unwrap();
    }

    #[test]
    fn no_word_is_two_for_the_compiler() {
        for space in ['\u{85}', '\u{200e}', '\u{200f}', '\u{2028}', '\u{2029}'] {
            let text = endless(|evil| format!("\nfn{space}{evil}"));
            assert_eq!(problem(&text).line, 2, "{space:?}");
        }
    }

    #[test]
    fn no_text_in_quotes_hides_the_end_of_a_line() {
        let text = endless(|evil| format!("\nfn quoted() {{ debugPrintf(\"//\"); }} fn {evil}"));
        assert!(problem(&text).what.en.contains("quotation"), "{:?}", problem(&text));
    }

    /// What naga makes of a text that nobody has looked at, and where the text lies.
    fn unseen(text: &str) -> (Module, Range<usize>) {
        let module = naga::front::wgsl::parse_str(&[AUTHOR, text].concat()).unwrap();
        (module, AUTHOR.len()..AUTHOR.len() + text.len())
    }

    #[test]
    fn what_has_no_prefix_is_found_by_its_place() {
        for text in [
            "fn evil() -> f32 { return 1.0; }",
            "const evil: f32 = 1.0;",
            "var<private> evil: f32;",
            "var<private> my_evil: f32; @group(0) @binding(0) var<uniform> frame: vec4f;",
            "@group(0) @binding(0) var<uniform> my_evil: vec4f;",
            "override my_evil: f32 = 1.0;",
            "@fragment fn my_evil() {}",
        ] {
            let (module, own) = unseen(text);
            assert!(not_renamed(&module, &own).is_some(), "{text}");
        }
        let (module, own) =
            unseen("fn my_own() -> f32 { return my_value; }\nvar<private> my_value: f32;");
        assert_eq!(not_renamed(&module, &own), None);
    }

    #[test]
    fn every_loop_in_the_authors_part_is_limited_whatever_its_name_is() {
        let text = "fn evil() -> f32 { var y = 1.0; loop { y += 0.1; if y < 0.0 { break; } } return y; }\n";
        let limited = |own: fn(Range<usize>) -> Range<usize>| {
            let (mut module, place) = unseen(text);
            bound(&mut module, &own(place));
            let evil = module.functions.iter().find(|(_, f)| f.name.as_deref() == Some("evil"));
            let counts = |e: &Expression| *e == Expression::Literal(Literal::U32(MOST_STEPS));
            evil.unwrap().1.expressions.iter().any(|(_, e)| counts(e))
        };
        assert!(limited(|place| place));
        // The engine's own loops all end, and counting would only cost time.
        assert!(!limited(|place| place.end..place.end));
    }

    #[test]
    fn a_slope_is_only_there_between_pixels() {
        let surface = "fn surface(p: Point) -> Surface { var s = p.material; s.roughness = steep(p.uv.x); return s; }\n";
        let steep = |body: &str| format!("fn steep(x: f32) -> f32 {{\n{body}\n}}\n{surface}");
        SurfaceFile::parse("fine", &steep("return fwidth(x);")).unwrap();
        let looped = problem(&steep(
            "var y = x;\nfor (var i = 0; i < 4; i++) {\n    y += dpdx(y);\n}\nreturn y;",
        ));
        assert_eq!(
            (looped.line, looped.what.zh.as_str()),
            (4, "循环里不能问一个值在相邻像素之间怎样变")
        );
        let corner = problem(
            &(steep("return fwidth(x);")
                + "fn displace(v: Vertex) -> vec3f { return v.normal * steep(v.uv.x); }"),
        );
        assert!(corner.what.en.contains("moves corners"), "{corner:?}");
    }

    #[test]
    fn what_goes_deep_has_a_limit() {
        let within = |inner: String| {
            format!(
                "fn surface(p: Point) -> Surface {{\n var s = p.material;\n {inner}\n return s;\n}}"
            )
        };
        let sum = problem(&within(format!("s.roughness = 1.0{};", " + p.uv.x".repeat(1000))));
        assert_eq!((sum.line, sum.what.en.contains("statement")), (3, true), "{sum:?}");
        let chain = "if p.uv.x > 1.0 {} ".to_owned() + &"else if p.uv.x > 1.0 {} ".repeat(200);
        let chain = problem(&within(chain));
        assert_eq!(
            (chain.line, chain.what.en.contains("within each other")),
            (3, true),
            "{chain:?}"
        );
        // One after the other is no deeper than one.
        let many =
            "if p.uv.x > 1.0 {} else if p.uv.x > 2.0 {} else { s.alpha = 1.0; }\n".repeat(200);
        SurfaceFile::parse("many", &within(many)).unwrap();
    }

    #[test]
    fn code_has_a_limit() {
        // Two hundred calls of a function with two hundred calls, and once more.
        let many = |name: &str, what: &str| {
            format!(
                "fn {name}(x: f32) -> f32 {{ var y = x; {} return y; }}\n",
                format!("y = {what}(y);").repeat(200)
            )
        };
        let deep = [many("a", "sin"), many("b", "a"), many("c", "b")].concat();
        let deep = problem(
            &(deep
                + "fn surface(p: Point) -> Surface { var s = p.material; s.roughness = c(1.0); return s; }"),
        );
        assert!(deep.what.en.contains("20000 are the most"), "{deep:?}");
    }
}
