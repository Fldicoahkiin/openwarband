// What a step sees. Everything here is described in docs/visuals.md.

// The pixel that a step works on.
struct Pixel {
    // Column and row in the image that the step writes, from the top left corner
    at: vec2i,
    // Its middle as shares of the picture, from 0 to 1
    uv: vec2f,
    // Width and height of that image
    size: vec2f,
}

struct View {
    // Width and height of the picture in pixels, and one divided by them
    size: vec2f,
    texel: vec2f,
    // Where the eye is, and seconds that the game has run
    eye: vec3f,
    time: f32,
    // Directions of the eye. Seconds since the picture before this one
    right: vec3f,
    passed: f32,
    // From 0 to 63 and again, one more with each picture. It stays 0 if nothing smooths pictures over time
    up: vec3f,
    turn: f32,
    // 1 if there is a picture before this one
    forward: vec3f,
    known: f32,
    // From the eye to what the top left corner shows at a depth of 1 m, and from there to the other corners. 1 in
    // rooms
    corner: vec3f,
    room: f32,
    // Metres that the eye sees
    across: vec3f,
    far: f32,
    // For the engine: 1 if the picture holds numbers and not light
    down: vec3f,
    encoded: f32,
    // From the world to the picture, now and in the picture before
    clip: mat4x4f,
    clip_before: mat4x4f,
    // Towards the sun, and how many maps its shadows have
    sun: vec3f,
    sun_maps: f32,
    // Its light, which is black without a sun, and metres over which the edge of its shadow fades
    sun_light: vec3f,
    sun_edge: f32,
    // Light from all around, from above and from below. Texels along the edge of a map of the sun
    sky: vec3f,
    sun_texels: f32,
    ground: vec3f,
    pad: f32,
    // Colour, and how much of the light is lost on each metre
    fog: vec4f,
    // Metres at which each map of the sun ends, and the width of its texels in metres
    sun_ends: vec4f,
    sun_steps: vec4f,
    // From the world to each map of the sun: xy from 0 to 1, z depth, which is 1 towards the sun
    sun_places: array<mat4x4f, 4>,
    // Part of a pixel by which this picture is moved to the right and down, for whoever smooths pictures over time
    shift: vec2f,
    // By how much the scene wants its light to be multiplied, for an eye that does not adapt
    exposure: f32,
    rest: f32,
}

const PI: f32 = 3.14159265;
// Depth where there is nothing but the sky.
const SKY: f32 = 1e6;

fn inside(at: vec2i) -> vec2i {
    return clamp(at, vec2i(0), vec2i(view.size) - 1);
}

// Metres from the eye along the direction that it looks, at a pixel of the picture. It is `SKY` for the sky.
fn depth_at(at: vec2i) -> f32 {
    return textureLoad(depth, inside(at), 0).r;
}

// The point of the world that is seen at a place in the picture, for a depth.
fn world_at(uv: vec2f, away: f32) -> vec3f {
    return view.eye + (view.corner + view.across * uv.x + view.down * uv.y) * away;
}

// Where a point of the world is seen: its place in the picture and its depth.
fn seen_at(world: vec3f) -> vec3f {
    let clip = view.clip * vec4f(world, 1.0);
    return vec3f(vec2f(clip.x, -clip.y) / clip.w * 0.5 + 0.5, dot(world - view.eye, view.forward));
}

// The direction that the surface at a pixel faces, as its mesh says.
fn normal_at(at: vec2i) -> vec3f {
    let texel = textureLoad(normal, inside(at), 0).xyz * 2.0 - 1.0;
    return texel / max(length(texel), 1e-4);
}

// The direction that the surface at a pixel faces, as the depth around it says. Of the two neighbours along each way it
// takes the one that lies on the same surface.
fn flat_at(at: vec2i) -> vec3f {
    let middle = depth_at(at);
    let left = depth_at(at - vec2i(1, 0));
    let right = depth_at(at + vec2i(1, 0));
    let above = depth_at(at - vec2i(0, 1));
    let below = depth_at(at + vec2i(0, 1));
    let uv = (vec2f(at) + 0.5) * view.texel;
    let here = world_at(uv, middle);
    var x = world_at(uv + vec2f(view.texel.x, 0.0), right) - here;
    if abs(left - middle) < abs(right - middle) {
        x = here - world_at(uv - vec2f(view.texel.x, 0.0), left);
    }
    var y = world_at(uv + vec2f(0.0, view.texel.y), below) - here;
    if abs(above - middle) < abs(below - middle) {
        y = here - world_at(uv - vec2f(0.0, view.texel.y), above);
    }
    let up = cross(y, x);
    return up / max(length(up), 1e-20);
}

// A number from 0 to 1 that differs from pixel to pixel, evenly in every small square, and from picture to picture if
// pictures are smoothed over time. Jimenez, "Next Generation Post Processing in Call of Duty: Advanced Warfare", 2014.
fn grain(at: vec2i) -> f32 {
    let place = vec2f(at) + 5.588238 * view.turn;
    return fract(52.9829189 * fract(dot(place, vec2f(0.06711056, 0.00583715))));
}

// Four numbers with another one at a place. Direct3D 11 cannot change `numbers[n]` in a loop.
fn put(numbers: vec4f, n: u32, number: f32) -> vec4f {
    return select(numbers, vec4f(number), vec4u(0u, 1u, 2u, 3u) == vec4u(n));
}

// How bright a colour is to the eye.
fn brightness(light: vec3f) -> f32 {
    return dot(light, vec3f(0.2126, 0.7152, 0.0722));
}

// Light that the picture holds so far.
fn light_at(at: vec2i) -> vec3f {
    return light_of(textureLoad(color, inside(at), 0).rgb);
}

// The light behind what an image of the engine holds for it.
fn light_of(held: vec3f) -> vec3f {
    if view.encoded == 0.0 {
        return held;
    }
    return pow(max(held, vec3f(0.0)), vec3f(2.2));
}

fn held_for(light: vec3f) -> vec3f {
    // What is no number becomes black.
    let clean = clamp(light, vec3f(0.0), vec3f(1e4));
    if view.encoded == 0.0 {
        return clean;
    }
    return pow(clean, vec3f(1.0 / 2.2));
}

const SUN_TAPS: u32 = 16u;

fn sun_open_in(map: u32, world: vec3f, flat: vec3f) -> f32 {
    let texel = view.sun_steps[map];
    let here = (view.sun_places[map] * vec4f(world + flat * texel * 1.5, 1.0)).xyz;
    let wide = clamp(view.sun_edge / texel, 1.5, 6.0) / view.sun_texels;
    var sum = 0.0;
    for (var i = 0u; i < SUN_TAPS; i++) {
        let distance = sqrt((f32(i) + 0.5) / f32(SUN_TAPS)) * wide;
        let angle = f32(i) * 2.39996323;
        let there = here.xy + distance * vec2f(cos(angle), sin(angle));
        sum += textureSampleCompareLevel(sun_maps, shadow_sampler, there, map, here.z);
    }
    return sum / f32(SUN_TAPS);
}

// Which map of the sun sees a point. As many as there are if none does.
fn sun_map(world: vec3f) -> u32 {
    let away = dot(world - view.eye, view.forward);
    var map = 0u;
    while map < u32(view.sun_maps) && away > view.sun_ends[map] {
        map++;
    }
    return map;
}

// Share of the light of the sun that gets to a point of a surface, which faces `flat`.
fn sun_open(world: vec3f, flat: vec3f) -> f32 {
    let map = sun_map(world);
    if map >= u32(view.sun_maps) {
        return 1.0;
    }
    return sun_open_in(map, world, flat);
}
