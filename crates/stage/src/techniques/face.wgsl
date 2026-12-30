// `face_shader_high`, `faceshader_high_specular`, `faceshader_simple`, `face_shader`: faces. Alpha of the corners
// says how old they are, and the second texture and normal map show that age.

fn technique(v: Varying) -> Lit {
    let age = v.color.a;
    let texel = decoded(mix(picture(v.uv).rgb, second_picture(v.uv).rgb, age));
    var normal = normalize(v.normal);
    if BUMPS {
        var bump = textureSample(normal_map, surface_sampler, v.uv).rgb;
        if SHINES {
            // The slot of the specular map has the normal map of age.
            bump = mix(bump, textureSample(specular_map, surface_sampler, v.uv).rgb, age);
        }
        normal = surface_normal(v, bump);
    }
    let sun = sun();
    let eye = eye_from(v);
    let open = open_to_sun(v);
    var direct = soft(normal, sun.at) * open * sun.color;
    var around = ambient_flat() + softly_from_lamps(v, normal);
    if SHINES {
        around += from_sky(normal);
    }
    let color = texel * material.color.rgb * v.color.rgb;
    let all = within_reach(direct + around);
    let kept = all / max(direct + around, vec3f(1e-6));
    direct *= kept * color;
    around *= kept * color;
    if SHINES {
        let edge = saturate(1.0 - dot(eye, normal));
        direct += edge * material.gloss.rgb * sun.color * gleam(normal, eye, sun.at) * open;
    }
    // Skin never glows.
    let sum = direct + around;
    let least = min(sum, vec3f(1.0)) / max(sum, vec3f(1e-6));
    return Lit(direct * least, around * least, material.color.a);
}
