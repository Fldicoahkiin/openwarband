// Turns linear HDR radiance into display colour for an 8-bit target.

struct Output {
    // x exposure, y 1 to apply the tone curve
    options: vec4f,
}

@group(0) @binding(0) var<uniform> settings: Output;
@group(0) @binding(1) var radiance: texture_2d<f32>;

@vertex fn vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    // One triangle that covers the target.
    let corner = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4f(corner * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0);
}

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

@fragment fn fragment(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let texel = textureLoad(radiance, vec2i(at.xy), 0);
    var color = max(texel.rgb * settings.options.x, vec3f(0.0));
    if settings.options.y != 0.0 {
        color = neutral(color);
    }
    return vec4f(encode(clamp(color, vec3f(0.0), vec3f(1.0))), texel.a);
}
