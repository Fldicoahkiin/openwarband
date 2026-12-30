// Turns linear HDR radiance into display colour for an 8-bit target.

struct Settings {
    // x exposure, y tone curve: 0 none, 1 neutral, 2 film, z how much of the glow is added, w 1 if the picture
    // holds light to the power of 1 / 2.2. The glow has the exposure in it.
    options: vec4f,
    // x contrast, y saturation, z one through the square of the light that film shows as white
    grade: vec4f,
}

@group(0) @binding(0) var<uniform> settings: Settings;
@group(0) @binding(1) var radiance: texture_2d<f32>;
// Half the size of the picture. Black if there is none
@group(0) @binding(2) var glow: texture_2d<f32>;
@group(0) @binding(3) var image_sampler: sampler;
// How much the eye has adapted, as a factor to the exposure. One texel
@group(0) @binding(4) var adapted: texture_2d<f32>;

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

fn added(at: vec4f) -> vec3f {
    let uv = at.xy / vec2f(textureDimensions(radiance));
    return textureSampleLevel(glow, image_sampler, uv, 0.0).rgb * settings.options.z;
}

// Contrast turns brightness around middle grey, and leaves the colour. Middle grey stays.
fn graded(color: vec3f) -> vec3f {
    const MIDDLE: f32 = 0.18;
    let contrast = settings.grade.x;
    let saturation = settings.grade.y;
    if contrast == 1.0 && saturation == 1.0 {
        return color;
    }
    let bright = dot(color, vec3f(0.2126, 0.7152, 0.0722));
    let wanted = MIDDLE * pow(max(bright, 1e-6) / MIDDLE, contrast);
    let turned = color * (wanted / max(bright, 1e-6));
    return max(mix(vec3f(wanted), turned, saturation), vec3f(0.0));
}

fn exposure() -> f32 {
    return settings.options.x * textureLoad(adapted, vec2i(0), 0).r;
}

@fragment fn display(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let texel = textureLoad(radiance, vec2i(at.xy), 0);
    var color = graded(max(texel.rgb * exposure(), vec3f(0.0)) + added(at));
    if settings.options.y == 1.0 {
        color = neutral(color);
    }
    if settings.options.y == 2.0 {
        color = color * (1.0 + color * settings.grade.z) / (1.0 + color);
    }
    return vec4f(encode(clamp(color, vec3f(0.0), vec3f(1.0))), texel.a);
}

// For HDR targets, which take the light as it is.
@fragment fn copy(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let texel = textureLoad(radiance, vec2i(at.xy), 0);
    if settings.options.w != 0.0 {
        return vec4f(pow(max(texel.rgb, vec3f(0.0)), vec3f(2.2)), texel.a);
    }
    return vec4f(texel.rgb + added(at) / max(exposure(), 1e-6), texel.a);
}
