//! Sounds: files, voices around a listener, and the way to the speakers.
//!
//! - [`Clip`] is a sound in memory. [`Clip::read`] takes WAV, OGG Vorbis, MP3 and FLAC.
//! - [`Mixer`] turns voices into samples. It knows no device and no clock, so the same commands give
//!   the same samples.
//! - `Speaker` has a mixer on a thread of its own and plays what comes out. It goes on without a
//!   device, and with the next one when the present one goes away.
//!
//! It knows nothing of pictures, plugins or the game.

mod clip;
mod decode;
mod mixer;
#[cfg(feature = "speaker")]
mod speaker;

pub use clip::{Clip, Limits};
pub use mixer::{Change, Command, Listener, MOST_VOICES, Mixer, Place, Start, VoiceId};
#[cfg(feature = "speaker")]
pub use speaker::{Report, Speaker};

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("{name} is no sound that can be read: {what}")]
    Unknown { name: String, what: String },
    #[error("{name} is damaged: {what}")]
    Damaged { name: String, what: String },
    #[error("{name} is too large: {what}")]
    TooLarge { name: String, what: String },
    #[error("{0}")]
    Invalid(String),
    #[error("no sound: {0}")]
    Device(String),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
