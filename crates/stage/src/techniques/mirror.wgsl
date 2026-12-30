// `envmap_specular_diffuse`, `envmap_metal`: metal that shows a picture of its surroundings.

fn technique(v: Varying) -> Lit {
    let texel = decoded(picture(v.uv).rgb);
    let normal = normalize(v.normal);
    let sun = sun();
    let eye = eye_from(v);
    let open = open_to_sun(v) + 0.1;
    let shine = textureSample(specular_map, surface_sampler, v.uv).rgb;
    let gloss = frame.numbers.w * material.gloss.rgb * gleam(normal, eye, sun.at) * v.color.rgb;
    let color = material.color.rgb * v.color.rgb;
    let around = (ambient_flat() + from_sky(normal) + from_lamps(v, normal)) * color;
    let facing = saturate(dot(normal, sun.at)) * sun.color * color;
    let seen = surroundings((eye - normal).yz + 1.0).rgb * shine * around;
    let direct = texel * (facing + gloss * sun.color * shine) * open + facing * open * seen;
    return Lit(direct, texel * around + 0.3 * seen, 1.0);
}
