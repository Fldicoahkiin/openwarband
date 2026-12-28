// Turns linear HDR radiance into display colour for an 8-bit target.

struct Settings {
    // x exposure, y tone curve: 0 none, 1 neutral, 2 film
    options: vec4f,
}

@group(0) @binding(0) var<uniform> settings: Settings;
@group(0) @binding(1) var radiance: texture_2d<f32>;

// Khronos PBR Neutral tone mapper, from the published specification. Colours below the
// shoulder keep their hue and saturation, so textures stay comparable with their source.
fn neutral(value: vec3f) -> vec3f {
    let start = 0.8 - 0.04;
    let desaturation = 0.15;
    let low = min(value.r, min(value.g, value.b));
    let offset = select(0.04, low - 6.25 * low * low, low < 0.08);
    let color = value - offset;
    let peak = max(color.r, max(color.g, color.b));
    if peak < start {
        return color;
    }
    let d = 1.0 - start;
    let compressed = 1.0 - d * d / (peak + d - start);
    let g = 1.0 - 1.0 / (desaturation * (peak - compressed) + 1.0);
    return mix(color * compressed / peak, vec3f(compressed), g);
}

fn encode(c: vec3f) -> vec3f {
    let low = c * 12.92;
    let high = 1.055 * pow(abs(c), vec3f(1.0 / 2.4)) - 0.055;
    return select(high, low, c <= vec3f(0.0031308));
}

@fragment fn display(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let texel = textureLoad(radiance, vec2i(at.xy), 0);
    var color = max(texel.rgb * settings.options.x, vec3f(0.0));
    if settings.options.y == 1.0 {
        color = neutral(color);
    }
    if settings.options.y == 2.0 {
        color = color / (1.0 + color);
    }
    return vec4f(encode(clamp(color, vec3f(0.0), vec3f(1.0))), texel.a);
}

// For HDR targets, which take the light as it is.
@fragment fn copy(@builtin(position) at: vec4f) -> @location(0) vec4f {
    return textureLoad(radiance, vec2i(at.xy), 0);
}
