// Temporal antialiasing: each frame is moved by a part of a pixel, and blended with where the
// picture was before.

struct Settings {
    // xy size of the picture, z share of the new frame, w 1 when there is a frame before
    options: vec4f,
    // Shift of this frame in pixels, right and down
    shift: vec4f,
}

@group(0) @binding(0) var<uniform> settings: Settings;
@group(0) @binding(1) var color_image: texture_2d<f32>;
@group(0) @binding(2) var history: texture_2d<f32>;
@group(0) @binding(3) var depth_map: texture_depth_2d;
@group(0) @binding(4) var motion_image: texture_2d<f32>;
@group(0) @binding(5) var image_sampler: sampler;

// Brightness and two differences. Neighbouring colours line up along the first.
fn split(c: vec3f) -> vec3f {
    return vec3f(dot(c, vec3f(0.25, 0.5, 0.25)), 0.5 * (c.r - c.b), dot(c, vec3f(-0.25, 0.5, -0.25)));
}

fn join(c: vec3f) -> vec3f {
    let low = c.x - c.z;
    return vec3f(low + c.y, c.x + c.z, low - c.y);
}

// Squeezes brightness into 0 to 1, so that one bright pixel does not outweigh its neighbours.
fn squeeze(c: vec3f) -> vec3f {
    return c / (1.0 + max(c.r, max(c.g, c.b)));
}

fn release(c: vec3f) -> vec3f {
    return c / max(1.0 - max(c.r, max(c.g, c.b)), 1e-3);
}

// A Catmull-Rom filter in five bilinear samples, which keeps the history sharp. After Jimenez,
// "Filmic SMAA", 2016.
fn read_history(uv: vec2f) -> vec4f {
    let size = settings.options.xy;
    let at = uv * size;
    let middle = floor(at - 0.5) + 0.5;
    let f = at - middle;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (-0.5 + 0.5 * f);
    let inner = w1 + w2;
    let a = (middle - 1.0) / size;
    let b = (middle + w2 / inner) / size;
    let c = (middle + 2.0) / size;
    var sum = textureSampleLevel(history, image_sampler, b, 0.0) * inner.x * inner.y;
    sum += textureSampleLevel(history, image_sampler, vec2f(a.x, b.y), 0.0) * w0.x * inner.y;
    sum += textureSampleLevel(history, image_sampler, vec2f(c.x, b.y), 0.0) * w3.x * inner.y;
    sum += textureSampleLevel(history, image_sampler, vec2f(b.x, a.y), 0.0) * inner.x * w0.y;
    sum += textureSampleLevel(history, image_sampler, vec2f(b.x, c.y), 0.0) * inner.x * w3.y;
    let total = inner.x * inner.y + (w0.x + w3.x) * inner.y + inner.x * (w0.y + w3.y);
    return max(sum / total, vec4f(0.0));
}

@fragment fn resolve(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let pixel = vec2i(at.xy);
    let last = vec2i(settings.options.xy) - 1;
    var sum = vec3f(0.0);
    var squares = vec3f(0.0);
    var fresh = vec4f(0.0);
    var weights = 0.0;
    var nearest = -1.0;
    var source = pixel;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let there = clamp(pixel + vec2i(x, y), vec2i(0), last);
            let texel = textureLoad(color_image, there, 0);
            let color = vec4f(split(squeeze(texel.rgb)), texel.a);
            sum += color.rgb;
            squares += color.rgb * color.rgb;
            // Weight by distance from where the pixel would be without the shift.
            let gap = vec2f(f32(x), f32(y)) - settings.shift.xy;
            let weight = exp(-2.29 * dot(gap, gap));
            fresh += color * weight;
            weights += weight;
            // The nearest surface decides on the motion, so that edges move with what is in front.
            let depth = textureLoad(depth_map, there, 0);
            if depth > nearest {
                nearest = depth;
                source = there;
            }
        }
    }
    fresh /= weights;
    let uv = at.xy / settings.options.xy - textureLoad(motion_image, source, 0).xy;
    if settings.options.w == 0.0 || any(uv < vec2f(0.0)) || any(uv > vec2f(1.0)) {
        return vec4f(release(join(fresh.rgb)), fresh.a);
    }
    let old = read_history(uv);
    // What the neighbourhood does not contain now was covered or lit differently before.
    let mean = sum / 9.0;
    let spread = sqrt(max(squares / 9.0 - mean * mean, vec3f(0.0))) * 1.25;
    let before = clamp(split(squeeze(old.rgb)), mean - spread, mean + spread);
    let share = settings.options.z;
    return vec4f(release(join(mix(before, fresh.rgb, share))), mix(old.a, fresh.a, share));
}
