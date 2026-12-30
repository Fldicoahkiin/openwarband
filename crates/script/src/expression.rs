//! Formulas such as `fp0 = 2 * sin(fp1) + pos1x`, by the rules of the parser that WSE uses.

use openwarband_words::{Words, say};

/// Where the names in a formula lead to.
pub(crate) trait Names {
    fn get(&self, name: &str) -> Option<f32>;
    /// False if there is nothing with this name to write.
    fn set(&mut self, name: &str, value: f32) -> bool;
}

/// Brackets and signs within each other.
const DEEPEST: usize = 64;

/// Signs with two values, those that bind least first. A row binds from the left.
const SIGNS: [&[&str]; 5] =
    [&["||"], &["&&"], &["<=", ">=", "!=", "==", "<", ">"], &["+", "-"], &["*", "/"]];

struct Reader<'a, N> {
    text: &'a str,
    at: usize,
    depth: usize,
    names: &'a mut N,
    /// Whether the present part counts. The branch of `?` that was not taken writes nothing.
    counts: bool,
}

type Answer = Result<f32, Words>;

/// Works a formula out. Several can stand behind each other with a comma. The answer is that of the last one.
pub(crate) fn evaluate(text: &str, names: &mut impl Names) -> Answer {
    let mut reader = Reader { text, at: 0, depth: 0, names, counts: true };
    let mut value = reader.assignment()?;
    while reader.takes(",") {
        value = reader.assignment()?;
    }
    match reader.rest() {
        "" => Ok(value),
        rest => {
            let (rest, at) = (rest.chars().take(20).collect::<String>(), reader.at + 1);
            Err(say!(
                "the formula cannot go on with `{rest}`, at letter {at}",
                "公式在第 {at} 个字母处看不懂：`{rest}`"
            ))
        }
    }
}

impl<N: Names> Reader<'_, N> {
    fn rest(&mut self) -> &str {
        let rest = &self.text[self.at..];
        self.at += rest.len() - rest.trim_start().len();
        &self.text[self.at..]
    }

    fn takes(&mut self, sign: &str) -> bool {
        let is_next = self.rest().starts_with(sign);
        if is_next {
            self.at += sign.len();
        }
        is_next
    }

    fn deeper(&mut self, what: fn(&mut Self) -> Answer) -> Answer {
        if self.depth >= DEEPEST {
            return Err(say!(
                "the formula has more than {DEEPEST} brackets within each other",
                "公式里的括号套了超过 {DEEPEST} 层"
            ));
        }
        self.depth += 1;
        let value = what(self);
        self.depth -= 1;
        value
    }

    fn name(&mut self) -> Option<String> {
        let rest = self.rest();
        let ends = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'));
        let name = rest[..ends.unwrap_or(rest.len())].to_owned();
        let is_name = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_');
        is_name.then_some(name)
    }

    fn assignment(&mut self) -> Answer {
        let start = self.at;
        if let Some(name) = self.name() {
            self.at += name.len();
            if self.rest().starts_with('=') && !self.rest().starts_with("==") {
                self.at += 1;
                let value = self.deeper(Self::assignment)?;
                if self.counts && !self.names.set(&name, value) {
                    return Err(unknown(&name));
                }
                return Ok(value);
            }
            self.at = start;
        }
        self.choice()
    }

    fn choice(&mut self) -> Answer {
        let condition = self.signs(0)?;
        if !self.takes("?") {
            return Ok(condition);
        }
        let counts = self.counts;
        self.counts = counts && condition != 0.0;
        let yes = self.deeper(Self::assignment)?;
        if !self.takes(":") {
            return Err(say!("the formula has a `?` without a `:`", "公式里有 `?`，却没有 `:`"));
        }
        self.counts = counts && condition == 0.0;
        let no = self.deeper(Self::assignment)?;
        self.counts = counts;
        Ok(if condition != 0.0 { yes } else { no })
    }

    fn signs(&mut self, row: usize) -> Answer {
        let Some(signs) = SIGNS.get(row) else { return self.negated() };
        let mut value = self.signs(row + 1)?;
        while let Some(sign) = signs.iter().find(|sign| self.takes(sign)) {
            let other = self.signs(row + 1)?;
            let flag = |on: bool| f32::from(u8::from(on));
            value = match *sign {
                "||" => flag(value != 0.0 || other != 0.0),
                "&&" => flag(value != 0.0 && other != 0.0),
                "<=" => flag(value <= other),
                ">=" => flag(value >= other),
                "!=" => flag(value != other),
                "==" => flag(value == other),
                "<" => flag(value < other),
                ">" => flag(value > other),
                "+" => value + other,
                "-" => value - other,
                "*" => value * other,
                _ => value / other,
            };
        }
        Ok(value)
    }

    /// A power binds more than the sign in front of it.
    fn negated(&mut self) -> Answer {
        if self.takes("-") {
            return self.deeper(Self::negated).map(|value| -value);
        }
        let value = self.value()?;
        if self.takes("^") {
            self.deeper(Self::negated).map(|by| value.powf(by))
        } else {
            Ok(value)
        }
    }

    fn value(&mut self) -> Answer {
        if self.takes("(") {
            let value = self.deeper(Self::assignment)?;
            return if self.takes(")") { Ok(value) } else { Err(open()) };
        }
        let Some(name) = self.name() else { return self.number() };
        self.at += name.len();
        if self.takes("(") {
            let mut values = vec![self.deeper(Self::assignment)?];
            while self.takes(",") {
                values.push(self.deeper(Self::assignment)?);
            }
            if !self.takes(")") {
                return Err(open());
            }
            return function(&name, &values);
        }
        match &*name {
            "_pi" => Ok(std::f32::consts::PI),
            "_e" => Ok(std::f32::consts::E),
            _ => self.names.get(&name).ok_or_else(|| unknown(&name)),
        }
    }

    fn number(&mut self) -> Answer {
        let rest = self.rest();
        let length = number_length(rest);
        let Ok(value) = rest[..length].parse() else {
            let at = self.at + 1;
            return Err(say!(
                "the formula lacks a value at letter {at}",
                "公式在第 {at} 个字母处少了一个值"
            ));
        };
        self.at += length;
        Ok(value)
    }
}

fn open() -> Words {
    say!("a bracket of the formula is not closed", "公式里有括号没有关上")
}

fn unknown(name: &str) -> Words {
    say!(
        "the formula has no value `{name}`; there are fp0 to fp127, and pos1x, pos1fx and so on",
        "公式里没有 `{name}` 这个值；可以用 fp0 到 fp127，和 pos1x、pos1fx 这样的"
    )
}

/// How many letters at the beginning of a text are a number, such as `-1.5e3`.
pub(crate) fn number_length(text: &str) -> usize {
    let bytes = text.as_bytes();
    let digits = |from: usize| bytes[from..].iter().take_while(|b| b.is_ascii_digit()).count();
    let mut at = usize::from(matches!(bytes.first(), Some(b'-' | b'+')));
    let whole = digits(at);
    at += whole;
    let mut behind = 0;
    if bytes.get(at) == Some(&b'.') {
        behind = digits(at + 1);
        at += 1 + behind;
    }
    if whole + behind == 0 {
        return 0;
    }
    if matches!(bytes.get(at), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(bytes.get(at + 1), Some(b'-' | b'+')));
        let power = digits(at + 1 + sign);
        if power > 0 {
            at += 1 + sign + power;
        }
    }
    at
}

fn function(name: &str, values: &[f32]) -> Answer {
    let one: Option<fn(f32) -> f32> = match name {
        "sin" => Some(f32::sin),
        "cos" => Some(f32::cos),
        "tan" => Some(f32::tan),
        "asin" => Some(f32::asin),
        "acos" => Some(f32::acos),
        "atan" => Some(f32::atan),
        "sinh" => Some(f32::sinh),
        "cosh" => Some(f32::cosh),
        "tanh" => Some(f32::tanh),
        "asinh" => Some(f32::asinh),
        "acosh" => Some(f32::acosh),
        "atanh" => Some(f32::atanh),
        "log2" => Some(f32::log2),
        "log10" | "log" => Some(f32::log10),
        "ln" => Some(f32::ln),
        "exp" => Some(f32::exp),
        "sqrt" => Some(f32::sqrt),
        "sign" => Some(|value| if value == 0.0 { 0.0 } else { value.signum() }),
        "rint" => Some(|value| (value + 0.5).floor()),
        "abs" => Some(f32::abs),
        "deg2rad" => Some(f32::to_radians),
        "rad2deg" => Some(f32::to_degrees),
        "floor" => Some(f32::floor),
        "ceil" => Some(f32::ceil),
        _ => None,
    };
    let count = values.len();
    match (one, name, values) {
        (Some(function), _, [value]) => Ok(function(*value)),
        (None, "atan2", [y, x]) => Ok(y.atan2(*x)),
        (None, "fmod", [value, by]) => Ok(value % by),
        (None, "clamp", [value, one, other]) => Ok(value.max(one.min(*other)).min(one.max(*other))),
        (None, "sum", _) => Ok(values.iter().sum()),
        (None, "avg", _) => Ok(values.iter().sum::<f32>() / count as f32),
        (None, "min", _) => Ok(values.iter().copied().fold(f32::INFINITY, f32::min)),
        (None, "max", _) => Ok(values.iter().copied().fold(f32::NEG_INFINITY, f32::max)),
        _ => Err(say!(
            "formulas have no function `{name}` with {count} values",
            "公式里没有 {count} 个值的函数 `{name}`"
        )),
    }
}
