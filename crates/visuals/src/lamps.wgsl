// Lamps that have maps of what is in the way of their light, and how to read these maps.

struct Lamp {
    place: vec3f,
    // Metres at which nothing is left of its light
    reach: f32,
    // Its light at a distance of 1 m
    light: vec3f,
    // How much its shadows count. It rises from 0 to 1 when a lamp gets maps, and falls before it loses them
    shadow: f32,
}

struct Lamps {
    // The first `count` are there
    list: array<Lamp, 8>,
    // For each of them a number whose bits say in which of its six maps something moves
    moving: array<vec4u, 2>,
    count: u32,
    // Texels along the edge of a map
    edge: f32,
    // Metres before which nothing is in the way of a lamp
    near: f32,
    // Half the width of what a map sees at a distance of 1 m. It is a little more than 1, so that maps overlap
    spread: f32,
    // The most light that one lamp gives to a surface, where 1 is white, or 0
    brightest: f32,
}

// One of the six maps around a lamp.
struct Face {
    layer: i32,
    moving: bool,
    // Where it looks, and what is right and up on it
    forward: vec3f,
    right: vec3f,
    up: vec3f,
}

// The map of a lamp that sees what lies that way from it.
fn lamp_face(n: u32, way: vec3f) -> Face {
    let far = abs(way);
    var side = select(5u, 4u, way.z > 0.0);
    if far.x >= far.y && far.x >= far.z {
        side = select(1u, 0u, way.x > 0.0);
    } else if far.y >= far.z {
        side = select(3u, 2u, way.y > 0.0);
    }
    let axis = side / 2u;
    let turn = select(1.0, -1.0, (side & 1u) != 0u);
    let forward = turn * vec3f(f32(axis == 0u), f32(axis == 1u), f32(axis == 2u));
    let up = select(vec3f(0.0, 0.0, 1.0), vec3f(0.0, 1.0, 0.0), axis == 2u);
    let moving = (lamps.moving[n / 4u][n % 4u] >> side & 1u) != 0u;
    return Face(i32(n * 6u + side), moving, forward, cross(forward, up), up);
}

// Where something lies on a map, from 0 to 1 from its top left corner, and how far it is from the lamp along the
// direction of the map, in metres. `way` goes from the lamp to it.
fn on_face(face: Face, way: vec3f) -> vec3f {
    let away = max(dot(way, face.forward), 1e-6);
    let place = vec2f(dot(way, face.right), -dot(way, face.up)) / (away * lamps.spread);
    return vec3f(place * 0.5 + 0.5, away);
}

// How far the light gets at a place on a map, in metres along the direction of the map.
fn lamp_gets(face: Face, place: vec2f) -> f32 {
    let texel = clamp(vec2i(place * lamps.edge), vec2i(0), vec2i(i32(lamps.edge) - 1));
    var stored = 0.0;
    if face.moving {
        stored = textureLoad(lamp_maps_moving, texel, face.layer, 0);
    } else {
        stored = textureLoad(lamp_maps, texel, face.layer, 0);
    }
    return lamps.near / max(stored, 1e-7);
}

// How much of the light gets as far as `away` at a place on a map, as the mean of the four nearest texels.
fn lamp_passes(face: Face, place: vec2f, away: f32) -> f32 {
    let stored = lamps.near / max(away, lamps.near);
    if face.moving {
        return textureSampleCompareLevel(lamp_maps_moving, shadow_sampler, place, face.layer, stored);
    }
    return textureSampleCompareLevel(lamp_maps, shadow_sampler, place, face.layer, stored);
}

// How far a flat surface lies from the lamp where a map sees it, in metres along the direction of the map. `way` goes
// from the lamp to a point of it, and `flat` is the direction that it faces. Whoever reads a map around a point has to
// ask about the surface there, or a surface that light grazes would shade itself.
fn on_plane(face: Face, way: vec3f, flat: vec3f, place: vec2f) -> f32 {
    let x = (place.x * 2.0 - 1.0) * lamps.spread;
    let y = (1.0 - place.y * 2.0) * lamps.spread;
    let ray = face.forward + face.right * x + face.up * y;
    let away = dot(way, face.forward);
    let facing = dot(ray, flat);
    // Seen from its edge a surface has no end.
    let there = dot(way, flat) / select(facing, -1e-4, abs(facing) < 1e-4);
    return clamp(there, away * 0.8, away * 1.25);
}

const LAMP_TAPS: u32 = 8u;

// From a lamp to a point of a surface that faces `flat`, and off the surface by the width of a texel.
fn lamp_way(n: u32, world: vec3f, flat: vec3f) -> vec3f {
    let ray = world - lamps.list[n].place;
    let texel = 2.0 * lamps.spread / lamps.edge;
    return ray + flat * texel * max(abs(ray.x), max(abs(ray.y), abs(ray.z))) * 1.5;
}

// The same as `lamp_open` with a single look at the map, for smoke, hair and other things that are thin.
fn lamp_glance(n: u32, world: vec3f, flat: vec3f) -> f32 {
    let way = lamp_way(n, world, flat);
    let face = lamp_face(n, way);
    let here = on_face(face, way);
    return lamp_passes(face, here.xy, here.z);
}

// Share of the light of a lamp that gets to a point of a surface, which faces `flat`. The edge of a shadow is as soft
// as a texel of the map is wide.
fn lamp_open(n: u32, world: vec3f, flat: vec3f) -> f32 {
    let way = lamp_way(n, world, flat);
    let face = lamp_face(n, way);
    let here = on_face(face, way);
    var sum = 0.0;
    for (var i = 0u; i < LAMP_TAPS; i++) {
        let distance = sqrt((f32(i) + 0.5) / f32(LAMP_TAPS)) * 1.8 / lamps.edge;
        let angle = f32(i) * 2.39996323;
        let place = here.xy + distance * vec2f(cos(angle), sin(angle));
        sum += lamp_passes(face, place, on_plane(face, way, flat, place));
    }
    return sum / f32(LAMP_TAPS);
}
