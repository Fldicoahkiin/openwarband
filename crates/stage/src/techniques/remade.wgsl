// Materials of a remaster. What they scatter is as bright as the original next to them, by the rules of its family, and
// what they mirror follows from how rough they are and whether they are metal.
//
// `ROUND` surfaces get another light from below than from above, and all others the same on every side. `SKY` is for
// what the sky shines on. `ROUGH` surfaces are brighter for who looks along them. `LEAST` is the share of the sun that
// reaches the shade.

// Share of light around that a surface mirrors to the eye: x for each unit of reflectance, y on top of that. A fit
// published by Brian Karis, "Physically Based Shading on Mobile", 2014.
fn share_mirrored(rough: f32, facing: f32) -> vec2f {
    let r = rough * vec4f(-1.0, -0.0275, -0.572, 0.022) + vec4f(1.0, 0.0425, 1.04, -0.04);
    let a = min(r.x * r.x, exp2(-9.28 * facing)) * r.x + r.y;
    return vec2f(-1.04, 1.04) * a + r.zw;
}

// What a surface mirrors of a light, times PI, and in alpha the share that is left to scatter. The distribution is GGX,
// with the masking of Smith and the Fresnel term of Schlick. Heitz, "Understanding the Masking-Shadowing Function in
// Microfacet-Based BRDFs", 2014.
fn glint(normal: vec3f, eye: vec3f, light: vec3f, base: vec3f, rough: f32) -> vec4f {
    let middle = normalize(eye + light);
    let nl = saturate(dot(normal, light));
    let nv = max(dot(normal, eye), 1e-3);
    let nh = saturate(dot(normal, middle));
    let square = rough * rough * rough * rough;
    let d = nh * nh * (square - 1.0) + 1.0;
    let masking = 0.5 / (nl * sqrt(nv * nv * (1.0 - square) + square)
        + nv * sqrt(nl * nl * (1.0 - square) + square));
    let fresnel = base + (1.0 - base) * pow(1.0 - saturate(dot(eye, middle)), 5.0);
    return vec4f(fresnel * square / (d * d) * masking, 1.0 - max(fresnel.r, max(fresnel.g, fresnel.b)));
}

fn light_around(at: vec3f, open: f32) -> vec3f {
    if ROUND {
        return ambient_round(at, open);
    }
    return ambient_flat();
}

fn technique(v: Varying) -> Lit {
    let texel = textureSample(base_map, surface_sampler, v.uv);
    // Red is the share of light around that arrives, green how rough it is, and blue whether it is metal.
    let made = textureSample(specular_map, surface_sampler, v.uv);
    let slope = textureSample(normal_map, surface_sampler, v.uv).rg;
    let flat = slope * 2.0 - 1.0;
    let up = sqrt(max(1.0 - dot(flat, flat), 0.0));
    let normal = surface_normal(v, vec3f(slope, up * 0.5 + 0.5));
    let color = texel.rgb * material.color.rgb * v.color.rgb;
    let metal = saturate(material.finish.z * made.b);
    let rough = clamp(material.reflectance.a * made.g, 0.045, 1.0);
    let shiny = frame.switches.y != 0.0;
    let base = select(vec3f(0.0), mix(vec3f(0.04), color, metal), shiny);
    // What the original shows is the whole light of a surface. So what this one mirrors to who looks straight at it is
    // no part of what it scatters. Metal scatters nothing, but without highlights it would be black, so it keeps its
    // colour then.
    let straight = share_mirrored(rough, 1.0);
    let gone = 0.04 * straight.x + straight.y;
    let rest = max(color - gone / select(1.0, 0.6, ROUGH), vec3f(0.0)) / (1.0 - gone) * (1.0 - metal);
    let scatters = select(color, rest, shiny);

    let eye = eye_from(v);
    let sun = sun();
    var open = open_to_sun(v) + LEAST;
    if ROUGH {
        open = saturate(open);
        open *= open;
    }
    var around = light_around(normal, open);
    if SKY {
        around += from_sky(normal);
    }
    around *= made.r;
    let fit = share_mirrored(rough, saturate(dot(normal, eye)));
    let shows = select(vec3f(0.0), saturate(base * fit.x + fit.y), shiny);
    var shine = light_around(reflect(-eye, normal), open) * made.r * shows;
    around *= 1.0 - max(shows.r, max(shows.g, shows.b));

    for (var n = 0u; n < u32(frame.counts.x); n++) {
        let lamp = beam(v, n);
        let arrives = saturate(dot(normal, lamp.at)) * lamp.near;
        if arrives > 0.0 {
            let seen = glint(normal, eye, lamp.at, base, rough);
            around += arrives * lamp.color * seen.a;
            shine += arrives * lamp.color * seen.rgb;
        }
    }
    var direct = vec3f(0.0);
    var flash = vec3f(0.0);
    let facing = saturate(dot(normal, sun.at));
    if facing > 0.0 {
        let seen = glint(normal, eye, sun.at, base, rough);
        direct = facing * open * sun.color * seen.a;
        flash = facing * open * sun.color * seen.rgb;
    }
    // What is cut off in rooms is taken from both.
    let kept = within_reach(direct + around) / max(direct + around, vec3f(1e-6));
    let bright = scatters * kept * select(1.0, by_angle(v), ROUGH);
    var glow = material.emission.rgb;
    if dot(glow, glow) != 0.0 {
        glow *= textureSample(emission_map, surface_sampler, v.uv).rgb;
    }
    let alpha = texel.a * material.color.a * v.color.a;
    return Lit(direct * bright + select(vec3f(0.0), flash, shiny) + glow, around * bright + shine, alpha);
}
