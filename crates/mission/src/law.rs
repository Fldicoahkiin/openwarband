//! Rules of the original that somebody else can put his own in the place of.

use std::{fmt, sync::Arc};

/// A rule with a name. Two rules of the same name are the same.
pub struct Law<F: ?Sized> {
    pub name: String,
    pub run: Arc<F>,
}

impl<F: ?Sized> Law<F> {
    pub fn new(name: impl Into<String>, run: Arc<F>) -> Self {
        Self { name: name.into(), run }
    }
}

impl<F: ?Sized> Clone for Law<F> {
    fn clone(&self) -> Self {
        Self { name: self.name.clone(), run: self.run.clone() }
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
