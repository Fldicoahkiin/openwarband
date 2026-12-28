//! FBX, binary and text, through ufbx: <https://github.com/ufbx/ufbx>.

use super::scene;
use crate::{Certainty, LossKind, Losses, Model, Reader, Result, Source, Space};

pub struct Fbx;

impl Reader for Fbx {
    fn name(&self) -> &str {
        "FBX"
    }

    fn extensions(&self) -> &[&str] {
        &["fbx"]
    }

    fn recognize(&self, source: &Source) -> Certainty {
        if source.bytes.starts_with(b"Kaydara FBX Binary") {
            return Certainty::Yes;
        }
        // The text form starts with comments, then this.
        let start = &source.bytes[..source.bytes.len().min(4096)];
        let marks = [&b"FBXHeaderExtension:"[..], b"; FBX "];
        let known = marks.iter().any(|mark| start.windows(mark.len()).any(|w| w == *mark));
        if known { Certainty::Yes } else { Certainty::No }
    }

    fn read(&self, source: &Source) -> Result<Model> {
        let options =
            ufbx::LoadOpts { file_format: ufbx::FileFormat::Fbx, ..scene::options(source) };
        let scene = scene::load(source, "FBX", options)?;
        let mut losses = Losses::default();
        let settings = &scene.settings;
        let mut unit = settings.unit_meters as f32;
        if !(unit.is_finite() && unit > 0.0) {
            unit = 0.01;
            losses.add(
                LossKind::Repaired,
                "a unit of length that cannot be",
                "The file is taken to be in centimetres.",
                "Export the file again.",
            );
        }
        let axes = &settings.axes;
        let axis = |axis: ufbx::CoordinateAxis, sign: f32| {
            let axis = axis as usize;
            (axis / 2, if axis.is_multiple_of(2) { sign } else { -sign })
        };
        // What is on the right for someone who looks at the front is on the figure's left.
        let (right, front, up) =
            (axis(axes.right, -1.0), axis(axes.front, 1.0), axis(axes.up, 1.0));
        let space = Space::new(right, front, up, unit).unwrap_or_else(|| {
            losses.add(
                LossKind::Changed,
                "axes that the file does not name",
                "Y is taken to be up, and Z to be ahead of the figure.",
                "Export the file again.",
            );
            Space::GLTF.with_scale(unit)
        });
        scene::build(source, "FBX", &scene, space, Model { losses, ..Model::default() })
    }
}
