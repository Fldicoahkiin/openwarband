// Puts each part where it belongs, if it is one of those that are drawn.

@group(0) @binding(2) var<storage, read> parts: array<Part>;
@group(0) @binding(3) var<storage, read> joints: array<Affine>;
@group(0) @binding(4) var<storage, read> joints_before: array<Affine>;
@group(0) @binding(5) var<storage, read> reaches: array<Reach>;
@group(0) @binding(6) var<storage, read_write> instances: array<Instance>;
@group(0) @binding(7) var<storage, read_write> places_before: array<Affine>;
@group(0) @binding(8) var<storage, read_write> rooms: array<Room>;

// The most that a transform stretches one of the axes.
fn longest(m: Affine) -> f32 {
    let sizes = m.x * m.x + m.y * m.y + m.z * m.z;
    return sqrt(max(sizes.x, max(sizes.y, sizes.z)));
}

fn place_of(part: Part, member: Member) -> Affine {
    if part.joint == NONE {
        return member.place;
    }
    return times(member.place, times(joints[member.first_joint + part.joint], part.offset));
}

// Where it was in the frame before.
fn place_before_of(part: Part, member: Member) -> Affine {
    if part.joint == NONE {
        return member.place_before;
    }
    let joint = joints_before[member.first_joint + part.joint];
    return times(member.place_before, times(joint, part.offset));
}

// How large a part looks, as the radius on the picture in halves of its height.
fn size_of(part: Part, place: Affine) -> f32 {
    let radius = part.sphere.w * longest(place);
    let away = distance(point(place, part.sphere.xyz), settings.eye.xyz);
    // Inside of it, it is as large as can be.
    return radius * settings.eye.w / max(away - radius, 1e-3);
}

// The most that a transform makes anything longer. Exact for turns and scaling along the axes, and too much for
// anything that skews.
fn growth(m: Affine) -> f32 {
    let diagonal = m.x * m.x + m.y * m.y + m.z * m.z;
    let beside = abs(m.x * m.x.yzxw + m.y * m.y.yzxw + m.z * m.z.yzxw);
    let sums = diagonal.xyz + beside.xyz + beside.zxy;
    return sqrt(max(sums.x, max(sums.y, sums.z)));
}

fn is_drawn(part: Part, member: Member) -> bool {
    if member.joints == 0u || ((member.hidden[part.piece / 32u] >> (part.piece % 32u)) & 1u) == 1u {
        return false;
    }
    let first = part.levels & 255u;
    let end = (part.levels >> 8u) & 255u;
    let own = part.levels >> 16u;
    let forced = select(member.level, own, own != 0u);
    if forced != 0u {
        return first <= forced - 1u && forced - 1u < end;
    }
    var size = 0.0;
    for (var i = part.finest; i < part.finest + part.finest_count; i++) {
        let other = parts[i];
        size = max(size, size_of(other, place_of(other, member)));
    }
    let seen = size * settings.detail.x;
    return size >= settings.detail.y && seen >= part.sizes.x && seen < part.sizes.y;
}

@compute @workgroup_size(32) fn place(@builtin(global_invocation_id) id: vec3u) {
    let at = id.x;
    if at >= settings.counts.y {
        return;
    }
    let part = parts[at];
    if part.member == NONE {
        rooms[at] = Room(vec4f(0.0), vec4f(0.0));
        return;
    }
    let member = members[part.member];
    if !is_drawn(part, member) {
        rooms[at] = Room(vec4f(0.0), vec4f(0.0));
        return;
    }
    let bends = part.reach_count != 0u;
    let here = place_of(part, member);
    instances[at] = Instance(
        here,
        part.color,
        part.uv_offset,
        select(RIGID, member.first_joint, bends),
        EVERY_LIGHT,
    );
    places_before[at] = place_before_of(part, member);
    if !bends {
        let radius = part.sphere.w * growth(here);
        rooms[at] = Room(vec4f(point(here, part.sphere.xyz), 1.0), vec4f(radius));
        return;
    }
    // A blended vertex lies between the places its joints would move it to.
    let grown = growth(here);
    var low = vec3f(1e30);
    var high = vec3f(-1e30);
    for (var i = part.reach; i < part.reach + part.reach_count; i++) {
        let reach = reaches[i];
        let joint = joints[member.first_joint + reach.joint];
        let center = point(here, point(joint, reach.center));
        let radius = reach.radius * growth(joint) * grown;
        low = min(low, center - radius);
        high = max(high, center + radius);
    }
    rooms[at] = Room(vec4f((low + high) * 0.5, 1.0), vec4f((high - low) * 0.5, 0.0));
}
