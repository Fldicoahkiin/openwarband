// `bumpmap_interior`, `bumpmap_interior_new`, `bumpmap_interior_new_specmap`: rooms, which only lamps light.

fn technique(v: Varying) -> Lit {
    let texel = picture(v.uv);
    let normal = select(bumps(v), packed_bumps(v), PACKED);
    var light = ambient_flat();
    var shine = vec3f(0.0);
    let eye = eye_from(v);
    for (var n = 0u; n < u32(frame.counts.x); n++) {
        let lamp = beam(v, n);
        // Within a metre, a lamp of the newer ones gets no brighter.
        let near = select(min(lamp.near, 1.0), lamp.near, PACKED);
        light += saturate(dot(normal, lamp.at)) * near * lamp.color;
        if SHINES && near > 0.0 {
            shine += gleam(normal, eye, lamp.at) * near * lamp.color;
        }
    }
    var color = light * decoded(texel.rgb) * v.color.rgb;
    if SHINES {
        let share = dot(textureSample(specular_map, surface_sampler, v.uv).rgb, vec3f(0.33));
        color += shine * 0.1 * frame.numbers.w * material.gloss.rgb * share;
    }
    return Lit(vec3f(0.0), min(color, vec3f(1.0)), v.color.a);
}
