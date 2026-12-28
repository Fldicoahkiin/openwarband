// The farthest depth in each tile of the picture, and in tiles of twice the size, and so on.

const EDGE: u32 = 8u;

struct Level {
    // x place of the first tile, yz tiles across and down
    source: vec4u,
    result: vec4u,
}

@group(0) @binding(0) var<uniform> level: Level;
@group(0) @binding(1) var depth_map: texture_depth_2d;
@group(0) @binding(2) var<storage, read_write> tiles: array<f32>;

@compute @workgroup_size(8, 8) fn from_depth(@builtin(global_invocation_id) id: vec3u) {
    let across = level.result.y;
    if id.x >= across || id.y >= level.result.z {
        return;
    }
    let last = textureDimensions(depth_map) - 1u;
    // Depth is 1 at the near plane and 0 far away.
    var farthest = 1.0;
    for (var y = 0u; y < EDGE; y++) {
        for (var x = 0u; x < EDGE; x++) {
            let pixel = min(id.xy * EDGE + vec2u(x, y), last);
            farthest = min(farthest, textureLoad(depth_map, pixel, 0));
        }
    }
    tiles[level.result.x + id.y * across + id.x] = farthest;
}

@compute @workgroup_size(8, 8) fn from_tiles(@builtin(global_invocation_id) id: vec3u) {
    let across = level.result.y;
    if id.x >= across || id.y >= level.result.z {
        return;
    }
    let source = level.source;
    let last = source.yz - 1u;
    let a = id.xy * 2u;
    let b = min(a + 1u, last);
    let low = min(
        tiles[source.x + a.y * source.y + a.x],
        tiles[source.x + a.y * source.y + b.x],
    );
    let high = min(
        tiles[source.x + b.y * source.y + a.x],
        tiles[source.x + b.y * source.y + b.x],
    );
    tiles[level.result.x + id.y * across + id.x] = min(low, high);
}
