// Prepares the light of a sky map: its radiance blurred for every roughness, and its irradiance.

struct Settings {
    // x roughness, 0 to only shrink the image, y 1 for irradiance
    options: vec4f,
}

@group(0) @binding(0) var<uniform> settings: Settings;
// The sky map itself to shrink it, and the shrunk image for everything else.
@group(0) @binding(1) var source: texture_2d<f32>;
@group(0) @binding(2) var source_sampler: sampler;

const PI: f32 = 3.14159265;
const SIZE: vec2f = vec2f(256.0, 128.0);

fn direction(uv: vec2f) -> vec3f {
    let heading = (uv.x - 0.5) * 2.0 * PI;
    let from_top = uv.y * PI;
    return vec3f(sin(heading) * sin(from_top), cos(heading) * sin(from_top), cos(from_top));
}

fn position(d: vec3f) -> vec2f {
    let heading = atan2(d.x, select(d.y, 1e-6, abs(d.x) + abs(d.y) < 1e-6));
    return vec2f(heading / (2.0 * PI) + 0.5, acos(clamp(d.z, -1.0, 1.0)) / PI);
}

// Mean of the source under one pixel. Every sample takes in two by two texels.
@fragment fn shrink(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let count = clamp(vec2i(vec2f(textureDimensions(source)) / SIZE / 2.0), vec2i(1), vec2i(16));
    var sum = vec3f(0.0);
    for (var y = 0; y < count.y; y++) {
        for (var x = 0; x < count.x; x++) {
            let offset = (vec2f(f32(x), f32(y)) + 0.5) / vec2f(count) - 0.5;
            sum += textureSampleLevel(source, source_sampler, (at.xy + offset) / SIZE, 0.0).rgb;
        }
    }
    return vec4f(sum / f32(count.x * count.y), 1.0);
}

// Light that a white diffuse surface facing each way would show: irradiance / pi.
@fragment fn irradiance(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let normal = direction(at.xy / SIZE);
    let steps = vec2i(64, 32);
    var sum = vec3f(0.0);
    var total = 0.0;
    for (var y = 0; y < steps.y; y++) {
        for (var x = 0; x < steps.x; x++) {
            let uv = (vec2f(f32(x), f32(y)) + 0.5) / vec2f(steps);
            let weight = max(dot(normal, direction(uv)), 0.0) * sin(uv.y * PI);
            // Between four texels, for their mean.
            sum += textureSampleLevel(source, source_sampler, uv, 0.0).rgb * weight;
            total += weight;
        }
    }
    return vec4f(sum / total, 1.0);
}

const SAMPLES: u32 = 128u;

// Radiance around each direction as a rough surface would mirror it, seen from straight above.
@fragment fn blur(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let normal = direction(at.xy / SIZE);
    let side = normalize(cross(select(vec3f(0.0, 0.0, 1.0), vec3f(1.0, 0.0, 0.0), abs(normal.z) > 0.9), normal));
    let other = cross(normal, side);
    let alpha = settings.options.x * settings.options.x;
    var sum = vec3f(0.0);
    var total = 0.0;
    for (var i = 0u; i < SAMPLES; i++) {
        // Half vectors with the density of the GGX distribution.
        let share = (f32(i) + 0.5) / f32(SAMPLES);
        let angle = f32(i) * 2.39996323;
        let cosine = sqrt((1.0 - share) / (1.0 + (alpha * alpha - 1.0) * share));
        let sine = sqrt(max(1.0 - cosine * cosine, 0.0));
        let half_way = (side * cos(angle) + other * sin(angle)) * sine + normal * cosine;
        let light = half_way * 2.0 * dot(normal, half_way) - normal;
        let weight = dot(normal, light);
        if weight > 0.0 {
            sum += textureSampleLevel(source, source_sampler, position(light), 0.0).rgb * weight;
            total += weight;
        }
    }
    return vec4f(sum / total, 1.0);
}
