//! People and anything else with bones, moved by an animation graph.
//!
//! A [`Figure`] is a model with its movements, a [`Graph`] says which of them to play when, and a
//! [`Person`] follows a graph. Whatever a person does, the next thing may begin at once: bones never
//! jump, neither in place nor in speed.

mod adding;
mod bump;
mod crowd;
mod feet;
mod figure;
mod file;
mod footing;
mod graph;
mod leftover;
mod movement;
#[cfg(test)]
mod pairs;
mod parameters;
mod person;
mod physique;
mod playing;
mod rigid;
mod touch;
mod world;

pub use bump::{BUMPED, Bump};
pub use feet::{Floor, Ground, Level, Obstacle, Trunk};
pub use figure::{Bone, Figure, Leg};
pub use file::GraphFile;
pub use graph::{
    Add, Added, Amount, At, Condition, FACTS, Fact, Facts, Graph, Layer, Loose, Play, Rule, State,
    Take,
};
pub use leftover::{Fade, Leftover};
pub use movement::{About, Movement, Stand, abouts};
pub use openwarband_table::{Language, Problem, Words};
pub use parameters::{PARAMETERS, Parameter};
pub use person::{Blow, Doing, Person, STEP};
pub use physique::{Joint, Part, Physique};
pub use playing::{Cause, Told};
pub use rigid::{Rigid, wrap, yaw_of};
pub use touch::{Hit, Target, TargetId, Touch, Whom};
pub use world::{PersonId, SolidId, Times, World};

use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A model that cannot move.
    #[error("{0}")]
    Figure(Words),
    #[error(transparent)]
    Model(#[from] openwarband_model::Error),
    #[error("{path}: {source}")]
    File { path: PathBuf, source: std::io::Error },
    /// Mistakes in a graph, each with its file and line.
    #[error("{}", list(.0))]
    Graph(Vec<Problem>),
}

fn list(problems: &[Problem]) -> String {
    problems.iter().map(Problem::to_string).collect::<Vec<_>>().join("\n")
}

impl Error {
    pub(crate) fn file(path: &Path, source: std::io::Error) -> Self {
        Self::File { path: path.to_owned(), source }
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
