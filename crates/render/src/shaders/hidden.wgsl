// Whether a box lies behind the farthest depth of every tile that it touches. Whoever builds on this has `settings`
// with the view, the picture and the sizes of tiles, and `tiles`.

fn hidden(center: vec3f, extent: vec3f) -> bool {
    if settings.picture.z == 0.0 {
        return false;
    }
    let m = settings.view_projection;
    let middle = m * vec4f(center, 1.0);
    let x = m[0] * extent.x;
    let y = m[1] * extent.y;
    let z = m[2] * extent.z;
    var low = vec2f(1e9);
    var high = vec2f(-1e9);
    var nearest = 0.0;
    for (var i = 0u; i < 8u; i++) {
        let side = vec3f(vec3u(i, i >> 1u, i >> 2u) & vec3u(1u)) * 2.0 - 1.0;
        let corner = middle + x * side.x + y * side.y + z * side.z;
        // It reaches in front of the near plane, where nothing can hide it.
        if corner.w <= 0.0 || corner.z >= corner.w {
            return false;
        }
        let at = corner.xyz / corner.w;
        low = min(low, at.xy);
        high = max(high, at.xy);
        nearest = max(nearest, at.z);
    }
    // To pixels from the top left, and one more on each side.
    let size = settings.picture.xy;
    let first = (vec2f(low.x, -high.y) * 0.5 + 0.5) * size - 1.0;
    let last = (vec2f(high.x, -low.y) * 0.5 + 0.5) * size + 1.0;
    // The tiles know nothing about what lies outside of their picture.
    if any(first >= size) || any(last < vec2f(0.0)) {
        return false;
    }
    let a = vec2u(clamp(first, vec2f(0.0), size - 1.0));
    let b = vec2u(clamp(last, vec2f(0.0), size - 1.0));
    for (var i = 0u; i < LEVELS; i++) {
        let from_tile = a / (EDGE << i);
        let to_tile = b / (EDGE << i);
        if all(to_tile - from_tile <= vec2u(1u)) {
            let level = settings.levels[i];
            let upper = level.x + from_tile.y * level.y;
            let lower = level.x + to_tile.y * level.y;
            let farthest = min(
                min(tiles[upper + from_tile.x], tiles[upper + to_tile.x]),
                min(tiles[lower + from_tile.x], tiles[lower + to_tile.x]),
            );
            // A little closer, for rounding.
            return nearest * 1.0001 < farthest;
        }
    }
    return false;
}
