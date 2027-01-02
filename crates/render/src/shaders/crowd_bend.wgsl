// Blends the poses of each member, and keeps those of the picture before.

@group(0) @binding(2) var<storage, read> poses: array<Affine>;
@group(0) @binding(3) var<storage, read> rests: array<Affine>;
@group(0) @binding(4) var<storage, read_write> joints: array<Affine>;
@group(0) @binding(5) var<storage, read_write> joints_before: array<Affine>;

@compute @workgroup_size(8) fn bend(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= settings.counts.x {
        return;
    }
    let member = members[id.x];
    let room = settings.sizes.x;
    let from_pose = member.poses.x * room;
    let to_pose = member.poses.y * room;
    for (var i = 0u; i < member.joints; i++) {
        let a = poses[from_pose + i];
        let b = poses[to_pose + i];
        let share = member.share;
        let bone = Affine(mix(a.x, b.x, share), mix(a.y, b.y, share), mix(a.z, b.z, share));
        let joint = times(bone, rests[member.rest + i]);
        joints[member.first_joint + i] = joint;
        if member.is_new != 0u {
            joints_before[member.first_joint + i] = joint;
        }
    }
}
