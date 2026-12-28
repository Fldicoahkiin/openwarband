//! What a reader left out, changed or repaired.

use crate::names::short;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LossKind {
    /// In the file and not in the model.
    Unread,
    /// In the model in another form, or resting on an assumption.
    Changed,
    /// The file breaks the rules of its format, and was read in the way that makes sense.
    Repaired,
    /// The file names something that is not there.
    Missing,
}

impl LossKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Unread => "unread",
            Self::Changed => "changed",
            Self::Repaired => "repaired",
            Self::Missing => "missing",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Loss {
    pub kind: LossKind,
    pub what: String,
    /// What is different because of it.
    pub effect: String,
    /// What the author of the file can do.
    pub remedy: String,
    /// How often it happened.
    pub count: usize,
}

impl fmt::Display for Loss {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.kind.name(), self.what)?;
        if self.count > 1 {
            write!(f, " ({} times)", self.count)?;
        }
        write!(f, ". {} {}", self.effect, self.remedy)
    }
}

/// How many different ones are kept. A damaged file can have one for each of its bytes.
const MOST: usize = 256;

/// A list that counts repetitions instead of storing them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Losses(Vec<Loss>);

impl Losses {
    /// Pass `format_args!` and not `format!`: texts are cut at a fixed length, and what is behind it
    /// is not even copied. This matters where the file says how long a text is and how often it
    /// comes.
    pub fn add(
        &mut self,
        kind: LossKind,
        what: impl fmt::Display,
        effect: impl fmt::Display,
        remedy: impl fmt::Display,
    ) {
        let what = short(what);
        if self.0.len() >= MOST && !self.0.iter().any(|loss| loss.kind == kind && loss.what == what)
        {
            let more = "more than can be listed";
            return match self.0.last_mut() {
                Some(last) if last.what == more => last.count += 1,
                _ => self.0.push(Loss {
                    kind,
                    what: more.into(),
                    effect: "Something else is missing or changed.".into(),
                    remedy: "See to the others first.".into(),
                    count: 1,
                }),
            };
        }
        match self.0.iter_mut().find(|loss| loss.kind == kind && loss.what == what) {
            Some(loss) => loss.count += 1,
            None => self.0.push(Loss {
                kind,
                what,
                effect: short(effect),
                remedy: short(remedy),
                count: 1,
            }),
        }
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Loss> {
        self.0.iter()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Endless;

    impl fmt::Display for Endless {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            loop {
                f.write_str("wörd ")?;
            }
        }
    }

    #[test]
    fn long_texts_are_cut_before_they_are_written() {
        let mut losses = Losses::default();
        losses.add(LossKind::Missing, format_args!("the image `{Endless}`"), Endless, Endless);
        let loss = losses.iter().next().unwrap();
        assert!([&loss.what, &loss.effect, &loss.remedy].iter().all(|text| text.len() <= 256));
        assert!(loss.what.starts_with("the image `wörd wörd"));
    }

    #[test]
    fn the_list_ends_with_how_many_more_there_are() {
        let mut losses = Losses::default();
        (0..1000).for_each(|n| losses.add(LossKind::Missing, n, "", ""));
        assert_eq!(losses.iter().count(), MOST + 1);
        assert_eq!(losses.iter().last().unwrap().count, 1000 - MOST);
    }
}
