// What the scene and shadow passes share: instances, joints, materials and vertices.

// Row-major affine transform. The fourth component of each row is the translation.
struct Affine { x: vec4f, y: vec4f, z: vec4f }

struct Instance {
    place: Affine,
    color: vec4f,
    uv_offset: vec2f,
    first_joint: u32,
    pad: u32,
}

struct Material {
    color: vec4f,
    // rgb reflectance straight on, a roughness
    reflectance: vec4f,
    // x alpha cutoff, y 1 with a normal map, z 1 with light, w 1 to add to what is behind
    options: vec4f,
    // x most that any colour is reflected, y alpha cutoff for shadows
    limits: vec4f,
}

@group(1) @binding(0) var<uniform> material: Material;
@group(1) @binding(1) var base_map: texture_2d<f32>;
@group(1) @binding(2) var normal_map: texture_2d<f32>;
@group(1) @binding(3) var specular_map: texture_2d<f32>;
@group(1) @binding(4) var surface_sampler: sampler;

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

fn point(m: Affine, p: vec3f) -> vec3f {
    let v = vec4f(p, 1.0);
    return vec3f(dot(m.x, v), dot(m.y, v), dot(m.z, v));
}

fn direction(m: Affine, d: vec3f) -> vec3f {
    return vec3f(dot(m.x.xyz, d), dot(m.y.xyz, d), dot(m.z.xyz, d));
}

fn weighted(a: Affine, b: Affine, c: Affine, d: Affine, weight: vec4f) -> Affine {
    return Affine(
        a.x * weight.x + b.x * weight.y + c.x * weight.z + d.x * weight.w,
        a.y * weight.x + b.y * weight.y + c.y * weight.z + d.y * weight.w,
        a.z * weight.x + b.z * weight.y + c.z * weight.z + d.z * weight.w,
    );
}
