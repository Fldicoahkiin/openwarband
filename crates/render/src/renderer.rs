//! Resources by handle, and the steps from a `Frame` to an image.

use crate::{
    Adapter, Affine, Alpha, BodyValues, Cascade, Cover, DeviceOptions, Draw, EVERY_LIGHT, Effects,
    Error, Finish, Frame, Indices, Layer, Light, LightKind, Material, MaterialId, MeshData, MeshId,
    Metal, PixelFormat, Previous, Result, Shadows, SurfaceCode, SurfaceId, TargetDesc,
    TargetFormat, TargetId, Technique, TechniqueCode, TechniqueId, TextureId, TextureSource,
    TextureUse, TransparentOrder, Vertex,
    bounds::{Bounds, MeshBounds, Planes},
    cascades,
    cull::{self, Culled, Culling, Round, Tiles},
    dds::{self, Image as Pixels},
    gpu::{
        self, Attachment, Bindings, Blend, Buffer, BufferKind, Depth, Device, DrawCall, Format,
        Pipeline, PipelineDesc, Resource, Sampler, Screen, ScreenDesc, Slots, Stream, Texture,
        TextureDesc, VertexFormat, Work,
    },
    picture::{
        self, Groups, Image, Route, ScreenPipelines, Step, Steps, Target, screen_pipeline,
        whole_screen,
    },
    shader::Shader,
    sheet::{Piece, Run, Sheet, SheetId, Sheets},
    strokes::{Stroke, Strokes},
};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use std::{
    ops::Range,
    time::{Duration, Instant},
};

/// A window that targets are shown in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScreenId(u32);

/// Marks an instance without joints in the shaders.
const RIGID: u32 = u32::MAX;
/// Most cascades of a light.
const CASCADES: usize = 4;
/// Roughness of the layers of a sky's light. One more layer holds the irradiance.
const SKY_ROUGHNESS: [f32; 6] = [0.0, 0.2, 0.4, 0.6, 0.8, 1.0];
const SKY_SIZE: [u32; 2] = [256, 128];

const MESH: &str = include_str!("shaders/mesh.wgsl");
/// Source of the scene pass, in parts.
pub(crate) const SCENE: [&str; 2] =
    [MESH, concat!(include_str!("shaders/scene.wgsl"), include_str!("shaders/physical.wgsl"))];
/// The same without a technique.
pub(crate) const BARE_SCENE: [&str; 2] = [MESH, include_str!("shaders/scene.wgsl")];
/// The same of the passes for shadow maps.
pub(crate) const SHADOW: [&str; 2] = [MESH, include_str!("shaders/shadow.wgsl")];

/// `Vertex` with weights in 16 bits.
/// Joints that a vertex can name with 16 bits.
const MOST_JOINTS: u32 = 1 << 16;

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

/// `Frame` of `scene.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FrameConstants {
    view_projection: [[f32; 4]; 4],
    steady: [[f32; 4]; 4],
    steady_before: [[f32; 4]; 4],
    cascades: [[[f32; 4]; 4]; CASCADES],
    cascade_ends: [f32; 4],
    cascade_texels: [f32; 4],
    eye: [f32; 4],
    forward: [f32; 4],
    corner: [f32; 4],
    across: [f32; 4],
    down: [f32; 4],
    sky: [f32; 4],
    ground: [f32; 4],
    sky_strength: [f32; 4],
    sky_radiance: [f32; 4],
    fog: [f32; 4],
    counts: [f32; 4],
    switches: [f32; 4],
    numbers: [f32; 4],
    mirror: [[f32; 4]; 4],
    depth: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Instance {
    place: Affine,
    color: [f32; 4],
    uv_offset: [f32; 2],
    first_joint: u32,
    light: u32,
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
    reflectance: [f32; 4],
    options: [f32; 4],
    limits: [f32; 4],
    cover: [[f32; 4]; 3],
    cover_options: [f32; 4],
    cover_place: [f32; 4],
    metal: [f32; 4],
    finish: [f32; 4],
    emission: [f32; 4],
    gloss: [f32; 4],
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
    bounds: MeshBounds,
}

struct TextureEntry {
    texture: Texture,
    materials: u32,
    /// Destroyed by the caller, and waiting for its last material.
    released: bool,
}

struct MaterialEntry {
    alpha: Alpha,
    two_sided: bool,
    casts_shadow: bool,
    constants: Buffer,
    bindings: Bindings,
    textures: [Option<TextureId>; 12],
    pipelines: MaterialPipelines,
    surface: Option<SurfaceId>,
    technique: Option<TechniqueId>,
    /// Drawn after the rest.
    after: bool,
    /// Metres that its corners may move.
    reach: f32,
}

/// What draws the surfaces of a material.
#[derive(Clone, Copy)]
struct MaterialPipelines {
    /// Colour alone, and with layers.
    main: [Pipeline; 2],
    /// Goes over the same surfaces again, for edges that hide nothing.
    edges: Option<Pipeline>,
    /// Depth for a light.
    shadow: Pipeline,
}

/// What a pipeline does with the surfaces that it draws. The rest is the same for all.
#[derive(Clone, Copy, PartialEq)]
struct Way {
    fragment: Option<&'static str>,
    layered: bool,
    depth: Depth,
    blend: Blend,
    two_sided: bool,
}

/// A function that an author wrote, with the pipelines of the materials that have it.
struct SurfaceEntry {
    code: SurfaceCode,
    pipelines: Vec<(Way, Pipeline)>,
    /// Values of bodies that say nothing.
    start: Vec<[f32; 4]>,
    materials: u32,
    /// Destroyed by the caller, and waiting for its last material.
    released: bool,
}

/// Rules for light that a program has brought along, with the pipelines of the materials that have them.
struct TechniqueEntry {
    code: TechniqueCode,
    pipelines: Vec<(Way, Pipeline)>,
    materials: u32,
    released: bool,
}

/// Pipelines that draw meshes and the sky.
struct ScenePipelines {
    /// Those of materials without a function of an author.
    ways: Vec<(Way, Pipeline)>,
    backdrop: [Pipeline; 2],
    sky_shrink: Pipeline,
    sky_blur: Pipeline,
    sky_irradiance: Pipeline,
}

/// Buffers holding the contents of one frame, as long as the largest frame so far.
struct FrameBuffers {
    constants: Buffer,
    /// Those of the picture in the mirror.
    mirror: Buffer,
    instances: Buffer,
    joints: Buffer,
    lights: Buffer,
    places_before: Buffer,
    joints_before: Buffer,
    /// Where the values of each instance begin, and the values.
    value_places: Buffer,
    values: Buffer,
    /// World to clip space of each cascade.
    cascades: [Buffer; CASCADES],
    /// The instances that each pass draws, one list after another. It is the per-instance stream
    /// that tells the shader its instance.
    order: Buffer,
    capacity: Capacity,
}

/// Lengths of the frame's lists.
#[derive(Clone, Copy, PartialEq)]
struct Capacity {
    instances: usize,
    joints: usize,
    lights: usize,
    order: usize,
    values: usize,
}

/// The light of a sky map, blurred for each roughness.
struct Sky {
    id: TextureId,
    light: Texture,
    /// The map at the size of `light`, which everything else is made from.
    small: Texture,
    settings: Vec<Buffer>,
    ready: bool,
}

/// The bit of what the mirror shows.
const IN_MIRROR: u8 = 1 << (CASCADES + 1);

/// An instance and the passes that see it.
#[derive(Clone, Copy)]
struct Placed {
    mesh: MeshId,
    material: MaterialId,
    /// Bit 0 for the camera, bit 1 and up for the cascades, and [`IN_MIRROR`].
    seen: u8,
}

#[derive(Clone, Debug)]
pub struct PassReport {
    pub name: &'static str,
    /// Draw calls, or compute shaders.
    pub calls: usize,
    /// With occlusion culling, `Renderer::culled` tells how many of the scene's were drawn.
    pub triangles: u64,
}

/// What a frame came to.
#[derive(Clone, Debug)]
pub struct Report {
    pub draws: usize,
    /// Draws that lie in the view of the camera or a light.
    pub visible: usize,
    pub joints: usize,
    pub passes: Vec<PassReport>,
    pub cascades: Vec<Cascade>,
    /// Time that `render` worked on the calling thread.
    pub cpu: Duration,
    /// Time that `render` waited for the GPU to finish the frame before the last.
    pub waited: Duration,
}

pub struct Renderer {
    device: Box<dyn Device>,
    scene: ScenePipelines,
    screen: ScreenPipelines,
    meshes: Slots<Mesh>,
    textures: Slots<TextureEntry>,
    materials: Slots<MaterialEntry>,
    surfaces: Slots<SurfaceEntry>,
    techniques: Slots<TechniqueEntry>,
    targets: Slots<Target>,
    white: Texture,
    /// Stand in for shadow maps and sky light in frames without them.
    blank_shadow: Texture,
    blank_sky: Texture,
    blanks_drawn: bool,
    shadow_map: Option<(Texture, [u32; 2])>,
    skies: Vec<Sky>,
    buffers: FrameBuffers,
    groups: Groups,
    culling: Culling,
    strokes: Strokes,
    sheet: Sheets,
    sheets: Slots<Sheet>,
    // Kept between frames for their memory.
    sorted: Vec<(SortKey, u32)>,
    instances: Vec<Instance>,
    places_before: Vec<Affine>,
    value_places: Vec<u32>,
    values: Vec<[f32; 4]>,
    placed: Vec<Placed>,
    order: Vec<u32>,
    steps: Steps,
}

/// Opaque draws group by state, material and mesh. Transparent ones come last, and the far ones first.
type SortKey = (u64, u64);

/// What goes over a scene.
#[derive(Clone, Copy, Debug, Default)]
pub struct Over<'a> {
    /// In their order, over the scene itself.
    pub strokes: &'a [Stroke<'a>],
    /// In their order, over the finished picture.
    pub sheets: &'a [SheetId],
}

fn missing(what: &str, handle: u32) -> Error {
    Error::Invalid(format!("{what} {handle:#x} does not exist"))
}

/// The image of a texture that nobody has destroyed.
fn usable(textures: &Slots<TextureEntry>, id: TextureId) -> Result<Texture> {
    let entry = textures.get(id.0).filter(|entry| !entry.released);
    Ok(entry.ok_or_else(|| missing("texture", id.0))?.texture)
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

const LAYERS: [Format; 4] =
    [Format::Rgba16Float, Format::Rgba16Float, Image::Normal.format(), Image::Motion.format()];

impl Way {
    /// Every way that a material without a function of an author can ask for.
    fn all() -> impl Iterator<Item = Self> {
        let kinds = [
            (Some("plain"), false, Depth::Write, Blend::Replace),
            (Some("layered"), true, Depth::Write, Blend::Replace),
            (Some("plain"), false, Depth::Test, Blend::Over),
            (Some("thick"), false, Depth::Write, Blend::Over),
            (Some("thin"), false, Depth::Test, Blend::Over),
            (Some("mixed"), false, Depth::Test, Blend::Add),
            (Some("mixed"), false, Depth::Write, Blend::Add),
            (Some("mixed"), false, Depth::Test, Blend::Multiply),
            (Some("mixed"), false, Depth::Write, Blend::Multiply),
        ];
        let kinds = kinds.into_iter().flat_map(|(fragment, layered, depth, blend)| {
            [false, true].map(|two_sided| Self { fragment, layered, depth, blend, two_sided })
        });
        kinds.chain([Self::shadow(false), Self::shadow(true)])
    }

    /// Clothes are open surfaces. Seen from inside they still keep light out.
    fn shadow(masked: bool) -> Self {
        let fragment = masked.then_some("masked");
        let (depth, blend) = (Depth::Write, Blend::Replace);
        Self { fragment, layered: false, depth, blend, two_sided: true }
    }

    fn is_shadow(&self) -> bool {
        matches!(self.fragment, None | Some("masked"))
    }

    fn pipeline(&self, device: &mut dyn Device, shaders: [&Shader; 2]) -> Result<Pipeline> {
        let colors: &[Format] = match self {
            _ if self.is_shadow() => &[],
            Self { layered: true, .. } => &LAYERS,
            _ => &LAYERS[..1],
        };
        device.create_pipeline(&PipelineDesc {
            shader: shaders[usize::from(self.is_shadow())],
            vertex: "vertex",
            fragment: self.fragment,
            streams: &STREAMS,
            colors,
            depth: self.depth,
            blend: self.blend,
            two_sided: self.two_sided,
        })
    }
}

impl ScenePipelines {
    fn new(device: &mut dyn Device) -> Result<Self> {
        let scene = Shader::parse("scene", &SCENE)?;
        let shadow = Shader::parse("shadow", &SHADOW)?;
        let sky = [include_str!("shaders/screen.wgsl"), include_str!("shaders/sky.wgsl")];
        let sky = Shader::parse("sky", &sky)?;
        let hdr = Format::Rgba16Float;
        let ways = Way::all().map(|way| Ok((way, way.pipeline(device, [&scene, &shadow])?)));
        let ways = ways.collect::<Result<_>>()?;
        let mut backdrop = |fragment, colors: &[Format]| {
            device.create_pipeline(&PipelineDesc {
                shader: &scene,
                vertex: "backdrop",
                fragment: Some(fragment),
                streams: &[],
                colors,
                depth: Depth::Behind,
                blend: Blend::Replace,
                two_sided: true,
            })
        };
        let backdrop =
            [backdrop("backdrop_plain", &[hdr])?, backdrop("backdrop_layered", &LAYERS)?];
        Ok(Self {
            ways,
            backdrop,
            sky_shrink: screen_pipeline(device, &sky, "shrink", hdr)?,
            sky_blur: screen_pipeline(device, &sky, "blur", hdr)?,
            sky_irradiance: screen_pipeline(device, &sky, "irradiance", hdr)?,
        })
    }

    /// Any pipeline of the scene shader, for its groups of bindings.
    fn any(&self) -> Pipeline {
        self.ways[0].1
    }

    /// Any pipeline of the shader for shadow maps. They come last.
    fn any_shadow(&self) -> Pipeline {
        self.ways[self.ways.len() - 1].1
    }
}

/// The pipelines of a material, where `find` has or makes one.
fn pipelines_for(
    material: &Material,
    solid: bool,
    holes: bool,
    mut find: impl FnMut(Way) -> Result<Pipeline>,
) -> Result<MaterialPipelines> {
    let two_sided = material.two_sided;
    let (writes, both) = (material.writes_depth, material.alpha == Alpha::Blend);
    let depth = if writes { Depth::Write } else { Depth::Test };
    let mut way = |fragment, layered, depth, blend| {
        find(Way { fragment: Some(fragment), layered, depth, blend, two_sided })
    };
    let one = |pipeline| [pipeline; 2];
    let main = match material.alpha {
        _ if material.technique.is_some_and(|technique| technique.after) => {
            one(way("plain", false, Depth::Off, Blend::Over)?)
        }
        Alpha::Opaque | Alpha::Mask(_) => [
            way("plain", false, Depth::Write, Blend::Replace)?,
            way("layered", true, Depth::Write, Blend::Replace)?,
        ],
        Alpha::Blend if writes => one(way("thick", false, depth, Blend::Over)?),
        Alpha::Blend => one(way("plain", false, depth, Blend::Over)?),
        Alpha::Add => one(way("mixed", false, depth, Blend::Add)?),
        Alpha::Multiply => one(way("mixed", false, depth, Blend::Multiply)?),
    };
    let split = both && writes && !solid;
    let edges = split.then(|| way("thin", false, Depth::Test, Blend::Over)).transpose()?;
    let shadow = find(Way::shadow(holes || material.alpha != Alpha::Opaque))?;
    Ok(MaterialPipelines { main, edges, shadow })
}

impl FrameBuffers {
    fn new(device: &mut dyn Device, capacity: Capacity) -> Result<Self> {
        let mut make = |kind, count: usize, size: usize| {
            device.create_buffer(kind, (count * size) as u64, &[], true)
        };
        let (affine, matrix) = (size_of::<Affine>(), size_of::<Mat4>());
        let mut cascade = || make(BufferKind::Uniform, 1, matrix);
        let cascades = [cascade()?, cascade()?, cascade()?, cascade()?];
        Ok(Self {
            constants: make(BufferKind::Uniform, 1, size_of::<FrameConstants>())?,
            mirror: make(BufferKind::Uniform, 1, size_of::<FrameConstants>())?,
            instances: make(BufferKind::Storage, capacity.instances, size_of::<Instance>())?,
            joints: make(BufferKind::Storage, capacity.joints, affine)?,
            lights: make(BufferKind::Storage, capacity.lights, size_of::<LightConstants>())?,
            places_before: make(BufferKind::Storage, capacity.instances, affine)?,
            joints_before: make(BufferKind::Storage, capacity.joints, affine)?,
            value_places: make(BufferKind::Storage, capacity.instances, size_of::<u32>())?,
            values: make(BufferKind::Storage, capacity.values, size_of::<[f32; 4]>())?,
            cascades,
            order: make(BufferKind::Vertex, capacity.order, size_of::<u32>())?,
            capacity,
        })
    }

    fn destroy(self, device: &mut dyn Device) {
        let single = [
            self.constants,
            self.mirror,
            self.instances,
            self.joints,
            self.lights,
            self.places_before,
            self.joints_before,
            self.value_places,
            self.values,
            self.order,
        ];
        for buffer in single.into_iter().chain(self.cascades) {
            device.destroy_buffer(buffer);
        }
    }
}

impl Capacity {
    /// At least as long as needed. Growing by doubling keeps new buffers rare.
    fn grown(self, needed: Self) -> Self {
        let grow = |have: usize, need: usize| have.max(need.next_power_of_two());
        Self {
            instances: grow(self.instances, needed.instances),
            joints: grow(self.joints, needed.joints),
            lights: grow(self.lights, needed.lights),
            order: grow(self.order, needed.order),
            values: grow(self.values, needed.values),
        }
    }
}

fn four(v: [f32; 3], w: f32) -> [f32; 4] {
    [v[0], v[1], v[2], w]
}

impl Renderer {
    /// Opens the device and compiles every shader.
    pub fn new(options: &DeviceOptions) -> Result<Self> {
        let mut device = gpu::open(options)?;
        let scene = ScenePipelines::new(device.as_mut())?;
        let screen = ScreenPipelines::new(device.as_mut())?;
        let culling = Culling::new(device.as_mut())?;
        let strokes = Strokes::new(device.as_mut())?;
        let sheet = Sheets::new(device.as_mut())?;
        let white = device.create_texture(&TextureDesc {
            size: [1, 1],
            layers: None,
            format: Format::Rgba8,
            levels: vec![&[255; 4]],
            shared: false,
        })?;
        let blank = |format| TextureDesc { layers: Some(1), ..TextureDesc::target([1, 1], format) };
        let blank_shadow = device.create_texture(&blank(Format::Depth32Float))?;
        let blank_sky = device.create_texture(&blank(Format::Rgba16Float))?;
        let capacity =
            Capacity { instances: 256, joints: 1024, lights: 16, order: 1024, values: 16 };
        let buffers = FrameBuffers::new(device.as_mut(), capacity)?;
        Ok(Self {
            device,
            scene,
            screen,
            meshes: Slots::default(),
            textures: Slots::default(),
            materials: Slots::default(),
            surfaces: Slots::default(),
            techniques: Slots::default(),
            targets: Slots::default(),
            white,
            blank_shadow,
            blank_sky,
            blanks_drawn: false,
            shadow_map: None,
            skies: vec![],
            buffers,
            groups: Groups::default(),
            culling,
            strokes,
            sheet,
            sheets: Slots::default(),
            sorted: vec![],
            instances: vec![],
            places_before: vec![],
            value_places: vec![],
            values: vec![],
            placed: vec![],
            order: vec![],
            steps: Steps::default(),
        })
    }

    pub fn adapter(&self) -> &Adapter {
        self.device.adapter()
    }

    /// Messages from the API's validation layer since the last call.
    pub fn messages(&mut self) -> Vec<String> {
        self.device.messages()
    }

    /// Milliseconds that the graphics card spent on each pass of the latest frame known to have
    /// finished, which is the one before the last unless `wait` was called. Empty if the card
    /// cannot tell.
    pub fn gpu_times(&self) -> &[(&'static str, f32)] {
        self.device.timings()
    }

    /// What occlusion culling came to in the same frame, if it was on.
    pub fn culled(&self) -> Option<Culled> {
        self.device.reported().map(Culled::from)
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
            bounds: MeshBounds::new(data.vertices),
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
        mesh.bounds = MeshBounds::new(vertices);
        self.device.begin()?;
        self.device.write_buffer(mesh.vertices, bytemuck::cast_slice(&packed))
    }

    pub fn destroy_mesh(&mut self, id: MeshId) -> Result<()> {
        let mesh = self.meshes.remove(id.0).ok_or_else(|| missing("mesh", id.0))?;
        self.device.destroy_buffer(mesh.vertices);
        self.device.destroy_buffer(mesh.indices);
        Ok(())
    }

    /// An empty sheet.
    pub fn create_sheet(&mut self) -> SheetId {
        SheetId(self.sheets.insert(Sheet::default()))
    }

    /// Replaces everything on a sheet, from the next frame on. It stays there until the next time, so a
    /// menu that does not change costs nothing here. The runs follow each other through the pieces.
    pub fn update_sheet(&mut self, id: SheetId, pieces: &[Piece], runs: &[Run]) -> Result<()> {
        let sheet = self.sheets.get_mut(id.0).ok_or_else(|| missing("sheet", id.0))?;
        self.device.begin()?;
        sheet.replace(self.device.as_mut(), pieces, runs)
    }

    pub fn destroy_sheet(&mut self, id: SheetId) -> Result<()> {
        let sheet = self.sheets.remove(id.0).ok_or_else(|| missing("sheet", id.0))?;
        sheet.destroy(self.device.as_mut());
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
                image = Pixels::dds(bytes)?;
                (image.size, image.format, image.levels.iter().map(Vec::as_slice).collect())
            }
            TextureSource::File(path) => {
                let bytes = std::fs::read(path)
                    .map_err(|source| Error::File { path: path.to_owned(), source })?;
                image = Pixels::dds(&bytes)?;
                (image.size, image.format, image.levels.iter().map(Vec::as_slice).collect())
            }
        };
        if size.contains(&0) || size.iter().any(|&edge| edge > 16384) {
            return Err(Error::Invalid(format!("texture size {size:?}")));
        }
        let blocks = !matches!(format, PixelFormat::Rgba8 | PixelFormat::Rgba16Float);
        if blocks && size.iter().any(|edge| !edge.is_multiple_of(4)) {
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
            // Numbers of this kind are linear whatever they are for.
            (PixelFormat::Rgba16Float, _) => Format::Rgba16Float,
            (PixelFormat::Bc1, TextureUse::Color) => Format::Bc1Srgb,
            (PixelFormat::Bc1, TextureUse::Data) => Format::Bc1,
            (PixelFormat::Bc2, TextureUse::Color) => Format::Bc2Srgb,
            (PixelFormat::Bc2, TextureUse::Data) => Format::Bc2,
            (PixelFormat::Bc3, TextureUse::Color) => Format::Bc3Srgb,
            (PixelFormat::Bc3, TextureUse::Data) => Format::Bc3,
        };
        let desc = TextureDesc { size, layers: None, format, levels, shared: false };
        let texture = self.device.create_texture(&desc)?;
        let entry = TextureEntry { texture, materials: 0, released: false };
        Ok(TextureId(self.textures.insert(entry)))
    }

    /// The image itself goes when the last material that uses it is destroyed.
    pub fn destroy_texture(&mut self, id: TextureId) -> Result<()> {
        let entry = self.textures.get_mut(id.0).filter(|t| !t.released);
        entry.ok_or_else(|| missing("texture", id.0))?.released = true;
        if let Some(index) = self.skies.iter().position(|sky| sky.id == id) {
            let sky = self.skies.swap_remove(index);
            self.groups.clear(self.device.as_mut());
            for texture in [sky.light, sky.small] {
                self.device.destroy_texture(texture);
            }
            for buffer in sky.settings {
                self.device.destroy_buffer(buffer);
            }
        }
        self.collect_texture(id);
        Ok(())
    }

    fn collect_texture(&mut self, id: TextureId) {
        if self.textures.get(id.0).is_some_and(|t| t.released && t.materials == 0)
            && let Some(entry) = self.textures.remove(id.0)
        {
            // Strokes may have had it on them.
            for target in self.targets.iter_mut() {
                target.forget(self.device.as_mut(), entry.texture);
            }
            self.sheet.groups.forget(self.device.as_mut(), entry.texture);
            self.device.destroy_texture(entry.texture);
        }
    }

    fn texture(&self, id: TextureId) -> Result<Texture> {
        usable(&self.textures, id)
    }

    /// Makes a surface function ready for materials.
    pub fn create_surface(&mut self, code: SurfaceCode) -> SurfaceId {
        let start = code.file.start();
        let pipelines = vec![];
        SurfaceId(self.surfaces.insert(SurfaceEntry {
            code,
            pipelines,
            start,
            materials: 0,
            released: false,
        }))
    }

    /// Materials that have it keep it until they are destroyed too.
    pub fn destroy_surface(&mut self, id: SurfaceId) -> Result<()> {
        let entry = self.surfaces.get_mut(id.0).filter(|entry| !entry.released);
        entry.ok_or_else(|| missing("surface", id.0))?.released = true;
        self.collect_surface(id);
        Ok(())
    }

    fn collect_surface(&mut self, id: SurfaceId) {
        let done = |entry: &SurfaceEntry| entry.released && entry.materials == 0;
        if self.surfaces.get(id.0).is_some_and(done)
            && let Some(entry) = self.surfaces.remove(id.0)
        {
            self.groups.clear(self.device.as_mut());
            for (_, pipeline) in entry.pipelines {
                self.device.destroy_pipeline(pipeline);
            }
        }
    }

    /// Makes a technique ready for materials.
    pub fn create_technique(&mut self, code: TechniqueCode) -> TechniqueId {
        let entry = TechniqueEntry { code, pipelines: vec![], materials: 0, released: false };
        TechniqueId(self.techniques.insert(entry))
    }

    /// The last one that was made with a name.
    pub fn technique(&self, name: &str) -> Option<TechniqueId> {
        let mut all = self.techniques.entries().filter(|(_, entry)| !entry.released);
        let found = all.rfind(|(_, entry)| entry.code.name == name);
        found.map(|(id, _)| TechniqueId(id))
    }

    /// Materials that have it keep it until they are destroyed too.
    pub fn destroy_technique(&mut self, id: TechniqueId) -> Result<()> {
        let entry = self.techniques.get_mut(id.0).filter(|entry| !entry.released);
        entry.ok_or_else(|| missing("technique", id.0))?.released = true;
        self.collect_technique(id);
        Ok(())
    }

    fn collect_technique(&mut self, id: TechniqueId) {
        let done = |entry: &TechniqueEntry| entry.released && entry.materials == 0;
        if self.techniques.get(id.0).is_some_and(done)
            && let Some(entry) = self.techniques.remove(id.0)
        {
            self.groups.clear(self.device.as_mut());
            for (_, pipeline) in entry.pipelines {
                self.device.destroy_pipeline(pipeline);
            }
        }
    }

    pub fn create_material(&mut self, material: &Material) -> Result<MaterialId> {
        let surface = |i: usize| material.cover.and_then(|cover| cover.surfaces[i]);
        let surfaces = [surface(0), surface(1), surface(2)];
        let colors = surfaces.map(|s| s.map(|s| s.base_color));
        let normals = surfaces.map(|s| s.and_then(|s| s.normal));
        let textures = [
            material.base_color,
            material.normal,
            material.specular,
            material.cover.map(|cover| cover.mask),
            colors[0].or(material.technique.and_then(|technique| technique.second)),
            colors[1].or(material.technique.and_then(|technique| technique.around)),
            colors[2],
            normals[0],
            normals[1],
            normals[2],
            material.occlusion,
            material.emission_map,
        ];
        let mut bound = [self.white; 12];
        for (slot, id) in bound.iter_mut().zip(textures) {
            if let Some(id) = id {
                *slot = self.texture(id)?;
            }
        }
        let flag = |on: bool| if on { 1.0 } else { 0.0 };
        let cutoff = match material.alpha {
            Alpha::Mask(cutoff) => cutoff,
            // Below the smallest step that a texture has.
            Alpha::Blend => material.margin.max(1.0 / 512.0),
            _ => 0.0,
        };
        let file = material.surface.map(|id| {
            let entry = self.surfaces.get(id.0).filter(|entry| !entry.released);
            Ok::<_, Error>(entry.ok_or_else(|| missing("surface", id.0))?.code.file.clone())
        });
        let file = file.transpose()?;
        if file.is_some() && material.alpha == Alpha::Multiply {
            return Err(Error::Invalid("a surface that multiplies has no function".into()));
        }
        if let Some(Technique { id, .. }) = material.technique {
            let entry = self.techniques.get(id.0).filter(|entry| !entry.released);
            entry.ok_or_else(|| missing("technique", id.0))?;
            if file.is_some() {
                let both = "a material has a function of an author or a technique, and not both";
                return Err(Error::Invalid(both.into()));
            }
        }
        let holes = file.as_ref().is_some_and(|file| file.holes);
        // An author who decides on what is covered can make holes in anything.
        let cutoff = if holes { cutoff.max(1.0 / 512.0) } else { cutoff };
        let blends = material.alpha == Alpha::Blend;
        let limit = material.reflectance_limit.clamp(0.0, 1.0);
        let metal = material.metal.unwrap_or(Metal { color: [0.0; 3], share: 0.0 });
        let numbers = material.reflectance.iter().chain([&material.roughness, &cutoff, &limit]);
        let numbers = numbers.chain(&metal.color).chain([&metal.share]);
        let numbers = numbers.chain(&material.normal_scale);
        let numbers = numbers.chain(&material.emission).chain([&material.occlusion_strength]);
        let finish = match material.finish {
            Finish::Plain => -1.0,
            Finish::Metallic(share) => share.clamp(0.0, 1.0),
            Finish::Glossy => -2.0,
        };
        let numbers = numbers.chain([&finish]);
        let cover = surfaces.map(|s| s.map_or([0.0; 4], |s| four(s.color, s.repeat)));
        let place = material.cover.map_or([0.0; 4], |Cover { mask_scale, mask_offset, .. }| {
            [mask_scale[0], mask_scale[1], mask_offset[0], mask_offset[1]]
        });
        let gloss = material.technique.map_or([0.0; 4], |by| four(by.gloss, by.power));
        let numbers = numbers.chain(&material.color).chain(cover.as_flattened()).chain(&place);
        let numbers = numbers.chain(&gloss);
        if !numbers.copied().all(f32::is_finite) {
            return Err(Error::Invalid(format!("{material:?}")));
        }
        let constants = MaterialConstants {
            color: material.color,
            reflectance: four(material.reflectance, material.roughness.clamp(0.0, 1.0)),
            options: [
                cutoff,
                flag(material.normal.is_some()),
                flag(!material.unlit),
                flag(material.alpha == Alpha::Add),
            ],
            // Something half covered keeps half the light out, and a shadow map only knows all or none.
            limits: [limit, if blends { 0.5 } else { cutoff }, flag(material.receives_shadow), 0.0],
            cover,
            cover_options: four(
                normals.map(|normal| flag(normal.is_some())),
                flag(material.cover.is_some()),
            ),
            cover_place: place,
            metal: four(metal.color, metal.share.clamp(0.0, 1.0)),
            finish: [
                material.normal_scale[0],
                material.normal_scale[1],
                finish,
                flag(material.occlusion.is_some()) * material.occlusion_strength.clamp(0.0, 1.0),
            ],
            emission: four(material.emission, 0.0),
            gloss,
        };
        let solid = cutoff >= 0.5;
        let pipelines = match material.surface.and_then(|id| self.surfaces.get_mut(id.0)) {
            Some(SurfaceEntry { code, pipelines: known, .. }) => {
                let device = self.device.as_mut();
                pipelines_for(material, solid, holes, |way| {
                    if let Some((_, pipeline)) = known.iter().find(|(known, _)| *known == way) {
                        return Ok(*pipeline);
                    }
                    let pipeline = way.pipeline(device, [&code.scene, &code.shadow])?;
                    known.push((way, pipeline));
                    Ok(pipeline)
                })?
            }
            None if let Some(by) = material.technique
                && let Some(entry) = self.techniques.get_mut(by.id.0) =>
            {
                let device = self.device.as_mut();
                let shadows = &self.scene.ways;
                pipelines_for(material, solid, holes, |way| {
                    let known = if way.is_shadow() { shadows } else { &entry.pipelines };
                    if let Some((_, pipeline)) = known.iter().find(|(known, _)| *known == way) {
                        return Ok(*pipeline);
                    }
                    let pipeline = way.pipeline(device, [&entry.code.scene; 2])?;
                    entry.pipelines.push((way, pipeline));
                    Ok(pipeline)
                })?
            }
            None => pipelines_for(material, solid, holes, |way| {
                let found = self.scene.ways.iter().find(|(known, _)| *known == way);
                Ok(found.ok_or_else(|| Error::Invalid(format!("{material:?}")))?.1)
            })?,
        };
        let bytes = bytemuck::bytes_of(&constants);
        let constants =
            self.device.create_buffer(BufferKind::Uniform, bytes.len() as u64, bytes, false)?;
        let bindings = self.device.create_bindings(
            self.scene.any(),
            1,
            &[
                Resource::Buffer(constants),
                Resource::Texture(bound[0]),
                Resource::Texture(bound[1]),
                Resource::Texture(bound[2]),
                Resource::Sampler(Sampler::Surface),
                Resource::Texture(bound[3]),
                Resource::Sampler(Sampler::Image),
                Resource::Texture(bound[4]),
                Resource::Texture(bound[5]),
                Resource::Texture(bound[6]),
                Resource::Texture(bound[7]),
                Resource::Texture(bound[8]),
                Resource::Texture(bound[9]),
                Resource::Texture(bound[10]),
                Resource::Texture(bound[11]),
            ],
        )?;
        for id in textures.into_iter().flatten() {
            if let Some(entry) = self.textures.get_mut(id.0) {
                entry.materials += 1;
            }
        }
        if let Some(entry) = material.surface.and_then(|id| self.surfaces.get_mut(id.0)) {
            entry.materials += 1;
        }
        let technique = material.technique.map(|technique| technique.id);
        if let Some(entry) = technique.and_then(|id| self.techniques.get_mut(id.0)) {
            entry.materials += 1;
        }
        Ok(MaterialId(self.materials.insert(MaterialEntry {
            alpha: material.alpha,
            two_sided: material.two_sided,
            casts_shadow: material.casts_shadow
                && (!material.alpha.transparent() || blends && material.writes_depth),
            constants,
            bindings,
            textures,
            pipelines,
            surface: material.surface,
            technique,
            after: material.technique.is_some_and(|technique| technique.after),
            reach: file.filter(|file| file.displaces).map_or(0.0, |file| file.reach),
        })))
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
        if let Some(id) = entry.surface {
            if let Some(surface) = self.surfaces.get_mut(id.0) {
                surface.materials -= 1;
            }
            self.collect_surface(id);
        }
        if let Some(id) = entry.technique {
            if let Some(technique) = self.techniques.get_mut(id.0) {
                technique.materials -= 1;
            }
            self.collect_technique(id);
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
            shared: desc.shared,
            ..TextureDesc::target(desc.size, format)
        })?;
        let target = Target::new(self.device.as_mut(), texture, desc.size, desc.format)?;
        Ok(TargetId(self.targets.insert(target)))
    }

    /// A target that another Direct3D 11 device on the same card created as shared.
    pub fn open_target(&mut self, handle: u64) -> Result<TargetId> {
        let (texture, size, format) = self.device.open_shared_texture(handle)?;
        let format = match format {
            Format::Bgra8 => TargetFormat::Bgra8,
            Format::Rgba16Float => TargetFormat::Rgba16Float,
            _ => TargetFormat::Rgba8,
        };
        let target = Target::new(self.device.as_mut(), texture, size, format)?;
        Ok(TargetId(self.targets.insert(target)))
    }

    /// The handle by which other devices open a target created as shared.
    pub fn shared_handle(&self, id: TargetId) -> Result<u64> {
        let target = self.targets.get(id.0).ok_or_else(|| missing("target", id.0))?;
        self.device.shared_handle(target.texture)
    }

    pub fn destroy_target(&mut self, id: TargetId) -> Result<()> {
        let target = self.targets.remove(id.0).ok_or_else(|| missing("target", id.0))?;
        self.culling.forget(self.device.as_mut());
        target.destroy(self.device.as_mut());
        Ok(())
    }

    /// Prepares a window for [`Self::show`]. With `synced`, a picture stays for at least one refresh
    /// of the screen, and `show` waits when pictures come faster.
    ///
    /// # Safety
    /// The window has to live until the screen is destroyed or the renderer is dropped.
    pub unsafe fn create_screen(
        &mut self,
        window: &(impl HasWindowHandle + HasDisplayHandle),
        size: [u32; 2],
        synced: bool,
    ) -> Result<ScreenId> {
        let gone = |e| Error::Invalid(format!("the window has no handle: {e}"));
        let desc = ScreenDesc {
            window: window.window_handle().map_err(gone)?.as_raw(),
            display: window.display_handle().map_err(gone)?.as_raw(),
            size,
            synced,
        };
        Ok(ScreenId(self.device.create_screen(&desc)?.0))
    }

    /// Shows what a target holds, scaled to the window. The target is `Bgra8`, and the window may
    /// have changed its size.
    pub fn show(&mut self, screen: ScreenId, target: TargetId) -> Result<()> {
        let entry = self.targets.get(target.0).ok_or_else(|| missing("target", target.0))?;
        if entry.format != TargetFormat::Bgra8 {
            return Err(Error::Invalid(format!("a window cannot show {:?}", entry.format)));
        }
        self.device.show(Screen(screen.0), entry.texture)
    }

    pub fn destroy_screen(&mut self, screen: ScreenId) {
        self.device.destroy_screen(Screen(screen.0));
    }

    /// Submits one image. The GPU may still be drawing when this returns.
    pub fn render(&mut self, id: TargetId, frame: &Frame) -> Result<Report> {
        self.render_over(id, frame, Over::default())
    }

    /// The same, with strokes over the scene and sheets over the finished picture.
    pub fn render_over(&mut self, id: TargetId, frame: &Frame, over: Over) -> Result<Report> {
        let start = Instant::now();
        let textures = &self.textures;
        self.strokes.collect(over.strokes, |id| usable(textures, id))?;
        let target = self.targets.get(id.0).ok_or_else(|| missing("target", id.0))?;
        for sheet in over.sheets {
            let sheet = self.sheets.get(sheet.0).ok_or_else(|| missing("sheet", sheet.0))?;
            let pictures = sheet.runs().iter().filter_map(|run| run.picture);
            pictures.map(|id| usable(textures, id)).collect::<Result<Vec<_>>>()?;
            if target.format == TargetFormat::Rgba16Float {
                return Err(Error::Invalid(
                    "sheets go over finished pictures, not over light".into(),
                ));
            }
        }
        let (size, view_before) = (target.size, target.view);
        let mut route = Route::new(frame);
        self.check(frame)?;
        let steady = frame.camera.view_projection()?;
        let shaded = frame.effects.shadows.and_then(|shadows| {
            let casts = |l: &Light| l.casts_shadow && l.kind == LightKind::Directional;
            let index = frame.lights.iter().position(casts)?;
            Some((index, shadows))
        });
        let cascades = shaded.map_or(vec![], |(index, shadows)| {
            cascades::fit(&frame.camera, &shadows, frame.lights[index].place.into())
        });
        // Without anything that uses it, the frame before costs nothing.
        let previous = frame.previous.filter(|_| route.temporal);
        let mirror = frame.mirror.map(|height| {
            let camera = frame.camera.mirrored(height);
            Ok::<_, Error>((camera, camera.above(height)?))
        });
        let mirror = mirror.transpose()?;
        self.arrange(frame, previous, &steady, &cascades, mirror.as_ref().map(|m| &m.1))?;
        route.after = self.placed.iter().any(|placed| {
            placed.seen & 1 != 0 && self.materials.get(placed.material.0).is_some_and(|m| m.after)
        });
        let mirror = mirror.filter(|_| route.after);

        let wait = Instant::now();
        self.device.begin()?;
        let waited = wait.elapsed();

        self.steps.clear();
        self.draw_blanks();
        let needed = Capacity {
            instances: self.instances.len(),
            joints: frame.joints.len(),
            lights: frame.lights.len(),
            order: self.placed.len() * (2 + cascades.len()),
            values: self.values.len(),
        };
        let capacity = self.buffers.capacity.grown(needed);
        if capacity != self.buffers.capacity {
            let new = FrameBuffers::new(self.device.as_mut(), capacity)?;
            self.groups.clear(self.device.as_mut());
            std::mem::replace(&mut self.buffers, new).destroy(self.device.as_mut());
        }
        let shadow_map = self.draw_shadows(shaded.map(|(_, shadows)| shadows), &cascades)?;
        let sky = frame.sky_map.map(|map| self.prepare_sky(map.texture)).transpose()?;
        let [right, down] = route.shift(frame.index);
        let [width, height] = size.map(|edge| edge as f32);
        let shift = Vec3::new(2.0 * right / width, -2.0 * down / height, 0.0);
        let moved = Mat4::from_translation(shift) * steady;
        let shaded = shaded.map(|(index, shadows)| (index, shadows, &*cascades));
        let mut shown = None;
        if let Some((camera, view)) = mirror {
            shown = Some(self.draw_mirror(id, frame, shadow_map, sky)?);
            let frame = Frame { camera, ..*frame };
            let route = Route { occlusion: false, temporal: false, after: false, ..route };
            let constants = constants(&frame, route, [view; 4], shaded, sky.is_some());
            self.device.write_buffer(self.buffers.mirror, bytemuck::bytes_of(&constants))?;
        }
        let late = self.draw_scene(id, frame, route, &moved, (shadow_map, shown), sky)?;
        let before = view_before.unwrap_or(steady);
        let views = [moved, steady, before, mirror.map_or(Mat4::IDENTITY, |mirror| mirror.1)];
        let constants = constants(frame, route, views, shaded, sky.is_some());
        self.upload(frame, previous, &constants)?;

        let target = self.targets.get_mut(id.0).ok_or_else(|| missing("target", id.0))?;
        let device = self.device.as_mut();
        let strokes = (late, &mut self.strokes);
        target.finish(device, &self.screen, frame, route, strokes, &mut self.steps)?;
        if !over.sheets.is_empty() {
            let to = (target.texture, target.size, target.format == TargetFormat::Bgra8);
            let sheets = over.sheets.iter().filter_map(|id| self.sheets.get(id.0));
            let find = |id| usable(&self.textures, id);
            self.sheet.draw(device, to, sheets, find, &mut self.steps)?;
        }
        target.view = Some(steady);
        let work = self.steps.work();
        let culled = !self.culling.is_empty();
        device.submit(&work, self.culling.report().filter(|_| culled))?;
        for sky in &mut self.skies {
            sky.ready = true;
        }
        let report = |work: &Work| match work {
            Work::Draw(pass) => PassReport {
                name: pass.name,
                calls: pass.draws.len(),
                triangles: pass
                    .draws
                    .iter()
                    .map(|d| u64::from(d.count / 3) * u64::from(d.instances))
                    .sum(),
            },
            Work::Compute { name, dispatches } => {
                PassReport { name, calls: dispatches.len(), triangles: 0 }
            }
        };
        Ok(Report {
            draws: frame.draws.len(),
            visible: self.placed.len(),
            joints: frame.joints.len(),
            passes: work.iter().map(report).collect(),
            cascades,
            cpu: start.elapsed() - waited,
            waited,
        })
    }

    fn check(&self, frame: &Frame) -> Result<()> {
        if let Some(shadows) = frame.effects.shadows {
            let Shadows { distance, cascades, resolution, split, softness } = shadows;
            if !(distance > 0.0 && (1..=CASCADES as u32).contains(&cascades))
                || !(64..=8192).contains(&resolution)
                || !((0.0..=1.0).contains(&split) && softness >= 0.0)
            {
                return Err(Error::Invalid(format!("{shadows:?}")));
            }
        }
        if let Some(previous) = frame.previous
            && (previous.transforms.len() != frame.draws.len()
                || previous.joints.len() != frame.joints.len())
        {
            return Err(Error::Invalid(format!(
                "{} transforms and {} joints of the frame before, for {} draws and {} joints",
                previous.transforms.len(),
                previous.joints.len(),
                frame.draws.len(),
                frame.joints.len()
            )));
        }
        picture::check(frame)
    }

    /// Checks the draws, and lists those that the camera or a cascade sees, sorted.
    fn arrange(
        &mut self,
        frame: &Frame,
        previous: Option<Previous>,
        view: &Mat4,
        cascades: &[Cascade],
        mirror: Option<&Mat4>,
    ) -> Result<()> {
        let eye = Vec3::from(frame.camera.position);
        // The same list as in the frame before is almost in order already.
        let mut sorted = std::mem::take(&mut self.sorted);
        if sorted.len() != frame.draws.len() {
            sorted.clear();
            sorted.extend((0..frame.draws.len() as u32).map(|index| (SortKey::default(), index)));
        }
        for (key, index) in &mut sorted {
            let draw = &frame.draws[*index as usize];
            *key = self.sort_key(frame, draw, *index, eye).map_err(|e| match e {
                Error::Invalid(text) => Error::Invalid(format!("draw {index}: {text}")),
                other => other,
            })?;
        }
        sorted.sort();
        self.sorted = sorted;

        let camera = Planes::new(view);
        let mirror = mirror.map(Planes::new);
        let lights: Vec<_> = cascades
            .iter()
            .map(|c| Planes::new(&Mat4::from_cols_array_2d(&c.view_projection)))
            .collect();
        self.instances.clear();
        self.places_before.clear();
        self.value_places.clear();
        self.values.clear();
        self.placed.clear();
        self.culling.clear();
        let mut last = None;
        for &(_, index) in &self.sorted {
            let draw = &frame.draws[index as usize];
            // `sort_key` found both.
            let (Some(mesh), Some(material)) =
                (self.meshes.get(draw.mesh.0), self.materials.get(draw.material.0))
            else {
                continue;
            };
            let first = draw.joints.first as usize;
            let joints = &frame.joints[first..first + draw.joints.count as usize];
            let mut bounds: Bounds = mesh.bounds.at(&draw.transform, joints);
            bounds.extent += material.reach;
            let mut seen = u8::from(camera.see(&bounds));
            if material.casts_shadow {
                for (cascade, light) in lights.iter().enumerate() {
                    seen |= u8::from(light.see(&bounds)) << (cascade + 1);
                }
            }
            let covers = !material.alpha.transparent() && !material.after;
            if covers && mirror.as_ref().is_some_and(|mirror| mirror.see(&bounds)) {
                seen |= IN_MIRROR;
            }
            if seen == 0 {
                continue;
            }
            if frame.occlusion_culling && seen & 1 != 0 && covers {
                let this = Some((draw.mesh, draw.material));
                let next = (last != this).then_some(mesh.index_count);
                self.culling.add(self.placed.len() as u32, &bounds, next);
                last = this;
            }
            self.placed.push(Placed { mesh: draw.mesh, material: draw.material, seen });
            self.instances.push(Instance {
                place: draw.transform,
                color: draw.color,
                uv_offset: draw.uv_offset,
                first_joint: if joints.is_empty() { RIGID } else { draw.joints.first },
                light: frame.only_light.get(index as usize).copied().unwrap_or(EVERY_LIGHT),
            });
            if let Some(previous) = previous {
                self.places_before.push(previous.transforms[index as usize]);
            }
            let surface = material.surface.and_then(|id| self.surfaces.get(id.0));
            let place = self.values.len() as u32;
            self.value_places.push(if surface.is_some() { place } else { 0 });
            if let Some(SurfaceEntry { start, .. }) = surface {
                let found = frame.values.binary_search_by_key(&index, |values| values.draw);
                let own = found.ok().map(|found| frame.values[found]);
                let still = BodyValues {
                    draw: index,
                    seed: 0.0,
                    time: [frame.time; 2],
                    now: start,
                    before: start,
                };
                let BodyValues { seed, time: [now, then], now: values, before, .. } =
                    own.unwrap_or(still);
                if [values.len(), before.len()] != [start.len(); 2] {
                    return Err(Error::Invalid(format!(
                        "draw {index}: {} and {} groups of values for a surface with {}",
                        values.len(),
                        before.len(),
                        start.len()
                    )));
                }
                let stood = previous.map_or(&draw.transform, |p| &p.transforms[index as usize]);
                let place = |transform: &Affine| transform.translation().extend(0.0).into();
                self.values.extend([[seed, now, then, 0.0], place(&draw.transform), place(stood)]);
                self.values.extend(values.iter().chain(before));
            }
        }
        self.order.clear();
        Ok(())
    }

    fn sort_key(&self, frame: &Frame, draw: &Draw, index: u32, eye: Vec3) -> Result<SortKey> {
        let mesh = self.meshes.get(draw.mesh.0).ok_or_else(|| missing("mesh", draw.mesh.0))?;
        let material = self.materials.get(draw.material.0);
        let material = material.ok_or_else(|| missing("material", draw.material.0))?;
        let joints = draw.joints;
        if joints.count > MOST_JOINTS {
            // The indices in the mesh lost their upper bits before they got here.
            return Err(Error::Invalid(format!(
                "a skeleton of {} joints, and vertices can only name {MOST_JOINTS}",
                joints.count
            )));
        }
        if joints.count != 0 {
            let end = u64::from(joints.first) + u64::from(joints.count);
            if joints.count < mesh.joints || end > frame.joints.len() as u64 {
                return Err(Error::Invalid(format!(
                    "{joints:?} of {} joints for a mesh that uses {}",
                    frame.joints.len(),
                    mesh.joints
                )));
            }
        } else if joints.first as usize > frame.joints.len() {
            return Err(Error::Invalid(format!("{joints:?} of {} joints", frame.joints.len())));
        }
        let state =
            u32::from(matches!(material.alpha, Alpha::Mask(_))) * 2 + u32::from(material.two_sided);
        let (state, place) = match (material.alpha.transparent(), frame.order) {
            (false, _) => (state, 0),
            (true, TransparentOrder::AsGiven) => (u32::MAX, index),
            (true, TransparentOrder::FarToNear) => {
                let distance = eye.distance_squared(draw.transform.translation());
                (u32::MAX, !distance.to_bits())
            }
        };
        let pair = |high: u32, low: u32| u64::from(high) << 32 | u64::from(low);
        Ok((pair(state, place), pair(draw.material.0, draw.mesh.0)))
    }

    /// Clears the images that stand in for missing ones, once.
    fn draw_blanks(&mut self) {
        if self.blanks_drawn {
            return;
        }
        self.blanks_drawn = true;
        self.steps.steps.extend([
            Step::Draw {
                name: "blank shadow",
                colors: vec![],
                depth: Some(Attachment::new(self.blank_shadow, Some(0.0))),
                draws: 0..0,
            },
            Step::Draw {
                name: "blank sky",
                colors: vec![Attachment::new(self.blank_sky, Some([0.0; 4]))],
                depth: None,
                draws: 0..0,
            },
        ]);
    }

    /// Adds calls for the instances that `choose` gives a pipeline, in their order. Neighbours
    /// with the same mesh and material become one call, or two if `choose` gives another pipeline
    /// that goes over them again.
    fn add_calls(
        &mut self,
        groups: [Option<Bindings>; 2],
        choose: impl Fn(&Placed, &MaterialEntry) -> Option<(Pipeline, Option<Pipeline>)>,
    ) -> Range<usize> {
        let first = self.steps.calls.len();
        let mut last = None;
        // Where the calls of the last instance begin.
        let mut latest = first;
        for (instance, placed) in (0..).zip(&self.placed) {
            // `arrange` found both.
            let (Some(mesh), Some(material)) =
                (self.meshes.get(placed.mesh.0), self.materials.get(placed.material.0))
            else {
                continue;
            };
            let Some((pipeline, again)) = choose(placed, material) else { continue };
            let at = self.order.len() as u32;
            self.order.push(instance);
            if last == Some((placed.mesh, placed.material)) {
                self.steps.calls[latest..].iter_mut().for_each(|call| call.instances += 1);
                continue;
            }
            last = Some((placed.mesh, placed.material));
            latest = self.steps.calls.len();
            let call = DrawCall {
                pipeline,
                bindings: bindings_of(groups, material),
                streams: [Some(mesh.vertices), Some(self.buffers.order)],
                indices: Some((mesh.indices, mesh.wide)),
                count: mesh.index_count,
                first_instance: at,
                instances: 1,
                arguments: None,
            };
            self.steps.calls.push(call);
            self.steps.calls.extend(again.map(|pipeline| DrawCall { pipeline, ..call }));
        }
        first..self.steps.calls.len()
    }

    /// Adds a pass for each cascade, and returns the image that holds them.
    fn draw_shadows(&mut self, shadows: Option<Shadows>, cascades: &[Cascade]) -> Result<Texture> {
        let Some(shadows) = shadows else { return Ok(self.blank_shadow) };
        let shape = [shadows.resolution, shadows.cascades];
        let map = match self.shadow_map {
            Some((map, known)) if known == shape => map,
            old => {
                if let Some((texture, _)) = old {
                    self.groups.clear(self.device.as_mut());
                    self.device.destroy_texture(texture);
                }
                let desc = TextureDesc::target([shape[0]; 2], Format::Depth32Float);
                let desc = TextureDesc { layers: Some(shape[1]), ..desc };
                let map = self.device.create_texture(&desc)?;
                self.shadow_map = Some((map, shape));
                map
            }
        };
        let names = ["shadow 0", "shadow 1", "shadow 2", "shadow 3"];
        for ((layer, cascade), name) in (0..).zip(cascades).zip(names) {
            let constants = self.buffers.cascades[layer as usize];
            self.device.write_buffer(constants, bytemuck::bytes_of(&cascade.view_projection))?;
            let resources = [constants, self.buffers.instances, self.buffers.joints];
            let resources = resources.map(Resource::Buffer);
            let pipeline = self.scene.any_shadow();
            let group = self.groups.get(self.device.as_mut(), pipeline, &resources)?;
            let groups = [Some(group), self.values_group(true)?];
            let draws = self.add_calls(groups, |placed, material| {
                let seen = placed.seen >> (layer + 1) & 1 != 0;
                seen.then_some((material.pipelines.shadow, None))
            });
            self.steps.steps.push(Step::Draw {
                name,
                colors: vec![],
                depth: Some(Attachment { texture: map, layer, clear: Some(0.0) }),
                draws,
            });
        }
        Ok(map)
    }

    /// The light of a sky map and the map itself. Adds passes that make the light the first time.
    fn prepare_sky(&mut self, id: TextureId) -> Result<[Texture; 2]> {
        let source = self.texture(id)?;
        let known = self.skies.iter().position(|sky| sky.id == id);
        let index = match known {
            Some(index) => index,
            None => {
                let device = self.device.as_mut();
                let desc = TextureDesc::target(SKY_SIZE, Format::Rgba16Float);
                let small = device.create_texture(&desc)?;
                let layers = Some(SKY_ROUGHNESS.len() as u32 + 1);
                let light = device.create_texture(&TextureDesc { layers, ..desc })?;
                let mut settings = vec![];
                for roughness in SKY_ROUGHNESS {
                    let values = [roughness, 0.0, 0.0, 0.0];
                    let bytes = bytemuck::bytes_of(&values);
                    settings.push(device.create_buffer(BufferKind::Uniform, 16, bytes, false)?);
                }
                self.skies.push(Sky { id, light, small, settings, ready: false });
                self.skies.len() - 1
            }
        };
        let sky = &self.skies[index];
        if !sky.ready {
            let device = self.device.as_mut();
            let mut step = |pipeline, setting: usize, from, to| {
                let resources = [
                    Resource::Buffer(sky.settings[setting]),
                    Resource::Texture(from),
                    Resource::Sampler(Sampler::Panorama),
                ];
                let group = self.groups.get(device, pipeline, &resources)?;
                self.steps.screen("sky", pipeline, group, to);
                Ok::<_, Error>(())
            };
            let layer = |layer| Attachment { texture: sky.light, layer, clear: Some([0.0; 4]) };
            let small = Attachment::new(sky.small, Some([0.0; 4]));
            step(self.scene.sky_shrink, 0, source, small)?;
            step(self.scene.sky_shrink, 0, source, layer(0))?;
            for i in 1..SKY_ROUGHNESS.len() {
                step(self.scene.sky_blur, i, sky.small, layer(i as u32))?;
            }
            let last = SKY_ROUGHNESS.len() as u32;
            step(self.scene.sky_irradiance, 0, sky.small, layer(last))?;
        }
        Ok([sky.light, source])
    }

    /// The buffers with the values of bodies, for whatever has a function of an author.
    fn values_group(&mut self, shadow: bool) -> Result<Option<Bindings>> {
        let mut ways = self.surfaces.iter().flat_map(|entry| &entry.pipelines);
        let one = ways.find(|(way, _)| way.is_shadow() == shadow).map(|(_, pipeline)| *pipeline);
        let Some(pipeline) = one else { return Ok(None) };
        let resources = [self.buffers.value_places, self.buffers.values].map(Resource::Buffer);
        self.groups.of(self.device.as_mut(), pipeline, 2, &resources).map(Some)
    }

    /// Adds calls whose numbers a round of culling writes, one for each batch.
    fn add_culled_calls(
        &mut self,
        groups: [Option<Bindings>; 2],
        layered: bool,
        round: Round,
    ) -> Range<usize> {
        let first = self.steps.calls.len();
        let Some((order, numbers, mut place)) = self.culling.draws(round) else { return 0..0 };
        for batch in &self.culling.batches {
            let placed = self.placed[batch.instance as usize];
            // `arrange` found both.
            if let (Some(mesh), Some(material)) =
                (self.meshes.get(placed.mesh.0), self.materials.get(placed.material.0))
            {
                self.steps.calls.push(DrawCall {
                    pipeline: material.pipelines.main[usize::from(layered)],
                    bindings: bindings_of(groups, material),
                    streams: [Some(mesh.vertices), Some(order)],
                    indices: Some((mesh.indices, mesh.wide)),
                    count: batch.indices,
                    first_instance: 0,
                    instances: if round == Round::First { batch.count } else { 0 },
                    arguments: Some((numbers, place)),
                });
            }
            place += cull::NUMBERS;
        }
        first..self.steps.calls.len()
    }

    /// The bindings that all draws of a pass share. `last` are the images that only what is drawn after the rest
    /// can read.
    fn scene_group(
        &mut self,
        constants: Buffer,
        shadow_map: Texture,
        sky: Option<[Texture; 2]>,
        last: Option<[Texture; 3]>,
    ) -> Result<Bindings> {
        let [sky_light, sky_map] = sky.unwrap_or([self.blank_sky, self.white]);
        let [behind, depth, mirrored] = last.unwrap_or([self.white; 3]);
        let buffers = &self.buffers;
        let resources = [
            Resource::Buffer(constants),
            Resource::Buffer(buffers.instances),
            Resource::Buffer(buffers.joints),
            Resource::Buffer(buffers.lights),
            Resource::Buffer(buffers.places_before),
            Resource::Buffer(buffers.joints_before),
            Resource::Texture(shadow_map),
            Resource::Sampler(Sampler::Shadow),
            Resource::Texture(sky_light),
            Resource::Texture(sky_map),
            Resource::Sampler(Sampler::Panorama),
            Resource::Texture(behind),
            Resource::Texture(depth),
            Resource::Texture(mirrored),
        ];
        self.groups.get(self.device.as_mut(), self.scene.any(), &resources)
    }

    /// Adds the pass that draws what the mirror shows.
    fn draw_mirror(
        &mut self,
        id: TargetId,
        frame: &Frame,
        shadow_map: Texture,
        sky: Option<[Texture; 2]>,
    ) -> Result<Texture> {
        let group = self.scene_group(self.buffers.mirror, shadow_map, sky, None)?;
        let groups = [Some(group), self.values_group(false)?];
        let mut draws = self.add_calls(groups, |placed, material| {
            (placed.seen & IN_MIRROR != 0).then(|| (material.pipelines.main[0], None))
        });
        if frame.sky_map.is_some_and(|map| map.visible) {
            self.steps.calls.push(whole_screen(self.scene.backdrop[0], Some(group)));
            draws.end += 1;
        }
        let device = self.device.as_mut();
        let target = self.targets.get_mut(id.0).ok_or_else(|| missing("target", id.0))?;
        let color = target.image(device, Image::Mirror)?;
        let depth = target.image(device, Image::MirrorDepth)?;
        let background = picture::held(frame.background, frame.encoded);
        self.steps.steps.push(Step::Draw {
            name: "mirror",
            colors: vec![Attachment::new(color, Some(background))],
            depth: Some(Attachment::new(depth, Some(0.0))),
            draws,
        });
        Ok(color)
    }

    /// Adds the scene pass. Returns the draws that come after it, and the transparent ones that need a pass of
    /// their own.
    fn draw_scene(
        &mut self,
        id: TargetId,
        frame: &Frame,
        route: Route,
        view: &Mat4,
        (shadow_map, mirror): (Texture, Option<Texture>),
        sky: Option<[Texture; 2]>,
    ) -> Result<[Range<usize>; 2]> {
        let group = self.scene_group(self.buffers.constants, shadow_map, sky, None)?;
        let groups = [Some(group), self.values_group(false)?];
        let layered = route.layered();
        let target = self.targets.get_mut(id.0).ok_or_else(|| missing("target", id.0))?;
        let device = self.device.as_mut();
        let (mut colors, mut depth) = target.scene_attachments(device, route, frame.background)?;
        let opaque = if self.culling.is_empty() {
            self.add_calls(groups, |placed, material| {
                let covers = !material.alpha.transparent() && !material.after;
                let wanted = placed.seen & 1 != 0 && covers;
                wanted.then(|| (material.pipelines.main[usize::from(layered)], None))
            })
        } else {
            self.culling.upload(device)?;
            let tiles = match &mut target.tiles {
                Some(tiles) => tiles,
                none => none.insert(Tiles::new(device, target.size)?),
            };
            self.culling.round(device, tiles, Round::First, None, &mut self.steps)?;
            let draws = self.add_culled_calls(groups, layered, Round::First);
            self.steps.steps.push(Step::Draw {
                name: "scene",
                colors: colors.clone(),
                depth: Some(depth),
                draws,
            });
            // The second round adds to what the first one drew.
            colors.iter_mut().for_each(|color| color.clear = None);
            depth.clear = None;
            let target = self.targets.get_mut(id.0).ok_or_else(|| missing("target", id.0))?;
            if let Some(tiles) = &mut target.tiles {
                let drawn = Some((depth.texture, *view));
                let device = self.device.as_mut();
                self.culling.round(device, tiles, Round::Second, drawn, &mut self.steps)?;
            }
            self.add_culled_calls(groups, layered, Round::Second)
        };
        if frame.sky_map.is_some_and(|map| map.visible) {
            let pipeline = self.scene.backdrop[usize::from(layered)];
            self.steps.calls.push(whole_screen(pipeline, Some(group)));
        }
        let end = self.steps.calls.len();
        let transparent = self.add_calls(groups, |placed, material| {
            let clear = material.alpha.transparent() && !material.after;
            let wanted = placed.seen & 1 != 0 && clear;
            wanted.then_some((material.pipelines.main[0], material.pipelines.edges))
        });
        let (draws, rest) = match layered || route.after {
            true => (opaque.start..end, transparent),
            false => (opaque.start..transparent.end, 0..0),
        };
        let name = if self.culling.is_empty() { "scene" } else { "scene again" };
        let seen_depth = depth.texture;
        self.steps.steps.push(Step::Draw { name, colors, depth: Some(depth), draws });
        if !route.after {
            return Ok([0..0, rest]);
        }
        let target = self.targets.get_mut(id.0).ok_or_else(|| missing("target", id.0))?;
        let behind = target.image(self.device.as_mut(), Image::Behind)?;
        let last = Some([behind, seen_depth, mirror.unwrap_or(self.white)]);
        let group = self.scene_group(self.buffers.constants, shadow_map, sky, last)?;
        let after = self.add_calls([Some(group), groups[1]], |placed, material| {
            let wanted = placed.seen & 1 != 0 && material.after;
            wanted.then_some((material.pipelines.main[0], None))
        });
        Ok([after, rest])
    }

    fn upload(
        &mut self,
        frame: &Frame,
        previous: Option<Previous>,
        constants: &FrameConstants,
    ) -> Result<()> {
        let light = |light: &Light| match light.kind {
            LightKind::Directional => LightConstants {
                place: four(Vec3::from(light.place).normalize_or_zero().into(), 0.0),
                color: four(light.color, 0.0),
            },
            LightKind::Point => LightConstants {
                place: four(light.place, 1.0),
                color: four(light.color, light.range),
            },
        };
        let lights: Vec<_> = frame.lights.iter().map(light).collect();
        let buffers = &self.buffers;
        let mut write = |buffer, bytes| self.device.write_buffer(buffer, bytes);
        write(buffers.constants, bytemuck::bytes_of(constants))?;
        write(buffers.instances, bytemuck::cast_slice(&self.instances))?;
        write(buffers.joints, bytemuck::cast_slice(frame.joints))?;
        write(buffers.lights, bytemuck::cast_slice(&lights))?;
        write(buffers.order, bytemuck::cast_slice(&self.order))?;
        if !self.values.is_empty() {
            write(buffers.value_places, bytemuck::cast_slice(&self.value_places))?;
            write(buffers.values, bytemuck::cast_slice(&self.values))?;
        }
        if let Some(previous) = previous {
            write(buffers.places_before, bytemuck::cast_slice(&self.places_before))?;
            write(buffers.joints_before, bytemuck::cast_slice(previous.joints))?;
        }
        Ok(())
    }

    /// Blocks until the GPU has finished everything submitted.
    pub fn wait(&mut self) -> Result<()> {
        self.device.wait()
    }

    /// The target's pixels in its own format, top row first. Blocks.
    pub fn read(&mut self, id: TargetId) -> Result<Vec<u8>> {
        self.read_layer(id, Layer::Picture)
    }

    /// An image of the latest frame, top row first. Blocks.
    pub fn read_layer(&mut self, id: TargetId, layer: Layer) -> Result<Vec<u8>> {
        let target = self.targets.get(id.0).ok_or_else(|| missing("target", id.0))?;
        let texture = match layer {
            Layer::Picture => Some(target.texture),
            Layer::Depth => target.latest(Image::Depth),
            Layer::Motion => target.latest(Image::Motion),
            Layer::AmbientOcclusion => target.latest(Image::Shade),
        };
        let texture = texture
            .ok_or_else(|| Error::Invalid(format!("the latest frame did not draw {layer:?}")))?;
        self.device.read_texture(texture)
    }

    pub fn target_size(&self, id: TargetId) -> Result<[u32; 2]> {
        Ok(self.targets.get(id.0).ok_or_else(|| missing("target", id.0))?.size)
    }
}

/// The groups of a call: those of the pass, with the material's between them.
fn bindings_of(
    [pass, values]: [Option<Bindings>; 2],
    material: &MaterialEntry,
) -> [Option<Bindings>; 3] {
    [pass, Some(material.bindings), material.surface.and(values)]
}

/// `views` are the world to clip space matrices of this frame with its shift, without it, of the frame before, and
/// of the mirror.
fn constants(
    frame: &Frame,
    route: Route,
    views: [Mat4; 4],
    shaded: Option<(usize, Shadows, &[Cascade])>,
    sky: bool,
) -> FrameConstants {
    let camera = &frame.camera;
    let [right, up, forward] = [camera.right, camera.up, camera.forward].map(Vec3::from);
    let near = camera.near;
    let corner = forward + right * (camera.left_edge / near) + up * (camera.top_edge / near);
    let across = right * ((camera.right_edge - camera.left_edge) / near);
    let down = up * ((camera.bottom_edge - camera.top_edge) / near);
    let flag = |on: bool| if on { 1.0 } else { 0.0 };
    let map = frame.sky_map;
    let Effects { normal_maps, specular, .. } = frame.effects;
    let [view_projection, steady, steady_before, mirror] = views.map(|m| m.to_cols_array_2d());
    let mut constants = FrameConstants {
        view_projection,
        steady,
        steady_before,
        cascades: Zeroable::zeroed(),
        cascade_ends: [0.0; 4],
        cascade_texels: [1.0; 4],
        eye: four(camera.position, 1.0),
        forward: four(camera.forward, 0.0),
        corner: corner.extend(0.0).into(),
        across: across.extend(0.0).into(),
        down: down.extend(0.0).into(),
        sky: four(frame.sky, 0.0),
        ground: four(frame.ground, flag(frame.encoded)),
        sky_strength: map.map_or([0.0; 4], |map| four(map.strength, map.turn)),
        sky_radiance: map.map_or([0.0; 4], |map| four(map.light, 0.0)),
        fog: four(frame.fog.color, frame.fog.density),
        counts: [frame.lights.len() as f32, -1.0, 0.0, 0.0],
        switches: [
            flag(normal_maps),
            flag(specular),
            flag(sky),
            flag(frame.previous.is_some() && route.layered()),
        ],
        numbers: [frame.time, flag(route.occlusion), 1.0, frame.gloss],
        mirror,
        depth: [near / (camera.far - near), camera.far * near / (camera.far - near), 0.0, 0.0],
    };
    if let Some((index, shadows, cascades)) = shaded {
        for (i, cascade) in cascades.iter().enumerate() {
            constants.cascades[i] = cascade.to_map().to_cols_array_2d();
            constants.cascade_ends[i] = cascade.end;
            constants.cascade_texels[i] = cascade.texel;
        }
        constants.counts[1..].copy_from_slice(&[
            index as f32,
            cascades.len() as f32,
            shadows.softness,
        ]);
        constants.numbers[2] = shadows.resolution as f32;
    }
    constants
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
