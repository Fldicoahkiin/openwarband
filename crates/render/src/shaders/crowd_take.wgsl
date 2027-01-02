// Takes in what has changed since the picture before.

@group(0) @binding(2) var<storage, read> part_news: array<PartNews>;
@group(0) @binding(3) var<storage, read_write> parts: array<Part>;
@group(0) @binding(4) var<storage, read> pose_news: array<PoseNews>;
@group(0) @binding(5) var<storage, read> bones: array<Affine>;
@group(0) @binding(6) var<storage, read_write> poses: array<Affine>;

@compute @workgroup_size(32) fn take_parts(@builtin(global_invocation_id) id: vec3u) {
    if id.x < settings.counts.z {
        let news = part_news[id.x];
        parts[news.slot] = news.part;
    }
}

@compute @workgroup_size(8) fn take_poses(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= settings.counts.w {
        return;
    }
    let news = pose_news[id.x];
    let room = settings.sizes.x;
    for (var i = 0u; i < news.count; i++) {
        poses[news.slot * room + i] = bones[id.x * room + i];
    }
}
