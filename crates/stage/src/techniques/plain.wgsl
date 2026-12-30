// `notexture`, `no_shading`, `simple_shading` and their variants, `soft_particle_add`, `soft_particle_modulate`: a
// texture with its colours, and no light.
//
// `TAKES` says what is multiplied: 0 for the numbers of texture and colour, 1 for the light that the texture stands
// for, and 2 for the numbers of both, taken as light.

fn technique(v: Varying) -> Lit {
    var color = material.color * v.color;
    if TAKES == 0u {
        color = vec4f(decoded(encoded(v.color.rgb) * material.color.rgb), color.a);
    }
    if TEXTURED {
        let texel = picture(v.uv);
        let light = select(decoded(texel.rgb), texel.rgb, TAKES == 2u);
        color *= vec4f(light, texel.a);
    }
    if !HAS_ALPHA {
        color.a = 1.0;
    }
    return Lit(vec3f(0.0), color.rgb, color.a);
}
