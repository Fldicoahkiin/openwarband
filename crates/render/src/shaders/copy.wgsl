// The same picture once more, for draws that read it while they add to it.

@group(0) @binding(0) var image: texture_2d<f32>;

@fragment fn copy(@builtin(position) at: vec4f) -> @location(0) vec4f {
    return textureLoad(image, vec2i(at.xy), 0);
}
