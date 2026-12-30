//! Games that several people play.
//!
//! The server works everything out and tells the others. Nothing that comes over the network is trusted: lengths,
//! counts, numbers and states are looked at where they are read.

mod client;
mod key;
mod link;
mod message;
mod row;
mod server;
mod wire;

pub use client::{Client, Going, Line, Visitor};
pub use key::{Identity, Key};
pub use link::{Channel, Happening, Limits, Link, PeerId};
pub use message::{About, Sum};
pub use server::{Note, Rules, Server};
