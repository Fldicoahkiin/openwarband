//! Games that several people play.
//!
//! The server works everything out and tells the others. Nothing that comes over the network is trusted: lengths,
//! counts, numbers and states are looked at where they are read.

mod key;
mod link;

pub use key::{Identity, Key};
pub use link::{Channel, Happening, Limits, Link, PeerId};
