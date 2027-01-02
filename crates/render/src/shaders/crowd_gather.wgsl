// Notes which parts are drawn at all, in the order of the list, so that no view has to ask about any other. Of each
// thing there is a part for every level of detail, and only one of them is drawn at a time.

struct Listed { count: u32, pad_a: u32, pad_b: u32, pad_c: u32 }
struct Room { center: vec4f, extent: vec4f }

@group(0) @binding(0) var<uniform> listed: Listed;
@group(0) @binding(1) var<storage, read> rooms: array<Room>;
@group(0) @binding(2) var<storage, read> list: array<u32>;
// A bit for each of 32 parts
@group(0) @binding(3) var<storage, read_write> there: array<u32>;

@compute @workgroup_size(8) fn gather(@builtin(global_invocation_id) id: vec3u) {
    let first = id.x * 32u;
    if first > listed.count {
        return;
    }
    var bits = 0u;
    for (var i = 0u; i < 32u; i++) {
        if first + i >= listed.count {
            break;
        }
        if rooms[list[first + i]].center.w != 0.0 {
            bits |= 1u << i;
        }
    }
    there[id.x] = bits;
}
