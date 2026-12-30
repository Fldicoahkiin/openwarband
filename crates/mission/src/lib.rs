//! People, horses and teams in a scene, by the rules and the files of the original.
//!
//! What somebody does comes from `actions.txt` and the clips that it names. He has two [`Channel`]s, one
//! for the whole body or the legs and one for the upper body, and [`Skeleton`] mixes them into a pose.
//!
//! The names of flags and fields are those of the module system of TaleWorlds and of the source of the
//! Warband Script Enhancer; `docs/provenance.md` lists both.

mod actions;
mod channel;
mod skeleton;

pub use actions::{Action, Actions, Flags, Master, Part, PartFlags, RiderTurn};
pub use channel::{Channel, Happens, Held, PARAMETERS, Paces, Start};
pub use skeleton::{Clips, Pose, Section, Sections, Skeleton};
