//! Steps of a pack that change the picture.
//!
//! [`openwarband_visuals`] has read and checked them. They run between the passes of the engine, in the order that the
//! pack says. A step that is off leaves the images that it would have written empty, and whoever reads these gets
//! the value that the pack gives for that.

use crate::{
    Api, Camera, Cascade, Develop, Error, Frame, Job, Light, LightKind, Result, Shadows, VisualsId,
    frame::Visuals,
    gpu::{
        Attachment, Blend, Buffer, BufferKind, Depth, Device, Dispatch, Format, Pipeline,
        PipelineDesc, Resource, Sampler, Texture, TextureDesc, lasting,
    },
    picture::{Image, Steps, Target},
    shader::Shader,
    surface::prepare,
};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use openwarband_visuals::{Binding, ImageFormat, Pack, Place, Shape};
use std::sync::Arc;

/// The shaders of a pack for one graphics interface. They are made without a renderer, on any thread, and
/// [`Renderer::create_visuals`](crate::Renderer::create_visuals) is quick then.
pub struct VisualsCode {
    pack: Arc<Pack>,
    shaders: Vec<Shader>,
}

impl VisualsCode {
    /// `run` is that of [`SurfaceCode::new`](crate::SurfaceCode::new).
    pub fn new(pack: Arc<Pack>, api: Api, run: impl FnOnce(usize, Job)) -> Result<Self> {
        let shader = |step: &openwarband_visuals::Step| {
            Shader::with_foreign(&step.name, &[&step.source.text], |module| {
                step.source.bound(module)
            })
        };
        let mut shaders = pack.steps.iter().map(shader).collect::<Result<Vec<_>>>()?;
        if api == Api::Direct3d11 {
            use naga::ShaderStage::{Compute, Fragment, Vertex};
            let stages = pack.steps.iter().map(|step| match step.source.shape {
                Shape::Picture => vec![(Vertex, "whole"), (Fragment, "main")],
                Shape::Compute => vec![(Compute, "main")],
            });
            prepare(&mut shaders.iter_mut().zip(stages).collect::<Vec<_>>(), run)?;
        }
        Ok(Self { pack, shaders })
    }
}

pub(crate) fn format(format: ImageFormat) -> Format {
    match format {
        ImageFormat::R8 => Format::R8,
        ImageFormat::Rg8 => Format::Rg8,
        ImageFormat::Rgba8 => Format::Rgba8,
        ImageFormat::R16Float => Format::R16Float,
        ImageFormat::Rg16Float => Format::Rg16Float,
        ImageFormat::Rgba16Float => Format::Rgba16Float,
        ImageFormat::R32Float => Format::R32Float,
        ImageFormat::Rg11b10Float => Format::Rg11b10Float,
    }
}

/// An image that belongs to the engine, by the name that packs have for it.
fn engine(name: &str) -> Option<Image> {
    Some(match name {
        "depth" => Image::Metres,
        "normal" => Image::Normal,
        "motion" => Image::Motion,
        "open" => Image::Open,
        "lamps_first" => Image::LampsFirst,
        "lamps_second" => Image::LampsSecond,
        _ => return None,
    })
}

struct StepEntry {
    name: &'static str,
    pipeline: Pipeline,
}

/// `View` of `steps.wgsl`, in vectors of four.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct ViewConstants {
    size: [f32; 4],
    eye: [f32; 4],
    right: [f32; 4],
    up: [f32; 4],
    forward: [f32; 4],
    corner: [f32; 4],
    across: [f32; 4],
    down: [f32; 4],
    clip: [[f32; 4]; 4],
    clip_before: [[f32; 4]; 4],
    sun: [f32; 4],
    sun_light: [f32; 4],
    sky: [f32; 4],
    ground: [f32; 4],
    fog: [f32; 4],
    sun_ends: [f32; 4],
    sun_steps: [f32; 4],
    sun_places: [[[f32; 4]; 4]; 4],
    shift: [f32; 4],
}

/// A pack on the graphics card.
pub(crate) struct VisualsEntry {
    pub pack: Arc<Pack>,
    steps: Vec<StepEntry>,
    /// The numbers of each effect.
    values: Vec<Buffer>,
    /// What steps read of an image that nobody has written.
    empty: Vec<Texture>,
    /// Compute shaders write to these images.
    stored: Vec<bool>,
}

impl VisualsEntry {
    pub fn new(device: &mut dyn Device, code: &VisualsCode) -> Result<Self> {
        let pack = code.pack.clone();
        let mut steps = vec![];
        for (step, shader) in pack.steps.iter().zip(&code.shaders) {
            let formats = step.writes.iter().map(|name| match pack.image(name) {
                Some(n) => format(pack.images[n].format),
                None => engine(name).map_or(Format::Rgba16Float, Image::format),
            });
            let pipeline = match step.source.shape {
                Shape::Compute => device.create_compute(shader, "main")?,
                Shape::Picture => device.create_pipeline(&PipelineDesc {
                    shader,
                    vertex: "whole",
                    fragment: Some("main"),
                    streams: &[],
                    colors: &formats.collect::<Vec<_>>(),
                    depth: Depth::Off,
                    blend: Blend::Replace,
                    two_sided: true,
                })?,
            };
            steps.push(StepEntry { name: lasting(&step.name), pipeline });
        }
        let mut values = vec![];
        for effect in &pack.effects {
            let numbers: usize = effect.values.iter().map(|value| value.start.len()).sum();
            let size = numbers.div_ceil(4).max(1) as u64 * 16;
            values.push(device.create_buffer(BufferKind::Uniform, size, &[], true)?);
        }
        let mut empty = vec![];
        for image in &pack.images {
            let value = (image.empty * 255.0).round() as u8;
            empty.push(device.create_texture(&TextureDesc::texel(&[value; 4]))?);
        }
        let compute = pack.steps.iter().filter(|step| step.source.shape == Shape::Compute);
        let written: Vec<&String> = compute.flat_map(|step| &step.writes).collect();
        let stored = pack.images.iter().map(|image| written.contains(&&image.name)).collect();
        Ok(Self { steps, values, empty, stored, pack })
    }

    pub fn destroy(self, device: &mut dyn Device) {
        for step in self.steps {
            device.destroy_pipeline(step.pipeline);
        }
        for buffer in self.values {
            device.destroy_buffer(buffer);
        }
        for texture in self.empty {
            device.destroy_texture(texture);
        }
    }

    fn on(&self, given: &Visuals, step: usize) -> bool {
        given.effects.get(self.pack.steps[step].effect).is_some_and(|effect| effect.on)
    }

    /// Whether a step that runs takes the place of something that the engine does.
    pub fn replaces(&self, given: &Visuals, place: Place) -> bool {
        let instead = openwarband_visuals::When::Instead(place);
        let mut steps = self.pack.steps.iter().enumerate();
        steps.any(|(n, step)| step.when == instead && self.on(given, n))
    }

    /// Hands over the numbers of the effects.
    pub fn write(&self, device: &mut dyn Device, given: &Visuals) -> Result<()> {
        if given.effects.len() != self.pack.effects.len() {
            return Err(Error::Invalid(format!(
                "values for {} effects, and there are {}",
                given.effects.len(),
                self.pack.effects.len()
            )));
        }
        for ((effect, values), buffer) in
            given.effects.iter().zip(&self.pack.effects).zip(&self.values)
        {
            let wanted: usize = values.values.iter().map(|value| value.start.len()).sum();
            if effect.numbers.len() != wanted {
                let (name, found) = (&values.name, effect.numbers.len());
                return Err(Error::Invalid(format!(
                    "{found} numbers for {name}, which has {wanted}"
                )));
            }
            if effect.on && wanted > 0 {
                let mut numbers = effect.numbers.clone();
                numbers.resize(wanted.div_ceil(4) * 4, 0.0);
                device.write_buffer(*buffer, bytemuck::cast_slice(&numbers))?;
            }
        }
        Ok(())
    }
}

/// An image of a pack for one target. One that keeps what it held takes turns with another.
#[derive(Default)]
struct OwnImage {
    textures: [Option<Texture>; 2],
    latest: usize,
    /// Written in this picture, and in the one before.
    now: bool,
    before: bool,
    /// The latest holds what the pack gives for an image that nobody has written.
    blank: bool,
}

/// The images of a pack for one target.
pub(crate) struct OwnImages {
    id: VisualsId,
    images: Vec<OwnImage>,
}

impl OwnImages {
    pub fn textures(self) -> impl Iterator<Item = Texture> {
        self.images.into_iter().flat_map(|image| image.textures).flatten()
    }
}

/// What the engine has made for steps to read.
#[derive(Clone, Copy)]
pub(crate) struct Made {
    pub view: Buffer,
    pub lamps: Buffer,
    /// What stands still around lamps, and that with what moves.
    pub lamp_maps: [Texture; 2],
    pub sun_maps: Texture,
}

/// Runs the steps of a pack for one picture.
pub(crate) struct Runner<'r> {
    pub entry: &'r VisualsEntry,
    pub given: Visuals<'r>,
    pub made: Made,
    /// The first step that has not run yet.
    next: usize,
}

impl<'r> Runner<'r> {
    pub fn new(
        id: VisualsId,
        entry: &'r VisualsEntry,
        given: Visuals<'r>,
        made: Made,
        device: &mut dyn Device,
        target: &mut Target,
    ) -> Self {
        if target.own.as_ref().is_none_or(|own| own.id != id) {
            target.drop_own(device);
            let images = entry.pack.images.iter().map(|_| OwnImage::default()).collect();
            target.own = Some(OwnImages { id, images });
        }
        for image in target.own.iter_mut().flat_map(|own| &mut own.images) {
            (image.before, image.now) = (image.now, false);
        }
        Self { entry, given, made, next: 0 }
    }

    /// Whether a step takes the place of something that the engine does.
    pub fn replaces(&self, place: Place) -> bool {
        self.entry.replaces(&self.given, place)
    }

    /// Runs what comes before the engine does what belongs to a place. `color` is the picture so far, and changes with
    /// the steps that write it.
    pub fn until(
        &mut self,
        place: Place,
        device: &mut dyn Device,
        target: &mut Target,
        color: &mut Texture,
        steps: &mut Steps,
    ) -> Result<()> {
        while let Some(step) = self.entry.pack.steps.get(self.next)
            && step.when.precedes(place)
        {
            self.run_next(device, target, color, steps)?;
        }
        Ok(())
    }

    /// Runs all that are left, which make the finished picture.
    pub fn rest(
        &mut self,
        device: &mut dyn Device,
        target: &mut Target,
        color: &mut Texture,
        steps: &mut Steps,
    ) -> Result<()> {
        while self.next < self.entry.pack.steps.len() {
            self.run_next(device, target, color, steps)?;
        }
        Ok(())
    }

    fn run_next(
        &mut self,
        device: &mut dyn Device,
        target: &mut Target,
        color: &mut Texture,
        steps: &mut Steps,
    ) -> Result<()> {
        if self.entry.on(&self.given, self.next) {
            self.step(self.next, device, target, color, steps)?;
        }
        self.next += 1;
        Ok(())
    }

    fn step(
        &self,
        n: usize,
        device: &mut dyn Device,
        target: &mut Target,
        color: &mut Texture,
        steps: &mut Steps,
    ) -> Result<()> {
        let step = &self.entry.pack.steps[n];
        let StepEntry { name, pipeline } = self.entry.steps[n];
        // What it reads, before anything takes turns.
        let known = self.given_before(target);
        let mut resources = vec![];
        for binding in &step.source.bindings {
            resources.push(match binding {
                Binding::View => Some(Resource::Buffer(self.made.view)),
                Binding::Lamps => Some(Resource::Buffer(self.made.lamps)),
                Binding::Values => Some(Resource::Buffer(self.entry.values[step.effect])),
                Binding::LampMaps => Some(Resource::Texture(self.made.lamp_maps[0])),
                Binding::LampMapsMoving => Some(Resource::Texture(self.made.lamp_maps[1])),
                Binding::SunMaps => Some(Resource::Texture(self.made.sun_maps)),
                Binding::Smooth => Some(Resource::Sampler(Sampler::Level)),
                Binding::Repeating => Some(Resource::Sampler(Sampler::Surface)),
                Binding::Shadow => Some(Resource::Sampler(Sampler::Shadow)),
                Binding::Image(name) if name == "color" => Some(Resource::Texture(*color)),
                Binding::Image(name) => {
                    Some(Resource::Texture(self.read(device, target, name, steps)?))
                }
                Binding::Before(name) => {
                    let n = self.own(name)?;
                    let image = target.own.as_ref().map(|own| &own.images[n]);
                    let image = image.filter(|image| image.before && known);
                    let texture = image.and_then(|image| {
                        image.textures[if image.now { 1 - image.latest } else { image.latest }]
                    });
                    Some(Resource::Texture(texture.unwrap_or(self.entry.empty[n])))
                }
                Binding::Store(..) => None,
            });
        }
        let mut written = vec![];
        for name in &step.writes {
            written.push(match name.as_str() {
                "color" => target.other(device, *color)?,
                name => self.fill(device, target, name)?,
            });
        }
        let place = |name: &String| step.writes.iter().position(|written| written == name);
        let stores = step.source.bindings.iter().map(|binding| match binding {
            Binding::Store(name, level) => place(name).map(|n| Resource::Level(written[n], *level)),
            _ => None,
        });
        let resources: Option<Vec<Resource>> =
            resources.into_iter().zip(stores).map(|(read, store)| read.or(store)).collect();
        let resources = resources.ok_or_else(|| {
            Error::Invalid(format!("step {name} writes an image that it does not name"))
        })?;
        let bindings = target.groups.get(device, pipeline, &resources)?;
        match step.source.shape {
            Shape::Compute => {
                let [width, height] = self.size(target, &step.writes[0]);
                let groups = [width.div_ceil(8), height.div_ceil(8)];
                steps.compute(name, [Dispatch { pipeline, bindings, groups }]);
            }
            Shape::Picture => {
                let colors =
                    written.iter().map(|to| Attachment::new(*to, Some([0.0; 4]))).collect();
                steps.screens(name, pipeline, bindings, colors);
            }
        }
        if let Some(n) = step.writes.iter().position(|name| name == "color") {
            *color = written[n];
        }
        Ok(())
    }

    /// Whether what images held in the picture before is of use. After a cut it is not.
    fn given_before(&self, target: &Target) -> bool {
        target.view.is_some() && target.follows
    }

    fn own(&self, name: &str) -> Result<usize> {
        let found = self.entry.pack.image(name);
        found.ok_or_else(|| Error::Invalid(format!("no image {name}")))
    }

    fn size(&self, target: &Target, name: &str) -> [u32; 2] {
        match self.entry.pack.image(name).map(|n| &self.entry.pack.images[n]) {
            Some(image) if image.fixed => image.size,
            Some(image) => [0, 1].map(|i| target.size[i].div_ceil(image.size[i])),
            None => target.size,
        }
    }

    /// The image that a step reads. One that nobody has written in this picture is filled first, since steps read it by
    /// pixels.
    fn read(
        &self,
        device: &mut dyn Device,
        target: &mut Target,
        name: &str,
        steps: &mut Steps,
    ) -> Result<Texture> {
        if let Some(image) = engine(name) {
            if let Some(texture) = target.latest(image) {
                return Ok(texture);
            }
            let texture = target.image(device, image)?;
            steps.fill("blank", texture, 1.0);
            return Ok(texture);
        }
        let n = self.own(name)?;
        let known = target.own.as_ref().map(|own| &own.images[n]);
        let known = known.ok_or_else(|| Error::Invalid(format!("no image {name}")))?;
        if known.now || known.blank {
            return Ok(known.textures[known.latest].unwrap_or(self.entry.empty[n]));
        }
        let about = &self.entry.pack.images[n];
        if about.levels > 1 {
            return Ok(self.entry.empty[n]);
        }
        let texture = self.fill(device, target, name)?;
        steps.fill("blank", texture, about.empty);
        if let Some(own) = target.own.as_mut().map(|own| &mut own.images[n]) {
            (own.now, own.blank) = (false, true);
        }
        Ok(texture)
    }

    /// The image that a step writes, made the first time.
    fn fill(&self, device: &mut dyn Device, target: &mut Target, name: &str) -> Result<Texture> {
        if let Some(image) = engine(name) {
            return target.image(device, image);
        }
        let n = self.own(name)?;
        let size = self.size(target, name);
        let about = &self.entry.pack.images[n];
        let own = target.own.as_mut().map(|own| &mut own.images[n]);
        let own = own.ok_or_else(|| Error::Invalid(format!("no image {name}")))?;
        if about.keeps && !own.now {
            own.latest = 1 - own.latest;
        }
        (own.now, own.blank) = (true, false);
        if let Some(texture) = own.textures[own.latest] {
            return Ok(texture);
        }
        let desc = TextureDesc {
            mips: about.levels.min(size[0].max(size[1]).ilog2() + 1),
            stored: self.entry.stored[n],
            ..TextureDesc::target(size, format(about.format))
        };
        if desc.mips < about.levels {
            return Err(Error::Invalid(format!("{name} is too small for {} levels", about.levels)));
        }
        let texture = device.create_texture(&desc)?;
        own.textures[own.latest] = Some(texture);
        Ok(texture)
    }
}

/// What steps want to know about a frame. `views` are the world to clip space matrices of this frame and of the one
/// before, and `shift` is the part of a pixel by which this frame is moved.
pub(crate) fn view(
    frame: &Frame,
    size: [u32; 2],
    views: [Mat4; 2],
    shift: [f32; 2],
    passed: f32,
    shaded: Option<(usize, Shadows, &[Cascade])>,
) -> ViewConstants {
    let Camera { near, far, .. } = frame.camera;
    let camera = &frame.camera;
    let [width, height] = size.map(|edge| edge as f32);
    let [right, up, forward] = [camera.right, camera.up, camera.forward].map(Vec3::from);
    let across = right * ((camera.right_edge - camera.left_edge) / near);
    let down = up * ((camera.bottom_edge - camera.top_edge) / near);
    let corner = forward + right * (camera.left_edge / near) + up * (camera.top_edge / near);
    // What a pixel shows lies a part of a pixel aside from where it would without the shift.
    let corner = corner - across * (shift[0] / width) - down * (shift[1] / height);
    let smooth = shift != [0.0; 2];
    let flag = |on: bool| if on { 1.0 } else { 0.0 };
    let four = |v: Vec3, w: f32| v.extend(w).to_array();
    let sun: Option<&Light> = match shaded {
        Some((index, ..)) => frame.lights.get(index),
        None => frame.lights.iter().find(|light| light.kind == LightKind::Directional),
    };
    let towards = sun.map_or(Vec3::Z, |sun| Vec3::from(sun.place).normalize_or(Vec3::Z));
    let light = sun.map_or(Vec3::ZERO, |sun| Vec3::from(sun.color) / std::f32::consts::PI);
    let exposure = frame.output.develop.map_or(frame.output.exposure, Develop::steady);
    let mut out = ViewConstants {
        size: [width, height, 1.0 / width, 1.0 / height],
        eye: four(camera.position.into(), frame.time),
        right: four(right, passed),
        up: four(up, if smooth { (frame.index % 64) as f32 } else { 0.0 }),
        forward: four(forward, flag(frame.previous.is_some())),
        corner: four(corner, flag(frame.visuals.is_some_and(|visuals| visuals.room))),
        across: four(across, far),
        down: four(down, flag(frame.encoded)),
        clip: views[0].to_cols_array_2d(),
        clip_before: views[1].to_cols_array_2d(),
        sun: four(towards, 0.0),
        sun_light: four(light, 0.0),
        sky: four(frame.sky.into(), 1.0),
        ground: four(frame.ground.into(), 0.0),
        fog: four(frame.fog.color.into(), frame.fog.density),
        sun_ends: [0.0; 4],
        sun_steps: [1.0; 4],
        sun_places: Zeroable::zeroed(),
        shift: [shift[0], shift[1], exposure, 0.0],
    };
    if let Some((_, shadows, cascades)) = shaded {
        out.sun[3] = cascades.len() as f32;
        out.sun_light[3] = shadows.softness;
        out.sky[3] = shadows.resolution as f32;
        for (n, cascade) in cascades.iter().enumerate() {
            out.sun_places[n] = cascade.to_map().to_cols_array_2d();
            out.sun_ends[n] = cascade.end;
            out.sun_steps[n] = cascade.texel;
        }
    }
    out
}
