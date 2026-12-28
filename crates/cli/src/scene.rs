//! The JSON description of a picture.

use glam::Vec3;
use serde::{Deserialize, Serialize};
use wse3_render::{Camera, Fog, Light, LightKind, Output};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Scene {
    /// Folder name under Modules.
    pub module: String,
    /// Width and height in pixels.
    pub size: [u32; 2],
    pub camera: View,
    pub lights: Vec<LightSource>,
    /// Linear radiance from above and below.
    pub sky: [f32; 3],
    pub ground: [f32; 3],
    pub fog_color: [f32; 3],
    /// Per metre.
    pub fog_density: f32,
    /// Linear colour and coverage.
    pub background: [f32; 4],
    pub exposure: f32,
    pub tone_curve: bool,
    /// Seconds. Moves every person who has no `progress`.
    pub time: f32,
    /// Side of a square floor around the origin, in metres. 0 leaves it out.
    pub floor: f32,
    pub people: Vec<Person>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct View {
    pub eye: [f32; 3],
    pub target: [f32; 3],
    /// Vertical field of view in degrees.
    pub fov: f32,
    pub near: f32,
    pub far: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum LightSource {
    /// `towards` points at the light. `color` is irradiance.
    Directional { towards: [f32; 3], color: [f32; 3] },
    /// `color` is intensity. The light fades out at `range` metres.
    Point { position: [f32; 3], color: [f32; 3], range: f32 },
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Person {
    /// Name in skins.txt. Empty for the first.
    pub skin: String,
    /// Item ids from item_kinds1.txt, worn or held.
    pub items: Vec<String>,
    /// Name in actions.txt. Empty for the rest pose.
    pub action: String,
    /// Which of the action's sequences to play.
    pub variant: usize,
    /// Share of the sequence that has passed, 0 to 1. Without it, `time` decides.
    pub progress: Option<f32>,
    pub position: [f32; 3],
    /// Degrees, counter-clockwise from +Y.
    pub heading: f32,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            module: "Native".into(),
            size: [960, 1280],
            camera: View::default(),
            lights: vec![LightSource::Directional {
                towards: [-0.45, 0.75, 0.8],
                color: [3.4, 3.2, 2.9],
            }],
            sky: [0.42, 0.47, 0.55],
            ground: [0.16, 0.14, 0.12],
            fog_color: [0.0; 3],
            fog_density: 0.0,
            background: [0.32, 0.38, 0.46, 1.0],
            exposure: 1.0,
            tone_curve: true,
            time: 0.0,
            floor: 6.0,
            people: vec![],
        }
    }
}

impl Default for View {
    fn default() -> Self {
        Self { eye: [1.1, 3.6, 1.35], target: [0.0, 0.0, 0.95], fov: 34.0, near: 0.05, far: 500.0 }
    }
}

impl Scene {
    pub fn camera(&self) -> Camera {
        let [width, height] = self.size.map(|edge| edge as f32);
        let View { eye, target, fov, near, far } = self.camera;
        let (eye, target) = (Vec3::from(eye), Vec3::from(target));
        Camera::look_at(eye, target, fov.to_radians(), width / height, near, far)
    }

    pub fn lights(&self) -> Vec<Light> {
        self.lights
            .iter()
            .map(|light| match *light {
                LightSource::Directional { towards, color } => {
                    Light { kind: LightKind::Directional, place: towards, color, range: 0.0 }
                }
                LightSource::Point { position, color, range } => {
                    Light { kind: LightKind::Point, place: position, color, range }
                }
            })
            .collect()
    }

    pub fn fog(&self) -> Fog {
        Fog { color: self.fog_color, density: self.fog_density }
    }

    pub fn output(&self) -> Output {
        Output { exposure: self.exposure, tone_curve: self.tone_curve }
    }
}
