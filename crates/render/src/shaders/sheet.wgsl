// Flat pieces over a finished picture: what menus, texts and signs are made of.
//
// Every colour here is a number as the screen gets it, and halves are mixed as such. That is how the game
// draws its menus. Pictures are read as they are stored.

struct Settings {
    // From points of the picture, counted from the top left corner, to clip space
    scale: vec4f,
}

@group(0) @binding(0) var<uniform> settings: Settings;
@group(0) @binding(1) var picture: texture_2d<f32>;
@group(0) @binding(2) var picture_sampler: sampler;

struct Piece {
    @location(0) ab: vec4f,
    @location(1) cd: vec4f,
    @location(2) uv_ab: vec4f,
    @location(3) uv_cd: vec4f,
    @location(4) color_a: vec4f,
    @location(5) color_b: vec4f,
    @location(6) color_c: vec4f,
    @location(7) color_d: vec4f,
    // The rim around a letter
    @location(8) rim: vec4f,
}

struct Varying {
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
    @location(1) color: vec4f,
    @location(2) @interpolate(flat) rim: vec4f,
}

@vertex fn vertex(@builtin(vertex_index) index: u32, piece: Piece) -> Varying {
    // Two triangles, a b c and a c d.
    let corner = select(index - 2u, index, index < 3u);
    let second = index == 3u;
    let left = corner == 0u || second;
    var at = piece.cd.zw;
    var uv = piece.uv_cd.zw;
    var color = piece.color_d;
    if left {
        at = piece.ab.xy;
        uv = piece.uv_ab.xy;
        color = piece.color_a;
    } else if corner == 1u {
        at = piece.ab.zw;
        uv = piece.uv_ab.zw;
        color = piece.color_b;
    } else if corner == 2u {
        at = piece.cd.xy;
        uv = piece.uv_cd.xy;
        color = piece.color_c;
    }
    let clip = at * settings.scale.xy + vec2f(-1.0, 1.0);
    return Varying(vec4f(clip, 0.0, 1.0), uv, color, piece.rim);
}

@fragment fn picture_fragment(v: Varying) -> @location(0) vec4f {
    return textureSample(picture, picture_sampler, v.uv) * v.color;
}

@fragment fn solid_fragment(v: Varying) -> @location(0) vec4f {
    return vec4f(textureSample(picture, picture_sampler, v.uv).rgb * v.color.rgb, v.color.a);
}

@fragment fn shade_fragment(v: Varying) -> @location(0) vec4f {
    let color = textureSample(picture, picture_sampler, v.uv) * v.color;
    return vec4f(mix(vec3f(1.0), color.rgb, color.a), 1.0);
}

// Fonts of the game keep the letter in alpha. Their colour is white, and may be darker in a band around the
// letter, which is the rim. As in the original, the letter goes over into the rim where it covers a point only
// in part, so letters of a font without a band get dark edges.
@fragment fn letters_fragment(v: Varying) -> @location(0) vec4f {
    let texel = textureSample(picture, picture_sampler, v.uv);
    if v.rim.a == 0.0 {
        return vec4f(v.color.rgb, texel.a * v.color.a);
    }
    let band = clamp((1.0 - texel.r) * 1.25, 0.0, 1.0) * v.rim.a;
    let color = mix(v.rim.rgb, v.color.rgb, texel.a);
    return vec4f(color, clamp(texel.a + band, 0.0, 1.0) * v.color.a);
}
