//! Rules of the original that somebody else can put his own in the place of.

use std::{fmt, sync::Arc};

/// A rule with a name. Two rules of the same name are the same.
pub struct Law<F: ?Sized> {
    pub name: String,
    pub run: Arc<F>,
    /// It is that of the original, and whoever knows more already may work it out without asking it.
    is_usual: bool,
}

impl<F: ?Sized> Law<F> {
    pub fn new(name: impl Into<String>, run: Arc<F>) -> Self {
        Self { name: name.into(), run, is_usual: false }
    }

    /// The rule of the original.
    pub(crate) fn usual(run: Arc<F>) -> Self {
        Self { name: "native".into(), run, is_usual: true }
    }

    pub(crate) fn is_usual(&self) -> bool {
        self.is_usual
    }
}

impl<F: ?Sized> Clone for Law<F> {
    fn clone(&self) -> Self {
        Self { name: self.name.clone(), run: self.run.clone(), is_usual: self.is_usual }
    }
}

impl<F: ?Sized> PartialEq for Law<F> {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl<F: ?Sized> fmt::Debug for Law<F> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_tuple("Law").field(&self.name).finish()
    }
}
