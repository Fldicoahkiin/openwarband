//! The shaders of the engine with a function of an author in them.
//!
//! [`openwarband_surface`] has read and checked the function. Here it becomes a part of the shaders of the scene
//! and of shadow maps. Lines of theirs that begin with `//@` are for that, and are comments otherwise.

use crate::{
    Api, Result,
    renderer::{MESH, SCENE, SHADOW},
    shader::Shader,
    versions::{Version, Versions},
};
use openwarband_surface::SurfaceFile;

const VALUES: &str = include_str!("shaders/values.wgsl");

fn shadow(file: &SurfaceFile) -> Result<Shader> {
    let name = format!("shadow with {}", file.name);
    let parts = [MESH, &file.source(), VALUES, &SHADOW.replace("//@ ", "")];
    let own = file.own();
    let own = MESH.len() + own.start..MESH.len() + own.end;
    Shader::with_foreign(&name, &parts, |module| openwarband_surface::bound(module, &own))
}

/// The shaders of a surface for one graphics interface. They are made without a renderer, on any thread,
/// and [`Renderer::create_surface`](crate::Renderer::create_surface) is quick then.
pub struct SurfaceCode {
    pub(crate) file: SurfaceFile,
    pub(crate) scene: Versions,
    pub(crate) shadow: Shader,
}

/// Something that is called with each number below another.
pub type Job<'a> = &'a (dyn Fn(usize) + Sync);

impl SurfaceCode {
    /// For Direct3D 11 there are eight parts to compile, which take up to a second each. `run` gets their
    /// number and what does one of them. It may use as many threads as it likes, and
    /// [`one_by_one`] uses none.
    pub fn new(file: &SurfaceFile, api: Api, run: impl FnOnce(usize, Job)) -> Result<Self> {
        let name = format!("scene with {}", file.name);
        let mut scene = Versions::new(&name, SCENE.into(), Some(file))?;
        let mut shadow = shadow(file)?;
        if api == Api::Direct3d11 {
            use naga::ShaderStage::{Fragment, Vertex};
            let of_scene = ["plain", "layered", "thick", "thin", "mixed"];
            let of_scene = of_scene.map(|entry| (Fragment, entry)).into_iter();
            let of_scene = of_scene.chain([(Vertex, "vertex")]).collect();
            let of_shadow = vec![(Vertex, "vertex"), (Fragment, "masked")];
            let plain = scene.get(Version::Plain)?;
            prepare(&mut [(plain, of_scene), (&mut shadow, of_shadow)], run)?;
        }
        Ok(Self { file: file.clone(), scene, shadow })
    }
}

/// Does all parts of a job on this thread.
pub fn one_by_one(count: usize, job: Job) {
    (0..count).for_each(job);
}

/// Shaders with the stages of them that have to be there.
type Wanted<'s> = (&'s mut Shader, Vec<(naga::ShaderStage, &'static str)>);

/// What Direct3D 11 runs. No other system has its compiler.
#[cfg(not(windows))]
pub(crate) fn prepare(_: &mut [Wanted], _: impl FnOnce(usize, Job)) -> Result<()> {
    Err(crate::Error::Unsupported("Direct3D 11 needs Windows".into()))
}

#[cfg(windows)]
pub(crate) fn prepare(wanted: &mut [Wanted], run: impl FnOnce(usize, Job)) -> Result<()> {
    use std::sync::OnceLock;
    let parts = wanted
        .iter()
        .enumerate()
        .flat_map(|(n, (_, stages))| stages.iter().map(move |stage| (n, *stage, OnceLock::new())));
    let parts: Vec<_> = parts.collect();
    let compile = |n: usize, (stage, entry)| crate::gpu::compile(&*wanted[n].0, stage, entry);
    let job = |n: usize| {
        let (shader, stage, done) = &parts[n];
        done.get_or_init(|| compile(*shader, *stage));
    };
    run(parts.len(), &job);
    // Whoever ran it may have left some out.
    let made = parts.into_iter().map(|(shader, stage, done)| {
        let code = done.into_inner().unwrap_or_else(|| compile(shader, stage));
        code.map(|code| (shader, stage.1, code))
    });
    for (shader, entry, code) in made.collect::<Result<Vec<_>>>()? {
        wanted[shader].0.ready.insert(entry, code);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use naga::ShaderStage::{Fragment, Vertex};

    /// Every stage of the engine's shaders with the author's part in it, for both interfaces.
    #[test]
    fn it_becomes_shaders_for_both_interfaces() {
        let ember = include_str!("../../../examples/plugins/ember/surfaces/ember.wgsl");
        let holes = "fn surface(p: Point) -> Surface {\n    var s = p.material;\n\
            s.alpha *= noise(p.rest_position);\n    return s;\n}";
        let moves = "fn displace(v: Vertex) -> vec3f { return v.normal * 0.01; }";
        // Names that the engine has as well.
        let same = "struct Light { linear: f32 }\nfn linear(x: f32) -> f32 { return x; }\n\
            fn surface(p: Point) -> Surface {\n    var s = p.material;\n\
            let l = Light(0.5);\n    s.roughness = linear(l.linear);\n    return s;\n}";
        for text in [ember, holes, moves, same] {
            let file = SurfaceFile::parse("test", text).unwrap();
            let SurfaceCode { mut scene, shadow, .. } =
                SurfaceCode::new(&file, Api::Vulkan, one_by_one).unwrap();
            let scene = scene.get(Version::Plain).unwrap();
            let of_scene = ["plain", "layered", "thick", "thin", "mixed"].map(|e| (Fragment, e));
            for (stage, entry) in of_scene.into_iter().chain([(Vertex, "vertex")]) {
                scene.hlsl(stage, entry).unwrap();
                scene.spirv(stage, entry).unwrap();
            }
            for (stage, entry) in [(Vertex, "vertex"), (Fragment, "masked")] {
                shadow.hlsl(stage, entry).unwrap();
                shadow.spirv(stage, entry).unwrap();
            }
        }
    }

    #[test]
    fn the_deepest_text_that_may_be_fits_an_ordinary_thread() {
        let chain = |link: &str, count: usize| link.repeat(count);
        let sum = format!("s.roughness = 1.0{};", chain("+p.uv.x", 330));
        let members = format!("s.roughness = p.position{}.x;", chain(".xyz", 990));
        let signs = format!("s.alpha = select(0.0, 1.0, {}true);", chain("!", 150));
        let conditions = "if p.uv.x>1.0{s.alpha=0.5;}".to_owned()
            + &chain("else if p.uv.x>1.0{s.alpha=0.5;}", 97);
        let blocks = chain("if p.uv.x>1.0{", 97) + "s.alpha=0.5;" + &chain("}", 97);
        for inner in [sum, members, signs, conditions, blocks] {
            let text = format!(
                "fn surface(p: Point) -> Surface {{ var s = p.material; {inner} return s; }}"
            );
            let make = move || {
                let file = SurfaceFile::parse("deep", &text).unwrap();
                let mut code = SurfaceCode::new(&file, Api::Vulkan, one_by_one).unwrap();
                let scene = code.scene.get(Version::Plain).unwrap();
                scene.hlsl(Fragment, "plain").unwrap();
                scene.spirv(Fragment, "plain").unwrap();
            };
            // What a thread has if nobody asks for more.
            std::thread::Builder::new().stack_size(2 << 20).spawn(make).unwrap().join().unwrap();
        }
    }

    #[test]
    fn loops_of_an_author_count_their_steps() {
        let endless = "fn surface(p: Point) -> Surface {\n    var s = p.material;\n\
            loop { s.roughness += 0.1; if s.roughness < 0.0 { break; } }\n    return s;\n}";
        let file = SurfaceFile::parse("endless", endless).unwrap();
        let mut code = SurfaceCode::new(&file, Api::Vulkan, one_by_one).unwrap();
        let (text, _) = code.scene.get(Version::Plain).unwrap().hlsl(Fragment, "plain").unwrap();
        assert!(text.contains("steps_of_loops"), "{text}");
    }
}
