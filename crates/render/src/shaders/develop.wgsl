// Turns the light of a scene into a picture as the original does: glow, exposure by the brightness of the
// picture, and one of four curves.
//
// The rules are those of `postFX.fx`, which TaleWorlds gives to authors of modules. Brightness and glow are
// worked out with the numbers of a picture, which are light to the power of 1 / 2.2.

struct Settings {
    // x range of the picture, y factor of the exposure, z of the mean, w of the most
    exposure: vec4f,
    // x number from which on it glows, y power of what is above, z power of the blurred picture, w how much of it
    // is added
    glow: vec4f,
    // x which curve, y share of the way that the eye goes in this picture, z 1 if it adapts at all, w 1 if
    // `image` holds light to the power of 1 / 2.2 already
    options: vec4f,
}

const MIDDLE: f32 = 0.85;
const LEAST_EXPOSURE: f32 = 0.15;
const MOST_EXPOSURE: f32 = 3.0;
// Mean and most brightness for an eye that does not adapt.
const FIXED: vec2f = vec2f(0.5, 10.2);

@group(0) @binding(0) var<uniform> settings: Settings;
@group(0) @binding(1) var image: texture_2d<f32>;
// The blurred picture, or what the eye saw in the picture before
@group(0) @binding(2) var other: texture_2d<f32>;
// Held at the edges
@group(0) @binding(3) var image_sampler: sampler;
// Mean and most brightness. One texel
@group(0) @binding(4) var seen: texture_2d<f32>;

fn brightness() -> vec2f {
    return select(FIXED, textureLoad(seen, vec2i(0), 0).rg, settings.options.z != 0.0);
}

// An eighth of the size, with numbers from 0 to 1 for the whole range.
@fragment fn shrink(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let size = vec2f(textureDimensions(image));
    var sum = vec3f(0.0);
    for (var y = 0; y < 4; y++) {
        for (var x = 0; x < 4; x++) {
            // Between four pixels each time
            let place = at.xy * 8.0 + vec2f(f32(x), f32(y)) * 2.0 - 3.0;
            let held = max(textureSampleLevel(image, image_sampler, place / size, 0.0).rgb, vec3f(0.0));
            sum += select(pow(held, vec3f(1.0 / 2.2)), held, settings.options.w != 0.0);
        }
    }
    return vec4f(sum / 16.0 / settings.exposure.x, 1.0);
}

@fragment fn bright(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let exposure = (MIDDLE + 0.15 * MIDDLE / (1e-5 + brightness().x)) * settings.exposure.y;
    let number = textureLoad(image, vec2i(at.xy), 0).rgb * settings.exposure.x;
    let above = max(number * clamp(exposure, LEAST_EXPOSURE, MOST_EXPOSURE) - settings.glow.x, vec3f(0.0));
    let sum = dot(above, vec3f(0.5));
    if sum <= 0.0 {
        return vec4f(0.0, 0.0, 0.0, 1.0);
    }
    let glow = above * (pow(sum, settings.glow.y) / sum);
    return vec4f(select(glow, vec3f(0.0), dot(glow, glow) > 1000.0) / settings.exposure.x, 1.0);
}

// Weights of the texels at 0 to 3 and at 4 to 7 steps to either side.
const NEAR: vec4f = vec4f(0.256, 0.240, 0.144, 0.135);
const FAR: vec4f = vec4f(0.120, 0.065, 0.030, 0.010);

fn beside(at: vec4f, offset: vec2i) -> vec3f {
    let last = vec2i(textureDimensions(image)) - 1;
    let one = clamp(vec2i(at.xy) + offset, vec2i(0), last);
    let two = clamp(vec2i(at.xy) - offset, vec2i(0), last);
    return textureLoad(image, one, 0).rgb + textureLoad(image, two, 0).rgb;
}

fn blurred(at: vec4f, step: vec2i) -> vec4f {
    var sum = vec3f(0.0);
    for (var n = 0; n < 4; n++) {
        sum += beside(at, step * n) * NEAR[n] + beside(at, step * (n + 4)) * FAR[n];
    }
    return vec4f(sum, 1.0);
}

@fragment fn across(@builtin(position) at: vec4f) -> @location(0) vec4f {
    return blurred(at, vec2i(1, 0));
}

@fragment fn down(@builtin(position) at: vec4f) -> @location(0) vec4f {
    return blurred(at, vec2i(0, 1));
}

// Mean and most brightness in an image of 64 by 64, from sixteen places for each texel.
@fragment fn measure(@builtin(position) at: vec4f) -> @location(0) vec4f {
    var sum = 0.0;
    var most = 0.0;
    for (var y = 0; y < 4; y++) {
        for (var x = 0; x < 4; x++) {
            let uv = (floor(at.xy) + (vec2f(f32(x), f32(y)) + 0.5) / 4.0) / 64.0;
            let number = textureSampleLevel(image, image_sampler, uv, 0.0).rgb * settings.exposure.x;
            let light = dot(number, vec3f(0.299, 0.587, 0.114));
            sum += light;
            most = max(most, light);
        }
    }
    return vec4f(sum / 16.0, most, 0.0, 1.0);
}

// Four by four texels become one. Bright parts count for more in the mean.
fn gathered(at: vec4f) -> vec2f {
    let corner = vec2i(at.xy) * 4;
    var sum = 0.0;
    var most = 0.0;
    for (var y = 0; y < 4; y++) {
        for (var x = 0; x < 4; x++) {
            let here = textureLoad(image, corner + vec2i(x, y), 0).rg;
            sum += here.x * here.x;
            most = max(most, here.y);
        }
    }
    return vec2f(sqrt(sum / 16.0), most);
}

@fragment fn gather(@builtin(position) at: vec4f) -> @location(0) vec4f {
    return vec4f(gathered(at), 0.0, 1.0);
}

@fragment fn adapt(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let now = mix(textureLoad(other, vec2i(0), 0).rg, gathered(at), settings.options.y);
    return vec4f(now.x, max(now.y, 0.1), 0.0, 1.0);
}

fn curved(light: vec3f) -> vec3f {
    let eye = brightness() * settings.exposure.zw;
    let exposure = clamp(MIDDLE / (1e-5 + eye.x) * settings.exposure.y, LEAST_EXPOSURE, MOST_EXPOSURE);
    let color = light * exposure;
    switch u32(settings.options.x) {
        case 0u: {
            return color;
        }
        case 1u: {
            return 1.0 - exp2(-color);
        }
        case 2u: {
            return color / (color + 1.0);
        }
        default: {
            let high = exposure / max(eye.x, 1e-5) * max(color.r, max(color.g, color.b));
            return color * (high * (1.0 + high / max(eye.y, 1e-5)) / (1.0 + high));
        }
    }
}

@fragment fn show(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let texel = textureLoad(image, vec2i(at.xy), 0);
    let uv = at.xy / vec2f(textureDimensions(image));
    let around = max(textureSampleLevel(other, image_sampler, uv, 0.0).rgb, vec3f(0.0));
    let glow = pow(around, vec3f(settings.glow.z)) * settings.exposure.x * settings.glow.w;
    let held = max(texel.rgb, vec3f(0.0));
    let light = select(held, pow(held, vec3f(2.2)), settings.options.w != 0.0);
    let color = clamp(curved(light + glow), vec3f(0.0), vec3f(1.0));
    return vec4f(pow(color, vec3f(1.0 / 2.2)), texel.a);
}
