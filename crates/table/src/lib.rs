//! Reads text files that hold a Lua table with nothing but data, and keeps the [`Parameters`] of the
//! engine.
//!
//! `return { … }` with names, texts, numbers, sums of numbers, and tables within tables. Nothing in
//! it can be called, so reading a file takes no longer than its length allows, and every value knows
//! the line it is on. What the names mean is up to the caller, who can report a mistake of his own as
//! a [`Problem`] with the line of the value.
//!
//! ```
//! use openwarband_table::{Kind, Problem, meant, parse, say};
//!
//! let table = parse("return {\n\tsize = 3 / 4,\n\tcolor = \"red\",\n}").unwrap();
//! assert_eq!(table.get("size").unwrap().kind, Kind::Number(0.75));
//!
//! let known = ["size", "colour"];
//! let (name, value) = table.named.iter().find(|(name, _)| !known.contains(&name.as_str())).unwrap();
//! let problem = Problem::new(value.line, say!("a lamp has no `{name}`", "灯没有 `{name}`"))
//!     .hint(meant(name, known))
//!     .in_file("lamps/red.lua");
//! assert_eq!(
//!     problem.to_string(),
//!     "lamps/red.lua:3: a lamp has no `color`\n    Did you mean `colour`?"
//! );
//! ```

mod parameter;
mod problem;
mod read;
mod saved;
mod table;
mod tune;

pub use openwarband_words::{Language, Words, say};
pub use parameter::{By, Form, Given, MOMENTS, Origin, Parameter, Parameters, Present, Weights};
pub use problem::{Problem, Said, meant, short};
pub use read::{Unread, read_file};
pub use saved::{Saved, Watched};
pub use table::{Kind, MOST_BYTES, MOST_DEPTH, Table, Value, parse};
pub use tune::{Number, changed, numbers};
