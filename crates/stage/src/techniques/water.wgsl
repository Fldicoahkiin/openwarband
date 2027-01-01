// `watermap`, `watermap_mud`, `watermap_for_objects`: rivers, the sea, and the water in tubs.
//
// `LEVEL` water shows the scene in its mirror and lets one see the ground through it. Other water shows the picture
// of its surroundings that its material names.

// Metres at which the picture of the original ends. Its shaders count depth in shares of that.
const FAR: f32 = 1250.0;

fn technique(v: Varying) -> Lit {
    let sun = sun();
    let eye = eye_from(v);
    var normal = vec3f(0.0, 0.0, 1.0);
    if LEVEL && material.options.y != 0.0 {
        let slope = textureSample(normal_map, surface_sampler, v.uv).ag * 2.0 - 1.0;
        normal = vec3f(slope, sqrt(max(1.0 - dot(slope, slope), 0.0)));
    }
    if LEVEL && frame.swell.w != 0.0 {
        let runs = frame.swell.xy;
        let steep = frame.swell.w * cos(dot(runs, v.world.xy) - frame.swell.z);
        normal = normalize(normal - vec3f(normalize(runs) * steep, 0.0));
    }
    let facing = saturate(dot(eye, normal));
    var around: vec3f;
    if LEVEL {
        around = seen_in_mirror(v.world, 0.25 * normal.xy);
    } else {
        around = decoded(surroundings((eye - normal).yx * 3.4).rgb);
    }
    var fresnel = 0.0204 + 0.9796 * pow(1.0 - facing, 5.0);
    if !LEVEL {
        fresnel = min(fresnel, 0.01);
    }

    let scattered = saturate(dot(normal, sun.at)) * sun.color * v.color.rgb;
    var color = 0.01 * scattered * select(1.0, 0.125, MUD);
    let own = select(vec3f(0.0), around * vec3f(0.105, 0.175, 0.160) * fresnel, MUD);
    color += select(around * fresnel, mix(own, around, fresnel), MUD);
    // What the water itself looks like from above and from the side
    let deep = select(vec3f(1.0, 4.0, 6.0), vec3f(4.5, 8.0, 6.0), MUD) / 255.0;
    let flat = select(vec3f(1.0, 5.0, 10.0), vec3f(5.0, 7.0, 7.0), MUD) / 255.0;
    var through = pow(facing, 4.0);
    if LEVEL {
        color += mix(flat, deep, facing) * through;
    } else {
        color += sun.color * v.color.rgb * (through * 0.1 + 0.05);
    }
    if MUD {
        color += vec3f(0.022, 0.02, 0.005) * (1.0 - facing);
    }
    if !LEVEL {
        return Lit(vec3f(0.0), color, 1.0);
    }

    let room = room_behind(v.clip);
    var alpha = select((1.0 - 0.3 * eye.z) * v.color.a, 1.0, MUD);
    // Shallow water is clear at its edge, and deep water hides everything.
    alpha *= saturate(room / FAR * 2048.0);
    alpha += saturate(room / FAR * 32.0);
    let bent = seen_behind(v.clip, normal.xy * saturate(alpha) * 0.1);
    color = mix(color, bent, saturate(1.0 - alpha) * 0.55);
    if alpha > 0.1 {
        alpha *= 1.75;
    }
    alpha *= select(1.0, 1.25, MUD);
    // Nothing with an alpha below 0 is drawn.
    return Lit(vec3f(0.0), color, select(saturate(alpha), -1.0, room < 0.0));
}
