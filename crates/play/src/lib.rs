//! What goes on in the game from moment to moment: steps of a fixed length, input with its exact
//! times, plugins in Lua, and questions to the scene.
//!
//! It opens no window, draws nothing and reads no clock. The same input gives the same result, bit
//! for bit, whatever the number of pictures. See `docs/script.md`.

mod battle;
mod body;
mod camera;
mod clock;
mod drawing;
mod effects;
mod input;
mod looks;
mod map;
mod module;
mod online;
mod others;
mod people;
mod play;
mod plugin;
mod saves;
mod scene;
mod sight;
mod sound;
mod status;
mod surfaces;
mod tuned;
mod visuals;
mod watch;
mod windows;
mod wishes;
mod world;

pub use battle::{Battle, Between, Crowd, Flying, Moved, Soldier, Stand};
pub use body::{Body, Bone, Corner, Figure, NUMBERS, Part};
pub use camera::View;
pub use clock::{Clock, Due, MOST_STEPS, Ticks};
pub use drawing::{Batch, Blend, Drawing, MOST_POINTS, Point};
pub use input::{
    Change, Changed, Event, Hand, Input, KEYS, Key, MOVING, OfPlayer, Recording, Settings,
};
pub use looks::{Look, Looks};
pub use map::Overlook;
pub use module::{KEPT, Module, SHOWN};
pub use online::Online;
pub use openwarband_layers::{Desk, Places};
pub use openwarband_net as net;
pub use openwarband_screens::{Handle, Reading};
pub use openwarband_script::{
    Dress, Flow, Folder, Holder, Hung, Position, Skies, Translation, Weather,
};
pub use openwarband_table::{
    By, Form, Given, MOMENTS, Origin, Parameter, Parameters, Present, Saved, Watched, Weights,
    read_file,
};
pub use openwarband_words::Language;
pub use others::{Away, House, Others};
pub use play::Play;
pub use plugin::{
    Choice, Compiler, ENGINE, FUNCTIONS, Field, Function, Gives, HANDED, Handed, Host, Kind, Line,
    Manifest, Materials, Models, Options, Place, Plugin, Problem, STACK, Said, Setting, Skeleton,
    Spent, Status, Text, VALUES, Version, Wanted, parameter_page, reference, signature,
    tool_reference,
};
pub use saves::SavedGame;
pub use scene::{Ground, Hit, MaterialId, NoRoute, Route, Scene, ShapeId, Walk, Walker};
pub use sound::{MOST_VOICES, Playing, SoundEvent, SoundId, VoiceId, Whence};
pub use surfaces::{Wearer, Worn};
pub use tuned::Tunable;
pub use visuals::{VisualEffect, Visuals};
pub use wishes::{Errand, Pictured};
pub use world::{BodyId, DrawingId, Model, ModelId, Owner, Posed, World};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Something from the caller cannot be used.
    #[error("{0}")]
    Input(String),
    /// Lua failed outside of any plugin.
    #[error("Lua: {0}")]
    Lua(String),
    #[error("{path}: {source}")]
    File { path: std::path::PathBuf, source: std::io::Error },
}

impl Error {
    pub(crate) fn file(path: &std::path::Path, source: std::io::Error) -> Self {
        Self::File { path: path.to_owned(), source }
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
