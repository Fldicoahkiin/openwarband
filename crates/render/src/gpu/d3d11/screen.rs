//! Shows targets in a window.

use super::{Direct3d11, Texture, missing};
use crate::{
    Error, Result,
    gpu::{Screen, ScreenDesc, Shown},
};
use raw_window_handle::RawWindowHandle;
use windows::{
    Win32::{
        Foundation::{DXGI_STATUS_OCCLUDED, HWND},
        Graphics::{
            Direct3D11::ID3D11Texture2D,
            Dxgi::{Common::*, *},
        },
    },
    core::{BOOL, Interface},
};

pub(super) struct ScreenEntry {
    chain: IDXGISwapChain1,
    size: [u32; 2],
    synced: bool,
    /// Pictures need not wait for the screen, if they are told so.
    tearing: bool,
    /// A picture is in the chain that the window could not take yet.
    full: bool,
}

impl ScreenEntry {
    pub(super) fn set_synced(&mut self, synced: bool) {
        self.synced = synced;
    }

    fn flags(&self) -> DXGI_SWAP_CHAIN_FLAG {
        if self.tearing { DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING } else { DXGI_SWAP_CHAIN_FLAG(0) }
    }
}

impl Direct3d11 {
    pub(super) fn make_screen(&mut self, desc: &ScreenDesc) -> Result<Screen> {
        let RawWindowHandle::Win32(window) = desc.window else {
            return Err(Error::Invalid("the window is none of Windows".into()));
        };
        let window = HWND(window.hwnd.get() as *mut _);
        // SAFETY: the caller of `Renderer::create_screen` keeps the window alive, and out
        // parameters are valid for their calls.
        unsafe {
            let adapter = self.device.cast::<IDXGIDevice>()?.GetAdapter()?;
            let factory: IDXGIFactory2 = adapter.GetParent()?;
            let mut allowed = BOOL(0);
            let asked = factory.cast::<IDXGIFactory5>().and_then(|factory| {
                factory.CheckFeatureSupport(
                    DXGI_FEATURE_PRESENT_ALLOW_TEARING,
                    (&raw mut allowed).cast(),
                    size_of::<BOOL>() as u32,
                )
            });
            let tearing = asked.is_ok() && allowed.as_bool();
            let [width, height] = desc.size;
            let flags = if tearing { DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING.0 as u32 } else { 0 };
            let info = DXGI_SWAP_CHAIN_DESC1 {
                Width: width,
                Height: height,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 3,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                Flags: flags,
                ..Default::default()
            };
            let chain = factory.CreateSwapChainForHwnd(&self.device, window, &info, None, None)?;
            // The program decides what Alt and Enter do.
            factory.MakeWindowAssociation(window, DXGI_MWA_NO_ALT_ENTER)?;
            let entry =
                ScreenEntry { chain, size: desc.size, synced: desc.synced, tearing, full: false };
            Ok(Screen(self.screens.insert(entry)))
        }
    }

    pub(super) fn show_texture(
        &mut self,
        screen: Screen,
        texture: Texture,
        waits: bool,
    ) -> Result<Shown> {
        let picture = self.textures.get(texture.0).ok_or_else(|| missing("texture"))?;
        let entry = self.screens.get_mut(screen.0).ok_or_else(|| missing("screen"))?;
        // SAFETY: both images have the same size and format, and nothing else holds the buffers of
        // the chain when they are resized.
        unsafe {
            if entry.size != picture.size {
                let [width, height] = picture.size;
                let format = DXGI_FORMAT_B8G8R8A8_UNORM;
                entry.chain.ResizeBuffers(3, width, height, format, entry.flags())?;
                entry.size = picture.size;
                entry.full = false;
            }
            if waits || !entry.full {
                let onto: ID3D11Texture2D = entry.chain.GetBuffer(0)?;
                self.context.CopyResource(&onto, &picture.texture);
            }
            let mut flags = if entry.tearing && !entry.synced {
                DXGI_PRESENT_ALLOW_TEARING
            } else {
                DXGI_PRESENT(0)
            };
            if !waits {
                flags |= DXGI_PRESENT_DO_NOT_WAIT;
            }
            let shown = entry.chain.Present(u32::from(entry.synced), flags);
            entry.full = shown == DXGI_ERROR_WAS_STILL_DRAWING;
            Ok(match shown {
                _ if entry.full => Shown::Later,
                DXGI_STATUS_OCCLUDED => Shown::Hidden,
                shown => shown.ok().map(|()| Shown::Yes)?,
            })
        }
    }
}
