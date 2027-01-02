//! Leaves out opaque draws that others hide, on the graphics card.
//!
//! The processor already leaves out what lies outside of the view, since it has to record a call for
//! everything else. What hides behind a wall only the depth of the picture can tell, and that never
//! leaves the graphics card. `cull.wgsl` says how it goes.

use crate::{
    Result,
    bounds::Bounds,
    gpu::{Buffer, BufferKind, Device, Dispatch, Pipeline, REPORT, Resource, Texture},
    picture::{Groups, Steps},
    shader::Shader,
};
use bytemuck::{Pod, Zeroable};
use glam::Mat4;

/// Sizes of tiles. The smallest have an edge of 8 pixels, and each other twice that of the one
/// before. What touches more than two of the largest across or down is drawn.
const LEVELS: usize = 6;
const EDGE: u32 = 8;
/// Bytes of the numbers of a draw.
pub(crate) const NUMBERS: u32 = 20;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Settings {
    view_projection: [[f32; 4]; 4],
    picture: [f32; 4],
    counts: [u32; 4],
    levels: [[u32; 4]; LEVELS],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Candidate {
    center: [f32; 3],
    instance: u32,
    extent: [f32; 3],
    pad: u32,
}

/// Candidates in a row that one call can draw.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct Batch {
    first: u32,
    pub count: u32,
    pub indices: u32,
    /// The first of its instances. The shader has no use for it.
    pub instance: u32,
}

/// How many draws the tests left over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Culled {
    /// Opaque instances inside of the view, and those of them that were drawn.
    pub tested: u32,
    pub drawn: u32,
    /// Triangles of the instances that were drawn.
    pub triangles: u32,
}

impl From<[u32; REPORT]> for Culled {
    fn from([first, first_triangles, second, second_triangles, tested, ..]: [u32; REPORT]) -> Self {
        Self { tested, drawn: first + second, triangles: first_triangles + second_triangles }
    }
}

/// The farthest depth in tiles of a target, and what they were made from.
pub(crate) struct Tiles {
    buffer: Buffer,
    levels: [[u32; 4]; LEVELS],
    /// Source and result of each level.
    settings: Vec<Buffer>,
    /// World to clip space of the depth they come from.
    view: Option<Mat4>,
    size: [u32; 2],
}

impl Tiles {
    pub fn new(device: &mut dyn Device, size: [u32; 2]) -> Result<Self> {
        let mut levels = [[0; 4]; LEVELS];
        let mut settings = vec![];
        let (mut place, mut source) = (0, [0; 4]);
        for (i, level) in levels.iter_mut().enumerate() {
            let [across, down] = size.map(|edge| edge.div_ceil(EDGE << i));
            *level = [place, across, down, 0];
            place += across * down;
            let values = [source, *level];
            let bytes = bytemuck::bytes_of(&values);
            settings.push(device.create_buffer(BufferKind::Uniform, 32, bytes, false)?);
            source = *level;
        }
        let buffer = device.create_buffer(BufferKind::Work, u64::from(place) * 4, &[], false)?;
        Ok(Self { buffer, levels, settings, view: None, size })
    }

    /// World to clip space of the depth that they come from, the size of its picture with 1 behind it if there is any, and
    /// where the tiles of each size begin with how many there are across and down.
    pub fn told(&self) -> ([[f32; 4]; 4], [f32; 4], [[u32; 4]; LEVELS]) {
        let [width, height] = self.size.map(|edge| edge as f32);
        let is_there = if self.view.is_some() { 1.0 } else { 0.0 };
        let view = self.view.unwrap_or_default().to_cols_array_2d();
        (view, [width, height, is_there, 0.0], self.levels)
    }

    pub fn buffer(&self) -> Buffer {
        self.buffer
    }

    pub fn destroy(self, device: &mut dyn Device) {
        for buffer in self.settings.into_iter().chain([self.buffer]) {
            device.destroy_buffer(buffer);
        }
    }
}

struct Pipelines {
    look: Pipeline,
    sum: Pipeline,
    list: Pipeline,
    write: Pipeline,
    from_depth: Pipeline,
    from_tiles: Pipeline,
}

/// Buffers for a number of candidates and batches.
struct Buffers {
    settings: [Buffer; 2],
    candidates: Buffer,
    batches: Buffer,
    words: Buffer,
    order: Buffer,
    numbers: Buffer,
    report: Buffer,
    /// Candidates and batches that fit.
    capacity: [usize; 2],
}

impl Buffers {
    fn new(device: &mut dyn Device, capacity: [usize; 2]) -> Result<Self> {
        let [candidates, batches] = capacity.map(|count| count as u64);
        let mut make = |kind, size, dynamic| device.create_buffer(kind, size, &[], dynamic);
        let settings = size_of::<Settings>() as u64;
        Ok(Self {
            settings: [
                make(BufferKind::Uniform, settings, true)?,
                make(BufferKind::Uniform, settings, true)?,
            ],
            candidates: make(BufferKind::Storage, candidates * 32, true)?,
            batches: make(BufferKind::Storage, batches * 16, true)?,
            words: make(BufferKind::Work, (candidates / 32 + 1) * 16, false)?,
            order: make(BufferKind::Work, candidates * 8, false)?,
            numbers: make(BufferKind::Arguments, batches * 2 * u64::from(NUMBERS), false)?,
            report: make(BufferKind::Work, 32, false)?,
            capacity,
        })
    }

    fn destroy(self, device: &mut dyn Device) {
        let Self { settings, candidates, batches, words, order, numbers, report, .. } = self;
        for buffer in [settings[0], settings[1], candidates, batches, words, order, numbers, report]
        {
            device.destroy_buffer(buffer);
        }
    }
}

pub(crate) struct Culling {
    pipelines: Pipelines,
    buffers: Option<Buffers>,
    groups: Groups,
    candidates: Vec<Candidate>,
    pub batches: Vec<Batch>,
}

/// Before anything is drawn, and after the first draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Round {
    First,
    Second,
}

impl Culling {
    pub fn new(device: &mut dyn Device) -> Result<Self> {
        let cull = Shader::parse(
            "cull",
            &[include_str!("shaders/cull.wgsl"), include_str!("shaders/hidden.wgsl")],
        )?;
        let tiles = Shader::parse("tiles", &[include_str!("shaders/tiles.wgsl")])?;
        let pipelines = Pipelines {
            look: device.create_compute(&cull, "look")?,
            sum: device.create_compute(&cull, "sum")?,
            list: device.create_compute(&cull, "list")?,
            write: device.create_compute(&cull, "write")?,
            from_depth: device.create_compute(&tiles, "from_depth")?,
            from_tiles: device.create_compute(&tiles, "from_tiles")?,
        };
        let (candidates, batches) = (vec![], vec![]);
        Ok(Self { pipelines, buffers: None, groups: Groups::default(), candidates, batches })
    }

    pub fn clear(&mut self) {
        self.candidates.clear();
        self.batches.clear();
    }

    /// Lets go of the resources of targets that are about to be destroyed.
    pub fn forget(&mut self, device: &mut dyn Device) {
        self.groups.clear(device);
    }

    pub fn is_empty(&self) -> bool {
        self.candidates.is_empty()
    }

    /// Adds a draw. `next` starts another batch, with this many indices.
    pub fn add(&mut self, instance: u32, bounds: &Bounds, next: Option<u32>) {
        if let Some(indices) = next {
            let first = self.candidates.len() as u32;
            self.batches.push(Batch { first, count: 0, indices, instance });
        }
        if let Some(batch) = self.batches.last_mut() {
            batch.count += 1;
        }
        let Bounds { center, extent } = *bounds;
        self.candidates.push(Candidate {
            center: center.into(),
            instance,
            extent: extent.into(),
            pad: 0,
        });
    }

    /// Makes room for the candidates of this frame, and hands them over.
    pub fn upload(&mut self, device: &mut dyn Device) -> Result<()> {
        let needed = [self.candidates.len(), self.batches.len()];
        let known = self.buffers.as_ref().map_or([0; 2], |buffers| buffers.capacity);
        if needed[0] > known[0] || needed[1] > known[1] {
            let grown = [0, 1].map(|i| known[i].max(needed[i].next_power_of_two()));
            self.groups.clear(device);
            if let Some(old) = self.buffers.replace(Buffers::new(device, grown)?) {
                old.destroy(device);
            }
        }
        if let Some(buffers) = &self.buffers {
            device.write_buffer(buffers.candidates, bytemuck::cast_slice(&self.candidates))?;
            device.write_buffer(buffers.batches, bytemuck::cast_slice(&self.batches))?;
        }
        Ok(())
    }

    /// Where the draws of a round find their instances, and the numbers of its first batch. Those of
    /// the next batch lie `NUMBERS` bytes on.
    pub fn draws(&self, round: Round) -> Option<(Buffer, Buffer, u32)> {
        let buffers = self.buffers.as_ref()?;
        let first = round as u32 * self.batches.len() as u32 * NUMBERS;
        Some((buffers.order, buffers.numbers, first))
    }

    pub fn report(&self) -> Option<Buffer> {
        self.buffers.as_ref().map(|buffers| buffers.report)
    }

    /// Adds a pass that looks for what is hidden. Before the second round, it makes the tiles from
    /// the depth of the first draws, whose world to clip space is `view`.
    pub fn round(
        &mut self,
        device: &mut dyn Device,
        tiles: &mut Tiles,
        round: Round,
        drawn: Option<(Texture, Mat4)>,
        steps: &mut Steps,
    ) -> Result<()> {
        let Some(buffers) = &self.buffers else { return Ok(()) };
        let mut dispatches = vec![];
        let pipelines = &self.pipelines;
        if let Some((depth, view)) = drawn {
            for (i, (level, settings)) in tiles.levels.iter().zip(&tiles.settings).enumerate() {
                let pipeline = if i == 0 { pipelines.from_depth } else { pipelines.from_tiles };
                let resources = [
                    Resource::Buffer(*settings),
                    Resource::Texture(depth),
                    Resource::Buffer(tiles.buffer),
                ];
                let bindings = self.groups.get(device, pipeline, &resources)?;
                let groups = [level[1].div_ceil(8), level[2].div_ceil(8)];
                dispatches.push(Dispatch { pipeline, bindings, groups });
            }
            tiles.view = Some(view);
        }
        let words = self.candidates.len() as u32 / 32 + 1;
        let batches = self.batches.len() as u32;
        let (view_projection, picture, levels) = tiles.told();
        let counts = [self.candidates.len() as u32, batches, words, round as u32];
        let settings = Settings { view_projection, picture, counts, levels };
        let values = buffers.settings[round as usize];
        device.write_buffer(values, bytemuck::bytes_of(&settings))?;
        let resources = [
            values,
            buffers.candidates,
            buffers.batches,
            tiles.buffer,
            buffers.words,
            buffers.order,
            buffers.numbers,
            buffers.report,
        ];
        let resources = resources.map(Resource::Buffer);
        let bindings = self.groups.get(device, pipelines.look, &resources)?;
        for (pipeline, across) in [
            (pipelines.look, words.div_ceil(4)),
            (pipelines.sum, 1),
            (pipelines.list, words.div_ceil(16)),
            (pipelines.write, batches.div_ceil(16)),
        ] {
            dispatches.push(Dispatch { pipeline, bindings, groups: [across, 1] });
        }
        let name = if round == Round::First { "cull" } else { "cull again" };
        steps.compute(name, dispatches);
        Ok(())
    }
}
