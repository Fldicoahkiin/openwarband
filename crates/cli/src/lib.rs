//! Scenes described as JSON, built from the game's files and drawn without a window.

pub mod packing;
pub mod picture;
pub mod tour;

pub use openwarband_stage::{
    Fire, day, ground, map, place, resources, scene, solid, stage, things, visuals,
};
