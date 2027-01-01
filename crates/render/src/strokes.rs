//! Triangles that a program makes anew for every picture: trails, dust, cracks in the ground.

use crate::{
    Camera, Error, Fog, Result, TextureId,
    gpu::{
        Blend, Buffer, BufferKind, Depth, Device, DrawCall, Format, Pipeline, PipelineDesc,
        Resource, Sampler, Stream, Texture, TextureDesc, VertexFormat,
    },
    picture::Groups,
    shader::Shader,
};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StrokeKind {
    /// Covers what is behind it by its alpha. It fades over this many metres in front of a surface.
    Mix { soft: f32 },
    /// Adds its colour, scaled by alpha, to what is behind it.
    Add { soft: f32 },
    /// Is painted onto the surfaces that lie within `reach` metres on either side of the triangle.
    /// It fades over the last third, and on walls between 18 and 28 centimetres.
    Mark { reach: f32 },
    /// Letters of a font of Warband, which is their picture. They have a black rim, as with
    /// [`SheetKind::Letters`](crate::SheetKind::Letters).
    Letters,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct StrokeCorner {
    pub position: [f32; 3],
    /// sRGB, with linear alpha. Numbers above 1 go on in the same way, and are brighter than white.
    pub color: [f32; 4],
    /// The place in the picture, from its top left corner.
    pub uv: [f32; 2],
}

/// Triangles that go over the scene and over the strokes before them. They take no light.
///
/// Meshes with joints are no surfaces here: nothing fades in front of them, and marks leave them
/// out. Frames without ambient occlusion and temporal antialiasing do not know which ones they are.
#[derive(Clone, Copy, Debug)]
pub struct Stroke<'a> {
    pub kind: StrokeKind,
    /// A picture that is multiplied with the colours. Marks have none.
    pub picture: Option<TextureId>,
    /// Three for each triangle.
    pub corners: &'a [StrokeCorner],
}

impl<'a> Stroke<'a> {
    /// Without a picture.
    pub fn new(kind: StrokeKind, corners: &'a [StrokeCorner]) -> Self {
        Self { kind, picture: None, corners }
    }
}

/// `Corners` of `strokes.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Triangle {
    places: [[f32; 4]; 3],
    colors: [[f32; 4]; 3],
    uvs: [[f32; 2]; 3],
}

const TRIANGLES: Stream = Stream {
    stride: size_of::<Triangle>() as u32,
    per_instance: true,
    attributes: &[
        (0, VertexFormat::Float4, 0),
        (1, VertexFormat::Float4, 16),
        (2, VertexFormat::Float4, 32),
        (3, VertexFormat::Float4, 48),
        (4, VertexFormat::Float4, 64),
        (5, VertexFormat::Float4, 80),
        (6, VertexFormat::Float4, 96),
        (7, VertexFormat::Float2, 112),
    ],
};

/// `Settings` of `strokes.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Settings {
    view_projection: [[f32; 4]; 4],
    eye: [f32; 4],
    rays: [f32; 4],
    depth: [f32; 4],
    right: [f32; 4],
    up: [f32; 4],
    forward: [f32; 4],
    fog: [f32; 4],
    low_fog: [f32; 4],
}

/// Where fog lies low, as shaders have it. Heights are counted from `from`.
pub(crate) fn low_fog(fog: &Fog, from: f32) -> [f32; 4] {
    let low = fog.low;
    [low.base - from, 1.0 / low.depth.max(0.1), low.more, 0.0]
}

/// Corners of the room around a triangle.
const VOLUME: u32 = 24;

pub(crate) struct Strokes {
    pipelines: [Pipeline; 4],
    settings: Buffer,
    /// Stands in for the image of normals, and for a picture.
    blank: Texture,
    /// The triangles of a picture, and for how many there is room.
    triangles: Option<(Buffer, usize)>,
    // Kept between pictures for its memory.
    list: Vec<Triangle>,
    calls: Vec<Call>,
}

/// Triangles that follow each other.
struct Call {
    pipeline: usize,
    picture: Option<Texture>,
    first: u32,
    count: u32,
}

impl Strokes {
    pub fn new(device: &mut dyn Device) -> Result<Self> {
        let shader = Shader::parse("strokes", &[include_str!("shaders/strokes.wgsl")])?;
        let mut pipeline = |vertex, fragment, blend, two_sided| {
            device.create_pipeline(&PipelineDesc {
                shader: &shader,
                vertex,
                fragment: Some(fragment),
                streams: &[TRIANGLES],
                colors: &[Format::Rgba16Float],
                depth: Depth::Off,
                blend,
                two_sided,
            })
        };
        let pipelines = [
            pipeline("flat_vertex", "mix_fragment", Blend::Over, true)?,
            pipeline("flat_vertex", "add_fragment", Blend::Add, true)?,
            pipeline("mark_vertex", "mark_fragment", Blend::Over, false)?,
            pipeline("flat_vertex", "letters_fragment", Blend::Over, true)?,
        ];
        let size = size_of::<Settings>() as u64;
        let settings = device.create_buffer(BufferKind::Uniform, size, &[], true)?;
        let blank = device.create_texture(&TextureDesc::texel(&[255; 4]))?;
        Ok(Self { pipelines, settings, blank, triangles: None, list: vec![], calls: vec![] })
    }

    pub fn is_empty(&self) -> bool {
        self.calls.is_empty()
    }

    /// Checks what a picture gets and puts it together. Nothing of an earlier one stays. `find` finds
    /// the pictures on them.
    pub fn collect(
        &mut self,
        strokes: &[Stroke],
        find: impl Fn(TextureId) -> Result<Texture>,
    ) -> Result<()> {
        self.list.clear();
        self.calls.clear();
        for (i, stroke) in strokes.iter().enumerate() {
            let (which, metres) = match stroke.kind {
                StrokeKind::Mix { soft } => (0, soft),
                StrokeKind::Add { soft } => (1, soft),
                StrokeKind::Mark { reach } => (2, reach),
                StrokeKind::Letters => (3, 0.0),
            };
            let (triangles, rest) = stroke.corners.as_chunks::<3>();
            let fits = which != 2 || stroke.picture.is_none();
            if !(rest.is_empty() && fits && (0.0..=1000.0).contains(&metres)) {
                let count = stroke.corners.len();
                let Stroke { kind, picture, .. } = stroke;
                let text = format!("stroke {i}: {kind:?} with {count} corners and {picture:?}");
                return Err(Error::Invalid(text));
            }
            let first = self.list.len();
            self.list.extend(triangles.iter().map(|corners| Triangle {
                places: corners.map(|StrokeCorner { position: [x, y, z], .. }| [x, y, z, metres]),
                colors: corners.map(|corner| corner.color),
                uvs: corners.map(|corner| corner.uv),
            }));
            if !triangles.is_empty() {
                let (first, count) = (first as u32, triangles.len() as u32);
                let picture = stroke.picture.map(&find).transpose()?;
                self.calls.push(Call { pipeline: which, picture, first, count });
            }
        }
        Ok(())
    }

    /// Adds the calls that draw what was collected, for a pass that has only the colour attached.
    /// `shift` is the part of a pixel by which the scene was moved.
    pub fn calls(
        &mut self,
        device: &mut dyn Device,
        groups: &mut Groups,
        (depth, normals): (Texture, Option<Texture>),
        (camera, fog, size, shift, encoded): (&Camera, &Fog, [u32; 2], [f32; 2], bool),
        calls: &mut Vec<DrawCall>,
    ) -> Result<()> {
        let mut settings = settings(camera, fog, size, shift)?;
        settings.depth[2] = f32::from(normals.is_some());
        settings.depth[3] = f32::from(encoded);
        device.write_buffer(self.settings, bytemuck::bytes_of(&settings))?;
        let buffer = match self.triangles {
            Some((buffer, room)) if room >= self.list.len() => buffer,
            old => {
                let room = self.list.len().next_power_of_two().max(256);
                let bytes = (room * size_of::<Triangle>()) as u64;
                let buffer = device.create_buffer(BufferKind::Vertex, bytes, &[], true)?;
                if let Some((old, _)) = old {
                    device.destroy_buffer(old);
                }
                self.triangles = Some((buffer, room));
                buffer
            }
        };
        device.write_buffer(buffer, bytemuck::cast_slice(&self.list))?;
        for call in &self.calls {
            let pipeline = self.pipelines[call.pipeline];
            let resources = [
                Resource::Buffer(self.settings),
                Resource::Texture(depth),
                Resource::Texture(normals.unwrap_or(self.blank)),
                Resource::Texture(call.picture.unwrap_or(self.blank)),
                Resource::Sampler(Sampler::Surface),
            ];
            let bindings = groups.get(device, pipeline, &resources)?;
            calls.push(DrawCall {
                pipeline,
                bindings: [Some(bindings), None, None, None],
                streams: [Some(buffer), None],
                indices: None,
                count: if call.pipeline == 2 { VOLUME } else { 3 },
                first_instance: call.first,
                instances: call.count,
                arguments: None,
            });
        }
        Ok(())
    }
}

fn settings(camera: &Camera, fog: &Fog, size: [u32; 2], shift: [f32; 2]) -> Result<Settings> {
    let Camera {
        left_edge: l, right_edge: r, bottom_edge: b, top_edge: t, near: n, far: f, ..
    } = *camera;
    let [width, height] = size.map(|edge| edge as f32);
    let [right, down] = shift;
    let step = [(r - l) / n / width, (b - t) / n / height];
    // Places are counted from the eye: far from the origin that leaves more digits.
    let from_eye = Camera { position: [0.0; 3], ..*camera };
    let moved = Vec3::new(2.0 * right / width, -2.0 * down / height, 0.0);
    let view_projection = Mat4::from_translation(moved) * from_eye.view_projection()?;
    let wide = |v: [f32; 3]| [v[0], v[1], v[2], 0.0];
    Ok(Settings {
        view_projection: view_projection.to_cols_array_2d(),
        eye: wide(camera.position),
        rays: [l / n - step[0] * right, t / n - step[1] * down, step[0], step[1]],
        depth: [n / (f - n), f * n / (f - n), 0.0, 0.0],
        right: wide(camera.right),
        up: wide(camera.up),
        forward: wide(camera.forward),
        fog: [fog.color[0], fog.color[1], fog.color[2], fog.density],
        low_fog: low_fog(fog, camera.position[2]),
    })
}
