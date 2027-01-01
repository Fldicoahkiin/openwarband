// Triangles that a program makes anew for every picture, over a finished scene.
//
// The depth of the scene is read here instead of tested, so that a triangle can fade where it
// comes close to a surface, and a mark can be painted onto whatever is there.

struct Settings {
    // From a place relative to the eye to clip space, moved like the scene.
    view_projection: mat4x4f,
    eye: vec4f,
    // View position of a pixel at distance 1: xy of the top left corner, zw of the step to the next
    rays: vec4f,
    // Distance is y / (depth + x). z 1 with the image of normals, w 1 if the picture holds numbers
    depth: vec4f,
    right: vec4f,
    up: vec4f,
    forward: vec4f,
    // rgb colour, a density per metre
    fog: vec4f,
    // Fog near the ground, with heights counted from the eye: as in scene.wgsl
    low_fog: vec4f,
}

@group(0) @binding(0) var<uniform> settings: Settings;
@group(0) @binding(1) var depth_map: texture_depth_2d;
// Alpha is 0 where a mesh with joints is.
@group(0) @binding(2) var normal_image: texture_2d<f32>;
@group(0) @binding(3) var picture: texture_2d<f32>;
@group(0) @binding(4) var picture_sampler: sampler;

// One triangle.
struct Corners {
    // w metres over which it fades in front of a surface, or that a mark reaches to either side
    @location(0) a: vec4f,
    @location(1) b: vec4f,
    @location(2) c: vec4f,
    // sRGB, with linear alpha
    @location(3) color_a: vec4f,
    @location(4) color_b: vec4f,
    @location(5) color_c: vec4f,
    // Places in the picture
    @location(6) uv_ab: vec4f,
    @location(7) uv_c: vec2f,
}

fn linear(c: vec3f) -> vec3f {
    let low = c / 12.92;
    let high = pow(abs(c + 0.055) / 1.055, vec3f(2.4));
    return select(high, low, c <= vec3f(0.04045));
}

fn number(c: vec3f) -> vec3f {
    let low = c * 12.92;
    let high = 1.055 * pow(abs(c), vec3f(1.0 / 2.4)) - 0.055;
    return select(high, low, c <= vec3f(0.0031308));
}

// What the picture holds: light, or its numbers. A colour comes as numbers.
fn held(color: vec3f) -> vec3f {
    return select(linear(color), color, settings.depth.w != 0.0);
}

fn fog_held() -> vec3f {
    return select(settings.fog.rgb, pow(settings.fog.rgb, vec3f(1.0 / 2.2)), settings.depth.w != 0.0);
}

fn picture_held(uv: vec2f) -> vec4f {
    let texel = textureSample(picture, picture_sampler, uv);
    return vec4f(select(texel.rgb, number(texel.rgb), settings.depth.w != 0.0), texel.a);
}

// One of three, by its number.
fn chosen(index: u32, a: vec4f, b: vec4f, c: vec4f) -> vec4f {
    return select(select(c, b, index == 1u), a, index == 0u);
}

fn away(depth: f32) -> f32 {
    return settings.depth.y / (depth + settings.depth.x);
}

// Where the scene is at a pixel, from the eye.
fn seen(pixel: vec2i, depth: f32) -> vec3f {
    let ray = settings.rays.xy + settings.rays.zw * (vec2f(pixel) + 0.5);
    let direction = settings.right.xyz * ray.x + settings.up.xyz * ray.y + settings.forward.xyz;
    return direction * away(depth);
}

fn is_body(pixel: vec2i) -> bool {
    return settings.depth.z != 0.0 && textureLoad(normal_image, pixel, 0).a < 0.5;
}

// How much thicker than above the fog is on the way from one height to another one.
fn thickness(low: vec3f, from_height: f32, to_height: f32) -> f32 {
    let ends = (low.x - vec2f(from_height, to_height)) * low.y;
    let inside = clamp(ends, vec2f(0.0), vec2f(1.0));
    // What has come together from the upper edge down to each end
    let sums = (ends - 0.5 * inside) * inside;
    let apart = ends.y - ends.x;
    let middle = clamp(0.5 * (ends.x + ends.y), 0.0, 1.0);
    let share = select((sums.y - sums.x) / apart, middle, abs(apart) < 1e-3);
    return 1.0 + low.z * share;
}

fn clearness(place: vec3f) -> f32 {
    let clear = exp(-settings.fog.a * length(place));
    if settings.low_fog.z == 0.0 {
        return clear;
    }
    return pow(clear, thickness(settings.low_fog.xyz, 0.0, place.z));
}

struct Flat {
    @builtin(position) clip: vec4f,
    @location(0) color: vec4f,
    @location(1) place: vec3f,
    @location(2) @interpolate(flat) soft: f32,
    @location(3) uv: vec2f,
}

@vertex fn flat_vertex(@builtin(vertex_index) index: u32, v: Corners) -> Flat {
    let place = chosen(index, v.a, v.b, v.c).xyz - settings.eye.xyz;
    let color = chosen(index, v.color_a, v.color_b, v.color_c);
    return Flat(
        settings.view_projection * vec4f(place, 1.0),
        vec4f(held(color.rgb), color.a),
        place,
        v.a.w,
        select(select(v.uv_c, v.uv_ab.zw, index == 1u), v.uv_ab.xy, index == 0u),
    );
}

// Alpha that is left in front of the scene.
fn in_front(at: vec4f, alpha: f32, soft: f32) -> f32 {
    let depth = textureLoad(depth_map, vec2i(at.xy), 0);
    if at.z <= depth {
        discard;
    }
    if soft <= 0.0 || depth == 0.0 || is_body(vec2i(at.xy)) {
        return alpha;
    }
    return alpha * clamp((away(depth) - away(at.z)) / soft, 0.0, 1.0);
}

@fragment fn mix_fragment(v: Flat) -> @location(0) vec4f {
    let color = v.color * picture_held(v.uv);
    let alpha = in_front(v.clip, color.a, v.soft);
    return vec4f(mix(fog_held(), color.rgb, clearness(v.place)), alpha);
}

// Fonts of the game keep the letter in alpha. Their colour is white, and darker in a band around the letter.
@fragment fn letters_fragment(v: Flat) -> @location(0) vec4f {
    let texel = textureSample(picture, picture_sampler, v.uv);
    let band = clamp((1.0 - texel.r) * 1.25, 0.0, 1.0);
    let alpha = in_front(v.clip, clamp(texel.a + band, 0.0, 1.0) * v.color.a, 0.0);
    return vec4f(mix(fog_held(), v.color.rgb * texel.a, clearness(v.place)), alpha);
}

@fragment fn add_fragment(v: Flat) -> @location(0) vec4f {
    let color = v.color * picture_held(v.uv);
    let alpha = in_front(v.clip, color.a, v.soft);
    return vec4f(color.rgb * clearness(v.place), alpha);
}

struct Volume {
    @builtin(position) clip: vec4f,
    @location(0) @interpolate(flat) a: vec4f,
    @location(1) @interpolate(flat) b: vec3f,
    @location(2) @interpolate(flat) c: vec3f,
    @location(3) @interpolate(flat) color_a: vec4f,
    @location(4) @interpolate(flat) color_b: vec4f,
    @location(5) @interpolate(flat) color_c: vec4f,
}

// The room to both sides of the triangle, with its faces turned inwards. What is drawn are then the
// faces at the back, which are there from inside too.
@vertex fn mark_vertex(@builtin(vertex_index) index: u32, v: Corners) -> Volume {
    let a = v.a.xyz - settings.eye.xyz;
    let b = v.b.xyz - settings.eye.xyz;
    let c = v.c.xyz - settings.eye.xyz;
    let normal = cross(b - a, c - a);
    let size = length(normal);
    let side = index / 3u;
    let turn = 2u - index % 3u;
    var corner = turn;
    var above = side == 0u;
    if side == 1u {
        corner = (3u - turn) % 3u;
    } else if side > 1u {
        let first = (side - 2u) / 2u;
        let second = (first + 1u) % 3u;
        // Lower first, lower second, upper second; lower first, upper second, upper first.
        let even = side % 2u == 0u;
        corner = select(select(first, second, turn == 1u), select(second, first, turn == 0u), even);
        above = select(turn != 0u, turn == 2u, even);
    }
    var clip = vec4f(2.0, 2.0, 0.0, 1.0);
    if size > 1e-12 {
        let offset = normal / size * v.a.w * select(-1.0, 1.0, above);
        let place = chosen(corner, v.a, v.b, v.c).xyz - settings.eye.xyz;
        clip = settings.view_projection * vec4f(place + offset, 1.0);
    }
    return Volume(clip, vec4f(a, v.a.w), b, c, v.color_a, v.color_b, v.color_c);
}

// The nearer neighbour on one line of the image, seen from here. The other one may lie on another
// surface.
fn beside(pixel: vec2i, here: vec3f, step: vec2i) -> vec3f {
    let size = vec2i(textureDimensions(depth_map));
    let one = clamp(pixel - step, vec2i(0), size - 1);
    let other = clamp(pixel + step, vec2i(0), size - 1);
    let before = here - seen(one, textureLoad(depth_map, one, 0));
    let after = seen(other, textureLoad(depth_map, other, 0)) - here;
    let nearer = dot(before, before) < dot(after, after) && any(one != pixel);
    return select(after, before, nearer || all(other == pixel));
}

@fragment fn mark_fragment(v: Volume) -> @location(0) vec4f {
    let pixel = vec2i(v.clip.xy);
    let depth = textureLoad(depth_map, pixel, 0);
    if depth == 0.0 || is_body(pixel) {
        discard;
    }
    let here = seen(pixel, depth);
    let a = v.a.xyz;
    let across = cross(v.b - a, v.c - a);
    let square = dot(across, across);
    let height = abs(dot(here - a, across)) / sqrt(square);
    // Shares of the corners. They do not change along the normal of the triangle.
    let share_b = dot(cross(here - a, v.c - a), across) / square;
    let share_c = dot(cross(v.b - a, here - a), across) / square;
    let share_a = 1.0 - share_b - share_c;
    if height >= v.a.w || min(share_a, min(share_b, share_c)) < 0.0 {
        discard;
    }
    // Which way the surface faces. Both directions are turned towards the eye.
    let normal = cross(beside(pixel, here, vec2i(1, 0)), beside(pixel, here, vec2i(0, 1)));
    var facing = dot(normal, across) / max(length(normal) * sqrt(square), 1e-12);
    if (dot(normal, here) > 0.0) != (dot(across, a) > 0.0) {
        facing = -facing;
    }
    if facing < -0.2 {
        discard;
    }
    // On walls it ends soon, but the front of a step is no wall yet.
    let wall = 1.0 - smoothstep(0.25, 0.45, facing);
    var left = 1.0 - smoothstep(0.7 * v.a.w, v.a.w, height);
    left *= 1.0 - wall * smoothstep(0.18, 0.28, height);
    // From the first corner on, so that three equal colours stay what they are.
    let color = v.color_a + (v.color_b - v.color_a) * share_b + (v.color_c - v.color_a) * share_c;
    return vec4f(mix(fog_held(), held(color.rgb), clearness(here)), color.a * left);
}
