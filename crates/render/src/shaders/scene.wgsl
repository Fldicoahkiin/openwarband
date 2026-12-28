// Forward pass. Lighting is computed in linear space; the target holds HDR radiance.

struct Frame {
    view_projection: mat4x4f,
    eye: vec4f,
    // Radiance arriving from straight up and straight down.
    sky: vec4f,
    ground: vec4f,
    // rgb colour, a density per metre
    fog: vec4f,
    // x seconds, y number of lights
    time: vec4f,
}

// Row-major affine transform. The fourth component of each row is the translation.
struct Affine { x: vec4f, y: vec4f, z: vec4f }

struct Instance {
    place: Affine,
    color: vec4f,
    uv_offset: vec2f,
    first_joint: u32,
    pad: u32,
}

struct Light {
    // w is 0 for a direction towards the light, 1 for a position
    place: vec4f,
    // rgb irradiance (directional) or intensity (point), a range in metres
    color: vec4f,
}

struct Material {
    color: vec4f,
    // x alpha cutoff, y 1 when a normal map is bound
    options: vec4f,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var<storage, read> instances: array<Instance>;
@group(0) @binding(2) var<storage, read> joints: array<Affine>;
@group(0) @binding(3) var<storage, read> lights: array<Light>;

@group(1) @binding(0) var<uniform> material: Material;
@group(1) @binding(1) var base_map: texture_2d<f32>;
@group(1) @binding(2) var normal_map: texture_2d<f32>;
@group(1) @binding(3) var surface_sampler: sampler;

const RIGID: u32 = 0xffffffffu;
const PI: f32 = 3.14159265;

struct Vertex {
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) tangent: vec4f,
    @location(3) uv: vec2f,
    @location(4) color: vec4f,
    @location(5) joint: vec4u,
    @location(6) weight: vec4f,
    // Per instance. Instance indices from the API differ in whether they include the
    // first instance, so the index comes from a vertex stream instead.
    @location(7) instance: u32,
}

struct Varying {
    @builtin(position) clip: vec4f,
    @location(0) world: vec3f,
    @location(1) normal: vec3f,
    @location(2) tangent: vec4f,
    @location(3) uv: vec2f,
    @location(4) color: vec4f,
}

fn point(m: Affine, p: vec3f) -> vec3f {
    let v = vec4f(p, 1.0);
    return vec3f(dot(m.x, v), dot(m.y, v), dot(m.z, v));
}

fn direction(m: Affine, d: vec3f) -> vec3f {
    return vec3f(dot(m.x.xyz, d), dot(m.y.xyz, d), dot(m.z.xyz, d));
}

fn blend(first: u32, joint: vec4u, weight: vec4f) -> Affine {
    let a = joints[first + joint.x];
    let b = joints[first + joint.y];
    let c = joints[first + joint.z];
    let d = joints[first + joint.w];
    return Affine(
        a.x * weight.x + b.x * weight.y + c.x * weight.z + d.x * weight.w,
        a.y * weight.x + b.y * weight.y + c.y * weight.z + d.y * weight.w,
        a.z * weight.x + b.z * weight.y + c.z * weight.z + d.z * weight.w,
    );
}

fn linear(c: vec3f) -> vec3f {
    let low = c / 12.92;
    let high = pow(abs(c + 0.055) / 1.055, vec3f(2.4));
    return select(high, low, c <= vec3f(0.04045));
}

@vertex fn vertex(v: Vertex) -> Varying {
    let instance = instances[v.instance];
    var position = v.position;
    var normal = v.normal;
    var tangent = v.tangent.xyz;
    if instance.first_joint != RIGID {
        let skin = blend(instance.first_joint, v.joint, v.weight);
        position = point(skin, position);
        normal = direction(skin, normal);
        tangent = direction(skin, tangent);
    }
    var out: Varying;
    out.world = point(instance.place, position);
    out.clip = frame.view_projection * vec4f(out.world, 1.0);
    out.normal = direction(instance.place, normal);
    out.tangent = vec4f(direction(instance.place, tangent), v.tangent.w);
    out.uv = v.uv + instance.uv_offset;
    out.color = vec4f(linear(v.color.rgb), v.color.a) * instance.color;
    return out;
}

fn surface_normal(v: Varying) -> vec3f {
    let normal = normalize(v.normal);
    let sample = textureSample(normal_map, surface_sampler, v.uv).xyz * 2.0 - 1.0;
    let along = v.tangent.xyz - normal * dot(normal, v.tangent.xyz);
    if material.options.y == 0.0 || dot(along, along) < 1e-8 {
        return normal;
    }
    let tangent = normalize(along);
    // The green channel points down the image, as does the bitangent.
    let bitangent = cross(normal, tangent) * v.tangent.w;
    return normalize(tangent * sample.x + bitangent * sample.y + normal * sample.z);
}

@fragment fn fragment(v: Varying) -> @location(0) vec4f {
    let texel = textureSample(base_map, surface_sampler, v.uv);
    let normal = surface_normal(v);
    let color = texel * v.color * material.color;
    if color.a < material.options.x {
        discard;
    }
    var radiance = color.rgb * mix(frame.ground.rgb, frame.sky.rgb, normal.z * 0.5 + 0.5);
    for (var i = 0u; i < u32(frame.time.y); i++) {
        let light = lights[i];
        let offset = light.place.xyz - v.world * light.place.w;
        let square = max(dot(offset, offset), 1e-4);
        var strength = max(dot(normal, offset) / sqrt(square), 0.0);
        if light.place.w != 0.0 {
            // Inverse square, windowed so that it reaches zero at the range.
            let reach = square / max(light.color.a * light.color.a, 1e-4);
            let window = clamp(1.0 - reach * reach, 0.0, 1.0);
            strength *= window * window / square;
        }
        radiance += color.rgb / PI * light.color.rgb * strength;
    }
    let clear = exp(-frame.fog.a * distance(v.world, frame.eye.xyz));
    return vec4f(mix(frame.fog.rgb, radiance, clear), color.a);
}
