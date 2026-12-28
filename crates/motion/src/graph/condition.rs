//! Conditions such as `at_rest > 0.8 and alive`.
//!
//! They are turned into a short list of operations once, so that asking takes the same few steps
//! every time.

use wse3_table::{Problem, meant, short};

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
    Height,
    X,
    Y,
}

/// Every fact by its name, and whether it is true or false instead of a number.
pub const FACTS: [(&str, Fact, bool); 8] = [
    ("time", Fact::Time, false),
    ("done", Fact::Done, true),
    ("at_rest", Fact::AtRest, false),
    ("alive", Fact::Alive, true),
    ("push", Fact::Push, false),
    ("height", Fact::Height, false),
    ("x", Fact::X, false),
    ("y", Fact::Y, false),
];

impl Fact {
    /// Whether it is something about the event that a rule waits for.
    pub fn is_told(self) -> bool {
        matches!(self, Self::Push | Self::Height | Self::X | Self::Y)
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
            return Err(Problem::new(line, format!("a condition has {} letters", text.len()))
                .hint(format!("At most {MOST_BYTES} are read. Split it over several rules.")));
        }
        let mut reader =
            Reader { words: words(text, line)?, at: 0, takes, told, steps: vec![], line };
        let gives = reader.level(0, 0)?;
        if let Some(word) = reader.words.get(reader.at) {
            return Err(reader.unexpected(Some(word)));
        }
        if gives != Gives::Truth {
            return Err(Problem::new(line, format!("`{}` is a number", short(text)))
                .hint("Compare it with something, as in `speed > 0.2`."));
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
                None => return Err(Problem::new(line, format!("`{number}` is no number"))),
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
            return Err(Problem::new(line, format!("`{first}` in a condition")).hint(
                "Conditions have names, numbers, and, or, not, < > <= >= == ~= + - * / ( ).",
            ));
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
                return Problem::new(self.line, "`=` in a condition")
                    .hint("Two values are compared with `==`.");
            }
            Some(Word::Sign("!")) => {
                return Problem::new(self.line, "`!` in a condition")
                    .hint("Write `not`, or `~=` for two values that differ.");
            }
            Some(Word::Sign(sign)) => (*sign).to_owned(),
            None => {
                return Problem::new(self.line, "a condition breaks off")
                    .hint("Something is missing at its end, as in `speed >`.");
            }
        };
        Problem::new(self.line, format!("`{found}` where a condition does not go on with it"))
            .hint("Parts are joined with `and` or `or`.")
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
                    format!("`{sign}` between something that is not true or false")
                } else {
                    format!("`{sign}` with something that is no number")
                };
                return Err(Problem::new(self.line, what).hint("As in `time > 0.8 and alive`."));
            }
            self.steps.push(Step::Two(sign));
            left = if level < 3 { Gives::Truth } else { Gives::Number };
        }
    }

    fn single(&mut self, depth: usize) -> Result<Gives, Problem> {
        if depth > MOST_DEPTH {
            return Err(Problem::new(
                self.line,
                format!("more than {MOST_DEPTH} brackets in each other"),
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
                Gives::Truth => Err(Problem::new(self.line, "`-` before something true or false")),
            },
            Some(Word::Sign("(")) => {
                let gives = self.level(0, depth + 1)?;
                if self.words.get(self.at) != Some(&Word::Sign(")")) {
                    return Err(Problem::new(self.line, "a bracket is never closed"));
                }
                self.at += 1;
                Ok(gives)
            }
            Some(Word::Name("not")) => match self.level(3, depth + 1)? {
                Gives::Truth => {
                    self.steps.push(Step::Not);
                    Ok(Gives::Truth)
                }
                Gives::Number => Err(Problem::new(self.line, "`not` before a number")
                    .hint("Put brackets around what it is about: `not (speed > 1)`.")),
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
                Err(Problem::new(self.line, format!("`{name}` belongs to an event"))
                    .hint("Only a rule with `on` can ask about it."))
            }
            Some((_, fact, truth)) => {
                self.steps.push(Step::Fact(*fact));
                Ok(if *truth { Gives::Truth } else { Gives::Number })
            }
            None => {
                let known = FACTS.iter().map(|(known, _, _)| *known);
                Err(Problem::new(self.line, format!("nothing is called `{}`", short(name)))
                    .hint(meant(name, self.takes.iter().copied().chain(known))))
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
