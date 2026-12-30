// The techniques that begin with `standart_`: armour, weapons, props and people, with every mixture of a normal
// map, highlights and silk.
//
// `SHINE` is 0 for no highlight, 1 for one that alpha of the texture tells, and 2 for one with a map of its own.

fn technique(v: Varying) -> Lit {
    let texel = picture(v.uv);
    var normal = normalize(v.normal);
    if BUMPS {
        normal = bumps(v);
    }
    let sun = sun();
    let eye = eye_from(v);
    let open = open_to_sun(v) + 0.05;
    var around = ambient_flat();
    if ROUND {
        around = ambient_round(normal, open);
    }
    if BUMPS {
        around += from_sky(normal);
    }
    around += from_lamps(v, normal);
    var facing = vec3f(saturate(dot(normal, sun.at)));
    if SILK {
        facing += sheen(v, normal, sun.at, eye);
    }
    var direct = facing * open * sun.color;
    let all = within_reach(direct + around);
    // What is cut off is taken from both.
    let kept = all / max(direct + around, vec3f(1e-6));
    let color = decoded(texel.rgb) * material.color.rgb * v.color.rgb;
    direct *= kept * color;
    around *= kept * color;

    var alpha = v.color.a * material.color.a;
    if SHINE != 1u {
        alpha *= texel.a;
    }
    if SHINE != 0u {
        var gloss = 0.1 * frame.numbers.w * material.gloss.rgb;
        if SHINE == 2u {
            gloss *= dot(textureSample(specular_map, surface_sampler, v.uv).rgb, vec3f(0.33));
        } else {
            gloss *= texel.a;
        }
        direct += gloss * sun.color * open * gleam(normal, eye, sun.at) * v.color.rgb;
        // Without a normal map, lamps are weaker.
        around += gloss * gleam_of_lamps(v, normal, eye) * select(0.1, 1.0, BUMPS);
    }
    return Lit(direct, around, alpha);
}
