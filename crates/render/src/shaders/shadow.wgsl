// Depth of the scene as seen by a light.

struct Cascade {
    view_projection: mat4x4f,
}

@group(0) @binding(0) var<uniform> cascade: Cascade;
@group(0) @binding(1) var<storage, read> instances: array<Instance>;
@group(0) @binding(2) var<storage, read> joints: array<Affine>;

struct Varying {
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
    @location(1) alpha: f32,
}

@vertex fn vertex(v: Vertex) -> Varying {
    let instance = instances[v.instance];
    var position = v.position;
    if instance.first_joint != RIGID {
        let at = v.joint + instance.first_joint;
        position = point(
            weighted(joints[at.x], joints[at.y], joints[at.z], joints[at.w], v.weight),
            position,
        );
    }
    return Varying(
        cascade.view_projection * vec4f(point(instance.place, position), 1.0),
        v.uv + instance.uv_offset,
        v.color.a * instance.color.a * material.color.a,
    );
}

@fragment fn masked(v: Varying) {
    if textureSample(base_map, surface_sampler, v.uv).a * v.alpha < material.options.x {
        discard;
    }
}
