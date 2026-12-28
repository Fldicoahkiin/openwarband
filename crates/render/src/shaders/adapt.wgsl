// How bright a picture is on the whole, and how an eye gets used to it.

struct Settings {
    // x exposure, y and z the logarithms to the base of two of the mean brightness between which
    // nothing changes, w share of the way to what the eye wants that it goes in this picture
    options: vec4f,
    // x how many times slower it gets used to the dark
    more: vec4f,
}

@group(0) @binding(0) var<uniform> settings: Settings;
@group(0) @binding(1) var image: texture_2d<f32>;
// What it was in the picture before. One texel
@group(0) @binding(2) var before: texture_2d<f32>;
// Held at the edges
@group(0) @binding(3) var image_sampler: sampler;

fn level(color: vec3f) -> f32 {
    return log2(max(dot(color, vec3f(0.2126, 0.7152, 0.0722)), 1e-4));
}

// Mean logarithm of the brightness in a small image of 64 by 64. Sixteen places of the picture for
// each texel are enough, since it changes slowly from one to the next.
@fragment fn measure(@builtin(position) at: vec4f) -> @location(0) vec4f {
    var sum = 0.0;
    for (var y = 0; y < 4; y++) {
        for (var x = 0; x < 4; x++) {
            let uv = (floor(at.xy) + (vec2f(f32(x), f32(y)) + 0.5) / 4.0) / 64.0;
            sum += level(textureSampleLevel(image, image_sampler, uv, 0.0).rgb);
        }
    }
    return vec4f(sum / 16.0, 0.0, 0.0, 1.0);
}

// Four by four texels become one.
@fragment fn gather(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let corner = vec2i(at.xy) * 4;
    var sum = 0.0;
    for (var y = 0; y < 4; y++) {
        for (var x = 0; x < 4; x++) {
            sum += textureLoad(image, corner + vec2i(x, y), 0).r;
        }
    }
    return vec4f(sum / 16.0, 0.0, 0.0, 1.0);
}

// `image` is the single texel of the mean.
@fragment fn adapt(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let mean = textureLoad(image, vec2i(0), 0).r + log2(max(settings.options.x, 1e-6));
    let wanted = clamp(mean, settings.options.y, settings.options.z) - mean;
    let old = log2(max(textureLoad(before, vec2i(0), 0).r, 1e-6));
    // The eye opens for the dark more slowly than it closes for the light.
    let speed = settings.options.w;
    let share = select(speed, 1.0 - pow(1.0 - speed, 1.0 / settings.more.x), wanted > old);
    return vec4f(exp2(mix(old, wanted, share)), 0.0, 0.0, 1.0);
}
