// The WSE3 renderer for programs in C and anything that can call it.
//
// Load the library, find wse3_get_api, and call it with WSE3_VERSION:
//
//     HMODULE library = LoadLibraryA("wse3_c.dll");
//     wse3_get_api_function get = (wse3_get_api_function)GetProcAddress(library, "wse3_get_api");
//     const wse3_api *wse3 = get(WSE3_VERSION);
//
// All calls for a renderer come from the thread that created it. The library opens no window, runs
// no message loop and starts no thread. Structures with a struct_size are filled in by the
// default_ functions, or start with { .struct_size = sizeof(...) }. Coordinates are right-handed
// with Z up, in metres. docs/design.md has the rest of the conventions.
//
// Generated from crates/capi/src. Do not edit.

#ifndef WSE3_H
#define WSE3_H

#include <stdint.h>

#ifdef _WIN32
#define WSE3_CALL __cdecl
#else
#define WSE3_CALL
#endif

struct wse3_api;
typedef const struct wse3_api *(WSE3_CALL *wse3_get_api_function)(uint32_t version);
typedef const char *(WSE3_CALL *wse3_build_function)(void);


#define WSE3_OK 0

// A value that was passed cannot be used.
#define WSE3_ERROR_INVALID 1

// The device or the system lacks something.
#define WSE3_ERROR_UNSUPPORTED 2

// A call of the graphics API failed.
#define WSE3_ERROR_DEVICE 3

// The graphics card was reset or removed. Destroy the renderer and start again.
#define WSE3_ERROR_LOST 4

// A file could not be read.
#define WSE3_ERROR_FILE 5

// The call came from another thread than the one that created the renderer.
#define WSE3_ERROR_THREAD 6

// A mistake in the library. The renderer can only be destroyed after it.
#define WSE3_ERROR_INTERNAL 7

#define WSE3_API_VULKAN 0

#define WSE3_API_D3D11 1

// A discrete card if there is one.
#define WSE3_ADAPTER_DEFAULT 0

// The first whose name contains `adapter_name`.
#define WSE3_ADAPTER_NAMED 1

// The one with `adapter_luid`. Sharing a target needs both devices on the same adapter.
#define WSE3_ADAPTER_LUID 2

// Microsoft's software rasteriser. Direct3D 11 only.
#define WSE3_ADAPTER_SOFTWARE 3

// `path`, UTF-8, names a DDS file.
#define WSE3_TEXTURE_FILE 0

// `data` holds a DDS file.
#define WSE3_TEXTURE_DDS 1

// `levels` holds pixels, or blocks of pixels, for each mip level.
#define WSE3_TEXTURE_PIXELS 2

// sRGB colour.
#define WSE3_USE_COLOR 0

// Numbers, such as normals.
#define WSE3_USE_DATA 1

#define WSE3_PIXELS_RGBA8 0

// DXT1
#define WSE3_PIXELS_BC1 1

// DXT3
#define WSE3_PIXELS_BC2 2

// DXT5
#define WSE3_PIXELS_BC3 3

// Four half floats, linear. Since version 1.1.
#define WSE3_PIXELS_RGBA16F 4

#define WSE3_ALPHA_OPAQUE 0

// Leaves out pixels with less alpha than `cutoff`.
#define WSE3_ALPHA_MASK 1

// Covers what is behind it by its alpha.
#define WSE3_ALPHA_BLEND 2

// Adds its colour, scaled by alpha, to what is behind it. Mirrors nothing.
#define WSE3_ALPHA_ADD 3

// Multiplies what is behind it with its colour, as far as alpha says. Takes no light.
#define WSE3_ALPHA_MULTIPLY 4

// Display colour, sRGB encoded.
#define WSE3_TARGET_RGBA8 0

// The same with red and blue swapped: DXGI_FORMAT_B8G8R8A8_UNORM.
#define WSE3_TARGET_BGRA8 1

// Linear radiance, without exposure or tone curve: DXGI_FORMAT_R16G16B16A16_FLOAT.
#define WSE3_TARGET_RGBA16F 2

// `place` points towards the light, `color` is irradiance.
#define WSE3_LIGHT_DIRECTIONAL 0

// `place` is the position, `color` is intensity.
#define WSE3_LIGHT_POINT 1

// Light that is too bright for the display is cut off.
#define WSE3_TONE_NONE 0

// Khronos PBR Neutral. Colours stay as they are up to the brightest ones.
#define WSE3_TONE_NEUTRAL 1

// x / (1 + x) for each colour, or x * (1 + x / white^2) / (1 + x). Bright colours turn pale, as on
// film. Since version 1.1.
#define WSE3_TONE_FILM 2

// Transparent draws by the distance of their origins, far to near.
#define WSE3_ORDER_FAR_TO_NEAR 0

// Transparent draws as they come.
#define WSE3_ORDER_AS_GIVEN 1

// The picture, in the target's format.
#define WSE3_LAYER_PICTURE 0

// One float: 1 at the near plane, 0 at the far plane and where nothing is drawn.
#define WSE3_LAYER_DEPTH 1

// Two half floats: how far a point has moved since the frame before, right and down, in shares of
// the picture's width and height.
#define WSE3_LAYER_MOTION 2

// Four bytes: the first is the share of ambient light that arrives.
#define WSE3_LAYER_AMBIENT_OCCLUSION 3

// Version of the interface: the upper 16 bits change when a program has to be built again, the
// lower 16 when something is added.
#define WSE3_VERSION ((1 << 16) | 2)

// A renderer. All calls for it come from the thread that created it.
typedef struct wse3_renderer wse3_renderer;

// 0 for success, or one of the `WSE3_ERROR_` values. `last_error` has the details.
typedef uint32_t wse3_result;

// UTF-8 that ends with a 0.
typedef struct wse3_name {
  char text[128];
} wse3_name;

typedef struct wse3_options {
  uint32_t struct_size;
  // WSE3_API_
  uint32_t api;
  // WSE3_ADAPTER_
  uint32_t adapter;
  // UTF-8
  const char *adapter_name;
  // The bytes of a Windows LUID, low part first.
  uint64_t adapter_luid;
  // 1 to 16
  uint32_t anisotropy;
  // Not 0 to turn on the API's validation layer, if it is installed.
  uint32_t validation;
  // Not 0 to make the same frame the same picture from the first one on. Without it, Direct3D 11
  // drivers improve shaders while they are in use, which may change the last bit of a pixel. Takes
  // the calling thread about 1.4 times as long. Vulkan is always like that. Since version 1.1.
  uint32_t steady;
  // 0. Room for later. Since version 1.1.
  uint32_t reserved;
} wse3_options;

// Text in these fields is UTF-8 and ends with a 0.
typedef struct wse3_adapter {
  char name[128];
  // Vulkan version or Direct3D feature level.
  char version[64];
  char driver[128];
  // 0 if the system has none.
  uint64_t luid;
  // WSE3_API_
  uint32_t api;
  uint32_t validation;
  uint32_t ray_query;
  uint32_t mesh_shader;
  uint32_t draw_indirect_count;
} wse3_adapter;

typedef struct wse3_vertex {
  float position[3];
  float normal[3];
  // xyz along increasing u. w is the sign that makes cross(normal, tangent) * w point towards
  // increasing v. All zero leaves normal maps out.
  float tangent[4];
  // Origin at the top left of the image.
  float uv[2];
  // Red, green, blue in sRGB, and linear alpha.
  uint8_t color[4];
  // Positions in the joints of the draw.
  uint16_t joints[4];
  // All zero for a mesh without a skeleton.
  float weights[4];
} wse3_vertex;

// Triangles, counter-clockwise seen from the front.
typedef struct wse3_mesh_data {
  uint32_t struct_size;
  // sizeof(wse3_vertex)
  uint32_t vertex_size;
  const struct wse3_vertex *vertices;
  const void *indices;
  uint32_t vertex_count;
  uint32_t index_count;
  // 2 or 4 bytes
  uint32_t index_size;
  // Not 0 to replace the vertices later with `update_mesh`.
  uint32_t dynamic;
} wse3_mesh_data;

// Handles are never 0.
typedef uint32_t wse3_mesh;

// Tightly packed rows.
typedef struct wse3_level {
  const void *data;
  uint64_t size;
} wse3_level;

typedef struct wse3_texture_data {
  uint32_t struct_size;
  // WSE3_TEXTURE_
  uint32_t source;
  // WSE3_USE_
  uint32_t usage;
  // WSE3_PIXELS_
  uint32_t format;
  const char *path;
  const void *data;
  uint64_t data_size;
  uint32_t width;
  uint32_t height;
  // Largest first.
  const struct wse3_level *levels;
  uint32_t level_count;
} wse3_texture_data;

typedef uint32_t wse3_texture;

// A surface over that of a material.
typedef struct wse3_cover_surface {
  // 0 leaves the surface out.
  wse3_texture base_color;
  // 0 for none
  wse3_texture normal;
  // Linear, multiplied with the texture.
  float color[3];
  // Times that its textures repeat while those of the material repeat once.
  float repeat;
} wse3_cover_surface;

// Up to three surfaces over that of a material. A mask says how much there is of each.
typedef struct wse3_cover {
  // Red is the first surface, green the second, blue the third. A later one lies over an earlier
  // one. The edge of the image goes on beyond it. 0 for no cover.
  wse3_texture mask;
  // From the mesh's texture coordinates to those of the mask: multiplied, then added.
  float mask_scale[2];
  float mask_offset[2];
  struct wse3_cover_surface surfaces[3];
} wse3_cover;

typedef struct wse3_material_data {
  uint32_t struct_size;
  // Textures, or 0 for none. The normal map is in tangent space, green towards increasing v.
  wse3_texture base_color;
  wse3_texture normal;
  // Multiplied with `reflectance`.
  wse3_texture specular;
  // Linear, multiplied with the texture.
  float color[4];
  // Share of light reflected straight back, per colour. About 0.04 for anything but metal.
  float reflectance[3];
  // Most that the product of `reflectance` and `specular` may come to in any colour. Steel
  // reflects about 0.6 and silver 0.95.
  float reflectance_limit;
  // 0 for a mirror, to 1. The square of it is the width of the GGX distribution.
  float roughness;
  // WSE3_ALPHA_
  uint32_t alpha;
  float cutoff;
  // Not 0 to show the colour as it is, without light or shadow.
  uint32_t unlit;
  uint32_t two_sided;
  // For transparent surfaces: not 0 to hide what is drawn behind them later.
  uint32_t writes_depth;
  uint32_t casts_shadow;
  // What lies over the surface in places, such as a path on grass. Since version 1.1.
  struct wse3_cover cover;
  // Not 0 to be as bright in the shadow of others as in the sun. Since version 1.1.
  uint32_t ignores_shadows;
  // Share of light that the metal in the surface reflects straight back, per colour. It also takes
  // the colour of the vertices and of the draw. With metal, `specular` is multiplied with this
  // instead of `reflectance`, and its alpha with `metal_share`. Since version 1.1.
  float metal[3];
  // How much of the surface is metal, from 0 to 1. The rest has `reflectance`. Since version 1.1.
  float metal_share;
} wse3_material_data;

typedef uint32_t wse3_material;

typedef struct wse3_target_data {
  uint32_t struct_size;
  uint32_t width;
  uint32_t height;
  // WSE3_TARGET_
  uint32_t format;
  // Not 0 to let other devices open it by `shared_handle`. Direct3D 11 only.
  uint32_t shared;
} wse3_target_data;

typedef uint32_t wse3_target;

// Right-handed. The six distances describe the frustum as seen at the near plane, so it may be
// off-centre.
typedef struct wse3_camera {
  float position[3];
  float right[3];
  float up[3];
  float forward[3];
  float left_edge;
  float right_edge;
  float bottom_edge;
  float top_edge;
  float near_plane;
  float far_plane;
} wse3_camera;

// A panorama of the sky, twice as wide as it is high. The middle of the image is towards +Y, and
// its right half towards +X. The top row is straight up.
typedef struct wse3_sky_map {
  // 0 for none
  wse3_texture texture;
  // Radiance of a white texel, as it is seen.
  float strength[3];
  // Radians, counter-clockwise seen from above.
  float turn;
  // Not 0 to show it where nothing is drawn, in place of `background`.
  uint32_t visible;
} wse3_sky_map;

typedef struct wse3_shadows {
  // Metres from the camera.
  float distance;
  // 1 to 4
  uint32_t cascades;
  // Side of each cascade's depth map in texels.
  uint32_t resolution;
  // 0 splits the distance evenly, 1 by a constant ratio.
  float split;
  // Metres over which a shadow's edge fades.
  float softness;
} wse3_shadows;

// Parts of the picture that can be left out one by one, with 0.
typedef struct wse3_effects {
  uint32_t normal_maps;
  // Highlights and reflections.
  uint32_t specular;
  uint32_t shadows;
  uint32_t ambient_occlusion;
  // Off for frames without `previous_transforms`.
  uint32_t temporal_antialiasing;
  struct wse3_shadows shadow_settings;
  // Metres within which a surface keeps ambient light from another.
  float occlusion_radius;
  // 0 for no occlusion, 1 for the computed amount.
  float occlusion_strength;
} wse3_effects;

typedef struct wse3_light {
  // WSE3_LIGHT_
  uint32_t kind;
  float place[3];
  float color[3];
  // Distance in metres at which a point light has faded out.
  float range;
  // Used for the first directional light where it is not 0.
  uint32_t casts_shadow;
} wse3_light;

// Three rows of a transform for column vectors. The fourth number of a row is the translation.
typedef struct wse3_affine {
  float rows[3][4];
} wse3_affine;

typedef struct wse3_draw {
  wse3_mesh mesh;
  wse3_material material;
  struct wse3_affine transform;
  // Linear, multiplied with the material and the vertex colour.
  float color[4];
  // Part of the frame's joints. A count of 0 draws the mesh as it is.
  uint32_t first_joint;
  uint32_t joint_count;
  float uv_offset[2];
} wse3_draw;

// Everything about one image. Colours are linear.
typedef struct wse3_frame {
  uint32_t struct_size;
  // Goes up by one from frame to frame.
  uint32_t index;
  // Seconds
  float time;
  struct wse3_camera camera;
  // Ambient radiance from straight up and straight down.
  float sky[3];
  float ground[3];
  // Adds its light to `sky` and `ground`.
  struct wse3_sky_map sky_map;
  float fog_color[3];
  // Per metre. The share of light that gets through is exp(-density * distance).
  float fog_density;
  float background[4];
  float exposure;
  // WSE3_TONE_
  uint32_t tone_curve;
  struct wse3_effects effects;
  // WSE3_ORDER_
  uint32_t order;
  uint32_t light_count;
  uint32_t joint_count;
  uint32_t draw_count;
  // sizeof(wse3_draw)
  uint32_t draw_size;
  const struct wse3_light *lights;
  // Joint matrices of every skeleton, one after another, from the mesh's bind pose to the
  // skeleton's space.
  const struct wse3_affine *joints;
  const struct wse3_draw *draws;
  // The transform of each draw in the frame before. NULL for the first frame and after a cut.
  const struct wse3_affine *previous_transforms;
  // The joints in the frame before. Needed next to `previous_transforms` if there are joints.
  const struct wse3_affine *previous_joints;
  // Radiance of a white texel of the sky map as it lights the scene. Negative for the same as
  // `sky_map.strength`. Since version 1.1.
  float sky_light[3];
  // Not 0 to leave out opaque draws that others hide. The picture stays the same. Since version
  // 1.1.
  uint32_t occlusion_culling;
  // Share of the light above white that is added around it. 0 for none. Since version 1.2, as are
  // the rest: frames of older versions look as they did.
  float bloom_strength;
  // How much more of it goes far than near, from 0 for a narrow rim to 4 for a haze.
  float bloom_spread;
  // Above 1, what is brighter than middle grey gets brighter, and what is darker gets darker.
  float contrast;
  // 0 for grey, and above 1 for stronger colours.
  float saturation;
  // The light that WSE3_TONE_FILM shows as white. 0 for none, so that nothing gets all the way.
  float white;
  // Not 0 for an eye that gets used to dark and to bright places. `previous_transforms` tells that
  // there was no cut.
  uint32_t adaptation;
  // Nothing changes while the mean brightness of a picture lies between these two. Counted in steps
  // of twice as much light, after the exposure, with white at 0.
  float adaptation_dark;
  float adaptation_bright;
  // Seconds after which a third of the way to a brighter place is left. To a darker one it takes
  // three times as long.
  float adaptation_seconds;
  // 0. Room for later.
  uint32_t reserved;
} wse3_frame;

typedef struct wse3_cascade {
  // Distances along the camera's forward axis.
  float start;
  float end;
  // Width of a texel in metres.
  float texel;
  // World to the clip space of the map, by columns.
  float view_projection[16];
} wse3_cascade;

// What a frame came to.
typedef struct wse3_report {
  // Set it before the call. Only as much as this is written.
  uint32_t struct_size;
  uint32_t draws;
  // Draws that the camera or a light can see.
  uint32_t visible;
  uint32_t joints;
  uint32_t calls;
  // Milliseconds that `render` worked on the calling thread.
  float cpu;
  // Milliseconds that `render` waited for the graphics card before that.
  float waited;
  uint32_t cascade_count;
  struct wse3_cascade cascades[4];
} wse3_report;

typedef struct wse3_pass_time {
  char name[32];
  float milliseconds;
} wse3_pass_time;

// The functions of the library. Newer versions add to the end.
typedef struct wse3_api {
  // Size of this table.
  uint32_t size;
  uint32_t version;
  // Details of the latest call on this thread that failed. UTF-8, valid until the next call.
  const char *(WSE3_CALL *last_error)(void);
  // Names of the graphics cards that an API can use. Writes at most `capacity` of them, and how
  // many there are to `count`.
  wse3_result (WSE3_CALL *adapters)(uint32_t api, struct wse3_name *names, uint32_t capacity, uint32_t *count);
  wse3_result (WSE3_CALL *default_options)(struct wse3_options *options);
  // Opens the device and compiles every shader. This takes about a second.
  wse3_result (WSE3_CALL *create_renderer)(const struct wse3_options *options, struct wse3_renderer **renderer);
  // Waits for the graphics card, and frees everything. NULL does nothing.
  wse3_result (WSE3_CALL *destroy_renderer)(struct wse3_renderer *renderer);
  wse3_result (WSE3_CALL *adapter)(struct wse3_renderer *renderer, struct wse3_adapter *adapter);
  // Takes the messages of the validation layer, one per line. What does not fit is lost.
  wse3_result (WSE3_CALL *messages)(struct wse3_renderer *renderer, char *text, uint32_t capacity);
  // Resources copy what they are given and reach the graphics card with the next frame, so
  // their creation can be spread over as many frames as needed.
  wse3_result (WSE3_CALL *create_mesh)(struct wse3_renderer *renderer,
                                       const struct wse3_mesh_data *data,
                                       wse3_mesh *mesh);
  // Replaces the vertices of a dynamic mesh from the next frame on. The count stays the same.
  wse3_result (WSE3_CALL *update_mesh)(struct wse3_renderer *renderer,
                                       wse3_mesh mesh,
                                       const struct wse3_vertex *vertices,
                                       uint32_t vertex_count);
  wse3_result (WSE3_CALL *destroy_mesh)(struct wse3_renderer *renderer, wse3_mesh mesh);
  wse3_result (WSE3_CALL *create_texture)(struct wse3_renderer *renderer,
                                          const struct wse3_texture_data *data,
                                          wse3_texture *texture);
  // The image goes when the last material that uses it is destroyed.
  wse3_result (WSE3_CALL *destroy_texture)(struct wse3_renderer *renderer, wse3_texture texture);
  wse3_result (WSE3_CALL *default_material)(struct wse3_material_data *data);
  // Reflectance and roughness for a classic highlight: `color` times the cosine between normal
  // and half vector to the power of `exponent`, next to a diffuse term of albedo times cosine.
  // `color` and `reflectance` are 3 floats each.
  wse3_result (WSE3_CALL *material_from_highlight)(float exponent,
                                                   const float *color,
                                                   float *reflectance,
                                                   float *roughness);
  wse3_result (WSE3_CALL *create_material)(struct wse3_renderer *renderer,
                                           const struct wse3_material_data *data,
                                           wse3_material *material);
  wse3_result (WSE3_CALL *destroy_material)(struct wse3_renderer *renderer, wse3_material material);
  // An image to draw into.
  wse3_result (WSE3_CALL *create_target)(struct wse3_renderer *renderer,
                                         const struct wse3_target_data *data,
                                         wse3_target *target);
  // A texture that another Direct3D 11 device on the same adapter created as a render target
  // with D3D11_RESOURCE_MISC_SHARED, by the handle from IDXGIResource::GetSharedHandle.
  wse3_result (WSE3_CALL *open_target)(struct wse3_renderer *renderer, void *handle, wse3_target *target);
  // For ID3D11Device::OpenSharedResource on another device. Do not close it.
  wse3_result (WSE3_CALL *shared_handle)(struct wse3_renderer *renderer, wse3_target target, void **handle);
  wse3_result (WSE3_CALL *target_size)(struct wse3_renderer *renderer,
                                       wse3_target target,
                                       uint32_t *width,
                                       uint32_t *height);
  wse3_result (WSE3_CALL *destroy_target)(struct wse3_renderer *renderer, wse3_target target);
  // An empty frame with black surroundings and every effect on.
  wse3_result (WSE3_CALL *default_frame)(struct wse3_frame *frame);
  // Submits one image, and returns while the graphics card may still be drawing. `report` may
  // be NULL. Another device that reads a shared target has to `wait` first.
  wse3_result (WSE3_CALL *render)(struct wse3_renderer *renderer,
                                  wse3_target target,
                                  const struct wse3_frame *frame,
                                  struct wse3_report *report);
  // Blocks until the graphics card has finished every frame.
  wse3_result (WSE3_CALL *wait)(struct wse3_renderer *renderer);
  // Milliseconds that the graphics card spent on each pass of the latest frame known to have
  // finished. Writes at most `capacity` of them, and how many there are to `count`.
  wse3_result (WSE3_CALL *pass_times)(struct wse3_renderer *renderer,
                                      struct wse3_pass_time *times,
                                      uint32_t capacity,
                                      uint32_t *count);
  // Copies an image of the latest frame, top row first, without gaps. Blocks. Writes its size in
  // bytes to `size`, also when `capacity` is too small for it.
  wse3_result (WSE3_CALL *read_target)(struct wse3_renderer *renderer,
                                       wse3_target target,
                                       uint32_t layer,
                                       void *data,
                                       uint64_t capacity,
                                       uint64_t *size);
} wse3_api;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

// The table of functions, or NULL if the library cannot serve a program built for `version`,
// which is WSE3_VERSION of its header.
const struct wse3_api *WSE3_CALL wse3_get_api(uint32_t version);

// The version of the library and the commit that it was built from, such as `0.1.0 (1234567)`. Name it
// when you report a problem. A program gets it also if there is no table for it. UTF-8, valid as long
// as the library is loaded.
const char *WSE3_CALL wse3_build(void);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus

#endif  /* WSE3_H */
