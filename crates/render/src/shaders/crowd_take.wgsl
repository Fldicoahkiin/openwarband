// Takes in what has changed since the picture before.

@group(0) @binding(2) var<storage, read> part_news: array<PartNews>;
@group(0) @binding(3) var<storage, read_write> parts: array<Part>;
@group(0) @binding(4) var<storage, read> pose_news: array<PoseNews>;
// Five words for each bone: its place, and how it is turned as a quaternion
@group(0) @binding(5) var<storage, read> bones: array<u32>;
@group(0) @binding(6) var<storage, read_write> poses: array<Affine>;

@compute @workgroup_size(32) fn take_parts(@builtin(global_invocation_id) id: vec3u) {
    if id.x < settings.counts.z {
        let news = part_news[id.x];
        parts[news.slot] = news.part;
    }
}

fn bone(at: u32) -> Affine {
    let place = bitcast<vec3f>(vec3u(bones[at], bones[at + 1u], bones[at + 2u]));
    let q = normalize(vec4f(unpack2x16snorm(bones[at + 3u]), unpack2x16snorm(bones[at + 4u])));
    let d = q + q;
    let squares = q.xyz * d.xyz;
    let mixed = q.xyz * d.yzx;
    let turned = q.w * d.xyz;
    return Affine(
        vec4f(1.0 - squares.y - squares.z, mixed.x - turned.z, mixed.z + turned.y, place.x),
        vec4f(mixed.x + turned.z, 1.0 - squares.x - squares.z, mixed.y - turned.x, place.y),
        vec4f(mixed.z - turned.y, mixed.y + turned.x, 1.0 - squares.x - squares.y, place.z),
    );
}

@compute @workgroup_size(8) fn take_poses(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= settings.counts.w {
        return;
    }
    let news = pose_news[id.x];
    let room = settings.sizes.x;
    for (var i = 0u; i < news.count; i++) {
        poses[news.slot * room + i] = bone((news.first + i) * 5u);
    }
}
