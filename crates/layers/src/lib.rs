//! Lays small modules over a large one.
//!
//! A plugin is a folder with a `plugin.lua` that says what it is called and what it needs. Beside its scripts it
//! can have a `changes.lua` that says what it changes in the tables of the module, by the names of things:
//!
//! ```lua
//! return {
//!     itm_sword_medieval_a = { value = 900 },
//!     trp_moon_guard = { like = "trp_swadian_knight", name = "Moon Guard", level = 31 },
//!     script_game_start = { run = { after = { { "troop_add_gold", "trp_player", 100 } } } },
//! }
//! ```
//!
//! [`lay`] puts what several of them want over a module, in memory, and gives a [`Folder`] that the engine reads
//! like the one on the disk. It also says who has changed what, and where two of them contradict each other. See
//! `docs/plugins.md`.
//!
//! [`Folder`]: openwarband_module::Folder

mod blocks;
mod change;
mod desk;
mod export;
mod lay;
mod log;
mod look;
mod manifest;
mod patch;
mod path;
mod rules;
mod setup;
mod show;
mod tables;
mod things;
mod went;

pub use desk::{COMMANDS, Command, Desk, Needs, Places, Who};
pub use lay::{
    Found, Laid, Plugin, REMASTER, changes_something, compare, engine, is_plugin, lay, manifest,
    plugins_in, runs,
};
pub use log::{Change, Conflict, Effect, conflicts};
pub use manifest::{Choice, Manifest, Order, Place, Said, Setting, Version, Wanted, sort};
pub use path::{LONGEST_PATH, path_names};
pub use setup::Setup;
