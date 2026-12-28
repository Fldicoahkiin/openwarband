//! What a reader left out, changed or repaired.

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

/// A list that counts repetitions instead of storing them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Losses(Vec<Loss>);

impl Losses {
    pub fn add(
        &mut self,
        kind: LossKind,
        what: impl Into<String>,
        effect: impl Into<String>,
        remedy: impl Into<String>,
    ) {
        let what = what.into();
        match self.0.iter_mut().find(|loss| loss.kind == kind && loss.what == what) {
            Some(loss) => loss.count += 1,
            None => self.0.push(Loss {
                kind,
                what,
                effect: effect.into(),
                remedy: remedy.into(),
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
