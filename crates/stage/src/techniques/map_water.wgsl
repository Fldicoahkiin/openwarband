// `map_water`, `map_water_high`: the sea and the rivers on the map of a campaign, and foam on them.
//
// The second one also shades its waves, and mirrors the map as far as the program around the shaders says. How far that
// is in the original is not published, so here it mirrors nothing.

fn technique(v: Varying) -> Lit {
    let texel = picture(v.uv);
    let normal = normalize(v.normal);
    let sun = sun();
    let tint = material.color.rgb * v.color.rgb;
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
