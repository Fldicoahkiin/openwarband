// `map_water`, `map_water_high`: the sea and the rivers on the map of a campaign, and foam on them.
//
// The second one also shades its waves, and mirrors the map as far as the program around the shaders says. Here that is
// not at all.

fn own_color(v: Varying, normal: vec3f, towards_sun: vec3f) -> vec3f {
    if !SHADED {
        return v.color.rgb;
    }
    let facing = saturate(dot(normal, towards_sun));
    return min(2.0 * v.color.rgb * min(0.1 + 1.3 * facing * facing, 1.0), vec3f(1.0));
}

fn technique(v: Varying) -> Lit {
    let texel = picture(v.uv);
    let normal = normalize(v.normal);
    let sun = sun();
    let tint = material.color.rgb * own_color(v, normal, sun.at);
    let light = ambient_flat() + from_sky(normal) + max(dot(normal, sun.at), 0.0) * sun.color;
    // The shader of the original takes the way from the eye for the way to it, so its Fresnel term is 1 for
    // everybody who looks from above. It adds the light a second time.
    var color = 2.0 * light * tint * decoded(texel.rgb);
    if WAVES {
        let slope = textureSample(normal_map, surface_sampler, v.uv * 8.0).ag * 2.0 - 1.0;
        let waves = vec3f(slope, sqrt(max(1.0 - dot(slope, slope), 0.0)));
        color *= saturate(dot(waves, sun.at));
    }
    return Lit(vec3f(0.0), color, texel.a * material.color.a * v.color.a);
}
