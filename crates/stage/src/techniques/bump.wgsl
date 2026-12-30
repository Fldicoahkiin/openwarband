// `bumpmap`, `dot3`, `dot3_multitex`: walls, houses and the ground.
//
// `ROUGH` surfaces are brighter for who looks along them. `LEAST` is the share of the sun that reaches the shade.

fn technique(v: Varying) -> Lit {
    var color: vec4f;
    var normal: vec3f;
    if LAYERED {
        // Kinds of ground are mixed as the numbers of their textures.
        let seen = texels(v.uv);
        color = vec4f(decoded(seen.color.rgb), 1.0);
        normal = surface_normal(v, seen.normal);
    } else {
        let texel = picture(v.uv);
        color = vec4f(decoded(texel.rgb), texel.a) * material.color;
        normal = select(bumps(v), packed_bumps(v), PACKED);
    }
    color *= v.color;
    let sun = sun();
    var open = open_to_sun(v) + LEAST;
    if ROUGH {
        open = saturate(open);
        open = select(open, open * open, TWICE);
    }
    let around = ambient_flat() + from_sky(normal) + from_lamps(v, normal);
    let direct = saturate(dot(normal, sun.at)) * open * sun.color;
    let bright = select(1.0, by_angle(v), ROUGH);
    return Lit(direct * color.rgb * bright, around * color.rgb * bright, color.a);
}
