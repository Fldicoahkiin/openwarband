//! Targets with the images that effects need on the way to them, and the passes over whole images.

use crate::{
    Adaptation, Bloom, Camera, Error, Frame, Output, Result, TargetFormat,
    cull::Tiles,
    gpu::{
        Attachment, Bindings, Blend, Buffer, BufferKind, Depth, Device, Dispatch, DrawCall, Format,
        Pass, Pipeline, PipelineDesc, Resource, Sampler, Texture, TextureDesc, Work,
    },
    shader::Shader,
    strokes::Strokes,
};
use glam::{Mat4, Vec3};
use std::ops::Range;

const SCREEN: &str = include_str!("shaders/screen.wgsl");
/// Frames after which the shifts of temporal antialiasing repeat.
const SHIFTS: u32 = 8;
/// Weight of the new frame in the history.
const FRESH: f32 = 0.1;
/// How many times slower an eye gets used to the dark than to the light.
const TO_DARK: f32 = 3.0;

/// Groups of bindings by their contents, made once.
#[derive(Default)]
pub(crate) struct Groups(Vec<(Pipeline, Vec<Resource>, Bindings)>);

impl Groups {
    /// Group 0 of a pipeline with these resources.
    pub fn get(
        &mut self,
        device: &mut dyn Device,
        pipeline: Pipeline,
        resources: &[Resource],
    ) -> Result<Bindings> {
        self.of(device, pipeline, 0, resources)
    }

    /// Any group of a pipeline with these resources, which differ from group to group.
    pub fn of(
        &mut self,
        device: &mut dyn Device,
        pipeline: Pipeline,
        group: usize,
        resources: &[Resource],
    ) -> Result<Bindings> {
        let known = self.0.iter().find(|(p, r, _)| *p == pipeline && r == resources);
        if let Some((_, _, bindings)) = known {
            return Ok(*bindings);
        }
        let bindings = device.create_bindings(pipeline, group, resources)?;
        self.0.push((pipeline, resources.to_vec(), bindings));
        Ok(bindings)
    }

    pub fn clear(&mut self, device: &mut dyn Device) {
        for (_, _, bindings) in self.0.drain(..) {
            device.destroy_bindings(bindings);
        }
    }

    /// Lets go of the groups with an image that is about to go.
    pub fn forget(&mut self, device: &mut dyn Device, texture: Texture) {
        let with = |(_, resources, _): &mut (_, Vec<Resource>, _)| {
            resources.contains(&Resource::Texture(texture))
        };
        for (_, _, bindings) in self.0.extract_if(.., with) {
            device.destroy_bindings(bindings);
        }
    }
}

/// A pass whose draws or dispatches are a range of the frame's list.
pub(crate) enum Step {
    Draw {
        name: &'static str,
        colors: Vec<Attachment<[f32; 4]>>,
        depth: Option<Attachment<f32>>,
        draws: Range<usize>,
    },
    Compute {
        name: &'static str,
        dispatches: Range<usize>,
    },
}

/// The passes of a frame while they are put together.
#[derive(Default)]
pub(crate) struct Steps {
    pub calls: Vec<DrawCall>,
    dispatches: Vec<Dispatch>,
    pub steps: Vec<Step>,
}

impl Steps {
    pub fn clear(&mut self) {
        self.calls.clear();
        self.dispatches.clear();
        self.steps.clear();
    }

    /// Adds a pass that runs one pipeline over the whole of an attachment.
    pub fn screen(
        &mut self,
        name: &'static str,
        pipeline: Pipeline,
        bindings: Bindings,
        color: Attachment<[f32; 4]>,
    ) {
        let first = self.calls.len();
        self.calls.push(whole_screen(pipeline, Some(bindings)));
        let draws = first..self.calls.len();
        self.steps.push(Step::Draw { name, colors: vec![color], depth: None, draws });
    }

    /// Adds a pass of compute shaders.
    pub fn compute(&mut self, name: &'static str, dispatches: impl IntoIterator<Item = Dispatch>) {
        let first = self.dispatches.len();
        self.dispatches.extend(dispatches);
        self.steps.push(Step::Compute { name, dispatches: first..self.dispatches.len() });
    }

    pub fn work(&self) -> Vec<Work<'_>> {
        let work = |step: &Step| match step {
            Step::Draw { name, colors, depth, draws } => Work::Draw(Pass {
                name,
                colors: colors.clone(),
                depth: *depth,
                draws: &self.calls[draws.clone()],
            }),
            Step::Compute { name, dispatches } => {
                Work::Compute { name, dispatches: &self.dispatches[dispatches.clone()] }
            }
        };
        self.steps.iter().map(work).collect()
    }
}

/// One triangle that covers the target.
pub(crate) fn whole_screen(pipeline: Pipeline, bindings: Option<Bindings>) -> DrawCall {
    DrawCall {
        pipeline,
        bindings: [bindings, None, None],
        streams: [None; 2],
        indices: None,
        count: 3,
        first_instance: 0,
        instances: 1,
        arguments: None,
    }
}

/// A pipeline that fills one attachment.
pub(crate) fn screen_pipeline(
    device: &mut dyn Device,
    shader: &Shader,
    fragment: &'static str,
    format: Format,
) -> Result<Pipeline> {
    device.create_pipeline(&PipelineDesc {
        shader,
        vertex: "vertex",
        fragment: Some(fragment),
        streams: &[],
        colors: &[format],
        depth: Depth::Off,
        blend: Blend::Replace,
        two_sided: true,
    })
}

/// Pipelines of the passes over whole images.
pub(crate) struct ScreenPipelines {
    occlusion: Pipeline,
    blur: Pipeline,
    compose: Pipeline,
    resolve: Pipeline,
    display: [Pipeline; 2],
    copy: Pipeline,
    /// The first step to a smaller image, the others, and the way back.
    bloom: [Pipeline; 3],
    /// The first look at how bright a picture is, the steps to a single number, and the eye that gets
    /// used to it.
    adapt: [Pipeline; 3],
    /// Stands in for a glow.
    dark: Texture,
    /// Stands in for an eye that does not adapt.
    one: Texture,
}

impl ScreenPipelines {
    pub fn new(device: &mut dyn Device) -> Result<Self> {
        let parse = |name, source| Shader::parse(name, &[SCREEN, source]);
        let occlusion = parse("occlusion", include_str!("shaders/occlusion.wgsl"))?;
        let compose = parse("compose", include_str!("shaders/compose.wgsl"))?;
        let temporal = parse("temporal", include_str!("shaders/temporal.wgsl"))?;
        let output = parse("output", include_str!("shaders/output.wgsl"))?;
        let bloom = parse("bloom", include_str!("shaders/bloom.wgsl"))?;
        let hdr = Format::Rgba16Float;
        let adapt = parse("adapt", include_str!("shaders/adapt.wgsl"))?;
        let mut texel = |value: u8| {
            device.create_texture(&TextureDesc {
                size: [1, 1],
                layers: None,
                format: Format::Rgba8,
                levels: vec![&[value; 4]],
                shared: false,
            })
        };
        let (dark, one) = (texel(0)?, texel(255)?);
        Ok(Self {
            bloom: [
                screen_pipeline(device, &bloom, "first", hdr)?,
                screen_pipeline(device, &bloom, "down", hdr)?,
                screen_pipeline(device, &bloom, "up", hdr)?,
            ],
            adapt: [
                screen_pipeline(device, &adapt, "measure", hdr)?,
                screen_pipeline(device, &adapt, "gather", hdr)?,
                screen_pipeline(device, &adapt, "adapt", hdr)?,
            ],
            dark,
            one,
            occlusion: screen_pipeline(device, &occlusion, "occlusion", Format::Rgba8)?,
            blur: screen_pipeline(device, &occlusion, "blur", Format::Rgba8)?,
            compose: screen_pipeline(device, &compose, "compose", hdr)?,
            resolve: screen_pipeline(device, &temporal, "resolve", hdr)?,
            display: [
                screen_pipeline(device, &output, "display", Format::Rgba8)?,
                screen_pipeline(device, &output, "display", Format::Bgra8)?,
            ],
            copy: screen_pipeline(device, &output, "copy", hdr)?,
        })
    }
}

/// Colours and depth of the scene pass.
type SceneImages = (Vec<Attachment<[f32; 4]>>, Attachment<f32>);

/// Images between the scene and the target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Image {
    Color,
    Depth,
    Ambient,
    Normal,
    Motion,
    Occlusion,
    /// `Occlusion` without its noise.
    Shade,
    Composed,
    /// The picture of this frame and of the one before take turns.
    History0,
    History1,
}

impl Image {
    const COUNT: usize = 10;

    pub const fn format(self) -> Format {
        match self {
            Self::Depth => Format::Depth32Float,
            Self::Normal => Format::Rgb10a2,
            Self::Motion => Format::Rg16Float,
            Self::Occlusion | Self::Shade => Format::Rgba8,
            _ => Format::Rgba16Float,
        }
    }
}

/// How much an eye that looks at a target has adapted.
struct Eye {
    /// Down to a single texel with the mean.
    steps: [Texture; 4],
    /// The factors of this picture and of the one before, which take turns.
    sees: [Texture; 2],
    latest: usize,
    /// When the latest picture was, in seconds.
    time: f32,
}

pub(crate) struct Target {
    pub texture: Texture,
    pub size: [u32; 2],
    pub format: TargetFormat,
    images: [Option<Texture>; Image::COUNT],
    /// Images that the latest frame drew.
    drawn: Vec<Image>,
    groups: Groups,
    /// Settings of the occlusion, temporal, output, bloom and adaptation passes.
    settings: [Buffer; 5],
    /// Images for bloom, each half as large as the one before. The second list has the light of the
    /// smaller ones added, and ends one earlier.
    glow: [Vec<Texture>; 2],
    eye: Option<Eye>,
    /// What the culling of the next frame starts from.
    pub tiles: Option<Tiles>,
    /// World to clip space of the latest frame, without its shift.
    pub view: Option<Mat4>,
    /// Which history image holds the latest frame, if that frame had temporal antialiasing.
    history: Option<Image>,
}

/// What a frame does on its way to a target.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Route {
    pub occlusion: bool,
    pub temporal: bool,
    pub bloom: bool,
}

impl Route {
    pub fn new(frame: &Frame) -> Self {
        Self {
            occlusion: frame.effects.ambient_occlusion.is_some(),
            temporal: frame.effects.temporal_antialiasing && frame.previous.is_some(),
            bloom: frame.effects.bloom.is_some_and(|bloom| bloom.strength > 0.0),
        }
    }

    /// Whether the scene pass writes images for later passes next to the colour.
    pub fn layered(self) -> bool {
        self.occlusion || self.temporal
    }

    /// Part of a pixel by which this frame is moved, right and down.
    pub fn shift(self, index: u32) -> [f32; 2] {
        if !self.temporal {
            return [0.0; 2];
        }
        // The Halton sequence covers the pixel evenly however many of its points are taken.
        let halton = |base: u32| {
            let (mut rest, mut scale, mut sum) = (index % SHIFTS + 1, 1.0, 0.0);
            while rest > 0 {
                scale /= base as f32;
                sum += scale * (rest % base) as f32;
                rest /= base;
            }
            sum - 0.5
        };
        [halton(2), halton(3)]
    }
}

impl Target {
    pub fn new(
        device: &mut dyn Device,
        texture: Texture,
        size: [u32; 2],
        format: TargetFormat,
    ) -> Result<Self> {
        let mut settings = |size| device.create_buffer(BufferKind::Uniform, size, &[], true);
        Ok(Self {
            texture,
            size,
            format,
            images: [None; Image::COUNT],
            drawn: vec![],
            groups: Groups::default(),
            settings: [settings(80)?, settings(32)?, settings(32)?, settings(16)?, settings(32)?],
            glow: [vec![], vec![]],
            eye: None,
            tiles: None,
            view: None,
            history: None,
        })
    }

    pub fn destroy(mut self, device: &mut dyn Device) {
        self.groups.clear(device);
        for buffer in self.settings {
            device.destroy_buffer(buffer);
        }
        if let Some(tiles) = self.tiles {
            tiles.destroy(device);
        }
        let eye = self.eye.into_iter().flat_map(|eye| eye.steps.into_iter().chain(eye.sees));
        let glow = self.glow.into_iter().flatten().chain(eye);
        for texture in self.images.into_iter().flatten().chain(glow).chain([self.texture]) {
            device.destroy_texture(texture);
        }
    }

    /// Makes an image the first time a frame draws into it.
    fn image(&mut self, device: &mut dyn Device, image: Image) -> Result<Texture> {
        self.drawn.push(image);
        if let Some(texture) = self.images[image as usize] {
            return Ok(texture);
        }
        let texture = device.create_texture(&TextureDesc::target(self.size, image.format()))?;
        self.images[image as usize] = Some(texture);
        Ok(texture)
    }

    /// An image that the latest frame drew.
    pub fn latest(&self, image: Image) -> Option<Texture> {
        self.images[image as usize].filter(|_| self.drawn.contains(&image))
    }

    /// Lets go of what uses an image that is about to go.
    pub fn forget(&mut self, device: &mut dyn Device, texture: Texture) {
        self.groups.forget(device, texture);
    }

    /// Attachments of the scene pass, cleared.
    pub fn scene_attachments(
        &mut self,
        device: &mut dyn Device,
        route: Route,
        background: [f32; 4],
    ) -> Result<SceneImages> {
        self.drawn.clear();
        let direct = self.format == TargetFormat::Rgba16Float && !route.layered() && !route.bloom;
        let color = if direct { self.texture } else { self.image(device, Image::Color)? };
        let mut colors = vec![Attachment::new(color, Some(background))];
        if route.layered() {
            // A normal of zero length, and no movement, where nothing is drawn.
            for (image, clear) in [
                (Image::Ambient, [0.0; 4]),
                (Image::Normal, [0.5, 0.5, 0.5, 1.0]),
                (Image::Motion, [0.0; 4]),
            ] {
                colors.push(Attachment::new(self.image(device, image)?, Some(clear)));
            }
        }
        Ok((colors, Attachment::new(self.image(device, Image::Depth)?, Some(0.0))))
    }

    /// Adds the passes that follow the scene. `transparent` are draws for a pass of their own,
    /// if the scene pass has not taken them. Strokes go over them.
    pub fn finish(
        &mut self,
        device: &mut dyn Device,
        pipelines: &ScreenPipelines,
        frame: &Frame,
        route: Route,
        (transparent, strokes): (Range<usize>, &mut Strokes),
        steps: &mut Steps,
    ) -> Result<()> {
        let direct = self.format == TargetFormat::Rgba16Float && !route.layered() && !route.bloom;
        if direct {
            return self.strokes(device, frame, route, self.texture, strokes, steps);
        }
        let mut color = self.image(device, Image::Color)?;
        if route.occlusion {
            color = self.occlusion(device, pipelines, frame, color, steps)?;
        }
        if !transparent.is_empty() {
            let depth = self.image(device, Image::Depth)?;
            steps.steps.push(Step::Draw {
                name: "transparent",
                colors: vec![Attachment::new(color, None)],
                depth: Some(Attachment::new(depth, None)),
                draws: transparent,
            });
        }
        self.strokes(device, frame, route, color, strokes, steps)?;
        if route.temporal {
            color = self.temporal(device, pipelines, frame, route, color, steps)?;
        } else {
            self.history = None;
        }
        let Output { exposure, tone_curve, white, contrast, saturation, adaptation } = frame.output;
        // A target that takes the light as it is needs the eye only to know what glows.
        let shown = self.format != TargetFormat::Rgba16Float || route.bloom;
        let adapted = match adaptation.filter(|_| shown) {
            Some(adaptation) => self.adapt(device, pipelines, frame, color, adaptation, steps)?,
            None => pipelines.one,
        };
        let glow = match frame.effects.bloom.filter(|_| route.bloom) {
            Some(bloom) => {
                self.bloom(device, pipelines, [color, adapted], (exposure, bloom), steps)?
            }
            None => (pipelines.dark, 0.0),
        };
        let settings = self.settings[2];
        let tone_curve = f32::from(tone_curve as u8);
        let values = [exposure, tone_curve, glow.1, 0.0, contrast, saturation, white.powi(-2), 0.0];
        device.write_buffer(settings, bytemuck::bytes_of(&values))?;
        let pipeline = match self.format {
            TargetFormat::Rgba8 => pipelines.display[0],
            TargetFormat::Bgra8 => pipelines.display[1],
            TargetFormat::Rgba16Float => pipelines.copy,
        };
        let resources = [
            Resource::Buffer(settings),
            Resource::Texture(color),
            Resource::Texture(glow.0),
            Resource::Sampler(Sampler::Image),
            Resource::Texture(adapted),
        ];
        let bindings = self.groups.get(device, pipeline, &resources)?;
        let target = Attachment::new(self.texture, Some([0.0; 4]));
        steps.screen("output", pipeline, bindings, target);
        Ok(())
    }

    /// Adds the passes that measure how bright a picture is. The answer is an image of one texel with
    /// the factor by which the eye has adapted.
    fn adapt(
        &mut self,
        device: &mut dyn Device,
        pipelines: &ScreenPipelines,
        frame: &Frame,
        color: Texture,
        adaptation: Adaptation,
        steps: &mut Steps,
    ) -> Result<Texture> {
        let hdr = Format::Rgba16Float;
        let known = self.eye.is_some() && frame.previous.is_some();
        let eye = match &mut self.eye {
            Some(eye) => eye,
            none => {
                let mut square = |edge| device.create_texture(&TextureDesc::target([edge; 2], hdr));
                let steps = [square(64)?, square(16)?, square(4)?, square(1)?];
                let sees = [square(1)?, square(1)?];
                none.insert(Eye { steps, sees, latest: 0, time: frame.time })
            }
        };
        let passed = (frame.time - eye.time).max(0.0);
        // After a cut it sees at once.
        let share = if known { 1.0 - (-passed / adaptation.seconds).exp() } else { 1.0 };
        (eye.latest, eye.time) = (1 - eye.latest, frame.time);
        let (from, to) = (eye.sees[1 - eye.latest], eye.sees[eye.latest]);
        let settings = self.settings[4];
        let Adaptation { dark, bright, .. } = adaptation;
        let values = [frame.output.exposure, dark, bright, share, TO_DARK, 0.0, 0.0, 0.0];
        device.write_buffer(settings, bytemuck::bytes_of(&values))?;
        let before = if known { from } else { pipelines.one };
        let [measure, gather, adapt] = pipelines.adapt;
        let [first, second, third, mean] = eye.steps;
        for (pipeline, image, to) in [
            (measure, color, first),
            (gather, first, second),
            (gather, second, third),
            (gather, third, mean),
            (adapt, mean, to),
        ] {
            let resources = [
                Resource::Buffer(settings),
                Resource::Texture(image),
                Resource::Texture(before),
                Resource::Sampler(Sampler::Image),
            ];
            let bindings = self.groups.get(device, pipeline, &resources)?;
            steps.screen("adaptation", pipeline, bindings, Attachment::new(to, Some([0.0; 4])));
        }
        Ok(to)
    }

    /// Adds the passes that spread the light above white. The answer is the image with it, and how
    /// much of it to add.
    fn bloom(
        &mut self,
        device: &mut dyn Device,
        pipelines: &ScreenPipelines,
        [color, adapted]: [Texture; 2],
        (exposure, bloom): (f32, Bloom),
        steps: &mut Steps,
    ) -> Result<(Texture, f32)> {
        let sizes = glow_sizes(self.size);
        let hdr = Format::Rgba16Float;
        if self.glow[0].is_empty() {
            for size in &sizes {
                self.glow[0].push(device.create_texture(&TextureDesc::target(*size, hdr))?);
            }
            for size in &sizes[..sizes.len() - 1] {
                self.glow[1].push(device.create_texture(&TextureDesc::target(*size, hdr))?);
            }
        }
        let spread = bloom.spread.clamp(0.0, 4.0);
        let settings = self.settings[3];
        device.write_buffer(settings, bytemuck::bytes_of(&[exposure, spread, 0.0, 0.0]))?;
        let [first, down, up] = pipelines.bloom;
        let mut pass = |groups: &mut Groups, pipeline, [image, smaller]: [Texture; 2], to| {
            let resources = [
                Resource::Buffer(settings),
                Resource::Texture(image),
                Resource::Texture(smaller),
                Resource::Sampler(Sampler::Image),
                Resource::Texture(adapted),
            ];
            let bindings = groups.get(device, pipeline, &resources)?;
            steps.screen("bloom", pipeline, bindings, Attachment::new(to, Some([0.0; 4])));
            Ok::<_, Error>(())
        };
        let [down_to, up_to] = &self.glow;
        let mut from = color;
        for (n, to) in down_to.iter().enumerate() {
            let pipeline = if n == 0 { first } else { down };
            pass(&mut self.groups, pipeline, [from, pipelines.dark], *to)?;
            from = *to;
        }
        for (image, to) in down_to.iter().zip(up_to).rev() {
            pass(&mut self.groups, up, [*image, from], *to)?;
            from = *to;
        }
        // Together the images have as much light as one of them.
        let whole: f32 = (0..sizes.len() as i32).map(|n| spread.powi(n)).sum();
        Ok((from, bloom.strength / whole))
    }

    /// Adds the pass that draws strokes over a picture, if there are any.
    fn strokes(
        &mut self,
        device: &mut dyn Device,
        frame: &Frame,
        route: Route,
        color: Texture,
        strokes: &mut Strokes,
        steps: &mut Steps,
    ) -> Result<()> {
        if strokes.is_empty() {
            return Ok(());
        }
        let depth = self.image(device, Image::Depth)?;
        let first = steps.calls.len();
        let view = (&frame.camera, &frame.fog, self.size, route.shift(frame.index));
        let surfaces = (depth, self.latest(Image::Normal));
        strokes.calls(device, &mut self.groups, surfaces, view, &mut steps.calls)?;
        steps.steps.push(Step::Draw {
            name: "strokes",
            colors: vec![Attachment::new(color, None)],
            depth: None,
            draws: first..steps.calls.len(),
        });
        Ok(())
    }

    fn occlusion(
        &mut self,
        device: &mut dyn Device,
        pipelines: &ScreenPipelines,
        frame: &Frame,
        color: Texture,
        steps: &mut Steps,
    ) -> Result<Texture> {
        let settings = self.settings[0];
        let values = occlusion_settings(frame, self.size);
        device.write_buffer(settings, bytemuck::bytes_of(&values))?;
        let depth = self.image(device, Image::Depth)?;
        let normal = self.image(device, Image::Normal)?;
        let ambient = self.image(device, Image::Ambient)?;
        let raw = self.image(device, Image::Occlusion)?;
        let shade = self.image(device, Image::Shade)?;
        let composed = self.image(device, Image::Composed)?;
        // Both entry points share one group, and the first must not read what it draws.
        let resources = |last| {
            [
                Resource::Buffer(settings),
                Resource::Texture(depth),
                Resource::Texture(normal),
                Resource::Texture(last),
            ]
        };
        let bindings = self.groups.get(device, pipelines.occlusion, &resources(normal))?;
        steps.screen(
            "occlusion",
            pipelines.occlusion,
            bindings,
            Attachment::new(raw, Some([1.0; 4])),
        );
        let bindings = self.groups.get(device, pipelines.blur, &resources(raw))?;
        steps.screen(
            "occlusion blur",
            pipelines.blur,
            bindings,
            Attachment::new(shade, Some([1.0; 4])),
        );
        let resources = [color, ambient, shade].map(Resource::Texture);
        let bindings = self.groups.get(device, pipelines.compose, &resources)?;
        let target = Attachment::new(composed, Some([0.0; 4]));
        steps.screen("compose", pipelines.compose, bindings, target);
        Ok(composed)
    }

    fn temporal(
        &mut self,
        device: &mut dyn Device,
        pipelines: &ScreenPipelines,
        frame: &Frame,
        route: Route,
        color: Texture,
        steps: &mut Steps,
    ) -> Result<Texture> {
        let (next, before) = match self.history {
            Some(Image::History0) => (Image::History1, Some(Image::History0)),
            Some(_) => (Image::History0, Some(Image::History1)),
            None => (Image::History0, None),
        };
        let settings = self.settings[1];
        let [width, height] = self.size.map(|edge| edge as f32);
        let [right, down] = route.shift(frame.index);
        let known = if before.is_some() { 1.0 } else { 0.0 };
        let values = [width, height, FRESH, known, right, down, 0.0, 0.0];
        device.write_buffer(settings, bytemuck::bytes_of(&values))?;
        let old = match before {
            Some(image) => self.image(device, image)?,
            None => color,
        };
        let new = self.image(device, next)?;
        let resources = [
            Resource::Buffer(settings),
            Resource::Texture(color),
            Resource::Texture(old),
            Resource::Texture(self.image(device, Image::Depth)?),
            Resource::Texture(self.image(device, Image::Motion)?),
            Resource::Sampler(Sampler::Image),
        ];
        let bindings = self.groups.get(device, pipelines.resolve, &resources)?;
        let target = Attachment::new(new, Some([0.0; 4]));
        steps.screen("temporal", pipelines.resolve, bindings, target);
        self.history = Some(next);
        Ok(new)
    }
}

/// Images down to one with 30 to 60 rows, so that light spreads over the same share of a picture of
/// any size.
fn glow_sizes(size: [u32; 2]) -> Vec<[u32; 2]> {
    let count = (size[0].min(size[1]) as f32 / 30.0).max(2.0).log2().floor() as u32;
    (1..=count.min(10)).map(|n| size.map(|edge| (edge >> n).max(1))).collect()
}

/// `Settings` of `occlusion.wgsl`.
fn occlusion_settings(frame: &Frame, size: [u32; 2]) -> [[f32; 4]; 5] {
    let Camera {
        left_edge: l, right_edge: r, bottom_edge: b, top_edge: t, near: n, far: f, ..
    } = frame.camera;
    let [width, height] = size.map(|edge| edge as f32);
    let effect = frame.effects.ambient_occlusion.unwrap_or_default();
    let row = |axis: [f32; 3], w| Vec3::from(axis).extend(w).to_array();
    [
        [l / n, t / n, (r - l) / n / width, (b - t) / n / height],
        [n / (f - n), f * n / (f - n), effect.radius, height * n / (t - b)],
        row(frame.camera.right, effect.strength),
        row(frame.camera.up, 0.0),
        row(frame.camera.forward, 0.0),
    ]
}

pub(crate) fn check(frame: &Frame) -> Result<()> {
    if let Some(effect) = frame.effects.ambient_occlusion
        && !(effect.radius > 0.0 && effect.radius.is_finite() && effect.strength.is_finite())
    {
        return Err(Error::Invalid(format!("{effect:?}")));
    }
    if let Some(bloom) = frame.effects.bloom
        && !(bloom.strength >= 0.0 && bloom.strength.is_finite() && bloom.spread.is_finite())
    {
        return Err(Error::Invalid(format!("{bloom:?}")));
    }
    let Output { white, contrast, saturation, adaptation, .. } = frame.output;
    if white.is_nan() || white <= 0.0 {
        return Err(Error::Invalid(format!("white is a light of {white}")));
    }
    let fits = |value: f32, most: f32| (0.0..=most).contains(&value);
    if !fits(contrast, 8.0) || !fits(saturation, 8.0) {
        return Err(Error::Invalid(format!("contrast {contrast} and saturation {saturation}")));
    }
    let works = |eye: Adaptation| {
        let range = eye.dark.is_finite() && eye.bright.is_finite() && eye.dark <= eye.bright;
        range && eye.seconds > 0.0
    };
    if !adaptation.is_none_or(works) {
        return Err(Error::Invalid(format!("{adaptation:?}")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shifts() -> Vec<[f32; 2]> {
        let route = Route { occlusion: false, temporal: true, bloom: false };
        (0..SHIFTS).map(|i| route.shift(i)).collect()
    }

    #[test]
    fn shifts_stay_in_the_pixel_and_average_to_its_middle() {
        let shifts = shifts();
        let sum = shifts.iter().fold([0.0; 2], |sum, s| [sum[0] + s[0], sum[1] + s[1]]);
        assert!(shifts.as_flattened().iter().all(|s| s.abs() < 0.5));
        assert!(sum.iter().all(|s| s.abs() / SHIFTS as f32 <= 0.1), "{sum:?}");
    }

    #[test]
    fn pictures_without_history_are_not_shifted() {
        assert_eq!(Route { occlusion: true, temporal: false, bloom: false }.shift(3), [0.0; 2]);
    }
}
