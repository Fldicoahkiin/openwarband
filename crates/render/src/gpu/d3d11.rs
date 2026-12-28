//! Direct3D 11 at feature level 11_0.
//!
//! The driver keeps destroyed resources alive for as long as the GPU needs them, and renames a
//! dynamic buffer when its contents are discarded, so neither appears here.

use super::{
    Adapter, AdapterChoice, Api, Bindings, Buffer, BufferKind, Capabilities, Device, DeviceOptions,
    DrawCall, Format, Pass, Pipeline, PipelineDesc, Resource, Sampler, Slots, Texture, TextureDesc,
    VertexFormat,
};
use crate::{
    Error, Result,
    shader::{Shader, Slot, SlotKind},
};
use naga::ShaderStage;
use std::collections::HashMap;
use windows::{
    Win32::{
        Foundation::{HANDLE, HMODULE},
        Graphics::{
            Direct3D::{
                D3D_DRIVER_TYPE_UNKNOWN, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL,
                D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1, D3D_SRV_DIMENSION_BUFFEREX,
                D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
                Fxc::{D3DCOMPILE_ENABLE_STRICTNESS, D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCompile},
                ID3DBlob,
            },
            Direct3D11::*,
            Dxgi::{Common::*, *},
        },
    },
    core::{BOOL, Interface, PCSTR, s},
};

const FRAMES: usize = 2;
/// Registers t0 up to this one are cleared between passes.
const VIEWS: usize = 16;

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
}

struct TextureEntry {
    texture: ID3D11Texture2D,
    view: Option<ID3D11ShaderResourceView>,
    color: Option<ID3D11RenderTargetView>,
    depth: Option<ID3D11DepthStencilView>,
    size: [u32; 2],
    format: Format,
}

struct PipelineEntry {
    vertex: ID3D11VertexShader,
    fragment: ID3D11PixelShader,
    input: Option<ID3D11InputLayout>,
    strides: Vec<u32>,
    raster: ID3D11RasterizerState,
    depth: ID3D11DepthStencilState,
    blend: ID3D11BlendState,
    groups: Vec<Vec<Slot>>,
}

enum Bound {
    Uniform(ID3D11Buffer),
    View(ID3D11ShaderResourceView),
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
    bindings: Slots<Vec<(u32, Bound)>>,
    /// Compiled shaders by name and stage. FXC is slow, and pipelines share shaders.
    code: HashMap<(String, ShaderStage), Vec<u8>>,
    surface_sampler: ID3D11SamplerState,
    /// Signalled when a submission has finished.
    frames: [(ID3D11Query, bool); FRAMES],
    count: u64,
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
        Format::Rgba8 => DXGI_FORMAT_R8G8B8A8_UNORM,
        Format::Rgba8Srgb => DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
        Format::Bgra8 => DXGI_FORMAT_B8G8R8A8_UNORM,
        Format::Rgba16Float => DXGI_FORMAT_R16G16B16A16_FLOAT,
        Format::Depth32Float => DXGI_FORMAT_D32_FLOAT,
        Format::Bc1 => DXGI_FORMAT_BC1_UNORM,
        Format::Bc1Srgb => DXGI_FORMAT_BC1_UNORM_SRGB,
        Format::Bc2 => DXGI_FORMAT_BC2_UNORM,
        Format::Bc2Srgb => DXGI_FORMAT_BC2_UNORM_SRGB,
        Format::Bc3 => DXGI_FORMAT_BC3_UNORM,
        Format::Bc3Srgb => DXGI_FORMAT_BC3_UNORM_SRGB,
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

fn compile(shader: &Shader, stage: ShaderStage, entry: &str, profile: PCSTR) -> Result<Vec<u8>> {
    let (text, entry) = shader.hlsl(stage, entry)?;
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
            D3DCOMPILE_ENABLE_STRICTNESS | D3DCOMPILE_OPTIMIZATION_LEVEL3,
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
        let flags = D3D11_CREATE_DEVICE_SINGLETHREADED | D3D11_CREATE_DEVICE_BGRA_SUPPORT;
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

            let mut sampler = None;
            device.CreateSamplerState(
                &D3D11_SAMPLER_DESC {
                    Filter: if options.anisotropy > 1 {
                        D3D11_FILTER_ANISOTROPIC
                    } else {
                        D3D11_FILTER_MIN_MAG_MIP_LINEAR
                    },
                    AddressU: D3D11_TEXTURE_ADDRESS_WRAP,
                    AddressV: D3D11_TEXTURE_ADDRESS_WRAP,
                    AddressW: D3D11_TEXTURE_ADDRESS_WRAP,
                    MaxAnisotropy: u32::from(options.anisotropy.clamp(1, 16)),
                    MaxLOD: f32::MAX,
                    ..Default::default()
                },
                Some(&mut sampler),
            )?;
            let query = || {
                let mut query = None;
                let desc = D3D11_QUERY_DESC { Query: D3D11_QUERY_EVENT, MiscFlags: 0 };
                device.CreateQuery(&desc, Some(&mut query))?;
                made(query)
            };
            let frames = [(query()?, false), (query()?, false)];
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
                surface_sampler: made(sampler)?,
                frames,
                count: 0,
            })
        }
    }

    fn code(&mut self, shader: &Shader, stage: ShaderStage) -> Result<Vec<u8>> {
        let key = (shader.name.clone(), stage);
        if let Some(code) = self.code.get(&key) {
            return Ok(code.clone());
        }
        let code = match stage {
            ShaderStage::Vertex => compile(shader, stage, "vertex", s!("vs_5_0"))?,
            _ => compile(shader, stage, "fragment", s!("ps_5_0"))?,
        };
        self.code.insert(key, code.clone());
        Ok(code)
    }

    /// Views for the ways a texture is used, and a handle to it.
    fn add_texture(
        &mut self,
        texture: ID3D11Texture2D,
        size: [u32; 2],
        format: Format,
        target: bool,
    ) -> Result<Texture> {
        let (mut view, mut color, mut depth) = (None, None, None);
        // SAFETY: the texture was created with the bind flags these views need.
        unsafe {
            if format == Format::Depth32Float {
                self.device.CreateDepthStencilView(&texture, None, Some(&mut depth))?;
            } else {
                self.device.CreateShaderResourceView(&texture, None, Some(&mut view))?;
                if target {
                    self.device.CreateRenderTargetView(&texture, None, Some(&mut color))?;
                }
            }
        }
        let entry = TextureEntry { texture, view, color, depth, size, format };
        Ok(Texture(self.textures.insert(entry)))
    }

    fn wait_for(&self, query: &ID3D11Query) -> Result<()> {
        let mut done = BOOL(0);
        while !done.as_bool() {
            // SAFETY: an event query returns one BOOL.
            unsafe {
                self.context.GetData(
                    query,
                    Some((&raw mut done).cast()),
                    size_of::<BOOL>() as u32,
                    0,
                )?;
            }
            if !done.as_bool() {
                std::thread::yield_now();
            }
        }
        Ok(())
    }

    fn bind(&self, bindings: Bindings) -> Result<()> {
        let entry = self.bindings.get(bindings.0).ok_or_else(|| missing("bindings"))?;
        let context = &self.context;
        for (register, bound) in entry {
            // SAFETY: the objects are alive. The context keeps its own references.
            unsafe {
                match bound {
                    Bound::Uniform(buffer) => {
                        let buffer = [Some(buffer.clone())];
                        context.VSSetConstantBuffers(*register, Some(&buffer));
                        context.PSSetConstantBuffers(*register, Some(&buffer));
                    }
                    Bound::View(view) => {
                        let view = [Some(view.clone())];
                        context.VSSetShaderResources(*register, Some(&view));
                        context.PSSetShaderResources(*register, Some(&view));
                    }
                    Bound::Sampler(sampler) => {
                        let sampler = [Some(sampler.clone())];
                        context.VSSetSamplers(*register, Some(&sampler));
                        context.PSSetSamplers(*register, Some(&sampler));
                    }
                }
            }
        }
        Ok(())
    }

    fn draw(&self, last: Option<&DrawCall>, draw: &DrawCall) -> Result<()> {
        let context = &self.context;
        let pipeline = self.pipelines.get(draw.pipeline.0).ok_or_else(|| missing("pipeline"))?;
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
                context.PSSetShader(&pipeline.fragment, None);
                context.RSSetState(&pipeline.raster);
                context.OMSetDepthStencilState(&pipeline.depth, 0);
                context.OMSetBlendState(&pipeline.blend, None, u32::MAX);
            }
            for (group, bindings) in draw.bindings.iter().enumerate() {
                let Some(bindings) = bindings else { continue };
                if !last.is_some_and(|l| l.bindings[group] == Some(*bindings)) {
                    self.bind(*bindings)?;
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
            context.DrawIndexedInstanced(draw.count, draw.instances, 0, 0, draw.first_instance);
        }
        Ok(())
    }

    fn pass(&self, pass: &Pass) -> Result<()> {
        let texture = |t: Texture| self.textures.get(t.0).ok_or_else(|| missing("target"));
        let target = texture(pass.color.0)?;
        let color = target.color.clone().ok_or_else(|| missing("colour target"))?;
        let depth =
            pass.depth.map(|d| texture(d)?.depth.clone().ok_or_else(|| missing("depth target")));
        let depth = depth.transpose()?;
        let [width, height] = target.size;
        // SAFETY: views are alive. A texture may not be bound for reading and writing at once, so
        // the views of the pass before go first.
        unsafe {
            let context = &self.context;
            context.VSSetShaderResources(0, Some(&[const { None }; VIEWS]));
            context.PSSetShaderResources(0, Some(&[const { None }; VIEWS]));
            context.OMSetRenderTargets(Some(&[Some(color.clone())]), depth.as_ref());
            context.ClearRenderTargetView(&color, &pass.color.1);
            if let Some(depth) = &depth {
                context.ClearDepthStencilView(depth, D3D11_CLEAR_DEPTH.0, 0.0, 0);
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
        unsafe { self.context.OMSetRenderTargets(None, None) };
        Ok(())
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
        let bind = match kind {
            BufferKind::Vertex => D3D11_BIND_VERTEX_BUFFER,
            BufferKind::Index => D3D11_BIND_INDEX_BUFFER,
            BufferKind::Uniform => D3D11_BIND_CONSTANT_BUFFER,
            BufferKind::Storage => D3D11_BIND_SHADER_RESOURCE,
        };
        let raw = kind == BufferKind::Storage;
        let desc = D3D11_BUFFER_DESC {
            ByteWidth: u32::try_from(size)
                .map_err(|_| Error::Invalid("buffer larger than 4 GB".into()))?,
            Usage: if dynamic { D3D11_USAGE_DYNAMIC } else { D3D11_USAGE_DEFAULT },
            BindFlags: bind.0 as u32,
            CPUAccessFlags: if dynamic { D3D11_CPU_ACCESS_WRITE.0 as u32 } else { 0 },
            MiscFlags: if raw { D3D11_RESOURCE_MISC_BUFFER_ALLOW_RAW_VIEWS.0 as u32 } else { 0 },
            StructureByteStride: 0,
        };
        let initial =
            D3D11_SUBRESOURCE_DATA { pSysMem: contents.as_ptr().cast(), ..Default::default() };
        let mut buffer = None;
        let mut view = None;
        // SAFETY: `contents` has the size named in the description.
        unsafe {
            self.device.CreateBuffer(&desc, Some(&initial), Some(&mut buffer))?;
        }
        let buffer = made(buffer)?;
        // SAFETY: the view covers the whole buffer.
        unsafe {
            if raw {
                let desc = D3D11_SHADER_RESOURCE_VIEW_DESC {
                    Format: DXGI_FORMAT_R32_TYPELESS,
                    ViewDimension: D3D_SRV_DIMENSION_BUFFEREX,
                    Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 {
                        BufferEx: D3D11_BUFFEREX_SRV {
                            FirstElement: 0,
                            NumElements: desc.ByteWidth / 4,
                            Flags: D3D11_BUFFEREX_SRV_FLAG_RAW.0 as u32,
                        },
                    },
                };
                self.device.CreateShaderResourceView(&buffer, Some(&desc), Some(&mut view))?;
            }
        }
        let entry = BufferEntry { buffer, size, view };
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

    fn create_texture(&mut self, desc: &TextureDesc) -> Result<Texture> {
        let target = desc.levels.is_empty();
        let bind = match (target, desc.format) {
            (false, _) => D3D11_BIND_SHADER_RESOURCE,
            (true, Format::Depth32Float) => D3D11_BIND_DEPTH_STENCIL,
            (true, _) => D3D11_BIND_SHADER_RESOURCE | D3D11_BIND_RENDER_TARGET,
        };
        let [width, height] = desc.size;
        let info = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: desc.levels.len().max(1) as u32,
            ArraySize: 1,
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
        let mut texture = None;
        // SAFETY: there is one description per mip level, each pointing at that level's rows.
        unsafe {
            let initial = (!target).then_some(levels.as_ptr());
            self.device.CreateTexture2D(&info, initial, Some(&mut texture))?;
        }
        self.add_texture(made(texture)?, desc.size, desc.format, target)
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
        let entry = TextureEntry { texture, view: None, color, depth: None, size, format };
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
        let vertex_code = self.code(desc.shader, ShaderStage::Vertex)?;
        let fragment_code = self.code(desc.shader, ShaderStage::Fragment)?;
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
        let mut blend = D3D11_BLEND_DESC::default();
        blend.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
            BlendEnable: desc.blend.into(),
            SrcBlend: D3D11_BLEND_SRC_ALPHA,
            DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
            BlendOp: D3D11_BLEND_OP_ADD,
            SrcBlendAlpha: D3D11_BLEND_ONE,
            DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
            BlendOpAlpha: D3D11_BLEND_OP_ADD,
            RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
        };
        let raster = D3D11_RASTERIZER_DESC {
            FillMode: D3D11_FILL_SOLID,
            CullMode: if desc.two_sided { D3D11_CULL_NONE } else { D3D11_CULL_BACK },
            FrontCounterClockwise: true.into(),
            DepthClipEnable: true.into(),
            ..Default::default()
        };
        let writes = desc.depth && !desc.blend;
        let depth = D3D11_DEPTH_STENCIL_DESC {
            DepthEnable: desc.depth.into(),
            DepthWriteMask: if writes {
                D3D11_DEPTH_WRITE_MASK_ALL
            } else {
                D3D11_DEPTH_WRITE_MASK_ZERO
            },
            DepthFunc: D3D11_COMPARISON_GREATER,
            ..Default::default()
        };
        let (mut vertex, mut fragment, mut input) = (None, None, None);
        let (mut raster_state, mut depth_state, mut blend_state) = (None, None, None);
        // SAFETY: descriptions and byte code outlive the calls.
        unsafe {
            let device = &self.device;
            device.CreateVertexShader(&vertex_code, None, Some(&mut vertex))?;
            device.CreatePixelShader(&fragment_code, None, Some(&mut fragment))?;
            if !elements.is_empty() {
                device.CreateInputLayout(&elements, &vertex_code, Some(&mut input))?;
            }
            device.CreateRasterizerState(&raster, Some(&mut raster_state))?;
            device.CreateDepthStencilState(&depth, Some(&mut depth_state))?;
            device.CreateBlendState(&blend, Some(&mut blend_state))?;
        }
        Ok(Pipeline(self.pipelines.insert(PipelineEntry {
            vertex: made(vertex)?,
            fragment: made(fragment)?,
            input,
            strides: desc.streams.iter().map(|s| s.stride).collect(),
            raster: made(raster_state)?,
            depth: made(depth_state)?,
            blend: made(blend_state)?,
            groups: desc.shader.layout.clone(),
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
        let mut bound = vec![];
        for (slot, resource) in slots.iter().zip(resources) {
            let item = match (resource, slot.kind) {
                (Resource::Buffer(b), SlotKind::Uniform) => {
                    let entry = self.buffers.get(b.0).ok_or_else(|| missing("buffer"))?;
                    Bound::Uniform(entry.buffer.clone())
                }
                (Resource::Buffer(b), SlotKind::Storage) => {
                    let entry = self.buffers.get(b.0).ok_or_else(|| missing("buffer"))?;
                    Bound::View(entry.view.clone().ok_or_else(|| missing("storage view"))?)
                }
                (Resource::Texture(t), SlotKind::Texture) => {
                    let entry = self.textures.get(t.0).ok_or_else(|| missing("texture"))?;
                    Bound::View(entry.view.clone().ok_or_else(|| missing("texture view"))?)
                }
                (Resource::Sampler(Sampler::Surface), SlotKind::Sampler) => {
                    Bound::Sampler(self.surface_sampler.clone())
                }
                _ => return Err(Error::Invalid(format!("{resource:?} bound as {:?}", slot.kind))),
            };
            bound.push((slot.register, item));
        }
        Ok(Bindings(self.bindings.insert(bound)))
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

    fn begin(&mut self) -> Result<()> {
        let slot = (self.count % FRAMES as u64) as usize;
        if self.frames[slot].1 {
            self.wait_for(&self.frames[slot].0)?;
            self.frames[slot].1 = false;
        }
        Ok(())
    }

    fn submit(&mut self, passes: &[Pass]) -> Result<()> {
        passes.iter().try_for_each(|pass| self.pass(pass))?;
        let slot = (self.count % FRAMES as u64) as usize;
        // SAFETY: the query is alive.
        unsafe {
            self.context.End(&self.frames[slot].0);
            self.context.Flush();
        }
        self.frames[slot].1 = true;
        self.count += 1;
        Ok(())
    }

    fn wait(&mut self) -> Result<()> {
        for slot in 0..FRAMES {
            if self.frames[slot].1 {
                self.wait_for(&self.frames[slot].0)?;
                self.frames[slot].1 = false;
            }
        }
        Ok(())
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
