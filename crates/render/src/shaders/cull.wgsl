// Leaves out what others hide, and writes the draws of the rest.
//
// A box is hidden if its nearest point lies behind the farthest depth of every tile that it
// touches. The first round looks at the tiles of the frame before, which is a guess: it decides
// only on what is drawn first. The second round looks at the tiles of those draws, and gives a
// second chance to what the first one left out.
//
// Instances keep their order whatever the graphics card does first. So the same frame is always the
// same picture.

const LEVELS: u32 = 6u;
const EDGE: u32 = 8u;

struct Settings {
    // World to clip space of the tiles.
    view_projection: mat4x4f,
    // xy size of the picture in pixels, z 1 if there are tiles
    picture: vec4f,
    // x boxes, y batches, z words for each round, w 0 for the first round and 1 for the second
    counts: vec4u,
    // For each size of tiles: x place of the first one, yz tiles across and down
    levels: array<vec4u, LEVELS>,
}

struct Box {
    center: vec3f,
    instance: u32,
    extent: vec3f,
    pad: u32,
}

// Boxes in a row with the same mesh and material.
struct Batch {
    first: u32,
    count: u32,
    indices: u32,
    instance: u32,
}

@group(0) @binding(0) var<uniform> settings: Settings;
@group(0) @binding(1) var<storage, read> boxes: array<Box>;
@group(0) @binding(2) var<storage, read> batches: array<Batch>;
@group(0) @binding(3) var<storage, read> tiles: array<f32>;
// x a bit for each of 32 boxes that is drawn, y how many are drawn before them
@group(0) @binding(4) var<storage, read_write> words: array<vec2u>;
@group(0) @binding(5) var<storage, read_write> order: array<u32>;
@group(0) @binding(6) var<storage, read_write> numbers: array<u32>;
// For each round, instances and triangles that are drawn, and then how many boxes there are.
@group(0) @binding(7) var<storage, read_write> report: array<atomic<u32>>;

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

// Decides on 32 boxes.
@compute @workgroup_size(4) fn look(@builtin(global_invocation_id) id: vec3u) {
    let counts = settings.counts;
    if id.x >= counts.z {
        return;
    }
    let first = id.x * 32u;
    var drawn = 0u;
    if counts.w == 1u {
        drawn = words[id.x].x;
    }
    var seen = 0u;
    for (var i = 0u; i < 32u; i++) {
        if first + i >= counts.x {
            break;
        }
        if ((drawn >> i) & 1u) == 0u {
            let candidate = boxes[first + i];
            if !hidden(candidate.center, candidate.extent) {
                seen |= 1u << i;
            }
        }
    }
    words[counts.w * counts.z + id.x] = vec2u(seen, countOneBits(seen));
}

// Turns the number in each word into the sum of those before it.
@compute @workgroup_size(1) fn sum() {
    let counts = settings.counts;
    var total = 0u;
    for (var i = counts.w * counts.z; i < (counts.w + 1u) * counts.z; i++) {
        let own = words[i].y;
        words[i].y = total;
        total += own;
    }
    atomicStore(&report[counts.w * 2u], total);
    atomicStore(&report[counts.w * 2u + 1u], 0u);
    atomicStore(&report[4], counts.x);
}

// Lists the instances of 32 boxes.
@compute @workgroup_size(16) fn list(@builtin(global_invocation_id) id: vec3u) {
    let counts = settings.counts;
    if id.x >= counts.z {
        return;
    }
    let word = words[counts.w * counts.z + id.x];
    var at = counts.w * counts.x + word.y;
    for (var i = 0u; i < 32u; i++) {
        if ((word.x >> i) & 1u) == 1u {
            order[at] = boxes[id.x * 32u + i].instance;
            at++;
        }
    }
}

// Boxes that are drawn before one.
fn before(index: u32) -> u32 {
    let counts = settings.counts;
    let word = words[counts.w * counts.z + index / 32u];
    return word.y + countOneBits(word.x & ((1u << (index % 32u)) - 1u));
}

// Writes the numbers of a batch: indices, instances, first index, first vertex, first instance.
@compute @workgroup_size(16) fn write(@builtin(global_invocation_id) id: vec3u) {
    let counts = settings.counts;
    if id.x >= counts.y {
        return;
    }
    let batch = batches[id.x];
    let first = before(batch.first);
    let instances = before(batch.first + batch.count) - first;
    let at = (counts.w * counts.y + id.x) * 5u;
    numbers[at] = batch.indices;
    numbers[at + 1u] = instances;
    numbers[at + 2u] = 0u;
    numbers[at + 3u] = 0u;
    numbers[at + 4u] = counts.w * counts.x + first;
    atomicAdd(&report[counts.w * 2u + 1u], instances * (batch.indices / 3u));
}
