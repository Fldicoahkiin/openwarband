//! Rules for light that a program brings along.
//!
//! The engine's own shader scatters and mirrors light by physical rules. A game that did it in another way looks
//! right only with its own rules, so those can be put in their place, for some materials or for all.

use crate::{
    Api, Job, Result,
    renderer::BARE_SCENE,
    surface::prepare,
    versions::{Version, Versions},
};
use naga::ShaderStage::{Fragment, Vertex};

/// WGSL with a function `technique` that gets a point of a surface and gives its light, as `physical.wgsl` has it:
///
/// ```wgsl
/// fn technique(v: Varying) -> Lit {
///     let texel = textureSample(base_map, surface_sampler, v.uv) * material.color * v.color;
///     return Lit(vec3f(0.0), texel.rgb, texel.a);
/// }
/// ```
///
/// It sees everything of `mesh.wgsl` and `scene.wgsl`. This is for programs, whose text is trusted. Authors of
/// plugins write a [surface](crate::SurfaceFile) instead, which is checked.
///
/// Lines that begin with `//&` are only there in frames with [visuals](crate::Visuals). They can multiply light from
/// all around with `opened.g`, and that of a lamp with `lamp_light(n, v.world)`.
pub struct TechniqueCode {
    pub(crate) scene: Versions,
}

impl TechniqueCode {
    /// The parts of the text follow each other. `run` is that of [`SurfaceCode::new`](crate::SurfaceCode::new).
    pub fn new(name: &str, parts: &[&str], api: Api, run: impl FnOnce(usize, Job)) -> Result<Self> {
        let mut scene = Versions::new(name, [BARE_SCENE, &parts.concat()].concat(), None)?;
        if api == Api::Direct3d11 {
            let entries = ["plain", "layered", "thick", "thin", "mixed"];
            let entries = entries.map(|entry| (Fragment, entry)).into_iter();
            let entries = entries.chain([(Vertex, "vertex")]).collect();
            prepare(&mut [(scene.get(Version::Plain)?, entries)], run)?;
        }
        Ok(Self { scene })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::one_by_one;

    #[test]
    fn a_technique_becomes_shaders_for_both_interfaces() {
        let text = "fn technique(v: Varying) -> Lit { return Lit(vec3f(0.0), v.color.rgb, 1.0); }";
        let mut code = TechniqueCode::new("bare", &[text], Api::Vulkan, one_by_one).unwrap();
        for version in [Version::Plain, Version::Facts, Version::Lit] {
            let shader = code.scene.get(version).unwrap();
            for (stage, entry) in [(Vertex, "vertex"), (Fragment, "plain"), (Fragment, "mixed")] {
                shader.hlsl(stage, entry).unwrap();
                shader.spirv(stage, entry).unwrap();
            }
        }
    }

    #[test]
    fn a_text_without_the_function_is_an_error() {
        let wrong = "fn other(v: Varying) -> Lit { return Lit(vec3f(0.0), vec3f(0.0), 1.0); }";
        assert!(TechniqueCode::new("wrong", &[wrong], Api::Vulkan, one_by_one).is_err());
    }
}
