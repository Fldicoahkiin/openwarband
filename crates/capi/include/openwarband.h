// The OpenWarband renderer for programs in C and anything that can call it.
//
// Load the library, find openwarband_get_api, and call it with OPENWARBAND_VERSION:
//
//     HMODULE library = LoadLibraryA("openwarband_c.dll");
//     openwarband_get_api_function get = (openwarband_get_api_function)GetProcAddress(library, "openwarband_get_api");
//     const openwarband_api *openwarband = get(OPENWARBAND_VERSION);
//
// All calls for a renderer come from the thread that created it. The library opens no window, runs
// no message loop and starts no thread. Structures with a struct_size are filled in by the
// default_ functions, or start with { .struct_size = sizeof(...) }. Coordinates are right-handed
// with Z up, in metres. docs/design.md has the rest of the conventions.
//
// Generated from crates/capi/src. Do not edit.

#ifndef OPENWARBAND_H
#define OPENWARBAND_H

#include <stdint.h>

#ifdef _WIN32
#define OPENWARBAND_CALL __cdecl
#else
#define OPENWARBAND_CALL
#endif

struct openwarband_api;
typedef const struct openwarband_api *(OPENWARBAND_CALL *openwarband_get_api_function)(uint32_t version);
typedef const char *(OPENWARBAND_CALL *openwarband_build_function)(void);


#define OPENWARBAND_OK 0

// A value that was passed cannot be used.
#define OPENWARBAND_ERROR_INVALID 1

// The device or the system lacks something.
#define OPENWARBAND_ERROR_UNSUPPORTED 2

// A call of the graphics API failed.
#define OPENWARBAND_ERROR_DEVICE 3

// The graphics card was reset or removed. Destroy the renderer and start again.
#define OPENWARBAND_ERROR_LOST 4

// A file could not be read.
#define OPENWARBAND_ERROR_FILE 5

// The call came from another thread than the one that created the renderer.
#define OPENWARBAND_ERROR_THREAD 6

// A mistake in the library. The renderer can only be destroyed after it.
#define OPENWARBAND_ERROR_INTERNAL 7

#define OPENWARBAND_API_VULKAN 0

#define OPENWARBAND_API_D3D11 1

// A discrete card if there is one.
#define OPENWARBAND_ADAPTER_DEFAULT 0

// The first whose name contains `adapter_name`.
#define OPENWARBAND_ADAPTER_NAMED 1

// The one with `adapter_luid`. Sharing a target needs both devices on the same adapter.
#define OPENWARBAND_ADAPTER_LUID 2

// Microsoft's software rasteriser. Direct3D 11 only.
#define OPENWARBAND_ADAPTER_SOFTWARE 3

// `path`, UTF-8, names a DDS file.
#define OPENWARBAND_TEXTURE_FILE 0

// `data` holds a DDS file.
#define OPENWARBAND_TEXTURE_DDS 1

// `levels` holds pixels, or blocks of pixels, for each mip level.
#define OPENWARBAND_TEXTURE_PIXELS 2

// sRGB colour.
#define OPENWARBAND_USE_COLOR 0

// Numbers, such as normals.
#define OPENWARBAND_USE_DATA 1

#define OPENWARBAND_PIXELS_RGBA8 0

// DXT1
#define OPENWARBAND_PIXELS_BC1 1

// DXT3
#define OPENWARBAND_PIXELS_BC2 2

// DXT5
#define OPENWARBAND_PIXELS_BC3 3

// Four half floats, linear. Since version 1.1.
#define OPENWARBAND_PIXELS_RGBA16F 4

#define OPENWARBAND_ALPHA_OPAQUE 0

// Leaves out pixels with less alpha than `cutoff`.
#define OPENWARBAND_ALPHA_MASK 1

// Covers what is behind it by its alpha.
#define OPENWARBAND_ALPHA_BLEND 2

// Adds its colour, scaled by alpha, to what is behind it. Mirrors nothing.
#define OPENWARBAND_ALPHA_ADD 3

// Multiplies what is behind it with its colour, as far as alpha says. Takes no light.
#define OPENWARBAND_ALPHA_MULTIPLY 4

// Display colour, sRGB encoded.
#define OPENWARBAND_TARGET_RGBA8 0

// The same with red and blue swapped: DXGI_FORMAT_B8G8R8A8_UNORM.
#define OPENWARBAND_TARGET_BGRA8 1

// Linear radiance, without exposure or tone curve: DXGI_FORMAT_R16G16B16A16_FLOAT.
#define OPENWARBAND_TARGET_RGBA16F 2

// `place` points towards the light, `color` is irradiance.
#define OPENWARBAND_LIGHT_DIRECTIONAL 0

// `place` is the position, `color` is intensity.
#define OPENWARBAND_LIGHT_POINT 1

// Light that is too bright for the display is cut off.
#define OPENWARBAND_TONE_NONE 0

// Khronos PBR Neutral. Colours stay as they are up to the brightest ones.
#define OPENWARBAND_TONE_NEUTRAL 1

// x / (1 + x) for each colour, or x * (1 + x / white^2) / (1 + x). Bright colours turn pale, as on
// film. Since version 1.1.
#define OPENWARBAND_TONE_FILM 2

// Transparent draws by the distance of their origins, far to near.
#define OPENWARBAND_ORDER_FAR_TO_NEAR 0

// Transparent draws as they come.
#define OPENWARBAND_ORDER_AS_GIVEN 1

// The picture, in the target's format.
#define OPENWARBAND_LAYER_PICTURE 0

// One float: 1 at the near plane, 0 at the far plane and where nothing is drawn.
#define OPENWARBAND_LAYER_DEPTH 1

// Two half floats: how far a point has moved since the frame before, right and down, in shares of
// the picture's width and height.
#define OPENWARBAND_LAYER_MOTION 2

// Four bytes: the first is the share of ambient light that arrives.
#define OPENWARBAND_LAYER_AMBIENT_OCCLUSION 3

// Version of the interface: the upper 16 bits change when a program has to be built again, the
// lower 16 when something is added.
#define OPENWARBAND_VERSION ((1 << 16) | 2)

// A renderer. All calls for it come from the thread that created it.
typedef struct openwarband_renderer openwarband_renderer;

// 0 for success, or one of the `OPENWARBAND_ERROR_` values. `last_error` has the details.
typedef uint32_t openwarband_result;

// UTF-8 that ends with a 0.
typedef struct openwarband_name {
  char text[128];
} openwarband_name;

typedef struct openwarband_options {
  uint32_t struct_size;
  // OPENWARBAND_API_
  uint32_t api;
  // OPENWARBAND_ADAPTER_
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
} openwarband_options;

// Text in these fields is UTF-8 and ends with a 0.
typedef struct openwarband_adapter {
  char name[128];
  // Vulkan version or Direct3D feature level.
  char version[64];
  char driver[128];
  // 0 if the system has none.
  uint64_t luid;
  // OPENWARBAND_API_
  uint32_t api;
  uint32_t validation;
  uint32_t ray_query;
  uint32_t mesh_shader;
  uint32_t draw_indirect_count;
} openwarband_adapter;

typedef struct openwarband_vertex {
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
} openwarband_vertex;

// Triangles, counter-clockwise seen from the front.
typedef struct openwarband_mesh_data {
  uint32_t struct_size;
  // sizeof(openwarband_vertex)
  uint32_t vertex_size;
  const struct openwarband_vertex *vertices;
  const void *indices;
  uint32_t vertex_count;
  uint32_t index_count;
  // 2 or 4 bytes
  uint32_t index_size;
  // Not 0 to replace the vertices later with `update_mesh`.
  uint32_t dynamic;
} openwarband_mesh_data;

// Handles are never 0.
typedef uint32_t openwarband_mesh;

// Tightly packed rows.
typedef struct openwarband_level {
  const void *data;
  uint64_t size;
} openwarband_level;

typedef struct openwarband_texture_data {
  uint32_t struct_size;
  // OPENWARBAND_TEXTURE_
  uint32_t source;
  // OPENWARBAND_USE_
  uint32_t usage;
  // OPENWARBAND_PIXELS_
  uint32_t format;
  const char *path;
  const void *data;
  uint64_t data_size;
  uint32_t width;
  uint32_t height;
  // Largest first.
  const struct openwarband_level *levels;
  uint32_t level_count;
} openwarband_texture_data;

typedef uint32_t openwarband_texture;

// A surface over that of a material.
typedef struct openwarband_cover_surface {
  // 0 leaves the surface out.
  openwarband_texture base_color;
  // 0 for none
  openwarband_texture normal;
  // Linear, multiplied with the texture.
  float color[3];
  // Times that its textures repeat while those of the material repeat once.
  float repeat;
} openwarband_cover_surface;

// Up to three surfaces over that of a material. A mask says how much there is of each.
typedef struct openwarband_cover {
  // Red is the first surface, green the second, blue the third. A later one lies over an earlier
  // one. The edge of the image goes on beyond it. 0 for no cover.
  openwarband_texture mask;
  // From the mesh's texture coordinates to those of the mask: multiplied, then added.
  float mask_scale[2];
  float mask_offset[2];
  struct openwarband_cover_surface surfaces[3];
} openwarband_cover;

typedef struct openwarband_material_data {
  uint32_t struct_size;
  // Textures, or 0 for none. The normal map is in tangent space, green towards increasing v.
  openwarband_texture base_color;
  openwarband_texture normal;
  // Multiplied with `reflectance`.
  openwarband_texture specular;
  // Linear, multiplied with the texture.
  float color[4];
  // Share of light reflected straight back, per colour. About 0.04 for anything but metal.
  float reflectance[3];
  // Most that the product of `reflectance` and `specular` may come to in any colour. Steel
  // reflects about 0.6 and silver 0.95.
  float reflectance_limit;
  // 0 for a mirror, to 1. The square of it is the width of the GGX distribution.
  float roughness;
  // OPENWARBAND_ALPHA_
  uint32_t alpha;
  float cutoff;
  // Not 0 to show the colour as it is, without light or shadow.
  uint32_t unlit;
  uint32_t two_sided;
  // For transparent surfaces: not 0 to hide what is drawn behind them later.
  uint32_t writes_depth;
  uint32_t casts_shadow;
  // What lies over the surface in places, such as a path on grass. Since version 1.1.
  struct openwarband_cover cover;
  // Not 0 to be as bright in the shadow of others as in the sun. Since version 1.1.
  uint32_t ignores_shadows;
  // Share of light that the metal in the surface reflects straight back, per colour. It also takes
  // the colour of the vertices and of the draw. With metal, `specular` is multiplied with this
  // instead of `reflectance`, and its alpha with `metal_share`. Since version 1.1.
  float metal[3];
  // How much of the surface is metal, from 0 to 1. The rest has `reflectance`. Since version 1.1.
  float metal_share;
} openwarband_material_data;

typedef uint32_t openwarband_material;

typedef struct openwarband_target_data {
  uint32_t struct_size;
  uint32_t width;
  uint32_t height;
  // OPENWARBAND_TARGET_
  uint32_t format;
  // Not 0 to let other devices open it by `shared_handle`. Direct3D 11 only.
  uint32_t shared;
} openwarband_target_data;

typedef uint32_t openwarband_target;

// Right-handed. The six distances describe the frustum as seen at the near plane, so it may be
// off-centre.
typedef struct openwarband_camera {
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
} openwarband_camera;

// A panorama of the sky, twice as wide as it is high. The middle of the image is towards +Y, and
// its right half towards +X. The top row is straight up.
typedef struct openwarband_sky_map {
  // 0 for none
  openwarband_texture texture;
  // Radiance of a white texel, as it is seen.
  float strength[3];
  // Radians, counter-clockwise seen from above.
  float turn;
  // Not 0 to show it where nothing is drawn, in place of `background`.
  uint32_t visible;
} openwarband_sky_map;

typedef struct openwarband_shadows {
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
} openwarband_shadows;

// Parts of the picture that can be left out one by one, with 0.
typedef struct openwarband_effects {
  uint32_t normal_maps;
  // Highlights and reflections.
  uint32_t specular;
  uint32_t shadows;
  uint32_t ambient_occlusion;
  // Off for frames without `previous_transforms`.
  uint32_t temporal_antialiasing;
  struct openwarband_shadows shadow_settings;
  // Metres within which a surface keeps ambient light from another.
  float occlusion_radius;
  // 0 for no occlusion, 1 for the computed amount.
  float occlusion_strength;
} openwarband_effects;

typedef struct openwarband_light {
  // OPENWARBAND_LIGHT_
  uint32_t kind;
  float place[3];
  float color[3];
  // Distance in metres at which a point light has faded out.
  float range;
  // Used for the first directional light where it is not 0.
  uint32_t casts_shadow;
} openwarband_light;

// Three rows of a transform for column vectors. The fourth number of a row is the translation.
typedef struct openwarband_affine {
  float rows[3][4];
} openwarband_affine;

typedef struct openwarband_draw {
  openwarband_mesh mesh;
  openwarband_material material;
  struct openwarband_affine transform;
  // Linear, multiplied with the material and the vertex colour.
  float color[4];
  // Part of the frame's joints. A count of 0 draws the mesh as it is.
  uint32_t first_joint;
  uint32_t joint_count;
  float uv_offset[2];
} openwarband_draw;

// Everything about one image. Colours are linear.
typedef struct openwarband_frame {
  uint32_t struct_size;
  // Goes up by one from frame to frame.
  uint32_t index;
  // Seconds
  float time;
  struct openwarband_camera camera;
  // Ambient radiance from straight up and straight down.
  float sky[3];
  float ground[3];
  // Adds its light to `sky` and `ground`.
  struct openwarband_sky_map sky_map;
  float fog_color[3];
  // Per metre. The share of light that gets through is exp(-density * distance).
  float fog_density;
  float background[4];
  float exposure;
  // OPENWARBAND_TONE_
  uint32_t tone_curve;
  struct openwarband_effects effects;
  // OPENWARBAND_ORDER_
  uint32_t order;
  uint32_t light_count;
  uint32_t joint_count;
  uint32_t draw_count;
  // sizeof(openwarband_draw)
  uint32_t draw_size;
  const struct openwarband_light *lights;
  // Joint matrices of every skeleton, one after another, from the mesh's bind pose to the
  // skeleton's space.
  const struct openwarband_affine *joints;
  const struct openwarband_draw *draws;
  // The transform of each draw in the frame before. NULL for the first frame and after a cut.
  const struct openwarband_affine *previous_transforms;
  // The joints in the frame before. Needed next to `previous_transforms` if there are joints.
  const struct openwarband_affine *previous_joints;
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
  // The light that OPENWARBAND_TONE_FILM shows as white. 0 for none, so that nothing gets all the way.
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
} openwarband_frame;

typedef struct openwarband_cascade {
  // Distances along the camera's forward axis.
  float start;
  float end;
  // Width of a texel in metres.
  float texel;
  // World to the clip space of the map, by columns.
  float view_projection[16];
} openwarband_cascade;

// What a frame came to.
typedef struct openwarband_report {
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
  struct openwarband_cascade cascades[4];
} openwarband_report;

typedef struct openwarband_pass_time {
  char name[32];
  float milliseconds;
} openwarband_pass_time;

// The functions of the library. Newer versions add to the end.
typedef struct openwarband_api {
  // Size of this table.
  uint32_t size;
  uint32_t version;
  // Details of the latest call on this thread that failed. UTF-8, valid until the next call.
  const char *(OPENWARBAND_CALL *last_error)(void);
  // Names of the graphics cards that an API can use. Writes at most `capacity` of them, and how
  // many there are to `count`.
  openwarband_result (OPENWARBAND_CALL *adapters)(uint32_t api,
                                                  struct openwarband_name *names,
                                                  uint32_t capacity,
                                                  uint32_t *count);
  openwarband_result (OPENWARBAND_CALL *default_options)(struct openwarband_options *options);
  // Opens the device and compiles every shader. This takes about a second.
  openwarband_result (OPENWARBAND_CALL *create_renderer)(const struct openwarband_options *options,
                                                         struct openwarband_renderer **renderer);
  // Waits for the graphics card, and frees everything. NULL does nothing.
  openwarband_result (OPENWARBAND_CALL *destroy_renderer)(struct openwarband_renderer *renderer);
  openwarband_result (OPENWARBAND_CALL *adapter)(struct openwarband_renderer *renderer,
                                                 struct openwarband_adapter *adapter);
  // Takes the messages of the validation layer, one per line. What does not fit is lost.
  openwarband_result (OPENWARBAND_CALL *messages)(struct openwarband_renderer *renderer,
                                                  char *text,
                                                  uint32_t capacity);
  // Resources copy what they are given and reach the graphics card with the next frame, so
  // their creation can be spread over as many frames as needed.
  openwarband_result (OPENWARBAND_CALL *create_mesh)(struct openwarband_renderer *renderer,
                                                     const struct openwarband_mesh_data *data,
                                                     openwarband_mesh *mesh);
  // Replaces the vertices of a dynamic mesh from the next frame on. The count stays the same.
  openwarband_result (OPENWARBAND_CALL *update_mesh)(struct openwarband_renderer *renderer,
                                                     openwarband_mesh mesh,
                                                     const struct openwarband_vertex *vertices,
                                                     uint32_t vertex_count);
  openwarband_result (OPENWARBAND_CALL *destroy_mesh)(struct openwarband_renderer *renderer, openwarband_mesh mesh);
  openwarband_result (OPENWARBAND_CALL *create_texture)(struct openwarband_renderer *renderer,
                                                        const struct openwarband_texture_data *data,
                                                        openwarband_texture *texture);
  // The image goes when the last material that uses it is destroyed.
  openwarband_result (OPENWARBAND_CALL *destroy_texture)(struct openwarband_renderer *renderer,
                                                         openwarband_texture texture);
  openwarband_result (OPENWARBAND_CALL *default_material)(struct openwarband_material_data *data);
  // Reflectance and roughness for a classic highlight: `color` times the cosine between normal
  // and half vector to the power of `exponent`, next to a diffuse term of albedo times cosine.
  // `color` and `reflectance` are 3 floats each.
  openwarband_result (OPENWARBAND_CALL *material_from_highlight)(float exponent,
                                                                 const float *color,
                                                                 float *reflectance,
                                                                 float *roughness);
  openwarband_result (OPENWARBAND_CALL *create_material)(struct openwarband_renderer *renderer,
                                                         const struct openwarband_material_data *data,
                                                         openwarband_material *material);
  openwarband_result (OPENWARBAND_CALL *destroy_material)(struct openwarband_renderer *renderer,
                                                          openwarband_material material);
  // An image to draw into.
  openwarband_result (OPENWARBAND_CALL *create_target)(struct openwarband_renderer *renderer,
                                                       const struct openwarband_target_data *data,
                                                       openwarband_target *target);
  // A texture that another Direct3D 11 device on the same adapter created as a render target
  // with D3D11_RESOURCE_MISC_SHARED, by the handle from IDXGIResource::GetSharedHandle.
  openwarband_result (OPENWARBAND_CALL *open_target)(struct openwarband_renderer *renderer,
                                                     void *handle,
                                                     openwarband_target *target);
  // For ID3D11Device::OpenSharedResource on another device. Do not close it.
  openwarband_result (OPENWARBAND_CALL *shared_handle)(struct openwarband_renderer *renderer,
                                                       openwarband_target target,
                                                       void **handle);
  openwarband_result (OPENWARBAND_CALL *target_size)(struct openwarband_renderer *renderer,
                                                     openwarband_target target,
                                                     uint32_t *width,
                                                     uint32_t *height);
  openwarband_result (OPENWARBAND_CALL *destroy_target)(struct openwarband_renderer *renderer,
                                                        openwarband_target target);
  // An empty frame with black surroundings and every effect on.
  openwarband_result (OPENWARBAND_CALL *default_frame)(struct openwarband_frame *frame);
  // Submits one image, and returns while the graphics card may still be drawing. `report` may
  // be NULL. Another device that reads a shared target has to `wait` first.
  openwarband_result (OPENWARBAND_CALL *render)(struct openwarband_renderer *renderer,
                                                openwarband_target target,
                                                const struct openwarband_frame *frame,
                                                struct openwarband_report *report);
  // Blocks until the graphics card has finished every frame.
  openwarband_result (OPENWARBAND_CALL *wait)(struct openwarband_renderer *renderer);
  // Milliseconds that the graphics card spent on each pass of the latest frame known to have
  // finished. Writes at most `capacity` of them, and how many there are to `count`.
  openwarband_result (OPENWARBAND_CALL *pass_times)(struct openwarband_renderer *renderer,
                                                    struct openwarband_pass_time *times,
                                                    uint32_t capacity,
                                                    uint32_t *count);
  // Copies an image of the latest frame, top row first, without gaps. Blocks. Writes its size in
  // bytes to `size`, also when `capacity` is too small for it.
  openwarband_result (OPENWARBAND_CALL *read_target)(struct openwarband_renderer *renderer,
                                                     openwarband_target target,
                                                     uint32_t layer,
                                                     void *data,
                                                     uint64_t capacity,
                                                     uint64_t *size);
} openwarband_api;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

// The table of functions, or NULL if the library cannot serve a program built for `version`,
// which is OPENWARBAND_VERSION of its header.
const struct openwarband_api *OPENWARBAND_CALL openwarband_get_api(uint32_t version);

// The version of the library and the commit that it was built from, such as `0.1.0 (1234567)`. Name it
// when you report a problem. A program gets it also if there is no table for it. UTF-8, valid as long
// as the library is loaded.
const char *OPENWARBAND_CALL openwarband_build(void);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus

#endif  /* OPENWARBAND_H */
