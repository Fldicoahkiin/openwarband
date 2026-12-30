//! Games that several people play.
//!
//! The server works everything out and tells the others. Nothing that comes over the network is trusted: lengths,
//! counts, numbers and states are looked at where they are read.

mod book;
mod client;
mod console;
mod edition;
mod key;
mod link;
mod message;
mod row;
mod server;
mod socket;
mod wire;

pub use book::key_in;
pub use client::{Client, Going, Line, Visitor};
pub use console::Console;
pub use edition::Edition;
pub use key::{Identity, Key};
pub use link::{Channel, Happening, Limits, Link, PeerId};
pub use message::About;
pub use server::{Note, Rules, Server};
pub use socket::{Found, PORT, Search, Sign, Socket};
