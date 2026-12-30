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

// For a picture that holds light to the power of 1 / 2.2.
@fragment fn compose_numbers(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let pixel = vec2i(at.xy);
    let color = textureLoad(color_image, pixel, 0);
    let ambient = textureLoad(ambient_image, pixel, 0).rgb * textureLoad(occlusion_map, pixel, 0).r;
    let light = pow(max(color.rgb, vec3f(0.0)), vec3f(2.2)) + ambient;
    return vec4f(pow(light, vec3f(1.0 / 2.2)), color.a);
}
