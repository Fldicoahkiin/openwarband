// Surfaces under light. Everything is computed in linear space; colours are HDR radiance.
//
// Lines that begin with a slash, a slash and an at sign are for surfaces that have a function of an
// author. They are taken into a second version of this shader, see surface.rs.

struct Frame {
    // World to clip space, moved by a part of a pixel for temporal antialiasing.
    view_projection: mat4x4f,
    // World to clip space of this frame and of the one before, not moved.
    steady: mat4x4f,
    steady_before: mat4x4f,
    // World to the depth map of each cascade: xy from 0 to 1, z depth.
    cascades: array<mat4x4f, 4>,
    // View depth at which each cascade ends, and the width of its texels in metres.
    cascade_ends: vec4f,
    cascade_texels: vec4f,
    eye: vec4f,
    forward: vec4f,
    // Direction through the top left corner of the image, and its change towards the other corners.
    corner: vec4f,
    across: vec4f,
    down: vec4f,
    // Ambient radiance arriving from straight up and straight down.
    sky: vec4f,
    ground: vec4f,
    // rgb radiance of a white texel of the sky map as it is seen, a its turn in radians
    sky_strength: vec4f,
    // The same as it lights the scene.
    sky_radiance: vec4f,
    // rgb colour, a density per metre
    fog: vec4f,
    // x lights, y index of the light with shadows or -1, z cascades, w softness of shadows in metres
    counts: vec4f,
    // x normal maps, y specular, z sky map, w 1 when things have a place before
    switches: vec4f,
    // x seconds, y 1 to keep ambient light apart, z resolution of the shadow maps
    numbers: vec4f,
}

struct Light {
    // w is 0 for a direction towards the light, 1 for a position
    place: vec4f,
    // rgb irradiance (directional) or intensity (point), a range in metres
    color: vec4f,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var<storage, read> instances: array<Instance>;
@group(0) @binding(2) var<storage, read> joints: array<Affine>;
@group(0) @binding(3) var<storage, read> lights: array<Light>;
// In the order of `instances`.
@group(0) @binding(4) var<storage, read> places_before: array<Affine>;
@group(0) @binding(5) var<storage, read> joints_before: array<Affine>;
@group(0) @binding(6) var shadow_map: texture_depth_2d_array;
@group(0) @binding(7) var shadow_sampler: sampler_comparison;
// Radiance of the sky map, blurred by roughness from layer to layer. The last is irradiance / pi.
@group(0) @binding(8) var sky_light: texture_2d_array<f32>;
@group(0) @binding(9) var sky_map: texture_2d<f32>;
@group(0) @binding(10) var sky_sampler: sampler;

const SKY_LAYERS: i32 = 6;

struct Varying {
    @builtin(position) clip: vec4f,
    @location(0) world: vec3f,
    @location(1) normal: vec3f,
    @location(2) tangent: vec4f,
    @location(3) uv: vec2f,
    @location(4) color: vec4f,
    // x, y and w of the steady clip position, now and in the frame before
    @location(5) now: vec3f,
    @location(6) before: vec3f,
    // 0 for what follows joints, 1 for the rest
    @location(7) @interpolate(flat) still: f32,
    @location(8) @interpolate(flat) light: u32,
    //@ @location(9) rest: vec3f,
    //@ @location(10) rest_normal: vec3f,
    //@ @location(11) @interpolate(flat) values: u32,
}

// What the scene pass leaves for later ones.
struct Layers {
    @location(0) color: vec4f,
    @location(1) ambient: vec4f,
    @location(2) normal: vec4f,
    @location(3) motion: vec2f,
}

@vertex fn vertex(v: Corner) -> Varying {
    let instance = instances[v.instance];
    let skinned = instance.first_joint != RIGID;
    let at = v.joint + instance.first_joint;
    var position = v.position;
    var normal = v.normal;
    var tangent = v.tangent.xyz;
    if skinned {
        let skin = weighted(joints[at.x], joints[at.y], joints[at.z], joints[at.w], v.weight);
        position = point(skin, position);
        normal = direction(skin, normal);
        tangent = direction(skin, tangent);
    }
    var world = point(instance.place, position);
    //@ let first = value_places[v.instance];
    //@ let corner = vec4f(linear(v.color.rgb), v.color.a) * instance.color;
    //@ let rest_normal = normalize(v.normal);
    //@ let faces = normalize(upright(instance.place, normal));
    //@ let uv = v.uv + instance.uv_offset;
    //@ load_now(first);
    //@ world += moved(Vertex(v.position, rest_normal, world, faces, uv, corner));
    var now = vec3f(0.0);
    var before = vec3f(0.0);
    if frame.switches.w != 0.0 {
        var old = v.position;
        if skinned {
            old = point(
                weighted(
                    joints_before[at.x],
                    joints_before[at.y],
                    joints_before[at.z],
                    joints_before[at.w],
                    v.weight,
                ),
                old,
            );
        }
        old = point(places_before[v.instance], old);
        //@ // It turns so little in a frame that the way it faces now will do.
        //@ load_before(first);
        //@ old += moved(Vertex(v.position, rest_normal, old, faces, uv, corner));
        now = (frame.steady * vec4f(world, 1.0)).xyw;
        before = (frame.steady_before * vec4f(old, 1.0)).xyw;
    }
    return Varying(
        frame.view_projection * vec4f(world, 1.0),
        world,
        upright(instance.place, normal),
        vec4f(direction(instance.place, tangent), v.tangent.w),
        v.uv + instance.uv_offset,
        vec4f(linear(v.color.rgb), v.color.a) * instance.color,
        now,
        before,
        select(1.0, 0.0, skinned),
        instance.light,
        //@ v.position,
        //@ rest_normal,
        //@ first,
    );
}

// Movement on the image since the frame before, right and down.
fn motion(now: vec3f, before: vec3f) -> vec2f {
    if frame.switches.w == 0.0 {
        return vec2f(0.0);
    }
    return (now.xy / now.z - before.xy / before.z) * vec2f(0.5, -0.5);
}

// What the textures say about a surface, with the colours of the material.
struct Texels {
    color: vec4f,
    // In the surface's own space, from 0 to 1. Green points down the image.
    normal: vec3f,
}

// A normal map holds x, y and z in red, green and blue, or x in alpha and y in green with nothing in
// blue, where z is what is left of a length of 1.
fn unpacked(texel: vec4f) -> vec3f {
    let x = texel.a * 2.0 - 1.0;
    let y = texel.g * 2.0 - 1.0;
    let z = sqrt(max(1.0 - x * x - y * y, 0.0));
    return select(texel.rgb, vec3f(texel.ag, z * 0.5 + 0.5), texel.b < 0.05);
}

fn covered(below: Texels, share: f32, color: vec3f, normal: vec3f) -> Texels {
    var mixed = mix(below.color.rgb, color, share);
    if material.cover_options.w > 1.5 {
        // A square root is as near to sRGB as eyes can tell, and costs less.
        let root = mix(sqrt(below.color.rgb), sqrt(color), share);
        mixed = root * root;
    }
    return Texels(vec4f(mixed, below.color.a), mix(below.normal, normal, share));
}

fn texels(uv: vec2f) -> Texels {
    var out_color = textureSample(base_map, surface_sampler, uv) * material.color;
    var out_normal = unpacked(textureSample(normal_map, surface_sampler, uv));
    if material.cover_options.w == 0.0 {
        return Texels(out_color, out_normal);
    }
    let level = vec3f(0.5, 0.5, 1.0);
    out_normal = select(level, out_normal, material.options.y != 0.0);
    let at = uv * material.cover_place.xy + material.cover_place.zw;
    let repeats = vec3f(material.cover[0].a, material.cover[1].a, material.cover[2].a);
    // A surface that is left out repeats zero times.
    let shares = select(
        vec3f(0.0),
        textureSample(cover_mask, mask_sampler, at).rgb,
        repeats != vec3f(0.0),
    );
    let uv_0 = uv * repeats.x;
    let uv_1 = uv * repeats.y;
    let uv_2 = uv * repeats.z;
    let has = material.cover_options.xyz != vec3f(0.0);
    let first = covered(
        Texels(out_color, out_normal),
        shares.r,
        textureSample(cover_base_0, surface_sampler, uv_0).rgb * material.cover[0].rgb,
        select(level, unpacked(textureSample(cover_normal_0, surface_sampler, uv_0)), has.x),
    );
    let second = covered(
        first,
        shares.g,
        textureSample(cover_base_1, surface_sampler, uv_1).rgb * material.cover[1].rgb,
        select(level, unpacked(textureSample(cover_normal_1, surface_sampler, uv_1)), has.y),
    );
    return covered(
        second,
        shares.b,
        textureSample(cover_base_2, surface_sampler, uv_2).rgb * material.cover[2].rgb,
        select(level, unpacked(textureSample(cover_normal_2, surface_sampler, uv_2)), has.z),
    );
}

fn surface_normal(v: Varying, texel: vec3f) -> vec3f {
    let normal = normalize(v.normal);
    let sample = texel * 2.0 - 1.0;
    let along = v.tangent.xyz - normal * dot(normal, v.tangent.xyz);
    let mapped = max(material.options.y, min(material.cover_options.w, 1.0)) * frame.switches.x;
    if mapped == 0.0 || dot(along, along) < 1e-8 {
        return normal;
    }
    let tangent = normalize(along);
    // The green channel points down the image, as does the bitangent.
    let bitangent = cross(normal, tangent) * v.tangent.w;
    let slope = sample.xy * material.finish.xy;
    return normalize(tangent * slope.x + bitangent * slope.y + normal * sample.z);
}

//@ // Which way a surface faces that has been moved by a height, from how the height changes over the
//@ // picture. Mikkelsen, "Bump Mapping Unparametrized Surfaces on the GPU", 2010.
//@ fn swollen(world: vec3f, normal: vec3f, height: f32) -> vec3f {
//@     let across = dpdx(world);
//@     let down = dpdy(world);
//@     let right = cross(down, normal);
//@     let up = cross(normal, across);
//@     let size = dot(across, right);
//@     let slope = sign(size) * (dpdx(height) * right + dpdy(height) * up);
//@     let tilted = abs(size) * normal - slope;
//@     return select(normal, normalize(tilted), dot(tilted, tilted) > 1e-30);
//@ }

const TAPS: u32 = 24u;

// Share of the light that reaches a point in one cascade.
fn cascade_light(cascade: u32, world: vec3f, flat: vec3f) -> f32 {
    let texel = frame.cascade_texels[cascade];
    let radius = clamp(frame.counts.w / texel, 1.5, 6.0) / frame.numbers.z;
    let map = frame.cascades[cascade];
    // A texel holds the depth of its middle, which is off by the slope over half a texel. Moving the
    // point off the surface by that much keeps it from shading itself.
    let at = (map * vec4f(world + flat * texel, 1.0)).xyz;
    // The change of depth on the surface with each step over the map. Surfaces that the light only
    // grazes are cut off, where the depth would change without end.
    let along = vec3f(
        dot(flat, vec3f(map[0].x, map[1].x, map[2].x)),
        dot(flat, vec3f(map[0].y, map[1].y, map[2].y)),
        dot(flat, vec3f(map[0].z, map[1].z, map[2].z)),
    );
    let sides = vec2f(
        dot(vec3f(map[0].x, map[1].x, map[2].x), vec3f(map[0].x, map[1].x, map[2].x)),
        dot(vec3f(map[0].z, map[1].z, map[2].z), vec3f(map[0].z, map[1].z, map[2].z)),
    );
    let steepest = 8.0 * sqrt(sides.y / sides.x);
    let slope = clamp(
        -along.xy / max(along.z, 1e-9) * (sides.y / sides.x),
        vec2f(-steepest),
        vec2f(steepest),
    );
    var light = 0.0;
    for (var i = 0u; i < TAPS; i++) {
        // A sunflower: even cover of a disc without rows that the eye would find.
        let distance = sqrt((f32(i) + 0.5) / f32(TAPS)) * radius;
        let angle = f32(i) * 2.39996323;
        let step = distance * vec2f(cos(angle), sin(angle));
        let depth = at.z + dot(step, slope);
        light += textureSampleCompareLevel(shadow_map, shadow_sampler, at.xy + step, cascade, depth);
    }
    return light / f32(TAPS);
}

// `flat` is the direction that the triangle itself faces.
fn shadow_light(world: vec3f, flat: vec3f) -> f32 {
    let depth = dot(world - frame.eye.xyz, frame.forward.xyz);
    let count = u32(frame.counts.z);
    var cascade = 0u;
    while cascade < count && depth > frame.cascade_ends[cascade] {
        cascade++;
    }
    if cascade == count {
        return 1.0;
    }
    let light = cascade_light(cascade, world, flat);
    // The last tenth of each cascade fades into the next, and of the last into no shadow.
    var start = 0.0;
    if cascade > 0u {
        start = frame.cascade_ends[cascade - 1u];
    }
    let end = frame.cascade_ends[cascade];
    let fade = clamp((depth - end) / ((end - start) * 0.1) + 1.0, 0.0, 1.0);
    if fade == 0.0 {
        return light;
    }
    var next = 1.0;
    if cascade + 1u < count {
        next = cascade_light(cascade + 1u, world, flat);
    }
    return mix(light, next, fade);
}

// Position on the sky map for a direction.
fn sky_position(d: vec3f) -> vec2f {
    let turn = frame.sky_strength.a;
    let x = d.x * cos(turn) + d.y * sin(turn);
    let y = d.y * cos(turn) - d.x * sin(turn);
    let up = clamp(d.z / max(length(d), 1e-6), -1.0, 1.0);
    // atan2 of two zeros is undefined, and any answer will do straight up.
    let heading = atan2(x, select(y, 1e-6, abs(x) + abs(y) < 1e-6));
    return vec2f(heading / (2.0 * PI) + 0.5, acos(up) / PI);
}

// Ambient light on a diffuse surface, as the radiance a white one would show.
fn ambient_diffuse(normal: vec3f) -> vec3f {
    var light = mix(frame.ground.rgb, frame.sky.rgb, normal.z * 0.5 + 0.5);
    if frame.switches.z != 0.0 {
        let uv = sky_position(normal);
        let sky = textureSampleLevel(sky_light, sky_sampler, uv, SKY_LAYERS, 0.0).rgb;
        light += sky * frame.sky_radiance.rgb;
    }
    return light;
}

// Ambient light from around a direction, blurred by roughness.
fn ambient_specular(d: vec3f, roughness: f32) -> vec3f {
    let width = max(roughness * roughness, 0.02);
    var light = mix(frame.ground.rgb, frame.sky.rgb, smoothstep(-width, width, d.z));
    if frame.switches.z != 0.0 {
        let uv = sky_position(d);
        let layer = roughness * f32(SKY_LAYERS - 1);
        let below = i32(layer);
        let above = min(below + 1, SKY_LAYERS - 1);
        let a = textureSampleLevel(sky_light, sky_sampler, uv, below, 0.0).rgb;
        let b = textureSampleLevel(sky_light, sky_sampler, uv, above, 0.0).rgb;
        light += mix(a, b, fract(layer)) * frame.sky_radiance.rgb;
    }
    return light;
}

// Share of ambient light that a surface reflects towards the eye: x for each unit of reflectance,
// y on top of that. A fit published by Brian Karis, "Physically Based Shading on Mobile".
fn ambient_reflectance(roughness: f32, facing: f32) -> vec2f {
    let r = roughness * vec4f(-1.0, -0.0275, -0.572, 0.022) + vec4f(1.0, 0.0425, 1.04, -0.04);
    let a = min(r.x * r.x, exp2(-9.28 * facing)) * r.x + r.y;
    return vec2f(-1.04, 1.04) * a + r.zw;
}

// The Cook-Torrance highlight with the GGX distribution, Smith's height-correlated masking and
// Schlick's Fresnel term. rgb highlight, a what is left for diffuse.
fn highlight(normal: vec3f, eye: vec3f, light: vec3f, reflectance: vec3f, roughness: f32) -> vec4f {
    let middle = normalize(eye + light);
    let nl = clamp(dot(normal, light), 0.0, 1.0);
    let nv = max(dot(normal, eye), 1e-3);
    let nh = clamp(dot(normal, middle), 0.0, 1.0);
    let vh = clamp(dot(eye, middle), 0.0, 1.0);
    let alpha = roughness * roughness;
    let square = alpha * alpha;
    let d = nh * nh * (square - 1.0) + 1.0;
    let distribution = square / (PI * d * d);
    let masking = 0.5 / (nl * sqrt(nv * nv * (1.0 - square) + square)
        + nv * sqrt(nl * nl * (1.0 - square) + square));
    let rise = pow(1.0 - vh, 5.0);
    // Nothing real reflects less than 2 % straight on, so less stands for a cavity.
    let edge = clamp(50.0 * max(reflectance.r, max(reflectance.g, reflectance.b)), 0.0, 1.0);
    let fresnel = reflectance + (edge - reflectance) * rise;
    let most = max(fresnel.r, max(fresnel.g, fresnel.b));
    return vec4f(fresnel * distribution * masking, 1.0 - most);
}

struct Lit {
    // Light with a known direction
    direct: vec3f,
    ambient: vec3f,
    alpha: f32,
}

// Leaves out what has less alpha than the material asks for, and anything not from `low` to `high`.
fn shade_part(v: Varying, low: f32, high: f32) -> Lit {
    let from_textures = texels(v.uv);
    let texel = from_textures.color;
    let shine = textureSample(specular_map, surface_sampler, v.uv);
    var normal = surface_normal(v, from_textures.normal);
    let plane = normalize(cross(dpdx(v.world), dpdy(v.world)));
    let flat = select(plane, -plane, dot(plane, v.normal) < 0.0);
    var color = texel * v.color;
    let eye = normalize(frame.eye.xyz - v.world);
    var wanted = material.reflectance.rgb * shine.rgb;
    if material.metal.a != 0.0 {
        let metal = material.metal.rgb * shine.rgb * v.color.rgb;
        wanted = mix(material.reflectance.rgb, metal, material.metal.a * shine.a);
    }
    var roughness = material.reflectance.a;
    if material.finish.z >= 0.0 {
        let share = material.finish.z * shine.b;
        wanted = mix(material.reflectance.rgb, color.rgb, share);
        // Without highlights metal keeps its colour, or it would be black.
        color = vec4f(color.rgb * (1.0 - share * frame.switches.y), color.a);
        roughness *= shine.g;
    } else if material.finish.z < -1.0 {
        roughness = 1.0 - (1.0 - roughness) * shine.a;
    }
    roughness = max(roughness, 0.045);
    // Whether it glows and what keeps ambient light out is the same for a whole material.
    var emission = material.emission.rgb;
    if dot(emission, emission) != 0.0 {
        emission *= textureSample(emission_map, surface_sampler, v.uv).rgb;
    }
    var open = 1.0;
    if material.finish.w != 0.0 {
        open = mix(1.0, textureSample(occlusion_map, surface_sampler, v.uv).r, material.finish.w);
    }
    let most = max(wanted.r, max(wanted.g, wanted.b));
    // Scaled as a whole, so that the colour stays.
    var reflectance = wanted * min(material.limits.x / max(most, 1e-6), 1.0);
    //@ load_now(v.values);
    //@ let smooth_normal = normalize(v.normal);
    //@ let rest_normal = normalize(v.rest_normal);
    //@ if DISPLACES {
    //@     let here = Vertex(v.rest, rest_normal, v.world, smooth_normal, v.uv, v.color);
    //@     normal = swollen(v.world, normal, dot(moved(here), smooth_normal));
    //@ }
    //@ let from_model = Surface(color.rgb, color.a, normal, roughness, reflectance, emission);
    //@ let made = author_surface(Point(
    //@     v.rest, rest_normal, v.world, smooth_normal, v.uv, v.color, eye, from_model,
    //@ ));
    //@ // What is no number becomes black, and nothing is brighter than a target can hold.
    //@ color = vec4f(clamp(made.color, vec3f(0.0), vec3f(1e4)), clamp(made.alpha, 0.0, 1.0));
    //@ let length_of_normal = dot(made.normal, made.normal);
    //@ let usable = length_of_normal > 1e-12 && length_of_normal < 1e12;
    //@ normal = select(normal, made.normal * inverseSqrt(max(length_of_normal, 1e-12)), usable);
    //@ roughness = clamp(made.roughness, 0.045, 1.0);
    //@ reflectance = clamp(made.reflectance, vec3f(0.0), vec3f(1.0));
    //@ emission = clamp(made.emission, vec3f(0.0), vec3f(1e4));
    if color.a < max(material.options.x, low) || color.a >= high {
        discard;
    }
    if material.options.z == 0.0 {
        return Lit(color.rgb + emission, vec3f(0.0), color.a);
    }
    // What adds its colour is no surface that mirrors, so black adds nothing.
    let shiny = frame.switches.y != 0.0 && material.options.w == 0.0;
    var direct = vec3f(0.0);
    var ambient = color.rgb * ambient_diffuse(normal);
    if material.corners.x != 1.0 {
        let corner = max(dot(v.color.rgb, vec3f(0.2126, 0.7152, 0.0722)), 1e-3);
        ambient *= pow(corner, material.corners.x - 1.0);
    }
    if shiny {
        let nv = clamp(dot(normal, eye), 0.0, 1.0);
        let fit = ambient_reflectance(roughness, nv);
        let edge = clamp(50.0 * max(reflectance.r, max(reflectance.g, reflectance.b)), 0.0, 1.0);
        let mirrored = clamp(reflectance * fit.x + edge * fit.y, vec3f(0.0), vec3f(1.0));
        let rest = 1.0 - max(mirrored.r, max(mirrored.g, mirrored.b));
        ambient = ambient * rest + mirrored * ambient_specular(reflect(-eye, normal), roughness);
    }
    for (var i = 0u; i < u32(frame.counts.x); i++) {
        let light = lights[i];
        if light.place.w != 0.0 && v.light != EVERY_LIGHT && v.light != i {
            continue;
        }
        let offset = light.place.xyz - v.world * light.place.w;
        let square = max(dot(offset, offset), 1e-4);
        let towards = offset / sqrt(square);
        let cosine = max(dot(normal, towards), 0.0);
        if cosine == 0.0 {
            continue;
        }
        var strength = cosine * material.limits.w;
        if light.place.w != 0.0 {
            // Inverse square, windowed so that it reaches zero at the range.
            let reach = square / max(light.color.a * light.color.a, 1e-4);
            let window = clamp(1.0 - reach * reach, 0.0, 1.0);
            strength *= window * window / square;
        }
        if f32(i) == frame.counts.y && material.limits.z != 0.0 {
            strength *= mix(1.0, shadow_light(v.world, flat), material.limits.z);
        }
        if shiny {
            let gloss = highlight(normal, eye, towards, reflectance, roughness);
            direct += (color.rgb / PI * gloss.a + gloss.rgb) * light.color.rgb * strength;
        } else {
            direct += color.rgb / PI * light.color.rgb * strength;
        }
    }
    if material.corners.z != 0.0 {
        let aside = 1.0 - clamp(dot(normalize(v.normal), eye), 0.0, 1.0);
        let bright = max(material.corners.y, material.corners.z * pow(aside, 1.75));
        direct *= bright;
        ambient *= bright;
    }
    return Lit(direct + emission, ambient * open, color.a);
}

fn shade(v: Varying) -> Lit {
    return shade_part(v, 0.0, 1e9);
}

fn clearness(world: vec3f) -> f32 {
    return exp(-frame.fog.a * distance(world, frame.eye.xyz));
}

fn through_fog(v: Varying, lit: Lit) -> vec4f {
    let color = mix(frame.fog.rgb, lit.direct + lit.ambient, clearness(v.world));
    return vec4f(color, lit.alpha);
}

@fragment fn plain(v: Varying) -> @location(0) vec4f {
    return through_fog(v, shade(v));
}

// The two halves of a surface that blends: what hides things behind it, and what does not.
@fragment fn thick(v: Varying) -> @location(0) vec4f {
    return through_fog(v, shade_part(v, 0.5, 1e9));
}

@fragment fn thin(v: Varying) -> @location(0) vec4f {
    return through_fog(v, shade_part(v, 0.0, 0.5));
}

@fragment fn layered(v: Varying) -> Layers {
    let lit = shade(v);
    let clear = clearness(v.world);
    var seen = lit.direct + lit.ambient;
    var ambient = vec4f(0.0);
    if frame.numbers.y != 0.0 {
        seen = lit.direct;
        ambient = vec4f(lit.ambient * clear, 1.0);
    }
    return Layers(
        vec4f(mix(frame.fog.rgb, seen, clear), lit.alpha),
        ambient,
        vec4f(normalize(v.normal) * 0.5 + 0.5, v.still),
        motion(v.now, v.before),
    );
}

// Surfaces that add to or multiply what is behind them. Fog takes their effect away.
@fragment fn mixed(v: Varying) -> @location(0) vec4f {
    let clear = clearness(v.world);
    if material.options.w == 1.0 {
        let lit = shade(v);
        return vec4f((lit.direct + lit.ambient) * clear, lit.alpha);
    }
    let texel = textureSample(base_map, surface_sampler, v.uv);
    let color = texel * v.color * material.color;
    return vec4f(mix(vec3f(1.0), color.rgb, color.a * clear), 1.0);
}

struct Backdrop {
    // At the far plane, so that everything is in front of it.
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
}

@vertex fn backdrop(@builtin(vertex_index) index: u32) -> Backdrop {
    let corner = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    return Backdrop(vec4f(corner * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0), corner);
}

fn backdrop_direction(uv: vec2f) -> vec3f {
    return frame.corner.xyz + frame.across.xyz * uv.x + frame.down.xyz * uv.y;
}

@fragment fn backdrop_plain(v: Backdrop) -> @location(0) vec4f {
    let uv = sky_position(backdrop_direction(v.uv));
    let color = textureSampleLevel(sky_map, sky_sampler, uv, 0.0).rgb * frame.sky_strength.rgb;
    return vec4f(color, 1.0);
}

@fragment fn backdrop_layered(v: Backdrop) -> Layers {
    let direction = backdrop_direction(v.uv);
    let uv = sky_position(direction);
    // The sky is too far away for the eye's own movement to matter.
    let now = (frame.steady * vec4f(direction, 0.0)).xyw;
    let before = (frame.steady_before * vec4f(direction, 0.0)).xyw;
    let color = textureSampleLevel(sky_map, sky_sampler, uv, 0.0).rgb * frame.sky_strength.rgb;
    return Layers(
        vec4f(color, 1.0),
        vec4f(0.0),
        vec4f(0.5, 0.5, 0.5, 1.0),
        motion(now, before),
    );
}
