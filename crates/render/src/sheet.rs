//! Flat pieces over the finished picture: what menus, texts and signs are made of.

use crate::{
    Error, Result, TextureId,
    gpu::{
        Attachment, Blend, Buffer, BufferKind, Depth, Device, DrawCall, Format, Pipeline,
        PipelineDesc, Resource, Sampler, Stream, Texture, TextureDesc, VertexFormat,
    },
    picture::{Groups, Step, Steps},
    shader::Shader,
};
use bytemuck::{Pod, Zeroable};

/// A flat piece with four corners: a letter, a picture, or a triangle if two corners fall together.
///
/// Places are points of the target, counted from its top left corner. Colours are numbers as the screen
/// gets them, and what is half covered is mixed as such.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Piece {
    /// Around the piece, one after the other. Both sides are seen.
    pub places: [[f32; 2]; 4],
    /// Places in the picture, from its top left corner.
    pub uvs: [[f32; 2]; 4],
    /// Red, green, blue and alpha.
    pub colors: [[u8; 4]; 4],
    /// Colour of the rim around a letter. Without alpha there is none.
    pub rim: [u8; 4],
}

impl Piece {
    /// An upright rectangle from its left, top, right and bottom edge, in the target and in the picture.
    pub fn upright(place: [f32; 4], uv: [f32; 4], color: [u8; 4]) -> Self {
        let around = |[l, t, r, b]: [f32; 4]| [[l, t], [r, t], [r, b], [l, b]];
        Self { places: around(place), uvs: around(uv), colors: [color; 4], rim: [0; 4] }
    }
}

/// How the pieces of a [`Run`] use their picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetKind {
    /// It is multiplied with the colours, and covers what is behind it by its alpha.
    Picture,
    /// The same, but it is added to what is behind it.
    Light,
    /// Letters from a font of the game: alpha has the letter, and the colour is darker around it for the rim.
    Letters,
    /// A picture whose own alpha does not count.
    Solid,
    /// What is behind it is multiplied with it.
    Shade,
}

/// Pieces that follow each other and have a picture in common.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    pub kind: SheetKind,
    /// Made with `TextureUse::Data`. White without one.
    pub picture: Option<TextureId>,
    pub count: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SheetId(pub(crate) u32);

const PIECES: Stream = Stream {
    stride: size_of::<Piece>() as u32,
    per_instance: true,
    attributes: &[
        (0, VertexFormat::Float4, 0),
        (1, VertexFormat::Float4, 16),
        (2, VertexFormat::Float4, 32),
        (3, VertexFormat::Float4, 48),
        (4, VertexFormat::Unorm8x4, 64),
        (5, VertexFormat::Unorm8x4, 68),
        (6, VertexFormat::Unorm8x4, 72),
        (7, VertexFormat::Unorm8x4, 76),
        (8, VertexFormat::Unorm8x4, 80),
    ],
};

/// Pieces that stay on the graphics card until they are replaced.
#[derive(Default)]
pub(crate) struct Sheet {
    /// And for how many pieces there is room.
    pieces: Option<(Buffer, usize)>,
    runs: Vec<Run>,
}

impl Sheet {
    pub fn runs(&self) -> &[Run] {
        &self.runs
    }

    pub fn replace(
        &mut self,
        device: &mut dyn Device,
        pieces: &[Piece],
        runs: &[Run],
    ) -> Result<()> {
        let count: u64 = runs.iter().map(|run| u64::from(run.count)).sum();
        if count != pieces.len() as u64 {
            let given = pieces.len();
            return Err(Error::Invalid(format!("runs of {count} pieces for a sheet of {given}")));
        }
        let finite = |piece: &Piece| {
            piece
                .places
                .as_flattened()
                .iter()
                .chain(piece.uvs.as_flattened())
                .all(|n| n.is_finite())
        };
        if let Some(n) = pieces.iter().position(|piece| !finite(piece)) {
            return Err(Error::Invalid(format!("piece {n} of a sheet: {:?}", pieces[n])));
        }
        if !pieces.is_empty() {
            let buffer = match self.pieces {
                Some((buffer, room)) if room >= pieces.len() => buffer,
                old => {
                    let room = pieces.len().next_power_of_two().max(64);
                    let bytes = (room * size_of::<Piece>()) as u64;
                    let buffer = device.create_buffer(BufferKind::Vertex, bytes, &[], true)?;
                    if let Some((old, _)) = old {
                        device.destroy_buffer(old);
                    }
                    self.pieces = Some((buffer, room));
                    buffer
                }
            };
            device.write_buffer(buffer, bytemuck::cast_slice(pieces))?;
        }
        self.runs = runs.to_vec();
        Ok(())
    }

    pub fn destroy(self, device: &mut dyn Device) {
        if let Some((buffer, _)) = self.pieces {
            device.destroy_buffer(buffer);
        }
    }
}

/// What draws sheets.
pub(crate) struct Sheets {
    /// For each kind, on targets that begin with red and on those that begin with blue.
    pipelines: [[Pipeline; 5]; 2],
    settings: Buffer,
    white: Texture,
    pub groups: Groups,
}

impl Sheets {
    pub fn new(device: &mut dyn Device) -> Result<Self> {
        let shader = Shader::parse("sheet", &[include_str!("shaders/sheet.wgsl")])?;
        let mut pipeline = |format, fragment, blend| {
            device.create_pipeline(&PipelineDesc {
                shader: &shader,
                vertex: "vertex",
                fragment: Some(fragment),
                streams: &[PIECES],
                colors: &[format],
                depth: Depth::Off,
                blend,
                two_sided: true,
            })
        };
        let mut all = |format| {
            Ok::<_, Error>([
                pipeline(format, "picture_fragment", Blend::Over)?,
                pipeline(format, "picture_fragment", Blend::Add)?,
                pipeline(format, "letters_fragment", Blend::Over)?,
                pipeline(format, "solid_fragment", Blend::Over)?,
                pipeline(format, "shade_fragment", Blend::Multiply)?,
            ])
        };
        let pipelines = [all(Format::Rgba8)?, all(Format::Bgra8)?];
        let settings = device.create_buffer(BufferKind::Uniform, 16, &[], true)?;
        let white = device.create_texture(&TextureDesc {
            size: [1, 1],
            layers: None,
            format: Format::Rgba8,
            levels: vec![&[255; 4]],
            shared: false,
        })?;
        Ok(Self { pipelines, settings, white, groups: Groups::default() })
    }

    /// Adds the pass that draws sheets into a finished target, one over the other.
    pub fn draw<'s>(
        &mut self,
        device: &mut dyn Device,
        (target, size, blue_first): (Texture, [u32; 2], bool),
        sheets: impl Iterator<Item = &'s Sheet>,
        find: impl Fn(TextureId) -> Result<Texture>,
        steps: &mut Steps,
    ) -> Result<()> {
        let [width, height] = size.map(|edge| edge as f32);
        let scale = [2.0 / width, -2.0 / height, 0.0, 0.0];
        device.write_buffer(self.settings, bytemuck::bytes_of(&scale))?;
        let from = steps.calls.len();
        for sheet in sheets {
            let Some((buffer, _)) = sheet.pieces else { continue };
            let mut first_instance = 0;
            for run in &sheet.runs {
                let first = first_instance;
                first_instance += run.count;
                if run.count == 0 {
                    continue;
                }
                let pipeline = self.pipelines[usize::from(blue_first)][run.kind as usize];
                let resources = [
                    Resource::Buffer(self.settings),
                    Resource::Texture(run.picture.map(&find).transpose()?.unwrap_or(self.white)),
                    Resource::Sampler(Sampler::Surface),
                ];
                let bindings = self.groups.get(device, pipeline, &resources)?;
                steps.calls.push(DrawCall {
                    pipeline,
                    bindings: [Some(bindings), None, None],
                    streams: [Some(buffer), None],
                    indices: None,
                    count: 6,
                    first_instance: first,
                    instances: run.count,
                    arguments: None,
                });
            }
        }
        if steps.calls.len() > from {
            steps.steps.push(Step::Draw {
                name: "sheets",
                colors: vec![Attachment::new(target, None)],
                depth: None,
                draws: from..steps.calls.len(),
            });
        }
        Ok(())
    }
}
