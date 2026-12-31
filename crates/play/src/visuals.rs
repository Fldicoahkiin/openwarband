//! What changes the picture, for panels and tools that show it. The program that draws keeps it up to date.
//!
//! Everything that can be changed is one of the [`Parameters`](crate::Parameters): `visuals.<effect>.on` and the other
//! values of an effect, `visuals.preset`, and `picture.shows`.

use openwarband_words::Words;
use std::path::PathBuf;

/// The visual pack of the picture, and how long everything takes. Without a pack only the times are there.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Visuals {
    pub name: Words,
    pub about: Words,
    pub folder: PathBuf,
    /// Names of its presets. The value of `visuals.preset` is a place in this list.
    pub presets: Vec<Words>,
    pub effects: Vec<VisualEffect>,
    /// All passes of the picture in their order, with the milliseconds that the graphics card needs for each. Steps of
    /// a pack are called `effect.function`.
    pub passes: Vec<(String, f32)>,
}

/// An effect of a visual pack.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VisualEffect {
    /// As in the names of its parameters.
    pub name: String,
    pub title: Words,
    /// What all of its steps need.
    pub milliseconds: f32,
}
