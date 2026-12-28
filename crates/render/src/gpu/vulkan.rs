//! Vulkan 1.3 with dynamic rendering and synchronization2.

use super::{
    Adapter, AdapterChoice, Api, Bindings, Buffer, BufferKind, Capabilities, Device, DeviceOptions,
    DrawCall, Format, Pass, Pipeline, PipelineDesc, Resource, Sampler, Slots, Texture, TextureDesc,
    VertexFormat,
};
use crate::{
    Error, Result,
    shader::{Slot, SlotKind},
};
use ash::{ext, khr, vk};
use gpu_allocator::{
    MemoryLocation,
    vulkan::{Allocation, AllocationCreateDesc, AllocationScheme, Allocator, AllocatorCreateDesc},
};
use naga::ShaderStage;
use std::{
    collections::HashMap,
    ffi::{CStr, c_void},
    mem::ManuallyDrop,
    sync::Mutex,
    time::Duration,
};

/// Frames submitted and not yet known to be finished.
const FRAMES: usize = 2;
const VALIDATION: &CStr = c"VK_LAYER_KHRONOS_validation";

impl From<vk::Result> for Error {
    fn from(error: vk::Result) -> Self {
        match error {
            vk::Result::ERROR_DEVICE_LOST => Self::Lost,
            _ => Self::Device(format!("Vulkan: {error}")),
        }
    }
}

/// Names the call that failed.
fn failed(call: &'static str) -> impl Fn(vk::Result) -> Error {
    move |error| match Error::from(error) {
        Error::Device(message) => Error::Device(format!("{call}: {message}")),
        other => other,
    }
}

/// Repeats a call of the Vulkan loader for as long as its answer is `INCOMPLETE`.
///
/// The Windows loader looks for drivers inside these calls. When another part of the process
/// creates a graphics device meanwhile, the search can come out as `INCOMPLETE`, also from calls
/// that return no list or only its length. The next search succeeds.
fn settled<T>(call: &'static str, attempt: impl Fn() -> Result<T, vk::Result>) -> Result<T> {
    const ATTEMPTS: u32 = 200;
    for _ in 1..ATTEMPTS {
        match attempt() {
            Err(vk::Result::INCOMPLETE) => std::thread::sleep(Duration::from_millis(1)),
            answer => return answer.map_err(failed(call)),
        }
    }
    attempt().map_err(failed(call))
}

impl From<gpu_allocator::AllocationError> for Error {
    fn from(error: gpu_allocator::AllocationError) -> Self {
        Self::Device(format!("Vulkan memory: {error}"))
    }
}

struct RawBuffer {
    buffer: vk::Buffer,
    memory: Allocation,
}

struct BufferEntry {
    kind: BufferKind,
    size: u64,
    /// One buffer, or one per frame in flight for dynamic contents.
    copies: Vec<RawBuffer>,
    /// The copy holding the latest contents of a dynamic vertex or index buffer.
    latest: usize,
    written: Option<u64>,
}

/// Last use of a target, to synchronise the next one against.
#[derive(Clone, Copy, PartialEq)]
struct Access {
    layout: vk::ImageLayout,
    stage: vk::PipelineStageFlags2,
    access: vk::AccessFlags2,
}

const UNUSED: Access = Access {
    layout: vk::ImageLayout::UNDEFINED,
    stage: vk::PipelineStageFlags2::NONE,
    access: vk::AccessFlags2::NONE,
};
const COPY_TO: Access = Access {
    layout: vk::ImageLayout::TRANSFER_DST_OPTIMAL,
    stage: vk::PipelineStageFlags2::COPY,
    access: vk::AccessFlags2::TRANSFER_WRITE,
};
const COPY_FROM: Access = Access {
    layout: vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
    stage: vk::PipelineStageFlags2::COPY,
    access: vk::AccessFlags2::TRANSFER_READ,
};
const SAMPLED: Access = Access {
    layout: vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
    stage: vk::PipelineStageFlags2::from_raw(
        vk::PipelineStageFlags2::VERTEX_SHADER.as_raw()
            | vk::PipelineStageFlags2::FRAGMENT_SHADER.as_raw(),
    ),
    access: vk::AccessFlags2::SHADER_SAMPLED_READ,
};
const COLOR: Access = Access {
    layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
    stage: vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT,
    access: vk::AccessFlags2::from_raw(
        vk::AccessFlags2::COLOR_ATTACHMENT_READ.as_raw()
            | vk::AccessFlags2::COLOR_ATTACHMENT_WRITE.as_raw(),
    ),
};
const DEPTH: Access = Access {
    layout: vk::ImageLayout::DEPTH_ATTACHMENT_OPTIMAL,
    stage: vk::PipelineStageFlags2::from_raw(
        vk::PipelineStageFlags2::EARLY_FRAGMENT_TESTS.as_raw()
            | vk::PipelineStageFlags2::LATE_FRAGMENT_TESTS.as_raw(),
    ),
    access: vk::AccessFlags2::from_raw(
        vk::AccessFlags2::DEPTH_STENCIL_ATTACHMENT_READ.as_raw()
            | vk::AccessFlags2::DEPTH_STENCIL_ATTACHMENT_WRITE.as_raw(),
    ),
};

struct TextureEntry {
    image: vk::Image,
    view: vk::ImageView,
    memory: Allocation,
    size: [u32; 2],
    format: Format,
    /// Drawn into by passes. Other textures stay readable by shaders after their upload.
    target: bool,
    last: Access,
}

struct PipelineEntry {
    pipeline: vk::Pipeline,
    layout: vk::PipelineLayout,
    groups: Vec<(vk::DescriptorSetLayout, Vec<Slot>)>,
}

struct BindingsEntry {
    pool: vk::DescriptorPool,
    /// One set, or one per frame in flight when a dynamic buffer is bound.
    sets: Vec<vk::DescriptorSet>,
    targets: Vec<Texture>,
}

enum Garbage {
    Buffer(RawBuffer),
    Texture(TextureEntry),
    Sets(vk::DescriptorPool, Vec<vk::DescriptorSet>),
}

/// A copy from a staging buffer, recorded ahead of the next submission.
struct Upload {
    source: RawBuffer,
    size: u64,
    to: UploadTarget,
}

enum UploadTarget {
    Buffer(vk::Buffer),
    Texture(vk::Image, Vec<vk::BufferImageCopy>),
}

struct Frame {
    pool: vk::CommandPool,
    commands: vk::CommandBuffer,
    fence: vk::Fence,
    submitted: bool,
    garbage: Vec<Garbage>,
}

struct Messenger {
    instance: ext::debug_utils::Instance,
    messenger: vk::DebugUtilsMessengerEXT,
    text: Box<Mutex<Vec<String>>>,
}

pub(super) struct Vulkan {
    adapter: Adapter,
    buffers: Slots<BufferEntry>,
    textures: Slots<TextureEntry>,
    pipelines: Slots<PipelineEntry>,
    bindings: Slots<BindingsEntry>,
    set_layouts: HashMap<Vec<Slot>, vk::DescriptorSetLayout>,
    descriptor_pools: Vec<vk::DescriptorPool>,
    surface_sampler: vk::Sampler,
    uploads: Vec<Upload>,
    /// As many as `FRAMES`.
    frames: Vec<Frame>,
    /// Submissions so far. The next one uses `frames[count % FRAMES]`.
    count: u64,
    queue: vk::Queue,
    // Dropped by hand, before the device it allocates from.
    allocator: ManuallyDrop<Allocator>,
    device: ash::Device,
    messenger: Option<Messenger>,
    instance: ash::Instance,
    entry: ash::Entry,
}

unsafe extern "system" fn collect(
    _: vk::DebugUtilsMessageSeverityFlagsEXT,
    _: vk::DebugUtilsMessageTypeFlagsEXT,
    data: *const vk::DebugUtilsMessengerCallbackDataEXT<'_>,
    user: *mut c_void,
) -> vk::Bool32 {
    // SAFETY: Vulkan passes a valid message, and `user` is the text box, which outlives the
    // messenger.
    unsafe {
        let text = &*user.cast::<Mutex<Vec<String>>>();
        let message = CStr::from_ptr((*data).p_message).to_string_lossy().into_owned();
        if let Ok(mut text) = text.lock() {
            text.push(message);
        }
    }
    vk::FALSE
}

fn load() -> Result<ash::Entry> {
    // SAFETY: the Vulkan loader has no unsound initialisers.
    unsafe { ash::Entry::load() }.map_err(|e| Error::Unsupported(format!("no Vulkan loader: {e}")))
}

fn create_instance(entry: &ash::Entry, validation: bool) -> Result<(ash::Instance, bool)> {
    // SAFETY: plain enumeration and creation with pointers that live through the call.
    unsafe {
        let layers = settled("vkEnumerateInstanceLayerProperties", || {
            entry.enumerate_instance_layer_properties()
        })?;
        let validation =
            validation && layers.iter().any(|l| l.layer_name_as_c_str() == Ok(VALIDATION));
        let available = settled("vkEnumerateInstanceExtensionProperties", || {
            entry.enumerate_instance_extension_properties(None)
        })?;
        let portability = available
            .iter()
            .any(|e| e.extension_name_as_c_str() == Ok(khr::portability_enumeration::NAME));
        let mut extensions = vec![];
        let mut flags = vk::InstanceCreateFlags::empty();
        if portability {
            extensions.push(khr::portability_enumeration::NAME.as_ptr());
            flags |= vk::InstanceCreateFlags::ENUMERATE_PORTABILITY_KHR;
        }
        let mut layers = vec![];
        if validation {
            layers.push(VALIDATION.as_ptr());
            extensions.push(ext::debug_utils::NAME.as_ptr());
        }
        let application = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_3);
        let info = vk::InstanceCreateInfo::default()
            .flags(flags)
            .application_info(&application)
            .enabled_layer_names(&layers)
            .enabled_extension_names(&extensions);
        let instance = settled("vkCreateInstance", || entry.create_instance(&info, None))?;
        Ok((instance, validation))
    }
}

struct Candidate {
    device: vk::PhysicalDevice,
    discrete: bool,
    limits: vk::PhysicalDeviceLimits,
    extensions: Vec<vk::ExtensionProperties>,
    adapter: Adapter,
}

impl Candidate {
    fn has(&self, name: &CStr) -> bool {
        self.extensions.iter().any(|e| e.extension_name_as_c_str() == Ok(name))
    }
}

/// Devices with everything the renderer relies on.
fn candidates(instance: &ash::Instance) -> Result<Vec<Candidate>> {
    let mut found = vec![];
    // SAFETY: queries on devices the instance returned.
    unsafe {
        for device in
            settled("vkEnumeratePhysicalDevices", || instance.enumerate_physical_devices())?
        {
            let mut ids = vk::PhysicalDeviceVulkan11Properties::default();
            let mut driver = vk::PhysicalDeviceVulkan12Properties::default();
            let mut properties = vk::PhysicalDeviceProperties2::default();
            let version = instance.get_physical_device_properties(device).api_version;
            if version < vk::API_VERSION_1_3 {
                continue;
            }
            properties = properties.push_next(&mut ids).push_next(&mut driver);
            instance.get_physical_device_properties2(device, &mut properties);
            let properties = properties.properties;
            let mut thirteen = vk::PhysicalDeviceVulkan13Features::default();
            let mut twelve = vk::PhysicalDeviceVulkan12Features::default();
            let mut features = vk::PhysicalDeviceFeatures2::default()
                .push_next(&mut thirteen)
                .push_next(&mut twelve);
            instance.get_physical_device_features2(device, &mut features);
            let features = features.features;
            if thirteen.dynamic_rendering == vk::FALSE
                || thirteen.synchronization2 == vk::FALSE
                || features.sampler_anisotropy == vk::FALSE
                || features.texture_compression_bc == vk::FALSE
            {
                continue;
            }
            let extensions = settled("vkEnumerateDeviceExtensionProperties", || {
                instance.enumerate_device_extension_properties(device)
            })?;
            let text = |t: Result<&CStr, _>| t.unwrap_or_default().to_string_lossy().into_owned();
            let mut candidate = Candidate {
                device,
                discrete: properties.device_type == vk::PhysicalDeviceType::DISCRETE_GPU,
                limits: properties.limits,
                extensions,
                adapter: Adapter {
                    api: Api::Vulkan,
                    name: text(properties.device_name_as_c_str()),
                    version: format!(
                        "{}.{}.{}",
                        vk::api_version_major(version),
                        vk::api_version_minor(version),
                        vk::api_version_patch(version)
                    ),
                    driver: format!(
                        "{} {}",
                        text(driver.driver_name_as_c_str()),
                        text(driver.driver_info_as_c_str())
                    ),
                    luid: (ids.device_luid_valid == vk::TRUE)
                        .then(|| u64::from_le_bytes(ids.device_luid)),
                    validation: false,
                    capabilities: Capabilities {
                        draw_indirect_count: twelve.draw_indirect_count == vk::TRUE,
                        ..Default::default()
                    },
                },
            };
            candidate.adapter.capabilities.ray_query = candidate.has(khr::ray_query::NAME);
            candidate.adapter.capabilities.mesh_shader = candidate.has(ext::mesh_shader::NAME);
            found.push(candidate);
        }
    }
    Ok(found)
}

pub(super) fn adapters() -> Result<Vec<String>> {
    let entry = load()?;
    let (instance, _) = create_instance(&entry, false)?;
    let names =
        candidates(&instance).map(|found| found.into_iter().map(|c| c.adapter.name).collect());
    // SAFETY: nothing created from the instance is left.
    unsafe { instance.destroy_instance(None) };
    names
}

fn choose(mut found: Vec<Candidate>, choice: &AdapterChoice) -> Result<Candidate> {
    let names: Vec<_> = found.iter().map(|c| c.adapter.name.clone()).collect();
    let index = match choice {
        AdapterChoice::Default => {
            found.iter().position(|c| c.discrete).or((!found.is_empty()).then_some(0))
        }
        AdapterChoice::Named(name) => {
            let name = name.to_lowercase();
            found.iter().position(|c| c.adapter.name.to_lowercase().contains(&name))
        }
        AdapterChoice::Luid(luid) => found.iter().position(|c| c.adapter.luid == Some(*luid)),
        AdapterChoice::Software => {
            return Err(Error::Unsupported("the software adapter is Direct3D 11 only".into()));
        }
    };
    let index = index.ok_or_else(|| {
        Error::Unsupported(format!(
            "no Vulkan 1.3 device matches {choice:?}; suitable devices: {names:?}"
        ))
    })?;
    Ok(found.swap_remove(index))
}

struct Opened {
    chosen: Candidate,
    device: ash::Device,
    family: u32,
    allocator: Allocator,
}

fn open(instance: &ash::Instance, options: &DeviceOptions) -> Result<Opened> {
    let chosen = choose(candidates(instance)?, &options.adapter)?;
    // SAFETY: the physical device came from the instance, and create infos live through their calls.
    unsafe {
        let families = instance.get_physical_device_queue_family_properties(chosen.device);
        let family = families
            .iter()
            .position(|f| f.queue_flags.contains(vk::QueueFlags::GRAPHICS))
            .ok_or_else(|| Error::Unsupported("the device cannot draw".into()))?
            as u32;
        let queues = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(family)
            .queue_priorities(&[1.0])];
        let mut extensions = vec![];
        if chosen.has(khr::portability_subset::NAME) {
            extensions.push(khr::portability_subset::NAME.as_ptr());
        }
        let features = vk::PhysicalDeviceFeatures::default()
            .sampler_anisotropy(true)
            .texture_compression_bc(true);
        let mut thirteen = vk::PhysicalDeviceVulkan13Features::default()
            .dynamic_rendering(true)
            .synchronization2(true);
        let info = vk::DeviceCreateInfo::default()
            .queue_create_infos(&queues)
            .enabled_extension_names(&extensions)
            .enabled_features(&features)
            .push_next(&mut thirteen);
        let device =
            instance.create_device(chosen.device, &info, None).map_err(failed("vkCreateDevice"))?;
        let allocator = Allocator::new(&AllocatorCreateDesc {
            instance: instance.clone(),
            device: device.clone(),
            physical_device: chosen.device,
            debug_settings: Default::default(),
            buffer_device_address: false,
            allocation_sizes: Default::default(),
        });
        match allocator {
            Ok(allocator) => Ok(Opened { chosen, device, family, allocator }),
            Err(e) => {
                device.destroy_device(None);
                Err(e.into())
            }
        }
    }
}

fn format(format: Format) -> vk::Format {
    match format {
        Format::Rgba8 => vk::Format::R8G8B8A8_UNORM,
        Format::Rgba8Srgb => vk::Format::R8G8B8A8_SRGB,
        Format::Bgra8 => vk::Format::B8G8R8A8_UNORM,
        Format::Rgba16Float => vk::Format::R16G16B16A16_SFLOAT,
        Format::Depth32Float => vk::Format::D32_SFLOAT,
        Format::Bc1 => vk::Format::BC1_RGBA_UNORM_BLOCK,
        Format::Bc1Srgb => vk::Format::BC1_RGBA_SRGB_BLOCK,
        Format::Bc2 => vk::Format::BC2_UNORM_BLOCK,
        Format::Bc2Srgb => vk::Format::BC2_SRGB_BLOCK,
        Format::Bc3 => vk::Format::BC3_UNORM_BLOCK,
        Format::Bc3Srgb => vk::Format::BC3_SRGB_BLOCK,
    }
}

fn vertex_format(format: VertexFormat) -> vk::Format {
    match format {
        VertexFormat::Float2 => vk::Format::R32G32_SFLOAT,
        VertexFormat::Float3 => vk::Format::R32G32B32_SFLOAT,
        VertexFormat::Float4 => vk::Format::R32G32B32A32_SFLOAT,
        VertexFormat::Unorm8x4 => vk::Format::R8G8B8A8_UNORM,
        VertexFormat::Uint16x4 => vk::Format::R16G16B16A16_UINT,
        VertexFormat::Unorm16x4 => vk::Format::R16G16B16A16_UNORM,
        VertexFormat::Uint => vk::Format::R32_UINT,
    }
}

fn aspect(format: Format) -> vk::ImageAspectFlags {
    match format {
        Format::Depth32Float => vk::ImageAspectFlags::DEPTH,
        _ => vk::ImageAspectFlags::COLOR,
    }
}

fn descriptor_type(kind: SlotKind) -> vk::DescriptorType {
    match kind {
        SlotKind::Uniform => vk::DescriptorType::UNIFORM_BUFFER,
        SlotKind::Storage => vk::DescriptorType::STORAGE_BUFFER,
        SlotKind::Texture => vk::DescriptorType::SAMPLED_IMAGE,
        SlotKind::Sampler => vk::DescriptorType::SAMPLER,
    }
}

fn missing(what: &str) -> Error {
    Error::Invalid(format!("{what} does not exist"))
}

impl Vulkan {
    pub fn new(options: &DeviceOptions) -> Result<Self> {
        let entry = load()?;
        let (instance, validation) = create_instance(&entry, options.validation)?;
        let opened = open(&instance, options);
        let Opened { chosen, device, family, allocator } = match opened {
            Ok(opened) => opened,
            Err(e) => {
                // SAFETY: `open` leaves nothing behind when it fails.
                unsafe { instance.destroy_instance(None) };
                return Err(e);
            }
        };
        // SAFETY: the family came from this physical device, and has at least one queue.
        let queue = unsafe { device.get_device_queue(family, 0) };
        let mut vulkan = Self {
            adapter: Adapter { validation, ..chosen.adapter },
            buffers: Slots::default(),
            textures: Slots::default(),
            pipelines: Slots::default(),
            bindings: Slots::default(),
            set_layouts: HashMap::new(),
            descriptor_pools: vec![],
            surface_sampler: vk::Sampler::null(),
            uploads: vec![],
            frames: vec![],
            count: 0,
            queue,
            allocator: ManuallyDrop::new(allocator),
            device,
            messenger: None,
            instance,
            entry,
        };
        // From here on, dropping `vulkan` cleans up whatever has been made.
        vulkan.prepare(family, &chosen.limits, options.anisotropy)?;
        Ok(vulkan)
    }

    fn prepare(
        &mut self,
        family: u32,
        limits: &vk::PhysicalDeviceLimits,
        anisotropy: u8,
    ) -> Result<()> {
        // SAFETY: the device is alive, and create infos live through their calls.
        unsafe {
            for _ in 0..FRAMES {
                let info = vk::CommandPoolCreateInfo::default().queue_family_index(family);
                let pool = self.device.create_command_pool(&info, None)?;
                self.frames.push(Frame {
                    pool,
                    commands: vk::CommandBuffer::null(),
                    fence: vk::Fence::null(),
                    submitted: false,
                    garbage: vec![],
                });
            }
            for frame in &mut self.frames {
                let info = vk::CommandBufferAllocateInfo::default()
                    .command_pool(frame.pool)
                    .command_buffer_count(1);
                frame.commands = self.device.allocate_command_buffers(&info)?[0];
                frame.fence = self.device.create_fence(&vk::FenceCreateInfo::default(), None)?;
            }
            let anisotropy = limits.max_sampler_anisotropy.min(f32::from(anisotropy)).max(1.0);
            self.surface_sampler = self.device.create_sampler(
                &vk::SamplerCreateInfo::default()
                    .mag_filter(vk::Filter::LINEAR)
                    .min_filter(vk::Filter::LINEAR)
                    .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
                    .anisotropy_enable(anisotropy > 1.0)
                    .max_anisotropy(anisotropy)
                    .max_lod(vk::LOD_CLAMP_NONE),
                None,
            )?;
            if self.adapter.validation {
                use vk::{
                    DebugUtilsMessageSeverityFlagsEXT as Severity,
                    DebugUtilsMessageTypeFlagsEXT as Type,
                };
                let text = Box::new(Mutex::new(vec![]));
                let debug = ext::debug_utils::Instance::new(&self.entry, &self.instance);
                let info = vk::DebugUtilsMessengerCreateInfoEXT::default()
                    .message_severity(Severity::WARNING | Severity::ERROR)
                    .message_type(Type::GENERAL | Type::VALIDATION)
                    .pfn_user_callback(Some(collect))
                    .user_data((&raw const *text).cast_mut().cast());
                let messenger = debug.create_debug_utils_messenger(&info, None)?;
                self.messenger = Some(Messenger { instance: debug, messenger, text });
            }
        }
        Ok(())
    }

    fn slot(&self) -> usize {
        (self.count % FRAMES as u64) as usize
    }

    /// Frees something the latest submission may still use, once it has finished.
    fn retire(&mut self, garbage: Garbage) {
        let last = (self.count.saturating_sub(1) % FRAMES as u64) as usize;
        self.frames[last].garbage.push(garbage);
    }

    fn free(&mut self, garbage: Garbage) {
        // SAFETY: callers pass resources that no pending submission uses.
        unsafe {
            match garbage {
                Garbage::Buffer(raw) => self.free_buffer(raw),
                Garbage::Texture(t) => {
                    self.device.destroy_image_view(t.view, None);
                    self.device.destroy_image(t.image, None);
                    // The block goes back to the allocator; there is nothing to report.
                    let _ = self.allocator.free(t.memory);
                }
                Garbage::Sets(pool, sets) => {
                    let _ = self.device.free_descriptor_sets(pool, &sets);
                }
            }
        }
    }

    unsafe fn free_buffer(&mut self, raw: RawBuffer) {
        // SAFETY: as for `free`.
        unsafe { self.device.destroy_buffer(raw.buffer, None) };
        let _ = self.allocator.free(raw.memory);
    }

    fn raw_buffer(
        &mut self,
        size: u64,
        usage: vk::BufferUsageFlags,
        location: MemoryLocation,
    ) -> Result<RawBuffer> {
        // SAFETY: the memory fits the buffer's own requirements.
        unsafe {
            let info = vk::BufferCreateInfo::default().size(size).usage(usage);
            let buffer = self.device.create_buffer(&info, None)?;
            let memory = self.allocator.allocate(&AllocationCreateDesc {
                name: "buffer",
                requirements: self.device.get_buffer_memory_requirements(buffer),
                location,
                linear: true,
                allocation_scheme: AllocationScheme::GpuAllocatorManaged,
            });
            let memory = match memory {
                Ok(memory) => memory,
                Err(e) => {
                    self.device.destroy_buffer(buffer, None);
                    return Err(e.into());
                }
            };
            self.device.bind_buffer_memory(buffer, memory.memory(), memory.offset())?;
            Ok(RawBuffer { buffer, memory })
        }
    }

    fn staging<'a>(
        &mut self,
        parts: impl Iterator<Item = &'a [u8]> + Clone,
    ) -> Result<(RawBuffer, u64)> {
        let size: usize = parts.clone().map(<[u8]>::len).sum();
        let mut raw = self.raw_buffer(
            size as u64,
            vk::BufferUsageFlags::TRANSFER_SRC,
            MemoryLocation::CpuToGpu,
        )?;
        let mut at = 0;
        for part in parts {
            fill(&mut raw, at, part)?;
            at += part.len();
        }
        Ok((raw, size as u64))
    }

    fn create_view(&self, image: vk::Image, format_: Format) -> Result<vk::ImageView> {
        let info = vk::ImageViewCreateInfo::default()
            .image(image)
            .view_type(vk::ImageViewType::TYPE_2D)
            .format(format(format_))
            .subresource_range(whole(aspect(format_)));
        // SAFETY: the image is alive and has memory.
        Ok(unsafe { self.device.create_image_view(&info, None)? })
    }

    fn set_layout(&mut self, slots: &[Slot]) -> Result<vk::DescriptorSetLayout> {
        if let Some(&layout) = self.set_layouts.get(slots) {
            return Ok(layout);
        }
        let bindings: Vec<_> = slots
            .iter()
            .map(|slot| {
                vk::DescriptorSetLayoutBinding::default()
                    .binding(slot.binding)
                    .descriptor_type(descriptor_type(slot.kind))
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT)
            })
            .collect();
        let info = vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings);
        // SAFETY: the bindings live through the call.
        let layout = unsafe { self.device.create_descriptor_set_layout(&info, None)? };
        self.set_layouts.insert(slots.to_vec(), layout);
        Ok(layout)
    }

    fn allocate_sets(
        &mut self,
        layout: vk::DescriptorSetLayout,
        count: usize,
    ) -> Result<(vk::DescriptorPool, Vec<vk::DescriptorSet>)> {
        let layouts = vec![layout; count];
        // SAFETY: pools and layouts are alive.
        unsafe {
            if let Some(&pool) = self.descriptor_pools.last() {
                let info = vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(pool)
                    .set_layouts(&layouts);
                match self.device.allocate_descriptor_sets(&info) {
                    Ok(sets) => return Ok((pool, sets)),
                    Err(
                        vk::Result::ERROR_OUT_OF_POOL_MEMORY | vk::Result::ERROR_FRAGMENTED_POOL,
                    ) => {}
                    Err(e) => return Err(e.into()),
                }
            }
            const SETS: u32 = 256;
            let sizes =
                [SlotKind::Uniform, SlotKind::Storage, SlotKind::Texture, SlotKind::Sampler].map(
                    |kind| {
                        vk::DescriptorPoolSize::default()
                            .ty(descriptor_type(kind))
                            .descriptor_count(SETS * 4)
                    },
                );
            let pool = self.device.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .flags(vk::DescriptorPoolCreateFlags::FREE_DESCRIPTOR_SET)
                    .max_sets(SETS)
                    .pool_sizes(&sizes),
                None,
            )?;
            self.descriptor_pools.push(pool);
            let info = vk::DescriptorSetAllocateInfo::default()
                .descriptor_pool(pool)
                .set_layouts(&layouts);
            Ok((pool, self.device.allocate_descriptor_sets(&info)?))
        }
    }

    fn transition(&mut self, texture: Texture, next: Access, keep: bool) -> Result<()> {
        let commands = self.frames[self.slot()].commands;
        let entry = self.textures.get_mut(texture.0).ok_or_else(|| missing("texture"))?;
        let mut barrier = image_barrier(entry.image, aspect(entry.format), entry.last, next);
        if !keep {
            barrier.old_layout = vk::ImageLayout::UNDEFINED;
        }
        // Reads after the same kind of read need no barrier.
        if entry.last != next || next != SAMPLED {
            entry.last = next;
            // SAFETY: the command buffer is recording and the image is alive.
            unsafe {
                self.device.cmd_pipeline_barrier2(
                    commands,
                    &vk::DependencyInfo::default().image_memory_barriers(&[barrier]),
                );
            }
        }
        Ok(())
    }

    fn record_uploads(&mut self) {
        let slot = self.slot();
        let commands = self.frames[slot].commands;
        for upload in std::mem::take(&mut self.uploads) {
            // SAFETY: source and destination stay alive until this submission has finished, and
            // the regions were computed from the texture's own size.
            unsafe {
                match upload.to {
                    UploadTarget::Buffer(buffer) => {
                        let region = vk::BufferCopy::default().size(upload.size);
                        self.device.cmd_copy_buffer(
                            commands,
                            upload.source.buffer,
                            buffer,
                            &[region],
                        );
                    }
                    UploadTarget::Texture(image, regions) => {
                        let color = vk::ImageAspectFlags::COLOR;
                        let barrier = |from, to| [image_barrier(image, color, from, to)];
                        self.device.cmd_pipeline_barrier2(
                            commands,
                            &vk::DependencyInfo::default()
                                .image_memory_barriers(&barrier(UNUSED, COPY_TO)),
                        );
                        self.device.cmd_copy_buffer_to_image(
                            commands,
                            upload.source.buffer,
                            image,
                            COPY_TO.layout,
                            &regions,
                        );
                        self.device.cmd_pipeline_barrier2(
                            commands,
                            &vk::DependencyInfo::default()
                                .image_memory_barriers(&barrier(COPY_TO, SAMPLED)),
                        );
                    }
                }
            }
            self.frames[slot].garbage.push(Garbage::Buffer(upload.source));
        }
        let written = vk::MemoryBarrier2::default()
            .src_stage_mask(vk::PipelineStageFlags2::COPY)
            .src_access_mask(vk::AccessFlags2::TRANSFER_WRITE)
            .dst_stage_mask(
                vk::PipelineStageFlags2::VERTEX_INPUT
                    | vk::PipelineStageFlags2::VERTEX_SHADER
                    | vk::PipelineStageFlags2::FRAGMENT_SHADER,
            )
            .dst_access_mask(vk::AccessFlags2::MEMORY_READ);
        // SAFETY: the command buffer is recording.
        unsafe {
            self.device.cmd_pipeline_barrier2(
                commands,
                &vk::DependencyInfo::default().memory_barriers(&[written]),
            );
        }
    }

    fn record_pass(&mut self, pass: &Pass) -> Result<()> {
        let slot = self.slot();
        let commands = self.frames[slot].commands;
        let mut seen = None;
        for bindings in pass.draws.iter().flat_map(|d| d.bindings).flatten() {
            if seen == Some(bindings) {
                continue;
            }
            seen = Some(bindings);
            let entry = self.bindings.get(bindings.0).ok_or_else(|| missing("bindings"))?;
            for texture in entry.targets.clone() {
                self.transition(texture, SAMPLED, true)?;
            }
        }
        self.transition(pass.color.0, COLOR, false)?;
        if let Some(depth) = pass.depth {
            self.transition(depth, DEPTH, false)?;
        }
        let texture = |t: Texture| self.textures.get(t.0).ok_or_else(|| missing("target"));
        let color = texture(pass.color.0)?;
        let [width, height] = color.size;
        let colors = [vk::RenderingAttachmentInfo::default()
            .image_view(color.view)
            .image_layout(COLOR.layout)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .clear_value(vk::ClearValue { color: vk::ClearColorValue { float32: pass.color.1 } })];
        let area = vk::Rect2D::default().extent(vk::Extent2D { width, height });
        let mut info = vk::RenderingInfo::default()
            .render_area(area)
            .layer_count(1)
            .color_attachments(&colors);
        let depth;
        if let Some(target) = pass.depth {
            depth = vk::RenderingAttachmentInfo::default()
                .image_view(texture(target)?.view)
                .image_layout(DEPTH.layout)
                .load_op(vk::AttachmentLoadOp::CLEAR)
                .store_op(vk::AttachmentStoreOp::STORE)
                .clear_value(vk::ClearValue {
                    depth_stencil: vk::ClearDepthStencilValue { depth: 0.0, stencil: 0 },
                });
            info = info.depth_attachment(&depth);
        }
        // Height is negative so that clip space has Y up, as in Direct3D.
        let viewport = vk::Viewport {
            x: 0.0,
            y: height as f32,
            width: width as f32,
            height: -(height as f32),
            min_depth: 0.0,
            max_depth: 1.0,
        };
        // SAFETY: attachments are in the layouts named above, and `draw` checks its handles.
        unsafe {
            self.device.cmd_begin_rendering(commands, &info);
            self.device.cmd_set_viewport(commands, 0, &[viewport]);
            self.device.cmd_set_scissor(commands, 0, &[area]);
            let mut last = None;
            let mut result = Ok(());
            for draw in pass.draws {
                result = self.draw(commands, slot, last, draw);
                if result.is_err() {
                    break;
                }
                last = Some(draw);
            }
            self.device.cmd_end_rendering(commands);
            result
        }
    }

    /// Records a draw, setting only what differs from the one before it.
    unsafe fn draw(
        &self,
        commands: vk::CommandBuffer,
        slot: usize,
        last: Option<&DrawCall>,
        draw: &DrawCall,
    ) -> Result<()> {
        let device = &self.device;
        let pipeline = self.pipelines.get(draw.pipeline.0).ok_or_else(|| missing("pipeline"))?;
        let buffer = |handle: Buffer| {
            let entry = self.buffers.get(handle.0).ok_or_else(|| missing("buffer"))?;
            Ok::<_, Error>(entry.copies[entry.latest].buffer)
        };
        // SAFETY: the command buffer is inside a rendering scope, every handle was looked up, and
        // the caller keeps counts within the buffers.
        unsafe {
            let same_pipeline = last.is_some_and(|l| l.pipeline == draw.pipeline);
            if !same_pipeline {
                device.cmd_bind_pipeline(
                    commands,
                    vk::PipelineBindPoint::GRAPHICS,
                    pipeline.pipeline,
                );
            }
            for (group, bindings) in draw.bindings.iter().enumerate() {
                let Some(bindings) = bindings else { continue };
                if same_pipeline && last.is_some_and(|l| l.bindings[group] == Some(*bindings)) {
                    continue;
                }
                let entry = self.bindings.get(bindings.0).ok_or_else(|| missing("bindings"))?;
                device.cmd_bind_descriptor_sets(
                    commands,
                    vk::PipelineBindPoint::GRAPHICS,
                    pipeline.layout,
                    group as u32,
                    &[entry.sets[slot % entry.sets.len()]],
                    &[],
                );
            }
            for (binding, stream) in draw.streams.iter().enumerate() {
                let Some(stream) = stream else { continue };
                if last.is_some_and(|l| l.streams[binding] == Some(*stream)) {
                    continue;
                }
                device.cmd_bind_vertex_buffers(commands, binding as u32, &[buffer(*stream)?], &[0]);
            }
            let Some((indices, wide)) = draw.indices else {
                device.cmd_draw(commands, draw.count, draw.instances, 0, draw.first_instance);
                return Ok(());
            };
            if last.is_none_or(|l| l.indices != draw.indices) {
                let kind = if wide { vk::IndexType::UINT32 } else { vk::IndexType::UINT16 };
                device.cmd_bind_index_buffer(commands, buffer(indices)?, 0, kind);
            }
            device.cmd_draw_indexed(
                commands,
                draw.count,
                draw.instances,
                0,
                0,
                draw.first_instance,
            );
        }
        Ok(())
    }

    /// Runs `record` between the start of a command buffer and its submission.
    fn run(&mut self, record: impl FnOnce(&mut Self) -> Result<()>) -> Result<()> {
        let slot = self.slot();
        let commands = self.frames[slot].commands;
        // SAFETY: `begin` made sure that the frame's pool and fence are idle.
        unsafe {
            self.device
                .reset_command_pool(self.frames[slot].pool, vk::CommandPoolResetFlags::empty())?;
            self.device.begin_command_buffer(
                commands,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )?;
            self.record_uploads();
            record(self)?;
            self.device.end_command_buffer(commands)?;
            let buffers = [vk::CommandBufferSubmitInfo::default().command_buffer(commands)];
            let submit = vk::SubmitInfo2::default().command_buffer_infos(&buffers);
            let frame = &mut self.frames[slot];
            self.device.queue_submit2(self.queue, &[submit], frame.fence)?;
            frame.submitted = true;
        }
        self.count += 1;
        Ok(())
    }
}

fn whole(aspect: vk::ImageAspectFlags) -> vk::ImageSubresourceRange {
    vk::ImageSubresourceRange::default()
        .aspect_mask(aspect)
        .level_count(vk::REMAINING_MIP_LEVELS)
        .layer_count(1)
}

fn image_barrier(
    image: vk::Image,
    aspect: vk::ImageAspectFlags,
    from: Access,
    to: Access,
) -> vk::ImageMemoryBarrier2<'static> {
    vk::ImageMemoryBarrier2::default()
        .src_stage_mask(from.stage)
        .src_access_mask(from.access)
        .dst_stage_mask(to.stage)
        .dst_access_mask(to.access)
        .old_layout(from.layout)
        .new_layout(to.layout)
        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .image(image)
        .subresource_range(whole(aspect))
}

fn fill(raw: &mut RawBuffer, at: usize, data: &[u8]) -> Result<()> {
    let mapped = raw
        .memory
        .mapped_slice_mut()
        .and_then(|m| m.get_mut(at..at + data.len()))
        .ok_or_else(|| Error::Device("Vulkan memory: buffer is not mapped".into()))?;
    mapped.copy_from_slice(data);
    Ok(())
}

impl Device for Vulkan {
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
        let usage = match kind {
            BufferKind::Vertex => vk::BufferUsageFlags::VERTEX_BUFFER,
            BufferKind::Index => vk::BufferUsageFlags::INDEX_BUFFER,
            BufferKind::Uniform => vk::BufferUsageFlags::UNIFORM_BUFFER,
            BufferKind::Storage => vk::BufferUsageFlags::STORAGE_BUFFER,
        };
        let mut copies = vec![];
        if dynamic {
            for _ in 0..FRAMES {
                let mut raw = self.raw_buffer(size, usage, MemoryLocation::CpuToGpu)?;
                fill(&mut raw, 0, data)?;
                copies.push(raw);
            }
        } else {
            let raw = self.raw_buffer(
                size,
                usage | vk::BufferUsageFlags::TRANSFER_DST,
                MemoryLocation::GpuOnly,
            )?;
            if !data.is_empty() {
                let (source, size) = self.staging(std::iter::once(data))?;
                let to = UploadTarget::Buffer(raw.buffer);
                self.uploads.push(Upload { source, size, to });
            }
            copies.push(raw);
        }
        let entry = BufferEntry { kind, size, copies, latest: 0, written: None };
        Ok(Buffer(self.buffers.insert(entry)))
    }

    fn write_buffer(&mut self, buffer: Buffer, data: &[u8]) -> Result<()> {
        let count = self.count;
        let slot = self.slot();
        let entry = self.buffers.get_mut(buffer.0).ok_or_else(|| missing("buffer"))?;
        if data.len() as u64 > entry.size || entry.copies.len() != FRAMES {
            return Err(Error::Invalid("write does not fit the buffer".into()));
        }
        entry.latest = match entry.kind {
            // Descriptor sets are made per frame in flight, so these follow the frame.
            BufferKind::Uniform | BufferKind::Storage => slot,
            // These may keep their contents over many frames. The other copy was last used
            // before the previous write, which is at least two submissions ago.
            _ if entry.written == Some(count) => entry.latest,
            _ => (entry.latest + 1) % FRAMES,
        };
        entry.written = Some(count);
        fill(&mut entry.copies[entry.latest], 0, data)
    }

    fn create_texture(&mut self, desc: &TextureDesc) -> Result<Texture> {
        if desc.shared {
            return Err(Error::Unsupported("shared targets on Vulkan".into()));
        }
        let target = desc.levels.is_empty();
        let usage = match (target, desc.format) {
            (false, _) => vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED,
            (true, Format::Depth32Float) => {
                vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::SAMPLED
            }
            (true, _) => {
                vk::ImageUsageFlags::COLOR_ATTACHMENT
                    | vk::ImageUsageFlags::SAMPLED
                    | vk::ImageUsageFlags::TRANSFER_SRC
            }
        };
        let [width, height] = desc.size;
        let info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(format(desc.format))
            .extent(vk::Extent3D { width, height, depth: 1 })
            .mip_levels(desc.levels.len().max(1) as u32)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .usage(usage);
        // SAFETY: the memory fits the image's own requirements.
        let (image, memory) = unsafe {
            let image = self.device.create_image(&info, None)?;
            let memory = self.allocator.allocate(&AllocationCreateDesc {
                name: "texture",
                requirements: self.device.get_image_memory_requirements(image),
                location: MemoryLocation::GpuOnly,
                linear: false,
                allocation_scheme: AllocationScheme::GpuAllocatorManaged,
            });
            let memory = match memory {
                Ok(memory) => memory,
                Err(e) => {
                    self.device.destroy_image(image, None);
                    return Err(e.into());
                }
            };
            self.device.bind_image_memory(image, memory.memory(), memory.offset())?;
            (image, memory)
        };
        let view = self.create_view(image, desc.format)?;
        if !target {
            let mut regions = vec![];
            let mut offset = 0;
            for (level, data) in desc.levels.iter().enumerate() {
                regions.push(
                    vk::BufferImageCopy::default()
                        .buffer_offset(offset)
                        .image_subresource(
                            vk::ImageSubresourceLayers::default()
                                .aspect_mask(vk::ImageAspectFlags::COLOR)
                                .mip_level(level as u32)
                                .layer_count(1),
                        )
                        .image_extent(vk::Extent3D {
                            width: (width >> level).max(1),
                            height: (height >> level).max(1),
                            depth: 1,
                        }),
                );
                offset += data.len() as u64;
            }
            let (source, size) = self.staging(desc.levels.iter().copied())?;
            self.uploads.push(Upload { source, size, to: UploadTarget::Texture(image, regions) });
        }
        Ok(Texture(self.textures.insert(TextureEntry {
            image,
            view,
            memory,
            size: desc.size,
            format: desc.format,
            target,
            last: UNUSED,
        })))
    }

    fn open_shared_texture(&mut self, _: u64) -> Result<(Texture, [u32; 2], Format)> {
        Err(Error::Unsupported("shared targets on Vulkan".into()))
    }

    fn shared_handle(&self, _: Texture) -> Result<u64> {
        Err(Error::Unsupported("shared targets on Vulkan".into()))
    }

    fn create_pipeline(&mut self, desc: &PipelineDesc) -> Result<Pipeline> {
        let mut groups = vec![];
        for slots in &desc.shader.layout {
            groups.push((self.set_layout(slots)?, slots.clone()));
        }
        let vertex = desc.shader.spirv(ShaderStage::Vertex, "vertex")?;
        let fragment = desc.shader.spirv(ShaderStage::Fragment, "fragment")?;
        let mut stream_info = vec![];
        let mut attributes = vec![];
        for (binding, stream) in (0..).zip(desc.streams) {
            stream_info.push(vk::VertexInputBindingDescription {
                binding,
                stride: stream.stride,
                input_rate: if stream.per_instance {
                    vk::VertexInputRate::INSTANCE
                } else {
                    vk::VertexInputRate::VERTEX
                },
            });
            attributes.extend(stream.attributes.iter().map(|&(location, format, offset)| {
                vk::VertexInputAttributeDescription {
                    location,
                    binding,
                    format: vertex_format(format),
                    offset,
                }
            }));
        }
        let input = vk::PipelineVertexInputStateCreateInfo::default()
            .vertex_binding_descriptions(&stream_info)
            .vertex_attribute_descriptions(&attributes);
        let assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
            .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
        let viewport =
            vk::PipelineViewportStateCreateInfo::default().viewport_count(1).scissor_count(1);
        let raster = vk::PipelineRasterizationStateCreateInfo::default()
            .cull_mode(if desc.two_sided {
                vk::CullModeFlags::NONE
            } else {
                vk::CullModeFlags::BACK
            })
            .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
            .line_width(1.0);
        let samples = vk::PipelineMultisampleStateCreateInfo::default()
            .rasterization_samples(vk::SampleCountFlags::TYPE_1);
        let depth = vk::PipelineDepthStencilStateCreateInfo::default()
            .depth_test_enable(desc.depth)
            .depth_write_enable(desc.depth && !desc.blend)
            .depth_compare_op(vk::CompareOp::GREATER);
        let blend = [vk::PipelineColorBlendAttachmentState::default()
            .blend_enable(desc.blend)
            .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
            .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
            .src_alpha_blend_factor(vk::BlendFactor::ONE)
            .dst_alpha_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
            .color_write_mask(vk::ColorComponentFlags::RGBA)];
        let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend);
        let dynamic = vk::PipelineDynamicStateCreateInfo::default()
            .dynamic_states(&[vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR]);
        let colors = [format(desc.color)];
        let mut targets =
            vk::PipelineRenderingCreateInfo::default().color_attachment_formats(&colors);
        if desc.depth {
            targets = targets.depth_attachment_format(format(Format::Depth32Float));
        }
        let layouts: Vec<_> = groups.iter().map(|g| g.0).collect();
        // SAFETY: naga validated the shaders, and every create info lives through its call.
        unsafe {
            let layout = self.device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default().set_layouts(&layouts),
                None,
            )?;
            let mut modules = vec![];
            for code in [&vertex, &fragment] {
                let info = vk::ShaderModuleCreateInfo::default().code(code);
                modules.push(self.device.create_shader_module(&info, None)?);
            }
            let stages = [
                vk::PipelineShaderStageCreateInfo::default()
                    .stage(vk::ShaderStageFlags::VERTEX)
                    .module(modules[0])
                    .name(c"vertex"),
                vk::PipelineShaderStageCreateInfo::default()
                    .stage(vk::ShaderStageFlags::FRAGMENT)
                    .module(modules[1])
                    .name(c"fragment"),
            ];
            let info = vk::GraphicsPipelineCreateInfo::default()
                .stages(&stages)
                .vertex_input_state(&input)
                .input_assembly_state(&assembly)
                .viewport_state(&viewport)
                .rasterization_state(&raster)
                .multisample_state(&samples)
                .depth_stencil_state(&depth)
                .color_blend_state(&blend)
                .dynamic_state(&dynamic)
                .layout(layout)
                .push_next(&mut targets);
            let made =
                self.device.create_graphics_pipelines(vk::PipelineCache::null(), &[info], None);
            for module in modules {
                self.device.destroy_shader_module(module, None);
            }
            match made {
                Ok(pipelines) => Ok(Pipeline(self.pipelines.insert(PipelineEntry {
                    pipeline: pipelines[0],
                    layout,
                    groups,
                }))),
                Err((_, e)) => {
                    self.device.destroy_pipeline_layout(layout, None);
                    Err(e.into())
                }
            }
        }
    }

    fn create_bindings(
        &mut self,
        pipeline: Pipeline,
        group: usize,
        resources: &[Resource],
    ) -> Result<Bindings> {
        let entry = self.pipelines.get(pipeline.0).ok_or_else(|| missing("pipeline"))?;
        let (layout, slots) = entry.groups.get(group).ok_or_else(|| missing("binding group"))?;
        let (layout, slots) = (*layout, slots.clone());
        if slots.len() != resources.len() {
            return Err(Error::Invalid(format!(
                "group {group} has {} bindings, not {}",
                slots.len(),
                resources.len()
            )));
        }
        let mut dynamic = false;
        let mut targets = vec![];
        for resource in resources {
            match resource {
                Resource::Buffer(b) => {
                    let buffer = self.buffers.get(b.0).ok_or_else(|| missing("buffer"))?;
                    dynamic |= buffer.copies.len() > 1;
                }
                Resource::Texture(t) => {
                    let texture = self.textures.get(t.0).ok_or_else(|| missing("texture"))?;
                    if texture.target {
                        targets.push(*t);
                    }
                }
                Resource::Sampler(_) => {}
            }
        }
        let (pool, sets) = self.allocate_sets(layout, if dynamic { FRAMES } else { 1 })?;
        for (copy, &set) in sets.iter().enumerate() {
            for (slot, resource) in slots.iter().zip(resources) {
                let mut buffers = [vk::DescriptorBufferInfo::default().range(vk::WHOLE_SIZE)];
                let mut images = [vk::DescriptorImageInfo::default().image_layout(SAMPLED.layout)];
                let mut write = vk::WriteDescriptorSet::default()
                    .dst_set(set)
                    .dst_binding(slot.binding)
                    .descriptor_type(descriptor_type(slot.kind));
                match resource {
                    Resource::Buffer(b) => {
                        let copies =
                            &self.buffers.get(b.0).ok_or_else(|| missing("buffer"))?.copies;
                        buffers[0].buffer = copies[copy % copies.len()].buffer;
                        write = write.buffer_info(&buffers);
                    }
                    Resource::Texture(t) => {
                        images[0].image_view =
                            self.textures.get(t.0).ok_or_else(|| missing("texture"))?.view;
                        write = write.image_info(&images);
                    }
                    Resource::Sampler(Sampler::Surface) => {
                        images[0].sampler = self.surface_sampler;
                        write = write.image_info(&images);
                    }
                }
                // SAFETY: the set is new, and the resources are alive.
                unsafe { self.device.update_descriptor_sets(&[write], &[]) };
            }
        }
        Ok(Bindings(self.bindings.insert(BindingsEntry { pool, sets, targets })))
    }

    fn destroy_buffer(&mut self, buffer: Buffer) {
        let Some(entry) = self.buffers.remove(buffer.0) else { return };
        for raw in entry.copies {
            self.cancel(|to| matches!(to, UploadTarget::Buffer(b) if *b == raw.buffer));
            self.retire(Garbage::Buffer(raw));
        }
    }

    fn destroy_texture(&mut self, texture: Texture) {
        let Some(entry) = self.textures.remove(texture.0) else { return };
        self.cancel(|to| matches!(to, UploadTarget::Texture(i, _) if *i == entry.image));
        self.retire(Garbage::Texture(entry));
    }

    fn destroy_bindings(&mut self, bindings: Bindings) {
        if let Some(entry) = self.bindings.remove(bindings.0) {
            self.retire(Garbage::Sets(entry.pool, entry.sets));
        }
    }

    fn begin(&mut self) -> Result<()> {
        let slot = self.slot();
        if self.frames[slot].submitted {
            let fence = [self.frames[slot].fence];
            // SAFETY: the fence was handed to a submission.
            unsafe {
                self.device.wait_for_fences(&fence, true, u64::MAX)?;
                self.device.reset_fences(&fence)?;
            }
            self.frames[slot].submitted = false;
        }
        for garbage in std::mem::take(&mut self.frames[slot].garbage) {
            self.free(garbage);
        }
        Ok(())
    }

    fn submit(&mut self, passes: &[Pass]) -> Result<()> {
        self.run(|vulkan| passes.iter().try_for_each(|pass| vulkan.record_pass(pass)))
    }

    fn wait(&mut self) -> Result<()> {
        // SAFETY: the device is alive, and one thread owns its queue.
        unsafe { self.device.device_wait_idle() }.map_err(Error::from)
    }

    fn read_texture(&mut self, texture: Texture) -> Result<Vec<u8>> {
        let entry = self.textures.get(texture.0).ok_or_else(|| missing("texture"))?;
        let [width, height] = entry.size;
        let (row, rows) = entry.format.rows(width, height);
        let size = u64::from(row) * u64::from(rows);
        let image = entry.image;
        let mut raw =
            self.raw_buffer(size, vk::BufferUsageFlags::TRANSFER_DST, MemoryLocation::GpuToCpu)?;
        self.begin()?;
        let target = raw.buffer;
        self.run(|vulkan| {
            vulkan.transition(texture, COPY_FROM, true)?;
            let region = vk::BufferImageCopy::default()
                .image_subresource(
                    vk::ImageSubresourceLayers::default()
                        .aspect_mask(vk::ImageAspectFlags::COLOR)
                        .layer_count(1),
                )
                .image_extent(vk::Extent3D { width, height, depth: 1 });
            let read = vk::MemoryBarrier2::default()
                .src_stage_mask(vk::PipelineStageFlags2::COPY)
                .src_access_mask(vk::AccessFlags2::TRANSFER_WRITE)
                .dst_stage_mask(vk::PipelineStageFlags2::HOST)
                .dst_access_mask(vk::AccessFlags2::HOST_READ);
            let commands = vulkan.frames[vulkan.slot()].commands;
            // SAFETY: the buffer holds the whole image, which `transition` made readable.
            unsafe {
                vulkan.device.cmd_copy_image_to_buffer(
                    commands,
                    image,
                    COPY_FROM.layout,
                    target,
                    &[region],
                );
                vulkan.device.cmd_pipeline_barrier2(
                    commands,
                    &vk::DependencyInfo::default().memory_barriers(&[read]),
                );
            }
            Ok(())
        })?;
        self.wait()?;
        let mapped = raw.memory.mapped_slice_mut();
        let bytes = mapped.and_then(|m| m.get(..size as usize)).map(<[u8]>::to_vec);
        self.free(Garbage::Buffer(raw));
        bytes.ok_or_else(|| Error::Device("Vulkan memory: buffer is not mapped".into()))
    }

    fn messages(&mut self) -> Vec<String> {
        let text = self.messenger.as_ref().and_then(|m| m.text.lock().ok());
        text.map(|mut text| std::mem::take(&mut *text)).unwrap_or_default()
    }
}

impl Vulkan {
    /// Forgets uploads into a resource that is about to go away.
    fn cancel(&mut self, matches: impl Fn(&UploadTarget) -> bool) {
        let (gone, kept) = std::mem::take(&mut self.uploads)
            .into_iter()
            .partition::<Vec<_>, _>(|upload| matches(&upload.to));
        self.uploads = kept;
        for upload in gone {
            self.free(Garbage::Buffer(upload.source));
        }
    }
}

impl Drop for Vulkan {
    fn drop(&mut self) {
        // Nothing can be done about a failure here; the driver frees the rest with the device.
        let _ = self.wait();
        let mut garbage: Vec<_> =
            self.frames.iter_mut().flat_map(|f| std::mem::take(&mut f.garbage)).collect();
        garbage.extend(
            std::mem::take(&mut self.uploads).into_iter().map(|u| Garbage::Buffer(u.source)),
        );
        garbage.extend(self.buffers.drain().flat_map(|b| b.copies).map(Garbage::Buffer));
        garbage.extend(self.textures.drain().map(Garbage::Texture));
        for item in garbage {
            self.free(item);
        }
        // SAFETY: the device is idle, and everything made from it is destroyed before it.
        unsafe {
            for entry in self.pipelines.drain() {
                self.device.destroy_pipeline(entry.pipeline, None);
                self.device.destroy_pipeline_layout(entry.layout, None);
            }
            for pool in self.descriptor_pools.drain(..) {
                self.device.destroy_descriptor_pool(pool, None);
            }
            for (_, layout) in self.set_layouts.drain() {
                self.device.destroy_descriptor_set_layout(layout, None);
            }
            self.device.destroy_sampler(self.surface_sampler, None);
            for frame in &self.frames {
                self.device.destroy_fence(frame.fence, None);
                self.device.destroy_command_pool(frame.pool, None);
            }
            ManuallyDrop::drop(&mut self.allocator);
            self.device.destroy_device(None);
            if let Some(messenger) = self.messenger.take() {
                messenger.instance.destroy_debug_utils_messenger(messenger.messenger, None);
            }
            self.instance.destroy_instance(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn an_unfinished_driver_search_is_repeated() {
        let answers = Cell::new(0);
        let settled = settled("call", || {
            answers.set(answers.get() + 1);
            if answers.get() < 4 { Err(vk::Result::INCOMPLETE) } else { Ok(answers.get()) }
        });
        assert_eq!(settled.unwrap(), 4);
    }

    #[test]
    fn other_errors_are_returned_at_once_with_the_call() {
        let error = settled::<()>("vkCall", || Err(vk::Result::ERROR_INCOMPATIBLE_DRIVER));
        assert!(error.unwrap_err().to_string().contains("vkCall"));
    }

    #[test]
    fn a_search_that_never_finishes_is_an_error() {
        assert!(settled::<()>("vkCall", || Err(vk::Result::INCOMPLETE)).is_err());
    }
}
