// `diffuse_map`, `diffuse_map_bump`, `map_mountain`, `map_mountain_bump`: the ground of the map of a campaign, and
// icons on it. They are darker for who looks down on them.
//
// `SNOWS` ground turns white where it is high, first where alpha of its texture is large. `SHADED` ground brings half of
// its colour along, which gets darker where it is turned away from the sun.

// The normal map lies so many times as dense as the texture.
const FINER: f32 = 1.4;

fn own_color(v: Varying, normal: vec3f, towards_sun: vec3f) -> vec3f {
    if !SHADED {
        return v.color.rgb;
    }
    let facing = saturate(dot(normal, towards_sun));
    return min(2.0 * v.color.rgb * min(0.1 + 1.3 * facing * facing, 1.0), vec3f(1.0));
}

fn technique(v: Varying) -> Lit {
    let texel = picture(v.uv);
    var color = decoded(texel.rgb);
    var alpha = texel.a * material.color.a * v.color.a;
    if SNOWS {
        let height = 0.7 * (v.world.z - 1.5);
        color = saturate(color + saturate(height * texel.a - 1.5));
        alpha = v.color.a;
    }
    let normal = normalize(v.normal);
    let sun = sun();
    let own = own_color(v, normal, sun.at);
    let tint = material.color.rgb * own;
    var facing = saturate(dot(normal, sun.at));
    var direct = sun.color * open_to_sun(v);
    if BUMPS {
        let texel = textureSample(normal_map, surface_sampler, v.uv * FINER).rgb;
        facing = saturate(dot(surface_normal(v, texel), sun.at));
    } else if !SNOWS {
        direct *= own;
    }
    if !SNOWS {
        direct *= material.color.rgb;
    }
    let aside = 1.0 - saturate(dot(eye_from(v), normal));
    let seen = color * max(0.6, select(aside * aside, aside, SNOWS) + 0.1);
    let around = (ambient_flat() + from_sky(normal)) * tint;
    return Lit(direct * facing * seen, around * seen, alpha);
}
