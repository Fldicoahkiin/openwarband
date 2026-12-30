//! Conditions such as `at_rest > 0.8 and alive`.
//!
//! They are turned into a short list of operations once, so that asking takes the same few steps
//! every time.

use openwarband_table::{Problem, meant, say, short};

/// Bytes of one condition.
const MOST_BYTES: usize = 1000;
const MOST_DEPTH: usize = 24;

/// Something that a condition can ask about, apart from the values that a graph takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fact {
    Time,
    Done,
    AtRest,
    Alive,
    Push,
    Lift,
    Height,
    Dx,
    Dy,
}

/// Every fact by its name, and whether it is true or false instead of a number.
pub const FACTS: [(&str, Fact, bool); 9] = [
    ("time", Fact::Time, false),
    ("done", Fact::Done, true),
    ("at_rest", Fact::AtRest, false),
    ("alive", Fact::Alive, true),
    ("push", Fact::Push, false),
    ("lift", Fact::Lift, false),
    ("height", Fact::Height, false),
    ("dx", Fact::Dx, false),
    ("dy", Fact::Dy, false),
];

impl Fact {
    /// Whether it is something about the event that a rule waits for.
    pub fn is_told(self) -> bool {
        matches!(self, Self::Push | Self::Lift | Self::Height | Self::Dx | Self::Dy)
    }
}

/// Where the numbers of a condition come from. What is true is 1.
pub trait Facts {
    fn take(&self, take: usize) -> f32;
    fn fact(&self, fact: Fact) -> f32;
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Number(f32),
    Take(usize),
    Fact(Fact),
    Not,
    Negate,
    Two(&'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Condition {
    steps: Vec<Step>,
    /// Values that wait at the same time at most.
    room: usize,
}

const SIGNS: [&str; 14] =
    ["<=", ">=", "==", "~=", "<", ">", "+", "-", "*", "/", "(", ")", "=", "!"];

#[derive(Clone, Debug, PartialEq)]
enum Word<'a> {
    Name(&'a str),
    Number(f32),
    Sign(&'static str),
}

struct Reader<'a> {
    words: Vec<Word<'a>>,
    at: usize,
    takes: &'a [&'a str],
    told: bool,
    steps: Vec<Step>,
    line: u32,
}

/// What a part of a condition gives.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Gives {
    Number,
    Truth,
}

impl Condition {
    /// `takes` are the names of the graph's values, and `told` says whether there is an event to ask
    /// about.
    pub fn parse(text: &str, takes: &[&str], told: bool, line: u32) -> Result<Self, Problem> {
        if text.len() > MOST_BYTES {
            let bytes = text.len();
            return Err(Problem::new(
                line,
                say!("a condition has {bytes} letters", "条件有 {bytes} 个字母"),
            )
            .hint(say!(
                "At most {MOST_BYTES} are read. Split it over several rules.",
                "最多读 {MOST_BYTES} 个。可以拆成几条规则。"
            )));
        }
        let mut reader =
            Reader { words: words(text, line)?, at: 0, takes, told, steps: vec![], line };
        let gives = reader.level(0, 0)?;
        if let Some(word) = reader.words.get(reader.at) {
            return Err(reader.unexpected(Some(word)));
        }
        if gives != Gives::Truth {
            let text = short(text);
            return Err(Problem::new(line, say!("`{text}` is a number", "`{text}` 是一个数字"))
                .hint(say!(
                    "Compare it with something, as in `speed > 0.2`.",
                    "拿它和别的比较，例如 `speed > 0.2`。"
                )));
        }
        let (mut now, mut room) = (0usize, 0);
        for step in &reader.steps {
            match step {
                Step::Not | Step::Negate => {}
                Step::Two(_) => now -= 1,
                _ => now += 1,
            }
            room = room.max(now);
        }
        Ok(Self { steps: reader.steps, room })
    }

    pub fn holds(&self, facts: &impl Facts) -> bool {
        let mut waiting: Vec<f32> = Vec::with_capacity(self.room);
        for step in &self.steps {
            let value = match step {
                Step::Number(number) => *number,
                Step::Take(take) => facts.take(*take),
                Step::Fact(fact) => facts.fact(*fact),
                Step::Not => truth(waiting.pop() == Some(0.0)),
                Step::Negate => -waiting.pop().unwrap_or(0.0),
                Step::Two(sign) => {
                    let (b, a) = (waiting.pop().unwrap_or(0.0), waiting.pop().unwrap_or(0.0));
                    match *sign {
                        "and" => truth(a != 0.0 && b != 0.0),
                        "or" => truth(a != 0.0 || b != 0.0),
                        "<" => truth(a < b),
                        ">" => truth(a > b),
                        "<=" => truth(a <= b),
                        ">=" => truth(a >= b),
                        "==" => truth(a == b),
                        "~=" => truth(a != b),
                        "+" => a + b,
                        "-" => a - b,
                        "*" => a * b,
                        _ => a / b,
                    }
                }
            };
            waiting.push(value);
        }
        waiting.pop().is_some_and(|value| value != 0.0)
    }
}

fn truth(truth: bool) -> f32 {
    f32::from(u8::from(truth))
}

fn words(text: &str, line: u32) -> Result<Vec<Word<'_>>, Problem> {
    let mut out = vec![];
    let mut rest = text.trim_start();
    while let Some(first) = rest.chars().next() {
        let taken = if first.is_ascii_digit() || first == '.' {
            let end = rest.find(|c: char| !c.is_ascii_alphanumeric() && c != '.');
            let number = &rest[..end.unwrap_or(rest.len())];
            match number.parse::<f32>().ok().filter(|n| n.is_finite()) {
                Some(value) => out.push(Word::Number(value)),
                None => {
                    let what = say!("`{number}` is no number", "`{number}` 不是数字");
                    return Err(Problem::new(line, what));
                }
            }
            number.len()
        } else if first.is_alphabetic() || first == '_' {
            let end = rest.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(rest.len());
            out.push(Word::Name(&rest[..end]));
            end
        } else if let Some(sign) = SIGNS.iter().find(|sign| rest.starts_with(**sign)) {
            out.push(Word::Sign(sign));
            sign.len()
        } else {
            let what = say!("`{first}` in a condition", "条件里有 `{first}`");
            return Err(Problem::new(line, what).hint(say!(
                "Conditions have names, numbers, and, or, not, < > <= >= == ~= + - * / ( ).",
                "条件里可以有名字、数字、and、or、not、< > <= >= == ~= + - * / ( )。"
            )));
        };
        rest = rest[taken..].trim_start();
    }
    Ok(out)
}

/// What binds two parts together, the loosest first.
const LEVELS: [&[&str]; 5] =
    [&["or"], &["and"], &["<", ">", "<=", ">=", "==", "~="], &["+", "-"], &["*", "/"]];

impl Reader<'_> {
    fn unexpected(&self, word: Option<&Word>) -> Problem {
        let found = match word {
            Some(Word::Name(name)) => short(name),
            Some(Word::Number(number)) => number.to_string(),
            Some(Word::Sign("=")) => {
                return Problem::new(self.line, say!("`=` in a condition", "条件里有 `=`"))
                    .hint(say!("Two values are compared with `==`.", "比较两个值用 `==`。"));
            }
            Some(Word::Sign("!")) => {
                return Problem::new(self.line, say!("`!` in a condition", "条件里有 `!`")).hint(
                    say!(
                        "Write `not`, or `~=` for two values that differ.",
                        "写 `not`，两个值不同写 `~=`。"
                    ),
                );
            }
            Some(Word::Sign(sign)) => (*sign).to_owned(),
            None => {
                return Problem::new(self.line, say!("a condition breaks off", "条件没有写完"))
                    .hint(say!(
                        "Something is missing at its end, as in `speed >`.",
                        "末尾少了东西，例如 `speed >`。"
                    ));
            }
        };
        let what = say!(
            "`{found}` where a condition does not go on with it",
            "条件在这里不能接 `{found}`"
        );
        Problem::new(self.line, what)
            .hint(say!("Parts are joined with `and` or `or`.", "两部分之间用 `and` 或 `or`。"))
    }

    fn level(&mut self, level: usize, depth: usize) -> Result<Gives, Problem> {
        if level == LEVELS.len() {
            return self.single(depth);
        }
        let mut left = self.level(level + 1, depth)?;
        loop {
            let sign = match self.words.get(self.at) {
                Some(Word::Sign(sign)) => LEVELS[level].iter().find(|s| *s == sign),
                Some(Word::Name(name)) => LEVELS[level].iter().find(|s| *s == name),
                _ => None,
            };
            let Some(sign) = sign else { return Ok(left) };
            self.at += 1;
            let right = self.level(level + 1, depth)?;
            let wanted = if level < 2 { Gives::Truth } else { Gives::Number };
            if left != wanted || right != wanted {
                let what = if level < 2 {
                    say!(
                        "`{sign}` between something that is not true or false",
                        "`{sign}` 两边要是成立或不成立的条件"
                    )
                } else {
                    say!("`{sign}` with something that is no number", "`{sign}` 两边要是数字")
                };
                return Err(Problem::new(self.line, what)
                    .hint(say!("As in `time > 0.8 and alive`.", "例如 `time > 0.8 and alive`。")));
            }
            self.steps.push(Step::Two(sign));
            left = if level < 3 { Gives::Truth } else { Gives::Number };
        }
    }

    fn single(&mut self, depth: usize) -> Result<Gives, Problem> {
        if depth > MOST_DEPTH {
            return Err(Problem::new(
                self.line,
                say!(
                    "more than {MOST_DEPTH} brackets in each other",
                    "括号套了超过 {MOST_DEPTH} 层"
                ),
            ));
        }
        let word = self.words.get(self.at).cloned();
        self.at += 1;
        match word {
            Some(Word::Number(number)) => {
                self.steps.push(Step::Number(number));
                Ok(Gives::Number)
            }
            Some(Word::Sign("-")) => match self.single(depth + 1)? {
                Gives::Number => {
                    self.steps.push(Step::Negate);
                    Ok(Gives::Number)
                }
                Gives::Truth => Err(Problem::new(
                    self.line,
                    say!("`-` before something true or false", "`-` 后面要是数字"),
                )),
            },
            Some(Word::Sign("(")) => {
                let gives = self.level(0, depth + 1)?;
                if self.words.get(self.at) != Some(&Word::Sign(")")) {
                    let what = say!("a bracket is never closed", "括号没有结束");
                    return Err(Problem::new(self.line, what));
                }
                self.at += 1;
                Ok(gives)
            }
            Some(Word::Name("not")) => match self.level(3, depth + 1)? {
                Gives::Truth => {
                    self.steps.push(Step::Not);
                    Ok(Gives::Truth)
                }
                Gives::Number => {
                    let what = say!("`not` before a number", "`not` 后面是数字");
                    Err(Problem::new(self.line, what).hint(say!(
                        "Put brackets around what it is about: `not (speed > 1)`.",
                        "用括号把条件括起来：`not (speed > 1)`。"
                    )))
                }
            },
            Some(Word::Name(name)) if name != "and" && name != "or" => self.name(name),
            word => Err(self.unexpected(word.as_ref())),
        }
    }

    fn name(&mut self, name: &str) -> Result<Gives, Problem> {
        if let Some(take) = self.takes.iter().position(|take| *take == name) {
            self.steps.push(Step::Take(take));
            return Ok(Gives::Number);
        }
        match FACTS.iter().find(|(known, _, _)| *known == name) {
            Some((_, fact, _)) if fact.is_told() && !self.told => {
                let what = say!("`{name}` belongs to an event", "`{name}` 是事件带来的");
                Err(Problem::new(self.line, what).hint(say!(
                    "Only a rule with `on` can ask about it.",
                    "只有写了 `on` 的规则才能用它。"
                )))
            }
            Some((_, fact, truth)) => {
                self.steps.push(Step::Fact(*fact));
                Ok(if *truth { Gives::Truth } else { Gives::Number })
            }
            None => {
                let known = FACTS.iter().map(|(known, _, _)| *known);
                let hint = meant(name, self.takes.iter().copied().chain(known));
                let name = short(name);
                let what = say!("nothing is called `{name}`", "没有叫 `{name}` 的参数");
                Err(Problem::new(self.line, what).hint(hint))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Now;

    impl Facts for Now {
        fn take(&self, _: usize) -> f32 {
            3.0
        }
        fn fact(&self, fact: Fact) -> f32 {
            match fact {
                Fact::Alive => 1.0,
                Fact::AtRest => 0.5,
                _ => 0.0,
            }
        }
    }

    fn ask(text: &str) -> bool {
        Condition::parse(text, &["speed"], false, 7).unwrap().holds(&Now)
    }

    fn error(text: &str) -> String {
        let problem = Condition::parse(text, &["speed"], false, 7).unwrap_err();
        assert_eq!(problem.line, 7);
        format!("{} / {}", problem.what, problem.hint)
    }

    #[test]
    fn a_condition_holds_when_its_parts_do() {
        assert!(ask("speed > 0.2"));
        assert!(ask("alive and at_rest >= 0.5 and not done"));
        assert!(!ask("at_rest > 0.8 and alive or done"));
        assert!(ask("done or speed == 1 + 2"));
        assert!(ask("not (speed < 2) and -speed < -2 * 1.4"));
        assert!(ask("speed - 1 - 1 == 1"));
    }

    #[test]
    fn mistakes_are_explained() {
        assert!(error("sped > 1").contains("Did you mean `speed`?"));
        assert!(error("speed >").contains("breaks off"));
        assert!(error("speed").contains("is a number"));
        assert!(error("speed = 1").contains("`==`"));
        assert!(error("(speed > 1").contains("never closed"));
        assert!(error("speed > 1 alive").contains("`and` or `or`"));
        assert!(error("alive > 1").contains("no number"));
        assert!(error("push > 1").contains("event"));
        assert!(error("speed > 1 & alive").contains("`&`"));
    }

    #[test]
    fn depth_and_length_have_an_end() {
        assert!(error(&"(".repeat(900)).contains("brackets"));
        assert!(error(&"not ".repeat(240)).contains("brackets"));
        assert!(error(&"-".repeat(900)).contains("brackets"));
        assert!(error(&"alive and ".repeat(1000)).contains("letters"));
        assert!(ask(&format!("{}alive", "alive and ".repeat(90))));
    }
}
