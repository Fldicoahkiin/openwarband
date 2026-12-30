//! Models and textures that take the place of those of the game, by the names that the game has for them.
//!
//! A pack is a folder `remaster` with these files, and all of them may be missing:
//!
//! ```text
//! remaster/meshes/barrel.glb                  in place of the mesh `barrel` with all its levels of detail
//! remaster/materials/old_planks/color.webp    what models name `materials/old_planks`
//! remaster/textures/planks_1.webp             in place of a texture of the game
//! remaster/replace.lua                        in place of materials of the game
//! ```
//!
//! [`Packs`] finds what is there for a name. [`shape::read`] and [`picture::read`] read the files, on any thread.
//! See `docs/remaster.md`.

mod folder;
pub mod picture;
pub mod shape;

pub use folder::{Made, Pack, Packs, StandIn, Used, bytes};
pub use openwarband_table::Problem;
