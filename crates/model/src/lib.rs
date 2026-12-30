//! Reads models and motions into one form.
//!
//! [`Readers`] picks a reader by the content of a file and returns a [`Model`]. Whatever the
//! format, the result uses the axes and the unit of `docs/design.md`: right-handed, Z up, metres,
//! figures facing +Y with their right hand towards +X. What a reader leaves out or changes is
//! listed in [`Model::losses`]. See `docs/model.md`.

mod axes;
mod bytes;
mod check;
mod clip;
mod deform;
mod format;
mod image;
mod loss;
mod mesh;
mod model;
mod names;
mod pose;
mod reader;
mod rig;
mod source;

pub use axes::Space;
pub use clip::{
    Angles, Binding, CameraMotion, Clip, Curve, Ease, Handles, LightMotion, Shape as CurveShape,
    Span, Switch, Track, Turn, Value, Vector, WeightTrack,
};
pub use deform::Deformed;
pub use image::{Pixels, PixelsFormat, Room};
pub use loss::{Loss, LossKind, Losses};
pub use mesh::{Influences, Mesh, Shape, Sphere, Surface};
pub use model::{
    About, AlphaMode, Body, BodyMode, BodyShape, BoneOffset, Constraint, Filter, Finish, Grant,
    Group, GroupEntry, Ik, IkLink, Image, ImageData, Impulse, Joint, JointKind, Material,
    MaterialOffset, Model, Morph, MorphEffect, Node, NormalMap, Outline, Panel, Placement, Ramp,
    Skin, SphereMap, SphereMode, Texture, TextureRef, Toon, UvTransform, Wrap,
};
pub use pose::{Pose, Transform};
pub use reader::{Certainty, Reader, Readers, guarded};
pub use rig::{Rig, Solved};
pub use source::{Assume, Beside, Files, Folder, Limits, NoFiles, Source};

/// Why a file could not be read.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The content is damaged. The model that was read before it should stay in use.
    #[error("{format}: {what}{}", at.map(|at| format!(" (at byte {at})")).unwrap_or_default())]
    Damaged { format: &'static str, what: String, at: Option<usize> },
    /// No reader takes the content.
    #[error("{0}")]
    Unknown(String),
    /// The file asks for more than [`Limits`] allow.
    #[error("{0}")]
    TooLarge(String),
    #[error("{path}: {source}")]
    File { path: std::path::PathBuf, source: std::io::Error },
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
