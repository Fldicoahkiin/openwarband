//! The structures of `openwarband.h`.
//!
//! Input structures start with their own size. A program built with an older header passes a
//! smaller one, and the fields it does not know take their defaults.

use std::ffi::{c_char, c_void};

/// 0 for success, or one of the `OPENWARBAND_ERROR_` values. `last_error` has the details.
pub type openwarband_result = u32;
/// Handles are never 0.
pub type openwarband_mesh = u32;
pub type openwarband_texture = u32;
pub type openwarband_material = u32;
pub type openwarband_target = u32;

pub const OPENWARBAND_OK: u32 = 0;
/// A value that was passed cannot be used.
pub const OPENWARBAND_ERROR_INVALID: u32 = 1;
/// The device or the system lacks something.
pub const OPENWARBAND_ERROR_UNSUPPORTED: u32 = 2;
/// A call of the graphics API failed.
pub const OPENWARBAND_ERROR_DEVICE: u32 = 3;
/// The graphics card was reset or removed. Destroy the renderer and start again.
pub const OPENWARBAND_ERROR_LOST: u32 = 4;
/// A file could not be read.
pub const OPENWARBAND_ERROR_FILE: u32 = 5;
/// The call came from another thread than the one that created the renderer.
pub const OPENWARBAND_ERROR_THREAD: u32 = 6;
/// A mistake in the library. The renderer can only be destroyed after it.
pub const OPENWARBAND_ERROR_INTERNAL: u32 = 7;

pub const OPENWARBAND_API_VULKAN: u32 = 0;
pub const OPENWARBAND_API_D3D11: u32 = 1;

/// A discrete card if there is one.
pub const OPENWARBAND_ADAPTER_DEFAULT: u32 = 0;
/// The first whose name contains `adapter_name`.
pub const OPENWARBAND_ADAPTER_NAMED: u32 = 1;
/// The one with `adapter_luid`. Sharing a target needs both devices on the same adapter.
pub const OPENWARBAND_ADAPTER_LUID: u32 = 2;
/// Microsoft's software rasteriser. Direct3D 11 only.
pub const OPENWARBAND_ADAPTER_SOFTWARE: u32 = 3;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct openwarband_options {
    pub struct_size: u32,
    /// OPENWARBAND_API_
    pub api: u32,
    /// OPENWARBAND_ADAPTER_
    pub adapter: u32,
    /// UTF-8
    pub adapter_name: *const c_char,
    /// The bytes of a Windows LUID, low part first.
    pub adapter_luid: u64,
    /// 1 to 16
    pub anisotropy: u32,
    /// Not 0 to turn on the API's validation layer, if it is installed.
    pub validation: u32,
    /// Not 0 to make the same frame the same picture from the first one on. Without it, Direct3D 11
    /// drivers improve shaders while they are in use, which may change the last bit of a pixel. Takes
    /// the calling thread about 1.4 times as long. Vulkan is always like that. Since version 1.1.
    pub steady: u32,
    /// 0. Room for later. Since version 1.1.
    pub reserved: u32,
}

/// UTF-8 that ends with a 0.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct openwarband_name {
    pub text: [c_char; 128],
}

/// Text in these fields is UTF-8 and ends with a 0.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct openwarband_adapter {
    pub name: [c_char; 128],
    /// Vulkan version or Direct3D feature level.
    pub version: [c_char; 64],
    pub driver: [c_char; 128],
    /// 0 if the system has none.
    pub luid: u64,
    /// OPENWARBAND_API_
    pub api: u32,
    pub validation: u32,
    pub ray_query: u32,
    pub mesh_shader: u32,
    pub draw_indirect_count: u32,
}

/// Three rows of a transform for column vectors. The fourth number of a row is the translation.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct openwarband_affine {
    pub rows: [[f32; 4]; 3],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct openwarband_vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    /// xyz along increasing u. w is the sign that makes cross(normal, tangent) * w point towards
    /// increasing v. All zero leaves normal maps out.
    pub tangent: [f32; 4],
    /// Origin at the top left of the image.
    pub uv: [f32; 2],
    /// Red, green, blue in sRGB, and linear alpha.
    pub color: [u8; 4],
    /// Positions in the joints of the draw.
    pub joints: [u16; 4],
    /// All zero for a mesh without a skeleton.
    pub weights: [f32; 4],
}

/// Triangles, counter-clockwise seen from the front.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct openwarband_mesh_data {
    pub struct_size: u32,
    /// sizeof(openwarband_vertex)
    pub vertex_size: u32,
    pub vertices: *const openwarband_vertex,
    pub indices: *const c_void,
    pub vertex_count: u32,
    pub index_count: u32,
    /// 2 or 4 bytes
    pub index_size: u32,
    /// Not 0 to replace the vertices later with `update_mesh`.
    pub dynamic: u32,
}

/// `path`, UTF-8, names a DDS file.
pub const OPENWARBAND_TEXTURE_FILE: u32 = 0;
/// `data` holds a DDS file.
pub const OPENWARBAND_TEXTURE_DDS: u32 = 1;
/// `levels` holds pixels, or blocks of pixels, for each mip level.
pub const OPENWARBAND_TEXTURE_PIXELS: u32 = 2;

/// sRGB colour.
pub const OPENWARBAND_USE_COLOR: u32 = 0;
/// Numbers, such as normals.
pub const OPENWARBAND_USE_DATA: u32 = 1;

pub const OPENWARBAND_PIXELS_RGBA8: u32 = 0;
/// DXT1
pub const OPENWARBAND_PIXELS_BC1: u32 = 1;
/// DXT3
pub const OPENWARBAND_PIXELS_BC2: u32 = 2;
/// DXT5
pub const OPENWARBAND_PIXELS_BC3: u32 = 3;
/// Four half floats, linear. Since version 1.1.
pub const OPENWARBAND_PIXELS_RGBA16F: u32 = 4;

/// Tightly packed rows.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct openwarband_level {
    pub data: *const c_void,
    pub size: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct openwarband_texture_data {
    pub struct_size: u32,
    /// OPENWARBAND_TEXTURE_
    pub source: u32,
    /// OPENWARBAND_USE_
    pub usage: u32,
    /// OPENWARBAND_PIXELS_
    pub format: u32,
    pub path: *const c_char,
    pub data: *const c_void,
    pub data_size: u64,
    pub width: u32,
    pub height: u32,
    /// Largest first.
    pub levels: *const openwarband_level,
    pub level_count: u32,
}

pub const OPENWARBAND_ALPHA_OPAQUE: u32 = 0;
/// Leaves out pixels with less alpha than `cutoff`.
pub const OPENWARBAND_ALPHA_MASK: u32 = 1;
/// Covers what is behind it by its alpha.
pub const OPENWARBAND_ALPHA_BLEND: u32 = 2;
/// Adds its colour, scaled by alpha, to what is behind it. Mirrors nothing.
pub const OPENWARBAND_ALPHA_ADD: u32 = 3;
/// Multiplies what is behind it with its colour, as far as alpha says. Takes no light.
pub const OPENWARBAND_ALPHA_MULTIPLY: u32 = 4;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct openwarband_material_data {
    pub struct_size: u32,
    /// Textures, or 0 for none. The normal map is in tangent space, green towards increasing v.
    pub base_color: openwarband_texture,
    pub normal: openwarband_texture,
    /// Multiplied with `reflectance`.
    pub specular: openwarband_texture,
    /// Linear, multiplied with the texture.
    pub color: [f32; 4],
    /// Share of light reflected straight back, per colour. About 0.04 for anything but metal.
    pub reflectance: [f32; 3],
    /// Most that the product of `reflectance` and `specular` may come to in any colour. Steel
    /// reflects about 0.6 and silver 0.95.
    pub reflectance_limit: f32,
    /// 0 for a mirror, to 1. The square of it is the width of the GGX distribution.
    pub roughness: f32,
    /// OPENWARBAND_ALPHA_
    pub alpha: u32,
    pub cutoff: f32,
    /// Not 0 to show the colour as it is, without light or shadow.
    pub unlit: u32,
    pub two_sided: u32,
    /// For transparent surfaces: not 0 to hide what is drawn behind them later.
    pub writes_depth: u32,
    pub casts_shadow: u32,
    /// What lies over the surface in places, such as a path on grass. Since version 1.1.
    pub cover: openwarband_cover,
    /// Not 0 to be as bright in the shadow of others as in the sun. Since version 1.1.
    pub ignores_shadows: u32,
    /// Share of light that the metal in the surface reflects straight back, per colour. It also takes
    /// the colour of the vertices and of the draw. With metal, `specular` is multiplied with this
    /// instead of `reflectance`, and its alpha with `metal_share`. Since version 1.1.
    pub metal: [f32; 3],
    /// How much of the surface is metal, from 0 to 1. The rest has `reflectance`. Since version 1.1.
    pub metal_share: f32,
}

/// A surface over that of a material.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct openwarband_cover_surface {
    /// 0 leaves the surface out.
    pub base_color: openwarband_texture,
    /// 0 for none
    pub normal: openwarband_texture,
    /// Linear, multiplied with the texture.
    pub color: [f32; 3],
    /// Times that its textures repeat while those of the material repeat once.
    pub repeat: f32,
}

/// Up to three surfaces over that of a material. A mask says how much there is of each.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct openwarband_cover {
    /// Red is the first surface, green the second, blue the third. A later one lies over an earlier
    /// one. The edge of the image goes on beyond it. 0 for no cover.
    pub mask: openwarband_texture,
    /// From the mesh's texture coordinates to those of the mask: multiplied, then added.
    pub mask_scale: [f32; 2],
    pub mask_offset: [f32; 2],
    pub surfaces: [openwarband_cover_surface; 3],
}

/// Display colour, sRGB encoded.
pub const OPENWARBAND_TARGET_RGBA8: u32 = 0;
/// The same with red and blue swapped: DXGI_FORMAT_B8G8R8A8_UNORM.
pub const OPENWARBAND_TARGET_BGRA8: u32 = 1;
/// Linear radiance, without exposure or tone curve: DXGI_FORMAT_R16G16B16A16_FLOAT.
pub const OPENWARBAND_TARGET_RGBA16F: u32 = 2;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct openwarband_target_data {
    pub struct_size: u32,
    pub width: u32,
    pub height: u32,
    /// OPENWARBAND_TARGET_
    pub format: u32,
    /// Not 0 to let other devices open it by `shared_handle`. Direct3D 11 only.
    pub shared: u32,
}

/// Right-handed. The six distances describe the frustum as seen at the near plane, so it may be
/// off-centre.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct openwarband_camera {
    pub position: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub forward: [f32; 3],
    pub left_edge: f32,
    pub right_edge: f32,
    pub bottom_edge: f32,
    pub top_edge: f32,
    pub near_plane: f32,
    pub far_plane: f32,
}

/// `place` points towards the light, `color` is irradiance.
pub const OPENWARBAND_LIGHT_DIRECTIONAL: u32 = 0;
/// `place` is the position, `color` is intensity.
pub const OPENWARBAND_LIGHT_POINT: u32 = 1;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct openwarband_light {
    /// OPENWARBAND_LIGHT_
    pub kind: u32,
    pub place: [f32; 3],
    pub color: [f32; 3],
    /// Distance in metres at which a point light has faded out.
    pub range: f32,
    /// Used for the first directional light where it is not 0.
    pub casts_shadow: u32,
}

/// A panorama of the sky, twice as wide as it is high. The middle of the image is towards +Y, and
/// its right half towards +X. The top row is straight up.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct openwarband_sky_map {
    /// 0 for none
    pub texture: openwarband_texture,
    /// Radiance of a white texel, as it is seen.
    pub strength: [f32; 3],
    /// Radians, counter-clockwise seen from above.
    pub turn: f32,
    /// Not 0 to show it where nothing is drawn, in place of `background`.
    pub visible: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct openwarband_shadows {
    /// Metres from the camera.
    pub distance: f32,
    /// 1 to 4
    pub cascades: u32,
    /// Side of each cascade's depth map in texels.
    pub resolution: u32,
    /// 0 splits the distance evenly, 1 by a constant ratio.
    pub split: f32,
    /// Metres over which a shadow's edge fades.
    pub softness: f32,
}

/// Parts of the picture that can be left out one by one, with 0.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct openwarband_effects {
    pub normal_maps: u32,
    /// Highlights and reflections.
    pub specular: u32,
    pub shadows: u32,
    pub ambient_occlusion: u32,
    /// Off for frames without `previous_transforms`.
    pub temporal_antialiasing: u32,
    pub shadow_settings: openwarband_shadows,
    /// Metres within which a surface keeps ambient light from another.
    pub occlusion_radius: f32,
    /// 0 for no occlusion, 1 for the computed amount.
    pub occlusion_strength: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct openwarband_draw {
    pub mesh: openwarband_mesh,
    pub material: openwarband_material,
    pub transform: openwarband_affine,
    /// Linear, multiplied with the material and the vertex colour.
    pub color: [f32; 4],
    /// Part of the frame's joints. A count of 0 draws the mesh as it is.
    pub first_joint: u32,
    pub joint_count: u32,
    pub uv_offset: [f32; 2],
}

/// Light that is too bright for the display is cut off.
pub const OPENWARBAND_TONE_NONE: u32 = 0;
/// Khronos PBR Neutral. Colours stay as they are up to the brightest ones.
pub const OPENWARBAND_TONE_NEUTRAL: u32 = 1;
/// x / (1 + x) for each colour, or x * (1 + x / white^2) / (1 + x). Bright colours turn pale, as on
/// film. Since version 1.1.
pub const OPENWARBAND_TONE_FILM: u32 = 2;

/// Transparent draws by the distance of their origins, far to near.
pub const OPENWARBAND_ORDER_FAR_TO_NEAR: u32 = 0;
/// Transparent draws as they come.
pub const OPENWARBAND_ORDER_AS_GIVEN: u32 = 1;

/// Everything about one image. Colours are linear.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct openwarband_frame {
    pub struct_size: u32,
    /// Goes up by one from frame to frame.
    pub index: u32,
    /// Seconds
    pub time: f32,
    pub camera: openwarband_camera,
    /// Ambient radiance from straight up and straight down.
    pub sky: [f32; 3],
    pub ground: [f32; 3],
    /// Adds its light to `sky` and `ground`.
    pub sky_map: openwarband_sky_map,
    pub fog_color: [f32; 3],
    /// Per metre. The share of light that gets through is exp(-density * distance).
    pub fog_density: f32,
    pub background: [f32; 4],
    pub exposure: f32,
    /// OPENWARBAND_TONE_
    pub tone_curve: u32,
    pub effects: openwarband_effects,
    /// OPENWARBAND_ORDER_
    pub order: u32,
    pub light_count: u32,
    pub joint_count: u32,
    pub draw_count: u32,
    /// sizeof(openwarband_draw)
    pub draw_size: u32,
    pub lights: *const openwarband_light,
    /// Joint matrices of every skeleton, one after another, from the mesh's bind pose to the
    /// skeleton's space.
    pub joints: *const openwarband_affine,
    pub draws: *const openwarband_draw,
    /// The transform of each draw in the frame before. NULL for the first frame and after a cut.
    pub previous_transforms: *const openwarband_affine,
    /// The joints in the frame before. Needed next to `previous_transforms` if there are joints.
    pub previous_joints: *const openwarband_affine,
    /// Radiance of a white texel of the sky map as it lights the scene. Negative for the same as
    /// `sky_map.strength`. Since version 1.1.
    pub sky_light: [f32; 3],
    /// Not 0 to leave out opaque draws that others hide. The picture stays the same. Since version
    /// 1.1.
    pub occlusion_culling: u32,
    /// Share of the light above white that is added around it. 0 for none. Since version 1.2, as are
    /// the rest: frames of older versions look as they did.
    pub bloom_strength: f32,
    /// How much more of it goes far than near, from 0 for a narrow rim to 4 for a haze.
    pub bloom_spread: f32,
    /// Above 1, what is brighter than middle grey gets brighter, and what is darker gets darker.
    pub contrast: f32,
    /// 0 for grey, and above 1 for stronger colours.
    pub saturation: f32,
    /// The light that OPENWARBAND_TONE_FILM shows as white. 0 for none, so that nothing gets all the way.
    pub white: f32,
    /// Not 0 for an eye that gets used to dark and to bright places. `previous_transforms` tells that
    /// there was no cut.
    pub adaptation: u32,
    /// Nothing changes while the mean brightness of a picture lies between these two. Counted in steps
    /// of twice as much light, after the exposure, with white at 0.
    pub adaptation_dark: f32,
    pub adaptation_bright: f32,
    /// Seconds after which a third of the way to a brighter place is left. To a darker one it takes
    /// three times as long.
    pub adaptation_seconds: f32,
    /// 0. Room for later.
    pub reserved: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct openwarband_cascade {
    /// Distances along the camera's forward axis.
    pub start: f32,
    pub end: f32,
    /// Width of a texel in metres.
    pub texel: f32,
    /// World to the clip space of the map, by columns.
    pub view_projection: [f32; 16],
}

/// What a frame came to.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct openwarband_report {
    /// Set it before the call. Only as much as this is written.
    pub struct_size: u32,
    pub draws: u32,
    /// Draws that the camera or a light can see.
    pub visible: u32,
    pub joints: u32,
    pub calls: u32,
    /// Milliseconds that `render` worked on the calling thread.
    pub cpu: f32,
    /// Milliseconds that `render` waited for the graphics card before that.
    pub waited: f32,
    pub cascade_count: u32,
    pub cascades: [openwarband_cascade; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct openwarband_pass_time {
    pub name: [c_char; 32],
    pub milliseconds: f32,
}

/// The picture, in the target's format.
pub const OPENWARBAND_LAYER_PICTURE: u32 = 0;
/// One float: 1 at the near plane, 0 at the far plane and where nothing is drawn.
pub const OPENWARBAND_LAYER_DEPTH: u32 = 1;
/// Two half floats: how far a point has moved since the frame before, right and down, in shares of
/// the picture's width and height.
pub const OPENWARBAND_LAYER_MOTION: u32 = 2;
/// Four bytes: the first is the share of ambient light that arrives.
pub const OPENWARBAND_LAYER_AMBIENT_OCCLUSION: u32 = 3;
