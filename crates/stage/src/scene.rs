//! The JSON description of a picture.

use glam::Vec3;
use openwarband_render::{self as render, Camera, Fog, LightKind, Output, TransparentOrder};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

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
    pub sky_map: Option<SkyMap>,
    pub fog_color: [f32; 3],
    /// Per metre.
    pub fog_density: f32,
    /// Linear colour and coverage.
    pub background: [f32; 4],
    pub exposure: f32,
    pub tone_curve: ToneCurve,
    /// The light that the tone curve of film shows as white. Without it, nothing gets all the way.
    pub white: Option<f32>,
    /// Above 1, bright parts get brighter and dark ones darker.
    pub contrast: f32,
    /// 0 for grey, and above 1 for stronger colours.
    pub saturation: f32,
    /// Without it, the exposure stays as it is.
    pub adaptation: Option<Adaptation>,
    pub effects: Effects,
    /// How small things look before their coarser levels of detail take over: with 2, half as large as
    /// with 1.
    pub detail: f32,
    /// Leave out what others hide. The picture stays the same.
    pub occlusion_culling: bool,
    /// Draw transparent things in the order of the scene instead of far to near.
    pub keep_order: bool,
    /// Seconds. Moves every person who has no `progress`.
    pub time: f32,
    /// Side of a square floor around the origin, in metres. 0 leaves it out.
    pub floor: f32,
    pub people: Vec<Person>,
    pub props: Vec<Prop>,
    /// A place of the game with all that stands in it. It takes the place of the floor.
    pub place: Option<Place>,
    pub army: Option<Army>,
}

/// Soldiers of the module, each in gear that the table of troops allows and with an action of their
/// own.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Army {
    pub soldiers: u32,
    /// X and Y of the middle. Without it, the first entry point of the place, or the origin.
    pub position: Option<[f32; 2]>,
    /// Metres from one to the next.
    pub spacing: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Place {
    /// Name in scenes.txt.
    pub scene: String,
    /// Folder with the heights of generated grounds. Without it they are flat.
    pub grounds: Option<PathBuf>,
    /// From 0 to 23. Some lights burn only at night.
    pub hour: u32,
    /// How much grass grows, compared with the game. 0 for none.
    pub grass: f32,
    /// How bright the lights of props are, compared with the game. 0 puts them out.
    pub lamps: f32,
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
    /// `towards` points at the light. `color` is irradiance. The first one casts shadows.
    Directional { towards: [f32; 3], color: [f32; 3] },
    /// `color` is intensity. The light fades out at `range` metres.
    Point { position: [f32; 3], color: [f32; 3], range: f32 },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToneCurve {
    None,
    Neutral,
    /// Bright colours turn pale. Pictures of the game look like this.
    Film,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SkyMap {
    /// A sky mesh of the game, such as `skybox_clearday`.
    pub mesh: String,
    /// Radiance of a white texel, as it is seen.
    pub strength: [f32; 3],
    /// The same as it lights the scene. Without it, that of `strength`.
    pub light: Option<[f32; 3]>,
    /// Use the pair of images with a high range, if the game has one.
    pub high_range: bool,
    /// Degrees, counter-clockwise seen from above.
    pub turn: f32,
    pub visible: bool,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Effects {
    pub normal_maps: bool,
    pub specular: bool,
    pub shadows: Option<Shadows>,
    pub ambient_occlusion: Option<AmbientOcclusion>,
    /// Takes more than one frame to show.
    pub temporal_antialiasing: bool,
    pub bloom: Option<Bloom>,
}

/// An eye that gets used to dark and to bright places. See `openwarband_render::Adaptation`.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Adaptation {
    pub dark: f32,
    pub bright: f32,
    pub seconds: f32,
}

/// Light around what is brighter than white.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Bloom {
    pub strength: f32,
    pub spread: f32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Shadows {
    pub distance: f32,
    pub cascades: u32,
    pub resolution: u32,
    pub split: f32,
    pub softness: f32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AmbientOcclusion {
    pub radius: f32,
    pub strength: f32,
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
    /// Seconds that the person is ahead of `time`.
    pub ahead: f32,
    pub position: [f32; 3],
    /// Degrees, counter-clockwise from +Y.
    pub heading: f32,
}

/// A mesh of the game standing on its own.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Prop {
    pub mesh: String,
    pub position: [f32; 3],
    /// Degrees, counter-clockwise from +Y.
    pub heading: f32,
}

impl Default for Army {
    fn default() -> Self {
        Self { soldiers: 100, position: None, spacing: 1.6 }
    }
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
            sky_map: None,
            fog_color: [0.0; 3],
            fog_density: 0.0,
            background: [0.32, 0.38, 0.46, 1.0],
            exposure: 1.0,
            tone_curve: ToneCurve::Neutral,
            white: None,
            contrast: 1.0,
            saturation: 1.0,
            adaptation: None,
            effects: Effects::default(),
            detail: 1.0,
            occlusion_culling: false,
            keep_order: false,
            time: 0.0,
            floor: 6.0,
            people: vec![],
            props: vec![],
            place: None,
            army: None,
        }
    }
}

impl Default for Place {
    fn default() -> Self {
        Self { scene: String::new(), grounds: None, hour: 12, grass: 1.0, lamps: 1.0 }
    }
}

impl Default for View {
    fn default() -> Self {
        Self { eye: [1.1, 3.6, 1.35], target: [0.0, 0.0, 0.95], fov: 34.0, near: 0.05, far: 500.0 }
    }
}

impl Default for SkyMap {
    fn default() -> Self {
        Self {
            mesh: String::new(),
            strength: [1.0; 3],
            light: None,
            high_range: false,
            turn: 0.0,
            visible: true,
        }
    }
}

impl Default for Effects {
    fn default() -> Self {
        let render::Effects { normal_maps, specular, temporal_antialiasing, .. } =
            Default::default();
        Self {
            normal_maps,
            specular,
            shadows: Some(Shadows::default()),
            ambient_occlusion: Some(AmbientOcclusion::default()),
            temporal_antialiasing,
            bloom: Some(Bloom::default()),
        }
    }
}

impl Default for Adaptation {
    fn default() -> Self {
        let render::Adaptation { dark, bright, seconds } = Default::default();
        Self { dark, bright, seconds }
    }
}

impl Default for Bloom {
    fn default() -> Self {
        let render::Bloom { strength, spread } = Default::default();
        Self { strength, spread }
    }
}

impl Default for Shadows {
    fn default() -> Self {
        let render::Shadows { distance, cascades, resolution, split, softness } =
            Default::default();
        Self { distance, cascades, resolution, split, softness }
    }
}

impl Default for AmbientOcclusion {
    fn default() -> Self {
        let render::AmbientOcclusion { radius, strength } = Default::default();
        Self { radius, strength }
    }
}

impl Effects {
    pub const NONE: Self = Self {
        normal_maps: false,
        specular: false,
        shadows: None,
        ambient_occlusion: None,
        temporal_antialiasing: false,
        bloom: None,
    };
}

impl View {
    /// The camera for a picture of this size.
    pub fn seen_at(&self, size: [u32; 2]) -> Camera {
        let [width, height] = size.map(|edge| edge as f32);
        let (eye, target) = (Vec3::from(self.eye), Vec3::from(self.target));
        let fov = self.fov.to_radians();
        Camera::look_at(eye, target, fov, width / height, self.near, self.far)
    }
}

impl Scene {
    pub fn camera(&self) -> Camera {
        self.camera.seen_at(self.size)
    }

    pub fn lights(&self) -> Vec<render::Light> {
        let light = |light: &LightSource| match *light {
            LightSource::Directional { towards, color } => render::Light {
                kind: LightKind::Directional,
                place: towards,
                color,
                range: 0.0,
                casts_shadow: true,
            },
            LightSource::Point { position, color, range } => render::Light {
                kind: LightKind::Point,
                place: position,
                color,
                range,
                casts_shadow: false,
            },
        };
        self.lights.iter().map(light).collect()
    }

    pub fn fog(&self) -> Fog {
        Fog { color: self.fog_color, density: self.fog_density }
    }

    pub fn output(&self) -> Output {
        let tone_curve = match self.tone_curve {
            ToneCurve::None => render::ToneCurve::None,
            ToneCurve::Neutral => render::ToneCurve::Neutral,
            ToneCurve::Film => render::ToneCurve::Film,
        };
        let eye = |eye: Adaptation| render::Adaptation {
            dark: eye.dark,
            bright: eye.bright,
            seconds: eye.seconds,
        };
        Output {
            exposure: self.exposure,
            tone_curve,
            white: self.white.unwrap_or(f32::INFINITY),
            contrast: self.contrast,
            saturation: self.saturation,
            adaptation: self.adaptation.map(eye),
        }
    }

    pub fn order(&self) -> TransparentOrder {
        if self.keep_order { TransparentOrder::AsGiven } else { TransparentOrder::FarToNear }
    }

    pub fn effects(&self) -> render::Effects {
        let shadows = |s: Shadows| render::Shadows {
            distance: s.distance,
            cascades: s.cascades,
            resolution: s.resolution,
            split: s.split,
            softness: s.softness,
        };
        let occlusion = |o: AmbientOcclusion| render::AmbientOcclusion {
            radius: o.radius,
            strength: o.strength,
        };
        render::Effects {
            normal_maps: self.effects.normal_maps,
            specular: self.effects.specular,
            shadows: self.effects.shadows.map(shadows),
            ambient_occlusion: self.effects.ambient_occlusion.map(occlusion),
            temporal_antialiasing: self.effects.temporal_antialiasing,
            bloom: self
                .effects
                .bloom
                .map(|b| render::Bloom { strength: b.strength, spread: b.spread }),
        }
    }
}
