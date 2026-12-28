//! What goes on in the game from moment to moment: steps of a fixed length, input with its exact
//! times, and questions to the scene.
//!
//! It opens no window, draws nothing and reads no clock. The same input gives the same result, bit
//! for bit, whatever the number of pictures.

mod clock;
mod input;
mod scene;

pub use clock::{Clock, Due, MOST_STEPS, Ticks};
pub use input::{Change, Event, Input, KEYS, Key, MOVING, Recording};
pub use scene::{Ground, Hit, MaterialId, Scene, ShapeId};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Something from the caller cannot be used.
    #[error("{0}")]
    Input(String),
    #[error("{path}: {source}")]
    File { path: std::path::PathBuf, source: std::io::Error },
}

impl Error {
    pub(crate) fn file(path: &std::path::Path, source: std::io::Error) -> Self {
        Self::File { path: path.to_owned(), source }
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
