//! Direct3D 11 at feature level 11_0.
//!
//! The driver keeps destroyed resources alive for as long as the GPU needs them, and renames a
//! dynamic buffer when its contents are discarded, so neither appears here.

use super::{
    Adapter, AdapterChoice, Api, Bindings, Blend, Buffer, BufferKind, Capabilities, Depth, Device,
    DeviceOptions, Dispatch, DrawCall, FRAMES, Format, MAX_SPANS, Pass, Pipeline, PipelineDesc,
    REPORT, Resource, Sampler, Slots, Targets, Texture, TextureDesc, VertexFormat, Work,
    check_dispatches, check_pass, spans,
};
use crate::{
    Error, Result,
    gpu::{Screen, ScreenDesc, Shown},
    kept::Kept,
    shader::{Shader, Slot, SlotKind},
};
use naga::ShaderStage;
use std::{collections::HashMap, path::PathBuf, sync::OnceLock};
use windows::{
    Win32::{
        Foundation::{HANDLE, HMODULE, S_FALSE},
        Graphics::{
            Direct3D::{
                D3D_DRIVER_TYPE_UNKNOWN, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL,
                D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1, D3D_SRV_DIMENSION_BUFFEREX,
                D3D_SRV_DIMENSION_TEXTURE2D, D3D_SRV_DIMENSION_TEXTURE2DARRAY,
                D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
                Fxc::{
                    D3DCOMPILE_ENABLE_STRICTNESS, D3DCOMPILE_OPTIMIZATION_LEVEL3,
                    D3DCOMPILE_SKIP_OPTIMIZATION, D3DCompile,
                },
                ID3DBlob,
            },
            Direct3D11::*,
            Dxgi::{Common::*, *},
        },
    },
    core::{BOOL, Interface, PCSTR, s},
};

mod screen;

/// Registers t0 up to this one are cleared between passes.
const VIEWS: usize = 64;

impl From<windows::core::Error> for Error {
    fn from(error: windows::core::Error) -> Self {
        match error.code() {
            DXGI_ERROR_DEVICE_REMOVED | DXGI_ERROR_DEVICE_RESET | DXGI_ERROR_DEVICE_HUNG => {
                Self::Lost
            }
            code => Self::Device(format!("Direct3D 11: {} ({:#010x})", error.message(), code.0)),
        }
    }
}

/// The out parameter of a creation call that succeeded.
fn made<T>(value: Option<T>) -> Result<T> {
    value.ok_or_else(|| Error::Device("Direct3D 11: nothing was created".into()))
}

struct BufferEntry {
    buffer: ID3D11Buffer,
    size: u64,
    view: Option<ID3D11ShaderResourceView>,
    /// For compute shaders to write to.
    work: Option<ID3D11UnorderedAccessView>,
}

struct TextureEntry {
    texture: ID3D11Texture2D,
    view: Option<ID3D11ShaderResourceView>,
    /// Each layer of a target, to draw into.
    layers: Vec<LayerView>,
    /// Each mip level of a target that compute shaders write to.
    stores: Vec<ID3D11UnorderedAccessView>,
    size: [u32; 2],
    format: Format,
    drawn: bool,
}

enum LayerView {
    Color(ID3D11RenderTargetView),
    Depth(ID3D11DepthStencilView),
}

struct PipelineEntry {
    stages: Stages,
    groups: Vec<Vec<Slot>>,
}

enum Stages {
    Draw(Box<DrawStages>),
    Compute(ID3D11ComputeShader),
}

struct DrawStages {
    vertex: ID3D11VertexShader,
    fragment: Option<ID3D11PixelShader>,
    input: Option<ID3D11InputLayout>,
    strides: Vec<u32>,
    raster: ID3D11RasterizerState,
    depth: ID3D11DepthStencilState,
    blend: ID3D11BlendState,
}

struct BindingsEntry {
    /// In the order of the group's bindings. A pipeline decides on the registers.
    resources: Vec<Bound>,
    targets: Vec<Texture>,
    written: Vec<Texture>,
}

struct Frame {
    /// Signalled when the submission has finished.
    done: ID3D11Query,
    submitted: bool,
    /// Tells how fast the clock ran, and whether it was steady.
    clock: ID3D11Query,
    /// Two for each span of passes.
    stamps: Vec<ID3D11Query>,
    passes: Vec<&'static str>,
    /// Where the words of a report go.
    report: ID3D11Buffer,
    reports: bool,
}

enum Bound {
    Uniform(ID3D11Buffer),
    View(ID3D11ShaderResourceView),
    Work(ID3D11UnorderedAccessView),
    Sampler(ID3D11SamplerState),
}

pub(super) struct Direct3d11 {
    adapter: Adapter,
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    messages: Option<ID3D11InfoQueue>,
    buffers: Slots<BufferEntry>,
    textures: Slots<TextureEntry>,
    pipelines: Slots<PipelineEntry>,
    bindings: Slots<BindingsEntry>,
    /// Compiled shaders by name and entry point. FXC is slow, and pipelines share shaders.
    code: HashMap<(u64, &'static str), Vec<u8>>,
    /// In the order of `Sampler::ALL`.
    samplers: Vec<ID3D11SamplerState>,
    frames: Vec<Frame>,
    timings: Vec<(&'static str, f32)>,
    reported: Option<[u32; REPORT]>,
    count: u64,
    screens: Slots<screen::ScreenEntry>,
}

fn factory() -> Result<IDXGIFactory1> {
    // SAFETY: no preconditions.
    Ok(unsafe { CreateDXGIFactory1()? })
}

fn describe(adapter: &IDXGIAdapter1) -> Result<(DXGI_ADAPTER_DESC1, String)> {
    // SAFETY: the adapter is alive.
    let desc = unsafe { adapter.GetDesc1()? };
    let length = desc.Description.iter().position(|&c| c == 0).unwrap_or(desc.Description.len());
    Ok((desc, String::from_utf16_lossy(&desc.Description[..length])))
}

/// Hardware adapters, the one with the most video memory first.
fn hardware() -> Result<Vec<(IDXGIAdapter1, DXGI_ADAPTER_DESC1, String)>> {
    let factory = factory()?;
    let mut found = vec![];
    // SAFETY: the factory is alive. Enumeration ends with an error.
    while let Ok(adapter) = unsafe { factory.EnumAdapters1(found.len() as u32) } {
        let (desc, name) = describe(&adapter)?;
        found.push((adapter, desc, name));
    }
    found.retain(|(_, desc, _)| desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0);
    found.sort_by_key(|(_, desc, _)| std::cmp::Reverse(desc.DedicatedVideoMemory));
    Ok(found)
}

pub(super) fn adapters() -> Result<Vec<String>> {
    Ok(hardware()?.into_iter().map(|(_, _, name)| name).collect())
}

fn luid(desc: &DXGI_ADAPTER_DESC1) -> u64 {
    (desc.AdapterLuid.HighPart as u32 as u64) << 32 | u64::from(desc.AdapterLuid.LowPart)
}

fn choose(choice: &AdapterChoice) -> Result<Option<IDXGIAdapter1>> {
    let found = hardware()?;
    let names: Vec<_> = found.iter().map(|(_, _, name)| name.clone()).collect();
    let chosen = match choice {
        AdapterChoice::Software => return Ok(None),
        AdapterChoice::Default => found.into_iter().next(),
        AdapterChoice::Named(wanted) => {
            let wanted = wanted.to_lowercase();
            found.into_iter().find(|(_, _, name)| name.to_lowercase().contains(&wanted))
        }
        AdapterChoice::Luid(wanted) => found.into_iter().find(|(_, desc, _)| luid(desc) == *wanted),
    };
    chosen.map(|(adapter, ..)| Some(adapter)).ok_or_else(|| {
        Error::Unsupported(format!("no adapter matches {choice:?}; adapters: {names:?}"))
    })
}

fn format(format: Format) -> DXGI_FORMAT {
    match format {
        Format::R8 => DXGI_FORMAT_R8_UNORM,
        Format::Rg8 => DXGI_FORMAT_R8G8_UNORM,
        Format::Rgba8 => DXGI_FORMAT_R8G8B8A8_UNORM,
        Format::Rgba8Srgb => DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
        Format::Bgra8 => DXGI_FORMAT_B8G8R8A8_UNORM,
        Format::Rgb10a2 => DXGI_FORMAT_R10G10B10A2_UNORM,
        Format::Rg11b10Float => DXGI_FORMAT_R11G11B10_FLOAT,
        Format::R16Float => DXGI_FORMAT_R16_FLOAT,
        Format::Rg16Float => DXGI_FORMAT_R16G16_FLOAT,
        Format::Rgba16Float => DXGI_FORMAT_R16G16B16A16_FLOAT,
        Format::R32Float => DXGI_FORMAT_R32_FLOAT,
        // Views read it as a float and draw into it as depth.
        Format::Depth32Float => DXGI_FORMAT_R32_TYPELESS,
        Format::Bc1 => DXGI_FORMAT_BC1_UNORM,
        Format::Bc1Srgb => DXGI_FORMAT_BC1_UNORM_SRGB,
        Format::Bc2 => DXGI_FORMAT_BC2_UNORM,
        Format::Bc2Srgb => DXGI_FORMAT_BC2_UNORM_SRGB,
        Format::Bc3 => DXGI_FORMAT_BC3_UNORM,
        Format::Bc3Srgb => DXGI_FORMAT_BC3_UNORM_SRGB,
        Format::Bc5 => DXGI_FORMAT_BC5_UNORM,
        Format::Bc7 => DXGI_FORMAT_BC7_UNORM,
        Format::Bc7Srgb => DXGI_FORMAT_BC7_UNORM_SRGB,
    }
}

fn vertex_format(format: VertexFormat) -> DXGI_FORMAT {
    match format {
        VertexFormat::Float2 => DXGI_FORMAT_R32G32_FLOAT,
        VertexFormat::Float3 => DXGI_FORMAT_R32G32B32_FLOAT,
        VertexFormat::Float4 => DXGI_FORMAT_R32G32B32A32_FLOAT,
        VertexFormat::Unorm8x4 => DXGI_FORMAT_R8G8B8A8_UNORM,
        VertexFormat::Uint16x4 => DXGI_FORMAT_R16G16B16A16_UINT,
        VertexFormat::Unorm16x4 => DXGI_FORMAT_R16G16B16A16_UNORM,
        VertexFormat::Uint => DXGI_FORMAT_R32_UINT,
    }
}

fn missing(what: &str) -> Error {
    Error::Invalid(format!("{what} does not exist"))
}

fn blob(blob: &ID3DBlob) -> &[u8] {
    // SAFETY: a blob describes its own memory, which lives as long as the borrow.
    unsafe { std::slice::from_raw_parts(blob.GetBufferPointer().cast(), blob.GetBufferSize()) }
}

static KEPT: OnceLock<Kept> = OnceLock::new();

pub(super) fn keep_shaders_in(folder: PathBuf) {
    KEPT.get_or_init(|| Kept::new(folder));
}

pub(crate) fn compile(shader: &Shader, stage: ShaderStage, entry: &str) -> Result<Vec<u8>> {
    let profile = match stage {
        ShaderStage::Vertex => s!("vs_5_0"),
        ShaderStage::Compute => s!("cs_5_0"),
        _ => s!("ps_5_0"),
    };
    // The driver compiles once more and leaves out as much by itself. For somebody who waits to see what he
    // has just written, seven times as long for the same picture is too much.
    let effort = match shader.foreign {
        true => D3DCOMPILE_SKIP_OPTIMIZATION,
        false => D3DCOMPILE_OPTIMIZATION_LEVEL3,
    };
    let (text, entry) = shader.hlsl(stage, entry)?;
    if shader.foreign {
        // Its author writes another one every few seconds.
        return compile_text(shader, &text, entry, profile, effort);
    }
    // SAFETY: the names of profiles are texts of this program.
    let profile_name = unsafe { profile.as_bytes() };
    let parts = [&b"d3dcompiler_47"[..], profile_name, &effort.to_le_bytes()];
    let parts = [&parts[..], &[entry.as_bytes(), text.as_bytes()]].concat();
    let make = || compile_text(shader, &text, entry.clone(), profile, effort);
    match KEPT.get() {
        Some(kept) => kept.get(&parts, make),
        None => make(),
    }
}

fn compile_text(
    shader: &Shader,
    text: &str,
    entry: String,
    profile: PCSTR,
    effort: u32,
) -> Result<Vec<u8>> {
    let entry = std::ffi::CString::new(entry)
        .map_err(|_| Error::Invalid("entry point name contains a null".into()))?;
    let (mut code, mut errors) = (None, None);
    // SAFETY: text and entry point outlive the call.
    let result = unsafe {
        D3DCompile(
            text.as_ptr().cast(),
            text.len(),
            None,
            None,
            None,
            PCSTR(entry.as_ptr().cast()),
            profile,
            D3DCOMPILE_ENABLE_STRICTNESS | effort,
            0,
            &mut code,
            Some(&mut errors),
        )
    };
    if let Err(e) = result {
        let message = errors.map_or(e.message(), |e| {
            String::from_utf8_lossy(blob(&e)).trim_end_matches('\0').to_owned()
        });
        return Err(Error::Shader { name: shader.name.clone(), message });
    }
    Ok(blob(&made(code)?).to_vec())
}

impl Direct3d11 {
    pub fn new(options: &DeviceOptions) -> Result<Self> {
        let adapter = choose(&options.adapter)?.map(|a| a.cast::<IDXGIAdapter>()).transpose()?;
        let driver = match adapter {
            Some(_) => D3D_DRIVER_TYPE_UNKNOWN,
            None => D3D_DRIVER_TYPE_WARP,
        };
        let (mut device, mut context, mut level) = (None, None, D3D_FEATURE_LEVEL::default());
        let mut create = |flags| {
            // SAFETY: out parameters are valid for the call.
            unsafe {
                D3D11CreateDevice(
                    adapter.as_ref(),
                    driver,
                    HMODULE::default(),
                    flags,
                    Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0]),
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    Some(&mut level),
                    Some(&mut context),
                )
            }
        };
        let mut flags = D3D11_CREATE_DEVICE_SINGLETHREADED | D3D11_CREATE_DEVICE_BGRA_SUPPORT;
        if options.steady {
            // The driver has no threads of its own then, on which it could replace a shader.
            flags |= D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS;
        }
        // The debug layer is an optional part of Windows.
        let validation = options.validation && create(flags | D3D11_CREATE_DEVICE_DEBUG).is_ok();
        if !validation {
            create(flags)?;
        }
        let device = made(device)?;
        let context = made(context)?;
        // SAFETY: every call below is on live objects with descriptions that outlive it.
        unsafe {
            let used: IDXGIAdapter1 = device.cast::<IDXGIDevice>()?.GetAdapter()?.cast()?;
            let (desc, name) = describe(&used)?;
            let version = used.CheckInterfaceSupport(&IDXGIDevice::IID).unwrap_or_default();
            let part = |shift: u32| version >> shift & 0xffff;
            let messages = validation.then(|| device.cast::<ID3D11InfoQueue>()).transpose()?;

            let mut samplers = vec![];
            for sampler in Sampler::ALL {
                let held = D3D11_TEXTURE_ADDRESS_CLAMP;
                let mut desc = D3D11_SAMPLER_DESC {
                    Filter: D3D11_FILTER_MIN_MAG_LINEAR_MIP_POINT,
                    AddressU: held,
                    AddressV: held,
                    AddressW: held,
                    MaxLOD: f32::MAX,
                    ..Default::default()
                };
                match sampler {
                    Sampler::Surface => {
                        desc.Filter = match options.anisotropy {
                            ..=1 => D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                            _ => D3D11_FILTER_ANISOTROPIC,
                        };
                        desc.MaxAnisotropy = u32::from(options.anisotropy.clamp(1, 16));
                        desc.AddressU = D3D11_TEXTURE_ADDRESS_WRAP;
                        desc.AddressV = D3D11_TEXTURE_ADDRESS_WRAP;
                    }
                    Sampler::Image => {}
                    Sampler::Level => desc.Filter = D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                    Sampler::Panorama => desc.AddressU = D3D11_TEXTURE_ADDRESS_WRAP,
                    Sampler::Shadow => {
                        desc.Filter = D3D11_FILTER_COMPARISON_MIN_MAG_LINEAR_MIP_POINT;
                        desc.ComparisonFunc = D3D11_COMPARISON_GREATER_EQUAL;
                    }
                }
                let mut sampler = None;
                device.CreateSamplerState(&desc, Some(&mut sampler))?;
                samplers.push(made(sampler)?);
            }
            let query = |kind| {
                let mut query = None;
                let desc = D3D11_QUERY_DESC { Query: kind, MiscFlags: 0 };
                device.CreateQuery(&desc, Some(&mut query))?;
                made(query)
            };
            let mut frames = vec![];
            for _ in 0..FRAMES {
                let mut stamps = vec![];
                for _ in 0..2 * MAX_SPANS {
                    stamps.push(query(D3D11_QUERY_TIMESTAMP)?);
                }
                let desc = D3D11_BUFFER_DESC {
                    ByteWidth: (REPORT * 4) as u32,
                    Usage: D3D11_USAGE_STAGING,
                    CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                    ..Default::default()
                };
                let mut report = None;
                device.CreateBuffer(&desc, None, Some(&mut report))?;
                frames.push(Frame {
                    report: made(report)?,
                    reports: false,
                    done: query(D3D11_QUERY_EVENT)?,
                    submitted: false,
                    clock: query(D3D11_QUERY_TIMESTAMP_DISJOINT)?,
                    stamps,
                    passes: vec![],
                });
            }
            Ok(Self {
                adapter: Adapter {
                    api: Api::Direct3d11,
                    name,
                    version: format!("feature level {}_{}", level.0 >> 12 & 15, level.0 >> 8 & 15),
                    driver: format!("{}.{}.{}.{}", part(48), part(32), part(16), part(0)),
                    luid: Some(luid(&desc)),
                    validation,
                    capabilities: Capabilities::default(),
                },
                device,
                context,
                messages,
                buffers: Slots::default(),
                textures: Slots::default(),
                pipelines: Slots::default(),
                bindings: Slots::default(),
                code: HashMap::new(),
                samplers,
                frames,
                timings: vec![],
                reported: None,
                count: 0,
                screens: Slots::default(),
            })
        }
    }

    fn code(
        &mut self,
        shader: &Shader,
        stage: ShaderStage,
        entry: &'static str,
    ) -> Result<Vec<u8>> {
        if let Some(code) = shader.ready.get(entry) {
            return Ok(code.clone());
        }
        let key = (shader.mark, entry);
        if let Some(code) = self.code.get(&key) {
            return Ok(code.clone());
        }
        let code = compile(shader, stage, entry)?;
        self.code.insert(key, code.clone());
        Ok(code)
    }

    /// The result of a query, once the graphics card has it.
    fn answer<T: Default>(&self, query: &ID3D11Query) -> Result<T> {
        loop {
            match self.answered(query)? {
                Some(answer) => return Ok(answer),
                None => std::thread::yield_now(),
            }
        }
    }

    /// The same if the graphics card has it already.
    fn answered<T: Default>(&self, query: &ID3D11Query) -> Result<Option<T>> {
        let mut answer = T::default();
        // SAFETY: callers ask for the type that belongs to the kind of query.
        let status = unsafe {
            let get = Interface::vtable(&self.context).GetData;
            get(
                Interface::as_raw(&self.context),
                Interface::as_raw(query),
                (&raw mut answer).cast(),
                size_of::<T>() as u32,
                0,
            )
        };
        match status {
            S_FALSE => Ok(None),
            status => Ok(status.ok().map(|()| Some(answer))?),
        }
    }

    fn slot(&self) -> usize {
        (self.count % FRAMES as u64) as usize
    }

    /// Waits for a submission, and reads its report and the times of its passes.
    fn finish(&mut self, slot: usize) -> Result<()> {
        if !self.frames[slot].submitted {
            return Ok(());
        }
        let _: BOOL = self.answer(&self.frames[slot].done)?;
        self.frames[slot].submitted = false;
        let frame = &self.frames[slot];
        self.reported = None;
        if frame.reports {
            let mut words = [0; REPORT];
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            // SAFETY: mapping gives the whole buffer, which holds a report.
            unsafe {
                self.context.Map(&frame.report, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
                std::ptr::copy_nonoverlapping(mapped.pData.cast(), words.as_mut_ptr(), REPORT);
                self.context.Unmap(&frame.report, 0);
            }
            self.reported = Some(words);
        }
        let clock: D3D11_QUERY_DATA_TIMESTAMP_DISJOINT = self.answer(&frame.clock)?;
        if clock.Disjoint.as_bool() || clock.Frequency == 0 {
            return Ok(());
        }
        let mut timings = vec![];
        for (name, [from, to]) in frame.passes.iter().zip(frame.stamps.as_chunks().0) {
            let ticks = self.answer::<u64>(to)?.wrapping_sub(self.answer(from)?);
            timings.push((*name, (ticks as f64 * 1000.0 / clock.Frequency as f64) as f32));
        }
        self.timings = timings;
        Ok(())
    }

    /// Binds a group to the registers its pipeline expects it in.
    fn bind(&self, slots: &[Slot], bindings: Bindings, compute: bool) -> Result<()> {
        let entry = self.bindings.get(bindings.0).ok_or_else(|| missing("bindings"))?;
        if slots.len() != entry.resources.len() {
            return Err(Error::Invalid("bindings of another group".into()));
        }
        let context = &self.context;
        for (slot, bound) in slots.iter().zip(&entry.resources) {
            let register = slot.register;
            // SAFETY: the objects are alive. The context keeps its own references.
            unsafe {
                match bound {
                    Bound::Uniform(buffer) if compute => {
                        context.CSSetConstantBuffers(register, Some(&[Some(buffer.clone())]));
                    }
                    Bound::View(view) if compute => {
                        context.CSSetShaderResources(register, Some(&[Some(view.clone())]));
                    }
                    Bound::Sampler(sampler) if compute => {
                        context.CSSetSamplers(register, Some(&[Some(sampler.clone())]));
                    }
                    Bound::Work(view) => {
                        let view = Some(view.clone());
                        context.CSSetUnorderedAccessViews(register, 1, Some(&raw const view), None);
                    }
                    Bound::Uniform(buffer) => {
                        let buffer = [Some(buffer.clone())];
                        context.VSSetConstantBuffers(register, Some(&buffer));
                        context.PSSetConstantBuffers(register, Some(&buffer));
                    }
                    Bound::View(view) => {
                        let view = [Some(view.clone())];
                        context.VSSetShaderResources(register, Some(&view));
                        context.PSSetShaderResources(register, Some(&view));
                    }
                    Bound::Sampler(sampler) => {
                        let sampler = [Some(sampler.clone())];
                        context.VSSetSamplers(register, Some(&sampler));
                        context.PSSetSamplers(register, Some(&sampler));
                    }
                }
            }
        }
        Ok(())
    }

    fn draw(&self, last: Option<&DrawCall>, draw: &DrawCall) -> Result<()> {
        let context = &self.context;
        let entry = self.pipelines.get(draw.pipeline.0).ok_or_else(|| missing("pipeline"))?;
        let Stages::Draw(pipeline) = &entry.stages else {
            return Err(Error::Invalid("a compute shader cannot draw".into()));
        };
        let buffer = |handle: Buffer| {
            let entry = self.buffers.get(handle.0).ok_or_else(|| missing("buffer"))?;
            Ok::<_, Error>(entry.buffer.clone())
        };
        let same_pipeline = last.is_some_and(|l| l.pipeline == draw.pipeline);
        // SAFETY: every handle was looked up, and the caller keeps counts within the buffers.
        unsafe {
            if !same_pipeline {
                context.IASetInputLayout(pipeline.input.as_ref());
                context.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                context.VSSetShader(&pipeline.vertex, None);
                context.PSSetShader(pipeline.fragment.as_ref(), None);
                context.RSSetState(&pipeline.raster);
                context.OMSetDepthStencilState(&pipeline.depth, 0);
                context.OMSetBlendState(&pipeline.blend, None, u32::MAX);
            }
            for (group, bindings) in draw.bindings.iter().enumerate() {
                let Some(bindings) = bindings else { continue };
                // Another pipeline may have the group in other registers.
                if !same_pipeline || last.is_none_or(|l| l.bindings[group] != Some(*bindings)) {
                    let slots = entry.groups.get(group);
                    self.bind(slots.ok_or_else(|| missing("binding group"))?, *bindings, false)?;
                }
            }
            for (slot, stream) in draw.streams.iter().enumerate() {
                let Some(stream) = stream else { continue };
                if same_pipeline && last.is_some_and(|l| l.streams[slot] == Some(*stream)) {
                    continue;
                }
                let stream = Some(buffer(*stream)?);
                let stride = pipeline.strides[slot];
                let (buffers, strides) = (&raw const stream, &raw const stride);
                context.IASetVertexBuffers(slot as u32, 1, Some(buffers), Some(strides), Some(&0));
            }
            let Some((indices, wide)) = draw.indices else {
                context.DrawInstanced(draw.count, draw.instances, 0, draw.first_instance);
                return Ok(());
            };
            if last.is_none_or(|l| l.indices != draw.indices) {
                let format = if wide { DXGI_FORMAT_R32_UINT } else { DXGI_FORMAT_R16_UINT };
                context.IASetIndexBuffer(&buffer(indices)?, format, 0);
            }
            if let Some((arguments, place)) = draw.arguments {
                context.DrawIndexedInstancedIndirect(&buffer(arguments)?, place);
                return Ok(());
            }
            context.DrawIndexedInstanced(draw.count, draw.instances, 0, 0, draw.first_instance);
        }
        Ok(())
    }

    /// The queries at both ends of a span of passes, those that `span` asks for.
    fn stamps(&mut self, name: &'static str, span: [bool; 2]) -> [Option<ID3D11Query>; 2] {
        let slot = self.slot();
        let frame = &mut self.frames[slot];
        if span[0] {
            frame.passes.push(name);
        }
        let index = frame.passes.len() - 1;
        let both = frame.stamps.as_chunks::<2>().0.get(index);
        [0, 1].map(|end| both.filter(|_| span[end]).map(|both| both[end].clone()))
    }

    /// `span` says whether the time of a span starts with the pass, and whether it ends.
    fn pass(&mut self, pass: &Pass, span: [bool; 2]) -> Result<()> {
        check_pass(pass, self)?;
        let [start, end] = self.stamps(pass.name, span);

        let mut size = None;
        let mut view = |texture: Texture, layer: u32| {
            let entry = self.textures.get(texture.0).ok_or_else(|| missing("target"))?;
            if *size.get_or_insert(entry.size) != entry.size {
                return Err(Error::Invalid(format!("attachments of {} differ in size", pass.name)));
            }
            entry.layers.get(layer as usize).ok_or_else(|| missing("layer"))
        };
        let mut colors = vec![];
        for color in &pass.colors {
            match view(color.texture, color.layer)? {
                LayerView::Color(view) => colors.push(Some(view.clone())),
                LayerView::Depth(_) => return Err(Error::Invalid("depth drawn as colour".into())),
            }
        }
        let mut depth_view = None;
        if let Some(depth) = &pass.depth {
            match view(depth.texture, depth.layer)? {
                LayerView::Depth(view) => depth_view = Some(view.clone()),
                LayerView::Color(_) => return Err(Error::Invalid("colour drawn as depth".into())),
            }
        }
        let [width, height] = size.ok_or_else(|| missing("attachment"))?;
        // SAFETY: views are alive. A texture may not be bound for reading and writing at once, so
        // the views of the pass before go first.
        unsafe {
            let context = &self.context;
            if let Some(start) = &start {
                context.End(start);
            }
            context.VSSetShaderResources(0, Some(&[const { None }; VIEWS]));
            context.PSSetShaderResources(0, Some(&[const { None }; VIEWS]));
            context.OMSetRenderTargets(Some(&colors), depth_view.as_ref());
            for (color, view) in pass.colors.iter().zip(&colors) {
                if let (Some(clear), Some(view)) = (&color.clear, view) {
                    context.ClearRenderTargetView(view, clear);
                }
            }
            if let (Some(clear), Some(view)) = (pass.depth.and_then(|d| d.clear), &depth_view) {
                context.ClearDepthStencilView(view, D3D11_CLEAR_DEPTH.0, clear, 0);
            }
            context.RSSetViewports(Some(&[D3D11_VIEWPORT {
                Width: width as f32,
                Height: height as f32,
                MaxDepth: 1.0,
                ..Default::default()
            }]));
        }
        let mut last = None;
        for draw in pass.draws {
            self.draw(last, draw)?;
            last = Some(draw);
        }
        // SAFETY: as above.
        unsafe {
            self.context.OMSetRenderTargets(None, None);
            if let Some(end) = &end {
                self.context.End(end);
            }
        }
        for texture in
            pass.colors.iter().map(|c| c.texture).chain(pass.depth.iter().map(|d| d.texture))
        {
            if let Some(entry) = self.textures.get_mut(texture.0) {
                entry.drawn = true;
            }
        }
        Ok(())
    }

    fn compute(
        &mut self,
        name: &'static str,
        dispatches: &[Dispatch],
        span: [bool; 2],
    ) -> Result<()> {
        check_dispatches(name, dispatches, self)?;
        let [start, end] = self.stamps(name, span);
        for dispatch in dispatches {
            for texture in self.written(dispatch.bindings).to_vec() {
                if let Some(entry) = self.textures.get_mut(texture.0) {
                    entry.drawn = true;
                }
            }
        }
        let context = &self.context;
        // SAFETY: every handle is looked up. What a shader writes may not be bound for reading, so
        // the streams of the passes before go first, and so does what each shader has bound.
        unsafe {
            if let Some(start) = &start {
                context.End(start);
            }
            context.VSSetShaderResources(0, Some(&[const { None }; VIEWS]));
            context.PSSetShaderResources(0, Some(&[const { None }; VIEWS]));
            let (buffers, zeros) = ([const { None }; 2], [0; 2]);
            let numbers = Some(zeros.as_ptr());
            context.IASetVertexBuffers(0, 2, Some(buffers.as_ptr()), numbers, numbers);
            for dispatch in dispatches {
                let entry = self.pipelines.get(dispatch.pipeline.0);
                let entry = entry.ok_or_else(|| missing("pipeline"))?;
                let Stages::Compute(shader) = &entry.stages else {
                    return Err(Error::Invalid("only compute shaders can be dispatched".into()));
                };
                let slots = entry.groups.first().ok_or_else(|| missing("binding group"))?;
                context.CSSetShader(shader, None);
                self.bind(slots, dispatch.bindings, true)?;
                context.Dispatch(dispatch.groups[0], dispatch.groups[1], 1);
                let nothing = [const { None }; 8];
                context.CSSetUnorderedAccessViews(0, 8, Some(nothing.as_ptr()), None);
                context.CSSetShaderResources(0, Some(&[const { None }; VIEWS]));
            }
            if let Some(end) = &end {
                context.End(end);
            }
        }
        Ok(())
    }

    /// Copies the words of a report to where the processor can read them.
    fn report(&mut self, report: Buffer) -> Result<()> {
        let slot = self.slot();
        let entry = self.buffers.get(report.0).ok_or_else(|| missing("buffer"))?;
        let words =
            D3D11_BOX { left: 0, top: 0, front: 0, right: (REPORT * 4) as u32, bottom: 1, back: 1 };
        // SAFETY: both buffers are alive and hold at least a report.
        unsafe {
            let to = &self.frames[slot].report;
            self.context.CopySubresourceRegion(to, 0, 0, 0, 0, &entry.buffer, 0, Some(&words));
        }
        self.frames[slot].reports = true;
        Ok(())
    }

    /// A view to draw into one layer.
    unsafe fn layer_view(
        &self,
        texture: &ID3D11Texture2D,
        desc: &TextureDesc,
        layer: u32,
    ) -> Result<LayerView> {
        let array = desc.layers.is_some();
        if desc.format == Format::Depth32Float {
            let mut info = D3D11_DEPTH_STENCIL_VIEW_DESC {
                Format: DXGI_FORMAT_D32_FLOAT,
                ViewDimension: D3D11_DSV_DIMENSION_TEXTURE2D,
                ..Default::default()
            };
            if array {
                info.ViewDimension = D3D11_DSV_DIMENSION_TEXTURE2DARRAY;
                info.Anonymous.Texture2DArray =
                    D3D11_TEX2D_ARRAY_DSV { MipSlice: 0, FirstArraySlice: layer, ArraySize: 1 };
            }
            let mut view = None;
            // SAFETY: the caller made the texture with depth binding and this layer.
            unsafe { self.device.CreateDepthStencilView(texture, Some(&info), Some(&mut view))? };
            return Ok(LayerView::Depth(made(view)?));
        }
        let mut info = D3D11_RENDER_TARGET_VIEW_DESC {
            Format: format(desc.format),
            ViewDimension: D3D11_RTV_DIMENSION_TEXTURE2D,
            ..Default::default()
        };
        if array {
            info.ViewDimension = D3D11_RTV_DIMENSION_TEXTURE2DARRAY;
            info.Anonymous.Texture2DArray =
                D3D11_TEX2D_ARRAY_RTV { MipSlice: 0, FirstArraySlice: layer, ArraySize: 1 };
        }
        let mut view = None;
        // SAFETY: the caller made the texture with target binding and this layer.
        unsafe { self.device.CreateRenderTargetView(texture, Some(&info), Some(&mut view))? };
        Ok(LayerView::Color(made(view)?))
    }
}

impl Targets for Direct3d11 {
    fn bound(&self, bindings: Bindings) -> &[Texture] {
        self.bindings.get(bindings.0).map_or(&[], |entry| &entry.targets)
    }

    fn written(&self, bindings: Bindings) -> &[Texture] {
        self.bindings.get(bindings.0).map_or(&[], |entry| &entry.written)
    }

    fn drawn(&self, texture: Texture) -> bool {
        self.textures.get(texture.0).is_some_and(|entry| entry.drawn)
    }
}

impl Device for Direct3d11 {
    fn adapter(&self) -> &Adapter {
        &self.adapter
    }

    fn create_buffer(
        &mut self,
        kind: BufferKind,
        size: u64,
        data: &[u8],
        dynamic: bool,
    ) -> Result<Buffer> {
        // Constant buffers come in multiples of 16 bytes, raw buffers in multiples of 4.
        let size = size.next_multiple_of(16);
        let mut contents = data.to_vec();
        contents.resize(size as usize, 0);
        let written = D3D11_BIND_SHADER_RESOURCE | D3D11_BIND_UNORDERED_ACCESS;
        let bind = match kind {
            BufferKind::Vertex => D3D11_BIND_VERTEX_BUFFER,
            BufferKind::Index => D3D11_BIND_INDEX_BUFFER,
            BufferKind::Uniform => D3D11_BIND_CONSTANT_BUFFER,
            BufferKind::Storage => D3D11_BIND_SHADER_RESOURCE,
            BufferKind::Work => written | D3D11_BIND_VERTEX_BUFFER,
            BufferKind::Arguments => written,
        };
        let work = matches!(kind, BufferKind::Work | BufferKind::Arguments);
        let raw = work || kind == BufferKind::Storage;
        let mut uses = 0;
        if raw {
            uses |= D3D11_RESOURCE_MISC_BUFFER_ALLOW_RAW_VIEWS.0;
        }
        if kind == BufferKind::Arguments {
            uses |= D3D11_RESOURCE_MISC_DRAWINDIRECT_ARGS.0;
        }
        let desc = D3D11_BUFFER_DESC {
            ByteWidth: u32::try_from(size)
                .map_err(|_| Error::Invalid("buffer larger than 4 GB".into()))?,
            Usage: if dynamic { D3D11_USAGE_DYNAMIC } else { D3D11_USAGE_DEFAULT },
            BindFlags: bind.0 as u32,
            CPUAccessFlags: if dynamic { D3D11_CPU_ACCESS_WRITE.0 as u32 } else { 0 },
            MiscFlags: uses as u32,
            StructureByteStride: 0,
        };
        let initial =
            D3D11_SUBRESOURCE_DATA { pSysMem: contents.as_ptr().cast(), ..Default::default() };
        let mut buffer = None;
        let (mut view, mut written) = (None, None);
        // SAFETY: `contents` has the size named in the description.
        unsafe {
            self.device.CreateBuffer(&desc, Some(&initial), Some(&mut buffer))?;
        }
        let buffer = made(buffer)?;
        let words = desc.ByteWidth / 4;
        // SAFETY: the views cover the whole buffer.
        unsafe {
            if work {
                let desc = D3D11_UNORDERED_ACCESS_VIEW_DESC {
                    Format: DXGI_FORMAT_R32_TYPELESS,
                    ViewDimension: D3D11_UAV_DIMENSION_BUFFER,
                    Anonymous: D3D11_UNORDERED_ACCESS_VIEW_DESC_0 {
                        Buffer: D3D11_BUFFER_UAV {
                            FirstElement: 0,
                            NumElements: words,
                            Flags: D3D11_BUFFER_UAV_FLAG_RAW.0 as u32,
                        },
                    },
                };
                self.device.CreateUnorderedAccessView(&buffer, Some(&desc), Some(&mut written))?;
            }
            if raw {
                let desc = D3D11_SHADER_RESOURCE_VIEW_DESC {
                    Format: DXGI_FORMAT_R32_TYPELESS,
                    ViewDimension: D3D_SRV_DIMENSION_BUFFEREX,
                    Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 {
                        BufferEx: D3D11_BUFFEREX_SRV {
                            FirstElement: 0,
                            NumElements: words,
                            Flags: D3D11_BUFFEREX_SRV_FLAG_RAW.0 as u32,
                        },
                    },
                };
                self.device.CreateShaderResourceView(&buffer, Some(&desc), Some(&mut view))?;
            }
        }
        let entry = BufferEntry { buffer, size, view, work: written };
        Ok(Buffer(self.buffers.insert(entry)))
    }

    fn write_buffer(&mut self, buffer: Buffer, data: &[u8]) -> Result<()> {
        let entry = self.buffers.get(buffer.0).ok_or_else(|| missing("buffer"))?;
        if data.len() as u64 > entry.size {
            return Err(Error::Invalid("write does not fit the buffer".into()));
        }
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: mapping gives the whole buffer, which is at least as long as `data`.
        unsafe {
            self.context.Map(&entry.buffer, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))?;
            std::ptr::copy_nonoverlapping(data.as_ptr(), mapped.pData.cast(), data.len());
            self.context.Unmap(&entry.buffer, 0);
        }
        Ok(())
    }

    fn send_buffer(&mut self, buffer: Buffer, data: &[u8]) -> Result<()> {
        let entry = self.buffers.get(buffer.0).ok_or_else(|| missing("buffer"))?;
        if data.len() as u64 > entry.size {
            return Err(Error::Invalid("write does not fit the buffer".into()));
        }
        let right = data.len() as u32;
        let part = D3D11_BOX { left: 0, top: 0, front: 0, right, bottom: 1, back: 1 };
        // SAFETY: the box is as long as `data`, and lies within the buffer.
        unsafe {
            let from = data.as_ptr().cast();
            self.context.UpdateSubresource(&entry.buffer, 0, Some(&part), from, 0, 0);
        }
        Ok(())
    }

    fn create_texture(&mut self, desc: &TextureDesc) -> Result<Texture> {
        let target = desc.levels.is_empty();
        let is_depth = desc.format == Format::Depth32Float;
        let mut bind = D3D11_BIND_SHADER_RESOURCE;
        if target {
            bind |= if is_depth { D3D11_BIND_DEPTH_STENCIL } else { D3D11_BIND_RENDER_TARGET };
        }
        if desc.stored {
            bind |= D3D11_BIND_UNORDERED_ACCESS;
        }
        let [width, height] = desc.size;
        let layers = desc.layers.unwrap_or(1);
        let info = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: if target { desc.mips } else { desc.levels.len() as u32 },
            ArraySize: layers,
            Format: format(desc.format),
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: bind.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: if desc.shared { D3D11_RESOURCE_MISC_SHARED.0 as u32 } else { 0 },
        };
        let levels: Vec<_> = (0..)
            .zip(&desc.levels)
            .map(|(level, data)| D3D11_SUBRESOURCE_DATA {
                pSysMem: data.as_ptr().cast(),
                SysMemPitch: desc.format.rows((width >> level).max(1), 1).0,
                SysMemSlicePitch: 0,
            })
            .collect();
        let read_as = if is_depth { DXGI_FORMAT_R32_FLOAT } else { format(desc.format) };
        let mut read = D3D11_SHADER_RESOURCE_VIEW_DESC {
            Format: read_as,
            ViewDimension: D3D_SRV_DIMENSION_TEXTURE2D,
            Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D11_TEX2D_SRV { MostDetailedMip: 0, MipLevels: info.MipLevels },
            },
        };
        if desc.layers.is_some() {
            read.ViewDimension = D3D_SRV_DIMENSION_TEXTURE2DARRAY;
            read.Anonymous.Texture2DArray = D3D11_TEX2D_ARRAY_SRV {
                MostDetailedMip: 0,
                MipLevels: 1,
                FirstArraySlice: 0,
                ArraySize: layers,
            };
        }
        let mut texture = None;
        let mut view = None;
        let mut entry = TextureEntry {
            // SAFETY: there is one description per mip level, each pointing at that level's rows.
            texture: unsafe {
                let initial = (!target).then_some(levels.as_ptr());
                self.device.CreateTexture2D(&info, initial, Some(&mut texture))?;
                made(texture)?
            },
            view: None,
            layers: vec![],
            stores: vec![],
            size: desc.size,
            format: desc.format,
            drawn: false,
        };
        // SAFETY: the texture has the bind flags and layers these views need.
        unsafe {
            self.device.CreateShaderResourceView(&entry.texture, Some(&read), Some(&mut view))?;
            entry.view = view;
            for layer in 0..if target { layers } else { 0 } {
                entry.layers.push(self.layer_view(&entry.texture, desc, layer)?);
            }
            for mip in 0..if desc.stored { info.MipLevels } else { 0 } {
                let store = D3D11_UNORDERED_ACCESS_VIEW_DESC {
                    Format: format(desc.format),
                    ViewDimension: D3D11_UAV_DIMENSION_TEXTURE2D,
                    Anonymous: D3D11_UNORDERED_ACCESS_VIEW_DESC_0 {
                        Texture2D: D3D11_TEX2D_UAV { MipSlice: mip },
                    },
                };
                let mut view = None;
                let texture = &entry.texture;
                self.device.CreateUnorderedAccessView(texture, Some(&store), Some(&mut view))?;
                entry.stores.push(made(view)?);
            }
        }
        Ok(Texture(self.textures.insert(entry)))
    }

    fn open_shared_texture(&mut self, handle: u64) -> Result<(Texture, [u32; 2], Format)> {
        let mut texture: Option<ID3D11Texture2D> = None;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: the runtime checks the handle and fails for one it does not know.
        let texture = unsafe {
            let handle = HANDLE(std::ptr::with_exposed_provenance_mut(handle as usize));
            self.device.OpenSharedResource(handle, &mut texture)?;
            let texture = made(texture)?;
            texture.GetDesc(&mut desc);
            texture
        };
        let format = [Format::Rgba8, Format::Bgra8, Format::Rgba16Float]
            .into_iter()
            .find(|f| self::format(*f) == desc.Format)
            .ok_or_else(|| {
                Error::Unsupported(format!("a shared texture of format {}", desc.Format.0))
            })?;
        if desc.BindFlags & D3D11_BIND_RENDER_TARGET.0 as u32 == 0 {
            return Err(Error::Unsupported("a shared texture that is not a target".into()));
        }
        let size = [desc.Width, desc.Height];
        // The owner may not have made it readable by shaders, and nothing here reads it.
        let mut color = None;
        // SAFETY: the texture is alive and is a render target.
        unsafe { self.device.CreateRenderTargetView(&texture, None, Some(&mut color))? };
        let layers = vec![LayerView::Color(made(color)?)];
        let stores = vec![];
        let entry =
            TextureEntry { texture, view: None, layers, stores, size, format, drawn: false };
        Ok((Texture(self.textures.insert(entry)), size, format))
    }

    fn shared_handle(&self, texture: Texture) -> Result<u64> {
        let entry = self.textures.get(texture.0).ok_or_else(|| missing("texture"))?;
        // SAFETY: the texture is alive.
        let handle = unsafe { entry.texture.cast::<IDXGIResource>()?.GetSharedHandle()? };
        if handle.is_invalid() {
            return Err(Error::Invalid("the target was not created as shared".into()));
        }
        Ok(handle.0.expose_provenance() as u64)
    }

    fn create_pipeline(&mut self, desc: &PipelineDesc) -> Result<Pipeline> {
        let vertex_code = self.code(desc.shader, ShaderStage::Vertex, desc.vertex)?;
        let fragment_code = desc.fragment.map(|e| self.code(desc.shader, ShaderStage::Fragment, e));
        let fragment_code = fragment_code.transpose()?;
        let mut elements = vec![];
        for (slot, stream) in (0..).zip(desc.streams) {
            elements.extend(stream.attributes.iter().map(|&(location, format, offset)| {
                D3D11_INPUT_ELEMENT_DESC {
                    // naga names the input at location n LOCn.
                    SemanticName: s!("LOC"),
                    SemanticIndex: location,
                    Format: vertex_format(format),
                    InputSlot: slot,
                    AlignedByteOffset: offset,
                    InputSlotClass: if stream.per_instance {
                        D3D11_INPUT_PER_INSTANCE_DATA
                    } else {
                        D3D11_INPUT_PER_VERTEX_DATA
                    },
                    InstanceDataStepRate: u32::from(stream.per_instance),
                }
            }));
        }
        let [source, target, source_alpha, target_alpha] = match desc.blend {
            Blend::Replace => {
                [D3D11_BLEND_ONE, D3D11_BLEND_ZERO, D3D11_BLEND_ONE, D3D11_BLEND_ZERO]
            }
            Blend::Over => {
                let rest = D3D11_BLEND_INV_SRC_ALPHA;
                [D3D11_BLEND_SRC_ALPHA, rest, D3D11_BLEND_ONE, rest]
            }
            Blend::Add => {
                [D3D11_BLEND_SRC_ALPHA, D3D11_BLEND_ONE, D3D11_BLEND_ZERO, D3D11_BLEND_ONE]
            }
            Blend::Multiply => {
                [D3D11_BLEND_ZERO, D3D11_BLEND_SRC_COLOR, D3D11_BLEND_ZERO, D3D11_BLEND_ONE]
            }
        };
        let replace = D3D11_RENDER_TARGET_BLEND_DESC {
            BlendEnable: false.into(),
            SrcBlend: D3D11_BLEND_ONE,
            DestBlend: D3D11_BLEND_ZERO,
            BlendOp: D3D11_BLEND_OP_ADD,
            SrcBlendAlpha: D3D11_BLEND_ONE,
            DestBlendAlpha: D3D11_BLEND_ZERO,
            BlendOpAlpha: D3D11_BLEND_OP_ADD,
            RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
        };
        let mut blend = D3D11_BLEND_DESC {
            IndependentBlendEnable: true.into(),
            RenderTarget: [replace; 8],
            ..Default::default()
        };
        blend.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
            BlendEnable: (desc.blend != Blend::Replace).into(),
            SrcBlend: source,
            DestBlend: target,
            SrcBlendAlpha: source_alpha,
            DestBlendAlpha: target_alpha,
            ..replace
        };
        let raster = D3D11_RASTERIZER_DESC {
            FillMode: D3D11_FILL_SOLID,
            CullMode: if desc.two_sided { D3D11_CULL_NONE } else { D3D11_CULL_BACK },
            FrontCounterClockwise: true.into(),
            DepthClipEnable: true.into(),
            ..Default::default()
        };
        let depth = D3D11_DEPTH_STENCIL_DESC {
            DepthEnable: (desc.depth != Depth::Off).into(),
            DepthWriteMask: match desc.depth {
                Depth::Write => D3D11_DEPTH_WRITE_MASK_ALL,
                _ => D3D11_DEPTH_WRITE_MASK_ZERO,
            },
            DepthFunc: match desc.depth {
                Depth::Behind | Depth::Again => D3D11_COMPARISON_GREATER_EQUAL,
                _ => D3D11_COMPARISON_GREATER,
            },
            ..Default::default()
        };
        let (mut vertex, mut fragment, mut input) = (None, None, None);
        let (mut raster_state, mut depth_state, mut blend_state) = (None, None, None);
        // SAFETY: descriptions and byte code outlive the calls.
        unsafe {
            let device = &self.device;
            device.CreateVertexShader(&vertex_code, None, Some(&mut vertex))?;
            if let Some(code) = &fragment_code {
                device.CreatePixelShader(code, None, Some(&mut fragment))?;
            }
            if !elements.is_empty() {
                device.CreateInputLayout(&elements, &vertex_code, Some(&mut input))?;
            }
            device.CreateRasterizerState(&raster, Some(&mut raster_state))?;
            device.CreateDepthStencilState(&depth, Some(&mut depth_state))?;
            device.CreateBlendState(&blend, Some(&mut blend_state))?;
        }
        let stages = DrawStages {
            vertex: made(vertex)?,
            fragment,
            input,
            strides: desc.streams.iter().map(|s| s.stride).collect(),
            raster: made(raster_state)?,
            depth: made(depth_state)?,
            blend: made(blend_state)?,
        };
        Ok(Pipeline(self.pipelines.insert(PipelineEntry {
            stages: Stages::Draw(Box::new(stages)),
            groups: desc.shader.layout.clone(),
        })))
    }

    fn create_compute(&mut self, shader: &Shader, entry: &'static str) -> Result<Pipeline> {
        let code = self.code(shader, ShaderStage::Compute, entry)?;
        let mut made_shader = None;
        // SAFETY: the byte code outlives the call.
        unsafe { self.device.CreateComputeShader(&code, None, Some(&mut made_shader))? };
        Ok(Pipeline(self.pipelines.insert(PipelineEntry {
            stages: Stages::Compute(made(made_shader)?),
            groups: shader.layout.clone(),
        })))
    }

    fn create_bindings(
        &mut self,
        pipeline: Pipeline,
        group: usize,
        resources: &[Resource],
    ) -> Result<Bindings> {
        let entry = self.pipelines.get(pipeline.0).ok_or_else(|| missing("pipeline"))?;
        let slots = entry.groups.get(group).ok_or_else(|| missing("binding group"))?;
        if slots.len() != resources.len() {
            return Err(Error::Invalid(format!(
                "group {group} has {} bindings, not {}",
                slots.len(),
                resources.len()
            )));
        }
        let mut entry = BindingsEntry { resources: vec![], targets: vec![], written: vec![] };
        for (slot, resource) in slots.iter().zip(resources) {
            entry.resources.push(match (resource, slot.kind) {
                (Resource::Buffer(b), SlotKind::Uniform) => {
                    let buffer = self.buffers.get(b.0).ok_or_else(|| missing("buffer"))?;
                    Bound::Uniform(buffer.buffer.clone())
                }
                (Resource::Buffer(b), SlotKind::Storage) => {
                    let buffer = self.buffers.get(b.0).ok_or_else(|| missing("buffer"))?;
                    Bound::View(buffer.view.clone().ok_or_else(|| missing("storage view"))?)
                }
                (Resource::Buffer(b), SlotKind::Work) => {
                    let buffer = self.buffers.get(b.0).ok_or_else(|| missing("buffer"))?;
                    Bound::Work(buffer.work.clone().ok_or_else(|| missing("view to write to"))?)
                }
                (Resource::Texture(t), SlotKind::Texture) => {
                    let texture = self.textures.get(t.0).ok_or_else(|| missing("texture"))?;
                    if !texture.layers.is_empty() {
                        entry.targets.push(*t);
                    }
                    Bound::View(texture.view.clone().ok_or_else(|| missing("texture view"))?)
                }
                (Resource::Level(t, mip), SlotKind::Image) => {
                    let texture = self.textures.get(t.0).ok_or_else(|| missing("texture"))?;
                    if !entry.written.contains(t) {
                        entry.written.push(*t);
                    }
                    let store = texture.stores.get(*mip as usize).cloned();
                    Bound::Work(store.ok_or_else(|| missing("mip level to write to"))?)
                }
                (Resource::Sampler(sampler), SlotKind::Sampler) => {
                    Bound::Sampler(self.samplers[*sampler as usize].clone())
                }
                _ => return Err(Error::Invalid(format!("{resource:?} bound as {:?}", slot.kind))),
            });
        }
        Ok(Bindings(self.bindings.insert(entry)))
    }

    fn destroy_buffer(&mut self, buffer: Buffer) {
        self.buffers.remove(buffer.0);
    }

    fn destroy_texture(&mut self, texture: Texture) {
        self.textures.remove(texture.0);
    }

    fn destroy_bindings(&mut self, bindings: Bindings) {
        self.bindings.remove(bindings.0);
    }

    fn destroy_pipeline(&mut self, pipeline: Pipeline) {
        self.pipelines.remove(pipeline.0);
    }

    fn begin(&mut self) -> Result<()> {
        self.finish(self.slot())
    }

    fn is_behind(&self) -> Result<bool> {
        let frame = &self.frames[self.slot()];
        Ok(frame.submitted && self.answered::<BOOL>(&frame.done)?.is_none())
    }

    fn submit(&mut self, work: &[Work], report: Option<Buffer>) -> Result<()> {
        let slot = self.slot();
        self.frames[slot].passes.clear();
        self.frames[slot].reports = false;
        // SAFETY: the query is alive.
        unsafe { self.context.Begin(&self.frames[slot].clock) };
        let mut result = work.iter().zip(spans(work)).try_for_each(|(work, span)| match work {
            Work::Draw(pass) => self.pass(pass, span),
            Work::Compute { name, dispatches } => self.compute(name, dispatches, span),
        });
        if let (Ok(()), Some(report)) = (&result, report) {
            result = self.report(report);
        }
        // SAFETY: the queries are alive.
        unsafe {
            self.context.End(&self.frames[slot].clock);
            self.context.End(&self.frames[slot].done);
            self.context.Flush();
        }
        self.frames[slot].submitted = true;
        self.count += 1;
        result
    }

    fn wait(&mut self) -> Result<()> {
        // The older one first, so that the times of the newer one stay.
        for offset in 0..FRAMES {
            self.finish((self.slot() + offset) % FRAMES)?;
        }
        Ok(())
    }

    fn create_screen(&mut self, desc: &ScreenDesc) -> Result<Screen> {
        self.make_screen(desc)
    }

    fn show(&mut self, screen: Screen, texture: Texture, waits: bool) -> Result<Shown> {
        self.show_texture(screen, texture, waits)
    }

    fn set_synced(&mut self, screen: Screen, synced: bool) -> Result<()> {
        let entry = self.screens.get_mut(screen.0).ok_or_else(|| missing("screen"))?;
        entry.set_synced(synced);
        Ok(())
    }

    fn destroy_screen(&mut self, screen: Screen) {
        self.screens.remove(screen.0);
    }

    fn timings(&self) -> &[(&'static str, f32)] {
        &self.timings
    }

    fn reported(&self) -> Option<[u32; REPORT]> {
        self.reported
    }

    fn read_texture(&mut self, texture: Texture) -> Result<Vec<u8>> {
        let entry = self.textures.get(texture.0).ok_or_else(|| missing("texture"))?;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        let mut copy = None;
        let (row, rows) = entry.format.rows(entry.size[0], entry.size[1]);
        let mut bytes = vec![0; (row * rows) as usize];
        // SAFETY: the copy has the texture's own description, and mapping it gives `rows` rows,
        // `RowPitch` apart, of at least `row` bytes.
        unsafe {
            entry.texture.GetDesc(&mut desc);
            desc.Usage = D3D11_USAGE_STAGING;
            desc.BindFlags = 0;
            desc.MiscFlags = 0;
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            self.device.CreateTexture2D(&desc, None, Some(&mut copy))?;
            let copy = made(copy)?;
            self.context.CopyResource(&copy, &entry.texture);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            for (i, line) in bytes.chunks_exact_mut(row as usize).enumerate() {
                let source = mapped.pData.cast::<u8>().add(i * mapped.RowPitch as usize);
                std::ptr::copy_nonoverlapping(source, line.as_mut_ptr(), line.len());
            }
            self.context.Unmap(&copy, 0);
        }
        Ok(bytes)
    }

    fn messages(&mut self) -> Vec<String> {
        let Some(queue) = &self.messages else { return vec![] };
        let mut text = vec![];
        // SAFETY: each message is read into a buffer of the length the queue asked for. The
        // buffer is aligned for the header it starts with.
        unsafe {
            for index in 0..queue.GetNumStoredMessages() {
                let mut length = 0;
                if queue.GetMessage(index, None, &mut length).is_err() {
                    continue;
                }
                let mut buffer = vec![0u64; length.div_ceil(8)];
                let message = buffer.as_mut_ptr().cast::<D3D11_MESSAGE>();
                if queue.GetMessage(index, Some(message), &mut length).is_err() {
                    continue;
                }
                let message = &*message;
                if message.Severity.0 <= D3D11_MESSAGE_SEVERITY_WARNING.0 {
                    let length = message.DescriptionByteLength.saturating_sub(1);
                    let bytes = std::slice::from_raw_parts(message.pDescription.cast(), length);
                    text.push(String::from_utf8_lossy(bytes).into_owned());
                }
            }
            queue.ClearStoredMessages();
        }
        text
    }
}
