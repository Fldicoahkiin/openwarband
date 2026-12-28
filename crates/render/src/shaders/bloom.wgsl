// Light that spreads around what is brighter than white, as it does in a lens and in an eye.
//
// What lies above white goes through images of half the size, a quarter and so on, and back up again.
// The filters are those of Jimenez, "Next Generation Post Processing in Call of Duty: Advanced
// Warfare", 2014: neither a small bright point nor a slow camera makes it pulse or show squares.

struct Settings {
    // x exposure, y share of each smaller image compared with the one before it
    options: vec4f,
}

// No colour of a point counts for more. A clear sky is many times as bright as white in blue alone, and
// would colour whatever stands before it.
const MOST: f32 = 2.0;

@group(0) @binding(0) var<uniform> settings: Settings;
// What is made smaller, or the image that the light of the smaller one is added to
@group(0) @binding(1) var image: texture_2d<f32>;
@group(0) @binding(2) var smaller: texture_2d<f32>;
// Held at the edges
@group(0) @binding(3) var image_sampler: sampler;
// How much the eye has adapted, as a factor to the exposure. One texel
@group(0) @binding(4) var adapted: texture_2d<f32>;

fn read(uv: vec2f, x: f32, y: f32) -> vec3f {
    let step = 1.0 / vec2f(textureDimensions(image));
    return textureSampleLevel(image, image_sampler, uv + vec2f(x, y) * step, 0.0).rgb;
}

// One target texel is as large as two of the image.
fn place(at: vec4f) -> vec2f {
    return at.xy * 2.0 / vec2f(textureDimensions(image));
}

// What is above white in the picture, and nothing of anything else. The brightest channel decides, so
// that embers glow too, which are only brighter than white in red.
fn above(color: vec3f) -> vec3f {
    let exposure = settings.options.x * textureLoad(adapted, vec2i(0), 0).r;
    let seen = max(color * exposure, vec3f(0.0));
    let most = max(seen.r, max(seen.g, seen.b));
    let over = max(most - 1.0, 0.0);
    // Begins softly, or a surface that wavers around white would flicker.
    let light = seen * (over * over / ((over + 0.5) * max(most, 1.0)));
    return light / (1.0 + light / MOST);
}

// Points that are much brighter than their neighbours count less. They would light up a whole square.
fn calm(color: vec3f) -> vec4f {
    let weight = 1.0 / (1.0 + max(color.r, max(color.g, color.b)));
    return vec4f(color * weight, weight);
}

// Five overlapping squares of two by two samples, each between four texels.
@fragment fn first(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let uv = place(at);
    let nw = above(read(uv, -2.0, -2.0));
    let n = above(read(uv, 0.0, -2.0));
    let ne = above(read(uv, 2.0, -2.0));
    let w = above(read(uv, -2.0, 0.0));
    let middle = above(read(uv, 0.0, 0.0));
    let e = above(read(uv, 2.0, 0.0));
    let sw = above(read(uv, -2.0, 2.0));
    let s = above(read(uv, 0.0, 2.0));
    let se = above(read(uv, 2.0, 2.0));
    let a = above(read(uv, -1.0, -1.0));
    let b = above(read(uv, 1.0, -1.0));
    let c = above(read(uv, -1.0, 1.0));
    let d = above(read(uv, 1.0, 1.0));
    var sum = calm((a + b + c + d) * 0.25) * 0.5;
    sum += calm((nw + n + w + middle) * 0.25) * 0.125;
    sum += calm((n + ne + middle + e) * 0.25) * 0.125;
    sum += calm((w + middle + sw + s) * 0.25) * 0.125;
    sum += calm((middle + e + s + se) * 0.25) * 0.125;
    return vec4f(sum.rgb / sum.a, 1.0);
}

@fragment fn down(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let uv = place(at);
    var sum = (read(uv, -1.0, -1.0) + read(uv, 1.0, -1.0) + read(uv, -1.0, 1.0) + read(uv, 1.0, 1.0)) * 0.125;
    sum += read(uv, 0.0, 0.0) * 0.125;
    sum += (read(uv, 0.0, -2.0) + read(uv, -2.0, 0.0) + read(uv, 2.0, 0.0) + read(uv, 0.0, 2.0)) * 0.0625;
    sum += (read(uv, -2.0, -2.0) + read(uv, 2.0, -2.0) + read(uv, -2.0, 2.0) + read(uv, 2.0, 2.0)) * 0.03125;
    return vec4f(sum, 1.0);
}

// A tent over three by three texels of the smaller image, on top of this one.
@fragment fn up(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let uv = at.xy / vec2f(textureDimensions(image));
    let step = 1.0 / vec2f(textureDimensions(smaller));
    var sum = vec3f(0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let weight = f32((2 - abs(x)) * (2 - abs(y))) / 16.0;
            let there = uv + vec2f(f32(x), f32(y)) * step;
            sum += textureSampleLevel(smaller, image_sampler, there, 0.0).rgb * weight;
        }
    }
    return vec4f(textureLoad(image, vec2i(at.xy), 0).rgb + sum * settings.options.y, 1.0);
}
