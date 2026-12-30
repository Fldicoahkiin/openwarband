// `hair_shader`, `hair_shader_aniso`, `hair_shader_aniso_static`: hair. The colour of the draw is that of the hair.

fn technique(v: Varying) -> Lit {
    let texel = picture(v.uv);
    let normal = normalize(v.normal);
    let sun = sun();
    let eye = eye_from(v);
    let open = open_to_sun(v);
    let color = decoded(texel.rgb) * v.color.rgb;
    let around = ambient_flat() + from_sky(normal) + softly_from_lamps(v, normal);
    if !THREADS {
        let direct = soft(normal, sun.at) * open * sun.color;
        return Lit(direct * color, around * color, texel.a * v.color.a * material.color.a);
    }
    let scattered = v.color.rgb * saturate(0.75 * dot(normal, sun.at) + 0.25);
    let direct = (scattered + sheen(v, normal, sun.at, eye)) * open * sun.color * color;
    // The colour of ambient light counts twice, once for the hair and once for what the corners get.
    let light = ambient_flat() + min(around, vec3f(1.0));
    let sum = direct + light * color;
    let kept = min(sum, vec3f(1.0)) / max(sum, vec3f(1e-6));
    return Lit(direct * kept, light * color * kept, texel.a * material.color.a);
}
