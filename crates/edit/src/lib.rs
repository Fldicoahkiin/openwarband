//! Changes the scenes of the game, for people and for agents alike.
//!
//! A [`Draft`] is a scene that is being changed. Every change is a [`Command`], which is also a line
//! of text, and commands that belong together make a step that can be taken back. [`diff`] says in
//! such commands what one scene has and another has not. See `docs/editing.md`.

mod brush;
mod command;
mod diff;
mod draft;
mod names;
mod save;
mod text;

pub use brush::{Area, Shape};
pub use command::{Angles, Command, Ground, Height, ObjectId, Spot, Turn, What};
pub use diff::{Diff, diff};
pub use draft::{Draft, Site, Step};
pub use names::{Known, Names};
pub use save::{Saved, save};
pub use text::{Line, parse, parse_line, write};

use std::fmt;
use wse3_words::Words;

/// Why something cannot be done, and what helps.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    /// The same for every problem of a kind, for programs.
    pub code: &'static str,
    /// What is wrong, and what helps.
    said: Box<[Words; 2]>,
    /// The line of the text that it comes from, counted from 1.
    pub line: Option<usize>,
}

impl Problem {
    fn new(code: &'static str, what: Words, help: Words) -> Self {
        Self { code, said: Box::new([what, help]), line: None }
    }

    fn at(self, line: usize) -> Self {
        Self { line: self.line.or(Some(line)), ..self }
    }

    /// What is wrong.
    pub fn what(&self) -> &Words {
        &self.said[0]
    }

    /// What helps.
    pub fn help(&self) -> &Words {
        &self.said[1]
    }

    /// The whole of it in one text.
    pub fn words(&self) -> Words {
        let ([what, help], line) = (&*self.said, self.line);
        let all =
            wse3_words::say!("{what}. {help}.", "{what}。{help}。", what = *what, help = *help);
        match line {
            Some(line) => wse3_words::say!("line {line}: {all}", "第 {line} 行：{all}", all = all),
            None => all,
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.words().fmt(f)
    }
}

impl std::error::Error for Problem {}

pub type Result<T, E = Problem> = std::result::Result<T, E>;
