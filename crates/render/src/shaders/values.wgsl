
// The values of bodies. Each has a block: seed, seconds now and in the frame before; where it stands now
// and stood then; its values now and then.
@group(2) @binding(0) var<storage, read> value_places: array<u32>;
@group(2) @binding(1) var<storage, read> values: array<vec4f>;

fn load_now(first: u32) {
    let head = values[first];
    object = Object(head.y, head.x, values[first + 1u].xyz);
    load_values(first + 3u);
}

fn load_before(first: u32) {
    let head = values[first];
    object = Object(head.z, head.x, values[first + 2u].xyz);
    load_values(first + 3u + GROUPS);
}

// As far as the author moves a point, but no further than the reach of the surface. What is no number
// moves nothing.
fn moved(v: Vertex) -> vec3f {
    let by = author_displace(v);
    let far = dot(by, by);
    if !(far < 1e12) {
        return vec3f(0.0);
    }
    return by * min(1.0, REACH / sqrt(max(far, 1e-18)));
}
