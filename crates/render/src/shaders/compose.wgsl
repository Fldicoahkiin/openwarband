// Puts ambient light back into the picture, as far as occlusion lets it through.

@group(0) @binding(0) var color_image: texture_2d<f32>;
@group(0) @binding(1) var ambient_image: texture_2d<f32>;
@group(0) @binding(2) var occlusion_map: texture_2d<f32>;

@fragment fn compose(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let pixel = vec2i(at.xy);
    let color = textureLoad(color_image, pixel, 0);
    let ambient = textureLoad(ambient_image, pixel, 0).rgb;
    return vec4f(color.rgb + ambient * textureLoad(occlusion_map, pixel, 0).r, color.a);
}
