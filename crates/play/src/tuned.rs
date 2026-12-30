//! Numbers in the files of plugins that somebody tries out while the game runs.
//!
//! Each has a name: the file without its ending, a dot, and the name of the number in it, such as
//! `effects/landing.dust.speed[2]`. What was tried is kept beside the settings of the plugin, so a
//! recording has it too.

use crate::{Choice, Settings};
use openwarband_words::Words;
use std::{collections::BTreeMap, ops::Range};

/// Numbers that take the place of those in the files of a plugin, by name.
pub type Tuned = BTreeMap<String, f64>;

/// A number in a file of a plugin.
#[derive(Clone, Debug, PartialEq)]
pub struct Tunable {
    pub name: String,
    pub value: f64,
    /// What the file says.
    pub written: f64,
    pub limits: [f64; 2],
    /// What it does, if its author says so.
    pub text: Words,
    /// The path within the folder of the plugin, and where the number is written in the file.
    pub file: String,
    pub line: u32,
    pub(crate) at: Range<usize>,
}

/// The start of the names of all numbers in a file.
pub(crate) fn stem(path: &str) -> &str {
    path.rsplit_once('.').map_or(path, |(stem, _)| stem)
}

/// What was tried for a file, by the names that its numbers have in it.
pub(crate) fn of_file<'a>(tuned: &'a Tuned, path: &str) -> impl Iterator<Item = (&'a str, f64)> {
    let stem = stem(path).to_owned();
    let of = move |(name, value): (&'a String, &f64)| {
        Some((name.strip_prefix(&*stem)?.strip_prefix('.')?, *value))
    };
    tuned.iter().filter_map(of)
}

/// The numbers among the values of plugins that are no settings: their names have a dot.
pub(crate) fn among(settings: &Settings, id: &str) -> Tuned {
    let values = settings.get(id).into_iter().flatten();
    let number = |(name, value): (&String, &Choice)| match value {
        Choice::Number(number) if name.contains('.') => Some((name.clone(), *number)),
        _ => None,
    };
    values.filter_map(number).collect()
}
