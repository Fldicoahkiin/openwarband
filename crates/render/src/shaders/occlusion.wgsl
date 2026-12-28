// How much of the ambient light nearby surfaces hold back, from the depth of the picture.
//
// For each pixel, two lines across the image find how high the surroundings rise on either side,
// and the light that comes in between is integrated exactly. The method is that of Jimenez et al.,
// "Practical Realtime Strategies for Accurate Indirect Occlusion", 2016.

struct Settings {
    // View position of a pixel at depth 1: xy of the top left corner, zw of the step to the next
    rays: vec4f,
    // Distance is y / (depth + x). z radius in metres, w pixels per metre at distance 1.
    depth: vec4f,
    // World to view, by rows. w of the first is the strength.
    right: vec4f,
    up: vec4f,
    forward: vec4f,
}

@group(0) @binding(0) var<uniform> settings: Settings;
@group(0) @binding(1) var depth_map: texture_depth_2d;
@group(0) @binding(2) var normal_image: texture_2d<f32>;

const PI: f32 = 3.14159265;
const DIRECTIONS: i32 = 2;
const STEPS: i32 = 6;

// Right, up and away from the eye, in metres.
fn view_position(pixel: vec2i, depth: f32) -> vec3f {
    let away = settings.depth.y / (depth + settings.depth.x);
    let ray = settings.rays.xy + settings.rays.zw * (vec2f(pixel) + 0.5);
    return vec3f(ray * away, away);
}

@fragment fn occlusion(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let pixel = vec2i(at.xy);
    let size = vec2i(textureDimensions(depth_map));
    let depth = textureLoad(depth_map, pixel, 0);
    if depth == 0.0 {
        return vec4f(1.0);
    }
    let here = view_position(pixel, depth);
    let world = textureLoad(normal_image, pixel, 0).xyz * 2.0 - 1.0;
    let normal = normalize(vec3f(
        dot(settings.right.xyz, world),
        dot(settings.up.xyz, world),
        dot(settings.forward.xyz, world),
    ));
    let eye = normalize(-here);
    let radius = settings.depth.z;
    let reach = min(radius * settings.depth.w / here.z, 128.0);
    if reach < 1.0 {
        return vec4f(1.0);
    }
    // Sixteen different turns and offsets repeat every four pixels, for the blur to average.
    let cell = (pixel.x & 3) + (pixel.y & 3) * 4;
    let turn = f32((cell * 7) & 15) / 16.0;
    let offset = f32((cell * 11 + 5) & 15) / 16.0;
    var light = 0.0;
    for (var i = 0; i < DIRECTIONS; i++) {
        let angle = (f32(i) + turn) * PI / f32(DIRECTIONS);
        let step = vec2f(cos(angle), sin(angle));
        // The plane through the eye that this line of the image lies in.
        let line = vec3f(step.x, -step.y, 0.0);
        let across = line - eye * dot(line, eye);
        let out_of_plane = normalize(cross(line, eye));
        let flat = normal - out_of_plane * dot(normal, out_of_plane);
        let flat_length = max(length(flat), 1e-4);
        let bend = clamp(dot(flat, eye) / flat_length, -1.0, 1.0);
        let tilt = sign(dot(across, flat)) * acos(bend);
        var horizon = vec2f(-1.0);
        for (var side = 0; side < 2; side++) {
            let away = select(-1.0, 1.0, side == 1);
            for (var j = 0; j < STEPS; j++) {
                let share = (f32(j) + offset + 0.1) / f32(STEPS);
                let there = pixel + vec2i(round(step * away * max(share * share * reach, f32(j) + 1.0)));
                if any(there < vec2i(0)) || any(there >= size) {
                    break;
                }
                let gap = view_position(there, textureLoad(depth_map, there, 0)) - here;
                let square = dot(gap, gap);
                // Surfaces count less towards the radius, and not at all beyond.
                let nearness = clamp(1.0 - square / (radius * radius), 0.0, 1.0);
                let cosine = dot(gap, eye) / max(sqrt(square), 1e-6);
                horizon[side] = max(horizon[side], mix(-1.0, cosine, nearness));
            }
        }
        // Angles from the eye to the horizons, cut off at the surface itself.
        let low = tilt + max(-acos(horizon.x) - tilt, -PI / 2.0);
        let high = tilt + min(acos(horizon.y) - tilt, PI / 2.0);
        let arcs = -cos(2.0 * low - tilt) + 2.0 * low * sin(tilt)
            - cos(2.0 * high - tilt) + 2.0 * high * sin(tilt)
            + 2.0 * cos(tilt);
        light += flat_length * arcs * 0.25;
    }
    let share = clamp(light / f32(DIRECTIONS), 0.0, 1.0);
    return vec4f(vec3f(mix(1.0, share, settings.right.w)), 1.0);
}

@group(0) @binding(3) var occlusion_map: texture_2d<f32>;

// Averages the sixteen turns, without mixing surfaces at different distances.
@fragment fn blur(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let pixel = vec2i(at.xy);
    let size = vec2i(textureDimensions(depth_map));
    let depth = textureLoad(depth_map, pixel, 0);
    if depth == 0.0 {
        return vec4f(1.0);
    }
    let away = settings.depth.y / (depth + settings.depth.x);
    var sum = 0.0;
    var total = 0.0;
    for (var y = -2; y < 2; y++) {
        for (var x = -2; x < 2; x++) {
            let there = clamp(pixel + vec2i(x, y), vec2i(0), size - 1);
            let other = settings.depth.y / (textureLoad(depth_map, there, 0) + settings.depth.x);
            let weight = max(1.0 - abs(other - away) / (settings.depth.z * 0.25), 0.0) + 1e-4;
            sum += textureLoad(occlusion_map, there, 0).r * weight;
            total += weight;
        }
    }
    return vec4f(vec3f(sum / total), 1.0);
}
