//! Resources by handle, and the steps from a `Frame` to an image.

use crate::{
    Adapter, Affine, Alpha, DeviceOptions, Draw, Error, Frame, Image, Indices, LightKind, Material,
    MaterialId, MeshData, MeshId, PixelFormat, Result, TargetDesc, TargetFormat, TargetId,
    TextureId, TextureSource, TextureUse, Vertex, dds,
    gpu::{
        self, Bindings, Buffer, BufferKind, Device, DrawCall, Format, Pass, Pipeline, PipelineDesc,
        Resource, Sampler, Slots, Stream, Texture, TextureDesc, VertexFormat,
    },
    shader::Shader,
};
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use std::time::{Duration, Instant};

/// Marks an instance without joints in `scene.wgsl`.
const RIGID: u32 = u32::MAX;

/// `Vertex` with weights in 16 bits.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PackedVertex {
    position: [f32; 3],
    normal: [f32; 3],
    tangent: [f32; 4],
    uv: [f32; 2],
    color: [u8; 4],
    joints: [u16; 4],
    weights: [u16; 4],
}

const STREAMS: [Stream; 2] = [
    Stream {
        stride: size_of::<PackedVertex>() as u32,
        per_instance: false,
        attributes: &[
            (0, VertexFormat::Float3, 0),
            (1, VertexFormat::Float3, 12),
            (2, VertexFormat::Float4, 24),
            (3, VertexFormat::Float2, 40),
            (4, VertexFormat::Unorm8x4, 48),
            (5, VertexFormat::Uint16x4, 52),
            (6, VertexFormat::Unorm16x4, 60),
        ],
    },
    Stream { stride: 4, per_instance: true, attributes: &[(7, VertexFormat::Uint, 0)] },
];

/// Uniform and storage layouts of `scene.wgsl` and `output.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FrameConstants {
    view_projection: [[f32; 4]; 4],
    eye: [f32; 4],
    sky: [f32; 4],
    ground: [f32; 4],
    fog: [f32; 4],
    time: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Instance {
    place: Affine,
    color: [f32; 4],
    uv_offset: [f32; 2],
    first_joint: u32,
    pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LightConstants {
    place: [f32; 4],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MaterialConstants {
    color: [f32; 4],
    options: [f32; 4],
}

struct Mesh {
    vertices: Buffer,
    indices: Buffer,
    wide: bool,
    index_count: u32,
    vertex_count: usize,
    dynamic: bool,
    /// Joints a draw has to supply: one more than the highest index used.
    joints: u32,
}

struct TextureEntry {
    texture: Texture,
    materials: u32,
    /// Destroyed by the caller, and waiting for its last material.
    released: bool,
}

struct MaterialEntry {
    pipeline: usize,
    blend: bool,
    constants: Buffer,
    bindings: Bindings,
    textures: [Option<TextureId>; 2],
}

struct Target {
    texture: Texture,
    size: [u32; 2],
    format: TargetFormat,
    depth: Texture,
    /// The HDR image of the scene pass, and what the output pass needs. Absent when the scene is
    /// drawn into the target itself.
    scene: Option<Scene>,
}

struct Scene {
    color: Texture,
    settings: Buffer,
    bindings: Bindings,
}

/// Buffers holding the contents of one frame, as long as the largest frame so far.
struct FrameBuffers {
    constants: Buffer,
    instances: Buffer,
    joints: Buffer,
    lights: Buffer,
    /// 0, 1, 2 and so on: the per-instance stream that tells the shader its instance.
    order: Buffer,
    bindings: Bindings,
    capacity: [usize; 3],
}

#[derive(Clone, Debug)]
pub struct PassReport {
    pub name: &'static str,
    pub calls: usize,
    pub triangles: u64,
}

/// What a frame came to.
#[derive(Clone, Debug)]
pub struct Report {
    pub draws: usize,
    pub joints: usize,
    pub passes: Vec<PassReport>,
    /// Time that `render` worked on the calling thread.
    pub cpu: Duration,
    /// Time that `render` waited for the GPU to finish the frame before the last.
    pub waited: Duration,
}

pub struct Renderer {
    device: Box<dyn Device>,
    /// Scene pipelines by alpha mode and culling, see `pipeline_index`.
    pipelines: Vec<Pipeline>,
    output_shader: Shader,
    output_pipelines: Vec<(Format, Pipeline)>,
    meshes: Slots<Mesh>,
    textures: Slots<TextureEntry>,
    materials: Slots<MaterialEntry>,
    targets: Slots<Target>,
    white: Texture,
    buffers: FrameBuffers,
    // Kept between frames for their memory.
    order: Vec<(SortKey, u32)>,
    instances: Vec<Instance>,
    calls: Vec<DrawCall>,
}

/// Opaque draws group by state. Transparent ones come last, and the far ones first.
type SortKey = (u32, u32, u32, u32);

const BLEND: usize = 2;

fn pipeline_index(alpha: Alpha, two_sided: bool) -> usize {
    let mode = match alpha {
        Alpha::Opaque => 0,
        Alpha::Mask(_) => 1,
        Alpha::Blend => BLEND,
    };
    mode * 2 + usize::from(two_sided)
}

fn missing(what: &str, handle: u32) -> Error {
    Error::Invalid(format!("{what} {handle:#x} does not exist"))
}

fn pack(vertex: &Vertex) -> PackedVertex {
    let sum: f32 = vertex.weights.iter().sum();
    let mut weights = [0; 4];
    if sum > 0.0 {
        weights = vertex.weights.map(|w| (w / sum * 65535.0).round() as u16);
        // Rounding may miss the total by a little. The largest weight takes the difference, so
        // that the blended transform stays affine.
        let total: i32 = weights.iter().map(|&w| i32::from(w)).sum();
        let largest = (0..4).max_by_key(|&i| weights[i]).unwrap_or(0);
        weights[largest] = (i32::from(weights[largest]) + 65535 - total) as u16;
    }
    PackedVertex {
        position: vertex.position,
        normal: vertex.normal,
        tangent: vertex.tangent,
        uv: vertex.uv,
        color: vertex.color,
        joints: vertex.joints,
        weights,
    }
}

/// Checks vertices, and returns them packed with the number of joints they need.
fn pack_all(vertices: &[Vertex]) -> Result<(Vec<PackedVertex>, u32)> {
    let mut joints = 0;
    let mut packed = Vec::with_capacity(vertices.len());
    for (i, vertex) in vertices.iter().enumerate() {
        if !vertex.weights.iter().all(|w| (0.0..=f32::MAX).contains(w)) {
            return Err(Error::Invalid(format!("weights of vertex {i}")));
        }
        for (&joint, &weight) in vertex.joints.iter().zip(&vertex.weights) {
            if weight > 0.0 {
                joints = joints.max(u32::from(joint) + 1);
            }
        }
        let mut vertex = pack(vertex);
        for (joint, weight) in vertex.joints.iter_mut().zip(vertex.weights) {
            if weight == 0 {
                *joint = 0;
            }
        }
        packed.push(vertex);
    }
    Ok((packed, joints))
}

fn create_frame_buffers(
    device: &mut dyn Device,
    pipeline: Pipeline,
    capacity: [usize; 3],
) -> Result<FrameBuffers> {
    let [instances, joints, lights] = capacity;
    let mut storage =
        |size: usize| device.create_buffer(BufferKind::Storage, size as u64, &[], true);
    let instance_buffer = storage(instances * size_of::<Instance>())?;
    let joint_buffer = storage(joints * size_of::<Affine>())?;
    let light_buffer = storage(lights * size_of::<LightConstants>())?;
    let constants =
        device.create_buffer(BufferKind::Uniform, size_of::<FrameConstants>() as u64, &[], true)?;
    let numbers: Vec<u32> = (0..instances as u32).collect();
    let order = device.create_buffer(
        BufferKind::Vertex,
        size_of_val(&*numbers) as u64,
        bytemuck::cast_slice(&numbers),
        false,
    )?;
    let bindings = device.create_bindings(
        pipeline,
        0,
        &[constants, instance_buffer, joint_buffer, light_buffer].map(Resource::Buffer),
    )?;
    Ok(FrameBuffers {
        constants,
        instances: instance_buffer,
        joints: joint_buffer,
        lights: light_buffer,
        order,
        bindings,
        capacity,
    })
}

impl Renderer {
    /// Opens the device and compiles every shader.
    pub fn new(options: &DeviceOptions) -> Result<Self> {
        let mut device = gpu::open(options)?;
        let shader = Shader::parse("scene", include_str!("shaders/scene.wgsl"))?;
        let mut pipelines = vec![];
        for blend in [false, false, true] {
            for two_sided in [false, true] {
                pipelines.push(device.create_pipeline(&PipelineDesc {
                    shader: &shader,
                    streams: &STREAMS,
                    color: Format::Rgba16Float,
                    depth: true,
                    blend,
                    two_sided,
                })?);
            }
        }
        let white = device.create_texture(&TextureDesc {
            size: [1, 1],
            format: Format::Rgba8,
            levels: vec![&[255; 4]],
            shared: false,
        })?;
        let buffers = create_frame_buffers(device.as_mut(), pipelines[0], [256, 1024, 16])?;
        Ok(Self {
            device,
            pipelines,
            output_shader: Shader::parse("output", include_str!("shaders/output.wgsl"))?,
            output_pipelines: vec![],
            meshes: Slots::default(),
            textures: Slots::default(),
            materials: Slots::default(),
            targets: Slots::default(),
            white,
            buffers,
            order: vec![],
            instances: vec![],
            calls: vec![],
        })
    }

    pub fn adapter(&self) -> &Adapter {
        self.device.adapter()
    }

    /// Messages from the API's validation layer since the last call.
    pub fn messages(&mut self) -> Vec<String> {
        self.device.messages()
    }

    pub fn create_mesh(&mut self, data: &MeshData) -> Result<MeshId> {
        let count = data.vertices.len();
        let (bytes, wide, index_count, highest): (&[u8], _, _, _) = match data.indices {
            Indices::U16(i) => {
                (bytemuck::cast_slice(i), false, i.len(), i.iter().max().map(|&i| i as usize))
            }
            Indices::U32(i) => {
                (bytemuck::cast_slice(i), true, i.len(), i.iter().max().map(|&i| i as usize))
            }
        };
        if index_count == 0 || !index_count.is_multiple_of(3) {
            return Err(Error::Invalid(format!("{index_count} indices are not triangles")));
        }
        if highest.is_some_and(|i| i >= count) {
            return Err(Error::Invalid(format!("an index is past the {count} vertices")));
        }
        let index_count = u32::try_from(index_count)
            .map_err(|_| Error::Invalid("more than 4 billion indices".into()))?;
        let (packed, joints) = pack_all(data.vertices)?;
        let vertices = self.device.create_buffer(
            BufferKind::Vertex,
            size_of_val(&*packed) as u64,
            bytemuck::cast_slice(&packed),
            data.dynamic,
        )?;
        let indices =
            self.device.create_buffer(BufferKind::Index, bytes.len() as u64, bytes, false)?;
        Ok(MeshId(self.meshes.insert(Mesh {
            vertices,
            indices,
            wide,
            index_count,
            vertex_count: count,
            dynamic: data.dynamic,
            joints,
        })))
    }

    /// Replaces the vertices of a dynamic mesh, from the next frame on.
    pub fn update_mesh(&mut self, id: MeshId, vertices: &[Vertex]) -> Result<()> {
        let mesh = self.meshes.get_mut(id.0).ok_or_else(|| missing("mesh", id.0))?;
        if !mesh.dynamic || vertices.len() != mesh.vertex_count {
            return Err(Error::Invalid(format!(
                "mesh {:#x} takes updates of {} vertices: {}",
                id.0, mesh.vertex_count, mesh.dynamic
            )));
        }
        let (packed, joints) = pack_all(vertices)?;
        mesh.joints = joints;
        self.device.begin()?;
        self.device.write_buffer(mesh.vertices, bytemuck::cast_slice(&packed))
    }

    pub fn destroy_mesh(&mut self, id: MeshId) -> Result<()> {
        let mesh = self.meshes.remove(id.0).ok_or_else(|| missing("mesh", id.0))?;
        self.device.destroy_buffer(mesh.vertices);
        self.device.destroy_buffer(mesh.indices);
        Ok(())
    }

    pub fn create_texture(
        &mut self,
        source: TextureSource,
        usage: TextureUse,
    ) -> Result<TextureId> {
        let image;
        let (size, format, levels) = match source {
            TextureSource::Pixels { size, format, levels } => (size, format, levels.to_vec()),
            TextureSource::Dds(bytes) => {
                image = Image::dds(bytes)?;
                (image.size, image.format, image.levels.iter().map(Vec::as_slice).collect())
            }
            TextureSource::File(path) => {
                let bytes = std::fs::read(path)
                    .map_err(|source| Error::File { path: path.to_owned(), source })?;
                image = Image::dds(&bytes)?;
                (image.size, image.format, image.levels.iter().map(Vec::as_slice).collect())
            }
        };
        if size.contains(&0) || size.iter().any(|&edge| edge > 16384) {
            return Err(Error::Invalid(format!("texture size {size:?}")));
        }
        if format != PixelFormat::Rgba8 && size.iter().any(|edge| !edge.is_multiple_of(4)) {
            return Err(Error::Unsupported(format!(
                "block compressed texture of {size:?}; edges must be multiples of 4"
            )));
        }
        let chain = size[0].max(size[1]).ilog2() as usize + 1;
        let fits =
            |(level, data): (usize, &&[u8])| data.len() == format.bytes(dds::level(size, level));
        if !(1..=chain).contains(&levels.len()) || !levels.iter().enumerate().all(fits) {
            return Err(Error::Invalid(format!("mip levels of a {size:?} texture")));
        }
        let format = match (format, usage) {
            (PixelFormat::Rgba8, TextureUse::Color) => Format::Rgba8Srgb,
            (PixelFormat::Rgba8, TextureUse::Data) => Format::Rgba8,
            (PixelFormat::Bc1, TextureUse::Color) => Format::Bc1Srgb,
            (PixelFormat::Bc1, TextureUse::Data) => Format::Bc1,
            (PixelFormat::Bc2, TextureUse::Color) => Format::Bc2Srgb,
            (PixelFormat::Bc2, TextureUse::Data) => Format::Bc2,
            (PixelFormat::Bc3, TextureUse::Color) => Format::Bc3Srgb,
            (PixelFormat::Bc3, TextureUse::Data) => Format::Bc3,
        };
        let desc = TextureDesc { size, format, levels, shared: false };
        let texture = self.device.create_texture(&desc)?;
        let entry = TextureEntry { texture, materials: 0, released: false };
        Ok(TextureId(self.textures.insert(entry)))
    }

    /// The image itself goes when the last material that uses it is destroyed.
    pub fn destroy_texture(&mut self, id: TextureId) -> Result<()> {
        let entry = self.textures.get_mut(id.0).filter(|t| !t.released);
        entry.ok_or_else(|| missing("texture", id.0))?.released = true;
        self.collect_texture(id);
        Ok(())
    }

    fn collect_texture(&mut self, id: TextureId) {
        if self.textures.get(id.0).is_some_and(|t| t.released && t.materials == 0)
            && let Some(entry) = self.textures.remove(id.0)
        {
            self.device.destroy_texture(entry.texture);
        }
    }

    pub fn create_material(&mut self, material: &Material) -> Result<MaterialId> {
        let textures = [material.base_color, material.normal];
        let mut bound = [self.white; 2];
        for (slot, id) in bound.iter_mut().zip(textures) {
            if let Some(id) = id {
                let entry = self.textures.get(id.0).filter(|t| !t.released);
                *slot = entry.ok_or_else(|| missing("texture", id.0))?.texture;
            }
        }
        let cutoff = match material.alpha {
            Alpha::Mask(cutoff) => cutoff,
            _ => 0.0,
        };
        let normal_mapped = if material.normal.is_some() { 1.0 } else { 0.0 };
        let constants =
            MaterialConstants { color: material.color, options: [cutoff, normal_mapped, 0.0, 0.0] };
        let bytes = bytemuck::bytes_of(&constants);
        let constants =
            self.device.create_buffer(BufferKind::Uniform, bytes.len() as u64, bytes, false)?;
        let pipeline = pipeline_index(material.alpha, material.two_sided);
        let bindings = self.device.create_bindings(
            self.pipelines[pipeline],
            1,
            &[
                Resource::Buffer(constants),
                Resource::Texture(bound[0]),
                Resource::Texture(bound[1]),
                Resource::Sampler(Sampler::Surface),
            ],
        )?;
        for id in textures.into_iter().flatten() {
            if let Some(entry) = self.textures.get_mut(id.0) {
                entry.materials += 1;
            }
        }
        let blend = material.alpha == Alpha::Blend;
        let entry = MaterialEntry { pipeline, blend, constants, bindings, textures };
        Ok(MaterialId(self.materials.insert(entry)))
    }

    pub fn destroy_material(&mut self, id: MaterialId) -> Result<()> {
        let entry = self.materials.remove(id.0).ok_or_else(|| missing("material", id.0))?;
        self.device.destroy_bindings(entry.bindings);
        self.device.destroy_buffer(entry.constants);
        for id in entry.textures.into_iter().flatten() {
            if let Some(texture) = self.textures.get_mut(id.0) {
                texture.materials -= 1;
            }
            self.collect_texture(id);
        }
        Ok(())
    }

    /// An image for `render` to draw into.
    pub fn create_target(&mut self, desc: &TargetDesc) -> Result<TargetId> {
        if desc.size.contains(&0) || desc.size.iter().any(|&edge| edge > 16384) {
            return Err(Error::Invalid(format!("target size {:?}", desc.size)));
        }
        let format = match desc.format {
            TargetFormat::Rgba8 => Format::Rgba8,
            TargetFormat::Bgra8 => Format::Bgra8,
            TargetFormat::Rgba16Float => Format::Rgba16Float,
        };
        let texture = self.device.create_texture(&TextureDesc {
            size: desc.size,
            format,
            levels: vec![],
            shared: desc.shared,
        })?;
        self.add_target(texture, desc.size, format)
    }

    /// A target that another Direct3D 11 device on the same card created as shared.
    pub fn open_target(&mut self, handle: u64) -> Result<TargetId> {
        let (texture, size, format) = self.device.open_shared_texture(handle)?;
        self.add_target(texture, size, format)
    }

    /// The handle by which other devices open a target created as shared.
    pub fn shared_handle(&self, id: TargetId) -> Result<u64> {
        let target = self.targets.get(id.0).ok_or_else(|| missing("target", id.0))?;
        self.device.shared_handle(target.texture)
    }

    fn add_target(&mut self, texture: Texture, size: [u32; 2], format: Format) -> Result<TargetId> {
        let image = |format| TextureDesc { size, format, levels: vec![], shared: false };
        let depth = self.device.create_texture(&image(Format::Depth32Float))?;
        let (public, scene) = match format {
            Format::Rgba16Float => (TargetFormat::Rgba16Float, None),
            _ => {
                let color = self.device.create_texture(&image(Format::Rgba16Float))?;
                let settings = self.device.create_buffer(BufferKind::Uniform, 16, &[], true)?;
                let pipeline = self.output_pipeline(format)?;
                let bindings = self.device.create_bindings(
                    pipeline,
                    0,
                    &[Resource::Buffer(settings), Resource::Texture(color)],
                )?;
                let public = match format {
                    Format::Bgra8 => TargetFormat::Bgra8,
                    _ => TargetFormat::Rgba8,
                };
                (public, Some(Scene { color, settings, bindings }))
            }
        };
        let target = Target { texture, size, format: public, depth, scene };
        Ok(TargetId(self.targets.insert(target)))
    }

    fn output_pipeline(&mut self, format: Format) -> Result<Pipeline> {
        if let Some((_, pipeline)) = self.output_pipelines.iter().find(|(f, _)| *f == format) {
            return Ok(*pipeline);
        }
        let pipeline = self.device.create_pipeline(&PipelineDesc {
            shader: &self.output_shader,
            streams: &[],
            color: format,
            depth: false,
            blend: false,
            two_sided: true,
        })?;
        self.output_pipelines.push((format, pipeline));
        Ok(pipeline)
    }

    pub fn destroy_target(&mut self, id: TargetId) -> Result<()> {
        let target = self.targets.remove(id.0).ok_or_else(|| missing("target", id.0))?;
        if let Some(scene) = target.scene {
            self.device.destroy_bindings(scene.bindings);
            self.device.destroy_buffer(scene.settings);
            self.device.destroy_texture(scene.color);
        }
        self.device.destroy_texture(target.depth);
        self.device.destroy_texture(target.texture);
        Ok(())
    }

    /// Submits one image. The GPU may still be drawing when this returns.
    pub fn render(&mut self, id: TargetId, frame: &Frame) -> Result<Report> {
        let start = Instant::now();
        let view_projection = frame.camera.view_projection()?;
        self.batch(frame)?;
        let wait = Instant::now();
        self.device.begin()?;
        let waited = wait.elapsed();
        self.reserve([self.instances.len(), frame.joints.len(), frame.lights.len()])?;

        let four = |v: [f32; 3], w: f32| [v[0], v[1], v[2], w];
        let constants = FrameConstants {
            view_projection: view_projection.to_cols_array_2d(),
            eye: four(frame.camera.position, 1.0),
            sky: four(frame.sky, 0.0),
            ground: four(frame.ground, 0.0),
            fog: four(frame.fog.color, frame.fog.density),
            time: [frame.time, frame.lights.len() as f32, 0.0, 0.0],
        };
        let lights: Vec<_> = frame
            .lights
            .iter()
            .map(|light| match light.kind {
                LightKind::Directional => LightConstants {
                    place: four(Vec3::from(light.place).normalize_or_zero().into(), 0.0),
                    color: four(light.color, 0.0),
                },
                LightKind::Point => LightConstants {
                    place: four(light.place, 1.0),
                    color: four(light.color, light.range),
                },
            })
            .collect();
        let buffers = &self.buffers;
        for (buffer, bytes) in [
            (buffers.constants, bytemuck::bytes_of(&constants)),
            (buffers.instances, bytemuck::cast_slice(&self.instances)),
            (buffers.joints, bytemuck::cast_slice(frame.joints)),
            (buffers.lights, bytemuck::cast_slice(&lights)),
        ] {
            self.device.write_buffer(buffer, bytes)?;
        }
        for call in &mut self.calls {
            call.bindings[0] = Some(self.buffers.bindings);
            call.streams[1] = Some(self.buffers.order);
        }

        let target = self.targets.get(id.0).ok_or_else(|| missing("target", id.0))?;
        let mut passes = vec![Pass {
            name: "scene",
            color: (target.scene.as_ref().map_or(target.texture, |s| s.color), frame.background),
            depth: Some(target.depth),
            draws: &self.calls,
        }];
        let output;
        if let Some(scene) = &target.scene {
            let tone_curve = if frame.output.tone_curve { 1.0 } else { 0.0 };
            let settings = [frame.output.exposure, tone_curve, 0.0, 0.0];
            self.device.write_buffer(scene.settings, bytemuck::bytes_of(&settings))?;
            let format = match target.format {
                TargetFormat::Bgra8 => Format::Bgra8,
                _ => Format::Rgba8,
            };
            let pipeline = self.output_pipelines.iter().find(|(f, _)| *f == format);
            output = [DrawCall {
                pipeline: pipeline.ok_or_else(|| missing("output for target", id.0))?.1,
                bindings: [Some(scene.bindings), None],
                streams: [None; 2],
                indices: None,
                count: 3,
                first_instance: 0,
                instances: 1,
            }];
            passes.push(Pass {
                name: "output",
                color: (target.texture, [0.0; 4]),
                depth: None,
                draws: &output,
            });
        }
        self.device.submit(&passes)?;
        let passes = passes
            .iter()
            .map(|pass| PassReport {
                name: pass.name,
                calls: pass.draws.len(),
                triangles: pass
                    .draws
                    .iter()
                    .map(|d| u64::from(d.count / 3) * u64::from(d.instances))
                    .sum(),
            })
            .collect();
        Ok(Report {
            draws: frame.draws.len(),
            joints: frame.joints.len(),
            passes,
            cpu: start.elapsed() - waited,
            waited,
        })
    }

    /// Checks the draws and turns them into `instances` and `calls`.
    fn batch(&mut self, frame: &Frame) -> Result<()> {
        let eye = Vec3::from(frame.camera.position);
        self.order.clear();
        for (index, draw) in (0..).zip(frame.draws) {
            let error = |e: Error| match e {
                Error::Invalid(text) => Error::Invalid(format!("draw {index}: {text}")),
                other => other,
            };
            let key = self.check(frame, draw, eye).map_err(error)?;
            self.order.push((key, index));
        }
        self.order.sort_unstable();

        self.instances.clear();
        self.calls.clear();
        let mut last = None;
        for &(_, index) in &self.order {
            let draw = &frame.draws[index as usize];
            let instance = self.instances.len() as u32;
            self.instances.push(Instance {
                place: draw.transform,
                color: draw.color,
                uv_offset: draw.uv_offset,
                first_joint: if draw.joints.count == 0 { RIGID } else { draw.joints.first },
                pad: 0,
            });
            if last == Some((draw.mesh, draw.material))
                && let Some(call) = self.calls.last_mut()
            {
                call.instances += 1;
                continue;
            }
            last = Some((draw.mesh, draw.material));
            // `check` found both.
            let (Some(mesh), Some(material)) =
                (self.meshes.get(draw.mesh.0), self.materials.get(draw.material.0))
            else {
                continue;
            };
            self.calls.push(DrawCall {
                pipeline: self.pipelines[material.pipeline],
                bindings: [None, Some(material.bindings)],
                streams: [Some(mesh.vertices), None],
                indices: Some((mesh.indices, mesh.wide)),
                count: mesh.index_count,
                first_instance: instance,
                instances: 1,
            });
        }
        Ok(())
    }

    fn check(&self, frame: &Frame, draw: &Draw, eye: Vec3) -> Result<SortKey> {
        let mesh = self.meshes.get(draw.mesh.0).ok_or_else(|| missing("mesh", draw.mesh.0))?;
        let material = self.materials.get(draw.material.0);
        let material = material.ok_or_else(|| missing("material", draw.material.0))?;
        let joints = draw.joints;
        if joints.count != 0 {
            let end = u64::from(joints.first) + u64::from(joints.count);
            if joints.count < mesh.joints || end > frame.joints.len() as u64 {
                return Err(Error::Invalid(format!(
                    "{joints:?} of {} joints for a mesh that uses {}",
                    frame.joints.len(),
                    mesh.joints
                )));
            }
        }
        let (state, far_first) = if material.blend {
            let distance = eye.distance_squared(draw.transform.translation());
            (u32::MAX, !distance.to_bits())
        } else {
            (material.pipeline as u32, 0)
        };
        Ok((state, far_first, draw.material.0, draw.mesh.0))
    }

    /// Makes the frame buffers at least this long, in instances, joints and lights.
    fn reserve(&mut self, needed: [usize; 3]) -> Result<()> {
        let mut capacity = self.buffers.capacity;
        for (have, need) in capacity.iter_mut().zip(needed) {
            *have = (*have).max(need.next_power_of_two());
        }
        if capacity != self.buffers.capacity {
            let new = create_frame_buffers(self.device.as_mut(), self.pipelines[0], capacity)?;
            let old = std::mem::replace(&mut self.buffers, new);
            self.device.destroy_bindings(old.bindings);
            for buffer in [old.constants, old.instances, old.joints, old.lights, old.order] {
                self.device.destroy_buffer(buffer);
            }
        }
        Ok(())
    }

    /// Blocks until the GPU has finished everything submitted.
    pub fn wait(&mut self) -> Result<()> {
        self.device.wait()
    }

    /// The target's pixels in its own format, top row first. Blocks.
    pub fn read(&mut self, id: TargetId) -> Result<Vec<u8>> {
        let target = self.targets.get(id.0).ok_or_else(|| missing("target", id.0))?;
        self.device.read_texture(target.texture)
    }

    pub fn target_size(&self, id: TargetId) -> Result<[u32; 2]> {
        Ok(self.targets.get(id.0).ok_or_else(|| missing("target", id.0))?.size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_weights_always_add_up_to_one() {
        for weights in [[1.0, 0.0, 0.0, 0.0], [0.3, 0.3, 0.3, 0.1], [5.0, 1.0, 1.0, 0.0]] {
            let packed = pack(&Vertex { weights, ..Zeroable::zeroed() });
            assert_eq!(packed.weights.iter().map(|&w| u32::from(w)).sum::<u32>(), 65535);
        }
    }

    #[test]
    fn a_mesh_needs_the_joints_that_have_weight() {
        let vertex =
            Vertex { joints: [70, 3, 900, 0], weights: [0.5, 0.5, 0.0, 0.0], ..Zeroable::zeroed() };
        assert_eq!(pack_all(&[vertex]).unwrap().1, 71);
    }
}
