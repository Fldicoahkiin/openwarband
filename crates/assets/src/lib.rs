//! Reads the files of Mount & Blade: Warband and of its mods.
//!
//! Positions and directions stay in the files' own axes: right-handed, Z up, characters facing +Y,
//! metres. UVs are flipped once so that their origin is the top left of the image.

mod body;
mod brf;
mod carried;
mod document;
mod face;
mod gear;
mod library;
mod models;
mod particles;
mod rig;
mod sco;
mod script;
mod tables;
mod walk;
mod wardrobe;
mod world;

pub use body::BodyShape;
pub use brf::{Archive, Geometry, Material, Mesh, ShaderName, Vertex, Weights};
pub use document::{GroundLayer, GroundPaint, LayerId, MOST_RAISED, Record, SceneDocument, Values};
pub use face::{FaceCode, Shape};
pub use gear::{AT_HAND, Chooser, Offer};
pub use library::{Library, Located};
pub use openwarband_terrain::{Code, Grid};
pub use particles::{Billboard, Keys, ParticleSystem};
pub use rig::{Bone, Clip, Skeleton};
pub use sco::{Layer, Object, ObjectKind, Paint, SceneFile};
pub use script::{PropLight, Started};
pub use tables::{Action, Attachment, Item, ItemKind, Sequence, Skin, Troop};
pub use walk::WalkMesh;
pub use wardrobe::{Outfit, Part, Piece, PieceKind, Side, When};
pub use world::{
    Climate, DayTime, GroundKind, PictureEffect, PlantKind, PropKind, Scene, SceneChange, Sky,
};

use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{path}: {source}")]
    File { path: PathBuf, source: std::io::Error },
    #[error("{0}")]
    Format(String),
    #[error("{path}: {message}")]
    InFile { path: PathBuf, message: String },
    #[error("no {kind} named {name}")]
    Missing { kind: &'static str, name: String },
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

impl Error {
    /// Names the file that a format error came from.
    fn at(self, path: &Path) -> Self {
        match self {
            Self::Format(message) => Self::InFile { path: path.to_owned(), message },
            other => other,
        }
    }
}

fn format<T>(message: impl Into<String>) -> Result<T> {
    Err(Error::Format(message.into()))
}

fn read(path: &Path) -> Result<Vec<u8>> {
    std::fs::read(path).map_err(|source| Error::File { path: path.to_owned(), source })
}

/// Text files are UTF-8 or, from older tools, Windows-1252.
fn decoded(bytes: Vec<u8>) -> String {
    match String::from_utf8(bytes) {
        Ok(text) => text.trim_start_matches('\u{feff}').to_owned(),
        Err(e) => encoding_rs::WINDOWS_1252.decode(e.as_bytes()).0.into_owned(),
    }
}
