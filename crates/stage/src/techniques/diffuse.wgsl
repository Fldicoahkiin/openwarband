// `diffuse`, `diffuse_dynamic`, `skin_diffuse`, `diffuse_no_shadow`: a texture that scatters light, without a normal
// map.

fn technique(v: Varying) -> Lit {
    let texel = picture(v.uv);
    let normal = normalize(v.normal);
    let sun = sun();
    let open = select(1.0, open_to_sun(v), IN_SHADOW);
    let color = decoded(texel.rgb) * material.color.rgb * v.color.rgb;
    let around = ambient_flat() + from_sky(normal) + from_lamps(v, normal);
    let direct = saturate(dot(normal, sun.at)) * open * sun.color;
    return Lit(direct * color, around * color, texel.a * material.color.a * v.color.a);
}
