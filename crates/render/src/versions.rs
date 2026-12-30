//! The scene shader in its versions: as it is, and the two that frames with visuals want.
//!
//! Without visuals a frame is drawn by the text as it always was, so that it stays the same to the last bit. What
//! visuals add stands in lines of its own, which are comments in the other versions.

use crate::{Api, Result, renderer::MESH, shader::Shader};
use naga::ShaderStage;
use openwarband_surface::SurfaceFile;
use openwarband_visuals::LAMPS;

const VALUES: &str = include_str!("shaders/values.wgsl");

/// Which version of a shader a pipeline has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Version {
    /// Without visuals.
    Plain,
    /// How far away surfaces are and where they face, at exactly the depth that `Lit` has.
    Facts,
    /// With images that say how open each point is to the light, and with shadows of lamps.
    Lit,
}

/// The scene shader with a technique, or with a function of an author.
pub(crate) struct Versions {
    pub name: String,
    /// What follows the part about meshes.
    text: String,
    file: Option<SurfaceFile>,
    made: [Option<Shader>; 3],
}

impl Versions {
    /// `text` follows the part about meshes. The plain version is made at once.
    pub fn new(name: &str, text: String, file: Option<&SurfaceFile>) -> Result<Self> {
        let mut out =
            Self { name: name.to_owned(), text, file: file.cloned(), made: [const { None }; 3] };
        out.made[0] = Some(out.make(Version::Plain)?);
        Ok(out)
    }

    pub fn has(&self, version: Version) -> bool {
        self.made[version as usize].is_some()
    }

    pub fn keep(&mut self, version: Version, shader: Shader) {
        self.made[version as usize] = Some(shader);
    }

    pub fn get(&mut self, version: Version) -> Result<&mut Shader> {
        if !self.has(version) {
            let shader = self.make(version)?;
            self.keep(version, shader);
        }
        let made = self.made[version as usize].as_mut();
        made.ok_or_else(|| crate::Error::Invalid("a shader without a version".into()))
    }

    /// Any thread can do this.
    pub fn make(&self, version: Version) -> Result<Shader> {
        let mut text = self.text.clone();
        if version != Version::Plain {
            // Both draw the same surfaces, and the second one draws where depths are equal.
            text =
                text.replacen("@builtin(position) clip", "@invariant @builtin(position) clip", 1);
        }
        let mut lamps = "";
        if version == Version::Lit {
            text = text.replace("//& ", "");
            lamps = LAMPS;
        }
        match &self.file {
            None => Shader::parse(&self.name, &[MESH, lamps, &text]),
            Some(file) => {
                text = text.replace("//@ ", "");
                let own = file.own();
                let own = MESH.len() + own.start..MESH.len() + own.end;
                let parts = [MESH, &file.source(), VALUES, lamps, &text];
                Shader::with_foreign(&self.name, &parts, |module| {
                    openwarband_surface::bound(module, &own);
                })
            }
        }
    }
}

/// Compiles stages of a shader ahead of time, where the interface has a compiler that is slow.
pub(crate) fn compile(
    shader: &mut Shader,
    api: Api,
    stages: &[(ShaderStage, &'static str)],
) -> Result<()> {
    #[cfg(windows)]
    if api == Api::Direct3d11 {
        for &(stage, entry) in stages {
            if !shader.ready.contains_key(entry) {
                let code = crate::gpu::compile(shader, stage, entry)?;
                shader.ready.insert(entry, code);
            }
        }
    }
    let _ = (shader, api, stages);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::SCENE;
    use naga::ShaderStage::{Fragment, Vertex};

    fn every(versions: &mut Versions) {
        let lit = ["plain", "thick", "thin", "mixed"];
        for (version, entries) in [
            (Version::Plain, &["plain", "layered", "thick", "thin", "mixed"][..]),
            (Version::Facts, &["facts", "facts_masked", "backdrop_facts"]),
            (Version::Lit, &lit),
        ] {
            let shader = versions.get(version).map_err(|error| error.to_string()).unwrap();
            for entry in entries {
                shader.hlsl(Fragment, entry).unwrap();
                shader.spirv(Fragment, entry).unwrap();
            }
            shader.hlsl(Vertex, "vertex").unwrap();
            shader.spirv(Vertex, "vertex").unwrap();
        }
    }

    #[test]
    fn every_version_becomes_a_shader_for_both_interfaces() {
        every(&mut Versions::new("scene", SCENE.into(), None).unwrap());
        let ember = include_str!("../../../examples/plugins/ember/surfaces/ember.wgsl");
        let ember = SurfaceFile::parse("ember", ember).unwrap();
        every(&mut Versions::new("ember", SCENE.into(), Some(&ember)).unwrap());
    }

    #[test]
    fn a_frame_without_visuals_reads_nothing_of_them() {
        let mut versions = Versions::new("scene", SCENE.into(), None).unwrap();
        assert_eq!(versions.get(Version::Plain).unwrap().layout.len(), 2);
        assert_eq!(versions.get(Version::Facts).unwrap().layout.len(), 2);
        assert_eq!(versions.get(Version::Lit).unwrap().layout.len(), 4);
    }
}
