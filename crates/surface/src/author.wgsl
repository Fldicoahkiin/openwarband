// What a surface function sees. Everything here is described in docs/surfaces.md.

// A point of the mesh, before `displace` moves it.
struct Vertex {
    // Where it is on the body at rest, in metres. It does not move with the body, so a pattern made
    // from it sticks.
    rest_position: vec3f,
    // Which way the surface faces there at rest. Its length is 1.
    rest_normal: vec3f,
    // The same in the world, where the body is now.
    position: vec3f,
    normal: vec3f,
    // Place in the textures.
    uv: vec2f,
    // Colour of the mesh, with its alpha.
    color: vec4f,
}

// How a point of a surface meets the light.
struct Surface {
    // Light that is scattered to all sides. Linear, from 0 to 1.
    color: vec3f,
    // Below the limit of the material, or below 1/512, there is a hole.
    alpha: f32,
    // Which way it faces in the world, with the normal map of the material.
    normal: vec3f,
    // From 0.045 for a mirror to 1 for chalk.
    roughness: f32,
    // Share of light that is mirrored straight on. 0.04 for most things, the colour of the metal for
    // metals, which scatter nothing.
    reflectance: vec3f,
    // Light of its own. 1 is as bright as white paper under the light of a clear day, and more glows.
    emission: vec3f,
}

// A point of the picture on a surface.
struct Point {
    rest_position: vec3f,
    rest_normal: vec3f,
    position: vec3f,
    // Which way the mesh faces, without a normal map.
    normal: vec3f,
    uv: vec2f,
    color: vec4f,
    // Towards the eye. Its length is 1.
    view: vec3f,
    // The surface as the material of the model has it.
    material: Surface,
}

struct Object {
    // Seconds that have gone by in the game.
    time: f32,
    // From 0 to 1, another one for each body.
    seed: f32,
    // Where the body stands.
    position: vec3f,
}

var<private> object: Object;

fn hash_cell(cell: vec3i) -> u32 {
    var h = (bitcast<u32>(cell.x) * 0x8da6b343u) ^ (bitcast<u32>(cell.y) * 0xd8163841u)
        ^ (bitcast<u32>(cell.z) * 0xcb1ab31fu);
    h = (h ^ (h >> 16u)) * 0x7feb352du;
    h = (h ^ (h >> 15u)) * 0x846ca68bu;
    return h ^ (h >> 16u);
}

// One of the directions to the middles of the edges of a cube, as Perlin's.
fn lean(cell: vec3i, d: vec3f) -> f32 {
    let h = hash_cell(cell) & 15u;
    let u = select(d.y, d.x, h < 8u);
    let v = select(select(d.z, d.x, h == 12u || h == 14u), d.y, h < 4u);
    return select(u, -u, (h & 1u) != 0u) + select(v, -v, (h & 2u) != 0u);
}

// Smooth hills and valleys from 0 to 1, about one to each unit of length. The same place always has the
// same height. Perlin, "Improving Noise", 2002.
fn noise(p: vec3f) -> f32 {
    let whole = floor(p);
    let cell = vec3i(whole);
    let d = p - whole;
    let s = d * d * d * (d * (d * 6.0 - 15.0) + 10.0);
    let low = mix(
        mix(lean(cell, d), lean(cell + vec3i(1, 0, 0), d - vec3f(1.0, 0.0, 0.0)), s.x),
        mix(
            lean(cell + vec3i(0, 1, 0), d - vec3f(0.0, 1.0, 0.0)),
            lean(cell + vec3i(1, 1, 0), d - vec3f(1.0, 1.0, 0.0)),
            s.x,
        ),
        s.y,
    );
    let high = mix(
        mix(
            lean(cell + vec3i(0, 0, 1), d - vec3f(0.0, 0.0, 1.0)),
            lean(cell + vec3i(1, 0, 1), d - vec3f(1.0, 0.0, 1.0)),
            s.x,
        ),
        mix(
            lean(cell + vec3i(0, 1, 1), d - vec3f(0.0, 1.0, 1.0)),
            lean(cell + vec3i(1, 1, 1), d - vec3f(1.0, 1.0, 1.0)),
            s.x,
        ),
        s.y,
    );
    return clamp(mix(low, high, s.z) * 0.5 + 0.5, 0.0, 1.0);
}

// The same with finer hills on the larger ones: four times, each twice as fine and half as high.
fn rough_noise(p: vec3f) -> f32 {
    let sum = noise(p) + 0.5 * noise(p * 2.03 + 17.1) + 0.25 * noise(p * 4.01 + 5.3)
        + 0.125 * noise(p * 8.05 + 41.7);
    return sum / 1.875;
}

// Three heights that have nothing to do with each other, from -1 to 1, to push things aside.
fn noise3(p: vec3f) -> vec3f {
    return vec3f(noise(p), noise(p + 71.3), noise(p.zxy + 37.9)) * 2.0 - 1.0;
}
