// Copies the map of what stands still around a lamp, for what moves to be drawn over it.

struct Face {
    view_projection: mat4x4f,
    layer: vec4u,
}

@group(0) @binding(0) var<uniform> face: Face;
@group(0) @binding(1) var still: texture_depth_2d_array;

@fragment fn copy(@builtin(position) at: vec4f) -> @builtin(frag_depth) f32 {
    return textureLoad(still, vec2i(at.xy), i32(face.layer.x), 0);
}
