//! Shows targets in a window.
//!
//! A picture is copied into the next image of the window's swapchain. The copy has command buffers
//! and fences of its own, so that it does not take a place among the frames.

use super::{Access, COPY_FROM, Texture, UNUSED, Vulkan, failed, image_barrier, missing, settled};
use crate::{
    Error, Result,
    gpu::{Screen, ScreenDesc, Shown},
};
use ash::{khr, vk};
use std::ffi::{CStr, c_char};

/// Copies on their way at the same time.
const COPIES: usize = 2;

/// The rest of the instance extensions differs from system to system.
const WANTED: [&CStr; 6] = [
    khr::surface::NAME,
    khr::win32_surface::NAME,
    khr::xlib_surface::NAME,
    khr::xcb_surface::NAME,
    khr::wayland_surface::NAME,
    ash::ext::metal_surface::NAME,
];

/// What an instance needs to show anything, as far as it is there.
pub(super) fn extensions(available: &[vk::ExtensionProperties]) -> Vec<*const c_char> {
    let there = |name: &&CStr| available.iter().any(|e| e.extension_name_as_c_str() == Ok(name));
    WANTED.iter().filter(|name| there(name)).map(|name| name.as_ptr()).collect()
}

/// Whether the loader knows windows at all.
pub(super) fn supported(entry: &ash::Entry) -> bool {
    // SAFETY: plain enumeration.
    let available = unsafe { entry.enumerate_instance_extension_properties(None) };
    available.is_ok_and(|list| extensions(&list).len() > 1)
}

struct Copy {
    pool: vk::CommandPool,
    commands: vk::CommandBuffer,
    /// Signalled when the copy has finished.
    fence: vk::Fence,
    /// Signalled when the image from the swapchain may be written.
    acquired: vk::Semaphore,
    submitted: bool,
}

pub(super) struct ScreenEntry {
    surface: vk::SurfaceKHR,
    swapchain: vk::SwapchainKHR,
    images: Vec<vk::Image>,
    /// For each image, signalled when the copy into it has finished.
    written: Vec<vk::Semaphore>,
    copies: Vec<Copy>,
    /// What was shown last.
    from: vk::Image,
    count: usize,
    /// Of the pictures that the swapchain was made for, and of its images.
    asked: [u32; 2],
    size: [u32; 2],
    synced: bool,
}

const SHOWN: Access = Access {
    layout: vk::ImageLayout::PRESENT_SRC_KHR,
    stage: vk::PipelineStageFlags2::NONE,
    access: vk::AccessFlags2::NONE,
};
const BLIT_TO: Access = Access {
    layout: vk::ImageLayout::TRANSFER_DST_OPTIMAL,
    stage: vk::PipelineStageFlags2::ALL_TRANSFER,
    access: vk::AccessFlags2::TRANSFER_WRITE,
};
const BLIT_FROM: Access = Access {
    layout: COPY_FROM.layout,
    stage: vk::PipelineStageFlags2::ALL_TRANSFER,
    access: vk::AccessFlags2::TRANSFER_READ,
};

/// The functions for windows, on a device that has them.
pub(super) struct Presenter {
    pub physical: vk::PhysicalDevice,
    pub family: u32,
    pub surfaces: khr::surface::Instance,
    pub swapchains: khr::swapchain::Device,
}

impl ScreenEntry {
    pub(super) fn set_synced(&mut self, synced: bool) {
        if self.synced != synced {
            // The next picture makes a new chain.
            (self.synced, self.asked) = (synced, [0; 2]);
        }
    }
}

impl Vulkan {
    fn presenter(&self) -> Result<&Presenter> {
        let none = || Error::Unsupported("windows with this Vulkan driver".into());
        self.presenter.as_ref().ok_or_else(none)
    }

    pub(super) fn make_screen(&mut self, desc: &ScreenDesc) -> Result<Screen> {
        self.presenter()?;
        // SAFETY: the caller of `Renderer::create_screen` keeps the window alive.
        let surface = unsafe {
            ash_window::create_surface(&self.entry, &self.instance, desc.display, desc.window, None)
        }
        .map_err(failed("vkCreateSurface"))?;
        let mut entry = ScreenEntry {
            surface,
            swapchain: vk::SwapchainKHR::null(),
            images: vec![],
            written: vec![],
            copies: vec![],
            from: vk::Image::null(),
            count: 0,
            asked: [0; 2],
            size: [0; 2],
            synced: desc.synced,
        };
        match self.fill_screen(&mut entry, desc.size) {
            Ok(()) => Ok(Screen(self.screens.insert(Some(entry)))),
            Err(error) => {
                self.free_screen(entry);
                Err(error)
            }
        }
    }

    fn fill_screen(&mut self, entry: &mut ScreenEntry, size: [u32; 2]) -> Result<()> {
        // SAFETY: the surface and the device are alive, and create infos live through their calls.
        unsafe {
            let Presenter { physical, family, surfaces, .. } = self.presenter()?;
            let shown =
                surfaces.get_physical_device_surface_support(*physical, *family, entry.surface)?;
            if !shown {
                return Err(Error::Unsupported("windows on the queue that draws".into()));
            }
            for _ in 0..COPIES {
                let info = vk::CommandPoolCreateInfo::default().queue_family_index(*family);
                let pool = self.device.create_command_pool(&info, None)?;
                entry.copies.push(Copy {
                    pool,
                    commands: vk::CommandBuffer::null(),
                    fence: vk::Fence::null(),
                    acquired: vk::Semaphore::null(),
                    submitted: false,
                });
            }
            for copy in &mut entry.copies {
                let info = vk::CommandBufferAllocateInfo::default()
                    .command_pool(copy.pool)
                    .command_buffer_count(1);
                copy.commands = self.device.allocate_command_buffers(&info)?[0];
                copy.fence = self.device.create_fence(&vk::FenceCreateInfo::default(), None)?;
                copy.acquired =
                    self.device.create_semaphore(&vk::SemaphoreCreateInfo::default(), None)?;
            }
        }
        self.fit_screen(entry, size)
    }

    /// Makes the swapchain anew for the window as it is now. A window without an area has none.
    fn fit_screen(&self, entry: &mut ScreenEntry, size: [u32; 2]) -> Result<()> {
        let Presenter { physical, surfaces, swapchains, .. } = self.presenter()?;
        // SAFETY: as above, and nothing uses the old swapchain once the device is idle.
        unsafe {
            self.device.device_wait_idle()?;
            let able =
                surfaces.get_physical_device_surface_capabilities(*physical, entry.surface)?;
            let extent = if able.current_extent.width == u32::MAX {
                let (low, high) = (able.min_image_extent, able.max_image_extent);
                vk::Extent2D {
                    width: size[0].clamp(low.width, high.width),
                    height: size[1].clamp(low.height, high.height),
                }
            } else {
                able.current_extent
            };
            let old = std::mem::take(&mut entry.swapchain);
            entry.images.clear();
            for semaphore in entry.written.drain(..) {
                self.device.destroy_semaphore(semaphore, None);
            }
            (entry.asked, entry.size) = (size, [extent.width, extent.height]);
            let created = if extent.width == 0 || extent.height == 0 {
                Ok(vk::SwapchainKHR::null())
            } else {
                self.swapchain(entry, &able, extent, old)
            };
            swapchains.destroy_swapchain(old, None);
            entry.swapchain = created?;
            if entry.swapchain != vk::SwapchainKHR::null() {
                let swapchain = entry.swapchain;
                entry.images = settled("vkGetSwapchainImagesKHR", || {
                    swapchains.get_swapchain_images(swapchain)
                })?;
                for _ in &entry.images {
                    let info = vk::SemaphoreCreateInfo::default();
                    entry.written.push(self.device.create_semaphore(&info, None)?);
                }
            }
        }
        Ok(())
    }

    fn swapchain(
        &self,
        entry: &ScreenEntry,
        able: &vk::SurfaceCapabilitiesKHR,
        extent: vk::Extent2D,
        old: vk::SwapchainKHR,
    ) -> Result<vk::SwapchainKHR> {
        let Presenter { physical, surfaces, swapchains, .. } = self.presenter()?;
        // SAFETY: as above.
        let (formats, modes) = unsafe {
            (
                settled("vkGetPhysicalDeviceSurfaceFormatsKHR", || {
                    surfaces.get_physical_device_surface_formats(*physical, entry.surface)
                })?,
                settled("vkGetPhysicalDeviceSurfacePresentModesKHR", || {
                    surfaces.get_physical_device_surface_present_modes(*physical, entry.surface)
                })?,
            )
        };
        // Targets hold sRGB values already, so the images must not convert them once more.
        let plain = |f: &&vk::SurfaceFormatKHR| {
            matches!(f.format, vk::Format::B8G8R8A8_UNORM | vk::Format::R8G8B8A8_UNORM)
                && f.color_space == vk::ColorSpaceKHR::SRGB_NONLINEAR
        };
        let format = formats
            .iter()
            .find(plain)
            .ok_or_else(|| Error::Unsupported("windows with eight bits for a colour".into()))?;
        let mode = if entry.synced {
            vk::PresentModeKHR::FIFO
        } else {
            // Always there is only the first of these.
            [vk::PresentModeKHR::IMMEDIATE, vk::PresentModeKHR::MAILBOX]
                .into_iter()
                .find(|mode| modes.contains(mode))
                .unwrap_or(vk::PresentModeKHR::FIFO)
        };
        let most = if able.max_image_count == 0 { u32::MAX } else { able.max_image_count };
        let alpha = [
            vk::CompositeAlphaFlagsKHR::OPAQUE,
            vk::CompositeAlphaFlagsKHR::INHERIT,
            vk::CompositeAlphaFlagsKHR::PRE_MULTIPLIED,
            vk::CompositeAlphaFlagsKHR::POST_MULTIPLIED,
        ]
        .into_iter()
        .find(|alpha| able.supported_composite_alpha.contains(*alpha))
        .unwrap_or(vk::CompositeAlphaFlagsKHR::OPAQUE);
        let info = vk::SwapchainCreateInfoKHR::default()
            .surface(entry.surface)
            .min_image_count((able.min_image_count + 1).min(most))
            .image_format(format.format)
            .image_color_space(format.color_space)
            .image_extent(extent)
            .image_array_layers(1)
            .image_usage(vk::ImageUsageFlags::TRANSFER_DST)
            .image_sharing_mode(vk::SharingMode::EXCLUSIVE)
            .pre_transform(able.current_transform)
            .composite_alpha(alpha)
            .present_mode(mode)
            .clipped(true)
            .old_swapchain(old);
        // SAFETY: as above.
        unsafe { swapchains.create_swapchain(&info, None) }.map_err(failed("vkCreateSwapchainKHR"))
    }

    pub(super) fn show_texture(
        &mut self,
        screen: Screen,
        texture: Texture,
        waits: bool,
    ) -> Result<Shown> {
        let entry = self.screens.get_mut(screen.0).and_then(Option::take);
        let mut entry = entry.ok_or_else(|| missing("screen"))?;
        let result = self.copy_to_screen(&mut entry, texture, waits);
        if let Some(place) = self.screens.get_mut(screen.0) {
            *place = Some(entry);
        }
        result
    }

    fn copy_to_screen(
        &mut self,
        entry: &mut ScreenEntry,
        texture: Texture,
        waits: bool,
    ) -> Result<Shown> {
        let patience = if waits { u64::MAX } else { 0 };
        let picture = self.textures.get(texture.0).ok_or_else(|| missing("texture"))?;
        let (image, size, last) = (picture.image, picture.size, picture.last);
        if entry.asked != size || entry.swapchain == vk::SwapchainKHR::null() {
            self.fit_screen(entry, size)?;
        }
        let which = entry.count % COPIES;
        let (swapchains, device) = (self.presenter()?.swapchains.clone(), self.device.clone());
        // SAFETY: everything belongs to this device. The fence says when a copy's commands and its
        // semaphore are free again.
        unsafe {
            if entry.copies[which].submitted {
                let fence = [entry.copies[which].fence];
                match device.wait_for_fences(&fence, true, patience) {
                    Err(vk::Result::TIMEOUT) => return Ok(Shown::Later),
                    other => other?,
                }
                device.reset_fences(&fence)?;
                entry.copies[which].submitted = false;
            }
            let copy = &entry.copies[which];
            let (pool, commands, fence, acquired) =
                (copy.pool, copy.commands, copy.fence, copy.acquired);
            let mut index = None;
            for _ in 0..2 {
                if entry.swapchain == vk::SwapchainKHR::null() {
                    return Ok(Shown::Hidden);
                }
                let next = swapchains.acquire_next_image(
                    entry.swapchain,
                    patience,
                    acquired,
                    vk::Fence::null(),
                );
                match next {
                    Ok((next, _)) => {
                        index = Some(next);
                        break;
                    }
                    Err(vk::Result::NOT_READY | vk::Result::TIMEOUT) => return Ok(Shown::Later),
                    // The window has changed.
                    Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => self.fit_screen(entry, size)?,
                    Err(error) => return Err(failed("vkAcquireNextImageKHR")(error)),
                }
            }
            // It keeps changing. The next picture will do.
            let Some(index) = index else { return Ok(Shown::Yes) };
            let onto = entry.images[index as usize];
            let written = entry.written[index as usize];

            device.reset_command_pool(pool, vk::CommandPoolResetFlags::empty())?;
            let info = vk::CommandBufferBeginInfo::default()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
            device.begin_command_buffer(commands, &info)?;
            let color = vk::ImageAspectFlags::COLOR;
            // The first barrier for the window's image waits where the semaphore is waited for.
            let free = Access { stage: BLIT_TO.stage, ..UNUSED };
            let barriers = [
                image_barrier(image, color, last, BLIT_FROM),
                image_barrier(onto, color, free, BLIT_TO),
            ];
            let dependency = vk::DependencyInfo::default().image_memory_barriers(&barriers);
            device.cmd_pipeline_barrier2(commands, &dependency);
            let layers = vk::ImageSubresourceLayers::default().aspect_mask(color).layer_count(1);
            let corners = |[width, height]: [u32; 2]| {
                [vk::Offset3D::default(), vk::Offset3D { x: width as i32, y: height as i32, z: 1 }]
            };
            let region = vk::ImageBlit::default()
                .src_subresource(layers)
                .src_offsets(corners(size))
                .dst_subresource(layers)
                .dst_offsets(corners(entry.size));
            let filter = if size == entry.size { vk::Filter::NEAREST } else { vk::Filter::LINEAR };
            device.cmd_blit_image(
                commands,
                image,
                BLIT_FROM.layout,
                onto,
                BLIT_TO.layout,
                &[region],
                filter,
            );
            let barriers = [image_barrier(onto, color, BLIT_TO, SHOWN)];
            let dependency = vk::DependencyInfo::default().image_memory_barriers(&barriers);
            device.cmd_pipeline_barrier2(commands, &dependency);
            device.end_command_buffer(commands)?;
            if let Some(picture) = self.textures.get_mut(texture.0) {
                picture.last = BLIT_FROM;
            }

            let wait = [vk::SemaphoreSubmitInfo::default()
                .semaphore(acquired)
                .stage_mask(vk::PipelineStageFlags2::ALL_TRANSFER)];
            let signal = [vk::SemaphoreSubmitInfo::default()
                .semaphore(written)
                .stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS)];
            let buffers = [vk::CommandBufferSubmitInfo::default().command_buffer(commands)];
            let submit = vk::SubmitInfo2::default()
                .wait_semaphore_infos(&wait)
                .command_buffer_infos(&buffers)
                .signal_semaphore_infos(&signal);
            device.queue_submit2(self.queue, &[submit], fence)?;
            entry.copies[which].submitted = true;
            entry.from = image;
            entry.count += 1;

            let (chains, indices, waits) = ([entry.swapchain], [index], [written]);
            let present = vk::PresentInfoKHR::default()
                .wait_semaphores(&waits)
                .swapchains(&chains)
                .image_indices(&indices);
            match swapchains.queue_present(self.queue, &present) {
                // Where the window only could be served better, it stays as it is.
                Ok(_) => Ok(Shown::Yes),
                Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {
                    entry.asked = [0; 2];
                    Ok(Shown::Yes)
                }
                Err(error) => Err(failed("vkQueuePresentKHR")(error)),
            }
        }
    }

    /// Waits for copies out of an image that is about to go.
    pub(super) fn finish_screens(&mut self, image: vk::Image) {
        if self.screens.iter().flatten().any(|entry| entry.from == image) {
            // SAFETY: the device is alive. A failure means that it is lost and does nothing more.
            let _ = unsafe { self.device.device_wait_idle() };
        }
    }

    pub(super) fn free_screen(&mut self, entry: ScreenEntry) {
        // SAFETY: the device is idle, and nothing refers to what is destroyed.
        unsafe {
            // Nothing can be done about a failure; what follows is right for a lost device too.
            let _ = self.device.device_wait_idle();
            for copy in entry.copies {
                self.device.destroy_semaphore(copy.acquired, None);
                self.device.destroy_fence(copy.fence, None);
                self.device.destroy_command_pool(copy.pool, None);
            }
            for semaphore in entry.written {
                self.device.destroy_semaphore(semaphore, None);
            }
            if let Some(Presenter { surfaces, swapchains, .. }) = &self.presenter {
                swapchains.destroy_swapchain(entry.swapchain, None);
                surfaces.destroy_surface(entry.surface, None);
            }
        }
    }
}
