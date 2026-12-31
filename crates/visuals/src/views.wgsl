//! shows = 0, 0 .. 7    what of the picture is seen alone | 单独看画面的哪一样
//! own_sun = no    steps of the pack look for the sun | 画面包自己算太阳照不照得到
//! own_lamps = no    steps of the pack look for the lamps | 画面包自己算灯照不照得到

// What an image holds as it is, so that half of it is half as bright on the screen.
fn plain(value: vec3f) -> vec4f {
    return vec4f(pow(clamp(value, vec3f(0.0), vec3f(1.0)), vec3f(2.2)), 1.0);
}

// The light of all lamps that cast shadows, and what it would be if nothing were in the way.
fn of_lamps(p: Pixel, away: f32) -> mat2x3f {
    var light = mat2x3f();
    if away >= SKY {
        return light;
    }
    let world = world_at(p.uv, away);
    let flat = flat_at(p.at);
    for (var n = 0u; n < lamps.count; n++) {
        let lamp = lamps.list[n];
        let way = lamp.place - world;
        let far = max(length(way), 0.05);
        let facing = dot(flat, way / far);
        if far < lamp.reach && facing > 0.0 {
            let one = lamp.light * (facing / (far * far));
            var open = 0.0;
            if own_lamps {
                let first = textureLoad(lamps_first, p.at, 0);
                let second = textureLoad(lamps_second, p.at, 0);
                open = select(second, first, n < 4u)[n % 4u];
            } else {
                open = mix(1.0, lamp_open(n, world, flat), lamp.shadow);
            }
            light += mat2x3f(one * open, one);
        }
    }
    return light;
}

fn shown(p: Pixel) -> vec4f {
    let what = u32(shows + 0.5);
    let away = depth_at(p.at);
    let sky = away >= SKY;
    // Red the sun, green what comes from all around, blue the lamps
    let arrives = textureLoad(open, p.at, 0).rgb;
    switch what {
        case 1u: {
            // White at the eye, half as bright 10 m away
            return plain(vec3f(select(10.0 / (10.0 + away), 0.0, sky)));
        }
        case 2u: {
            return plain(select(normal_at(p.at) * 0.5 + 0.5, vec3f(0.0), sky));
        }
        case 3u: {
            // Grey stands still, and 16 pixels are as much as can be seen
            let pixels = textureLoad(motion, p.at, 0).xy * view.size;
            return plain(vec3f(pixels / 32.0 + 0.5, 0.5));
        }
        case 4u: {
            let light = of_lamps(p, away)[0];
            return vec4f(light / (1.0 + light), 1.0);
        }
        case 5u: {
            var open = arrives.r;
            if !own_sun && !sky {
                let flat = flat_at(p.at);
                open *= sun_open(world_at(p.uv, away), flat) * step(0.0, dot(flat, view.sun));
            }
            return plain(vec3f(open));
        }
        case 6u: {
            return plain(vec3f(arrives.g));
        }
        default: {
            let light = of_lamps(p, away);
            let all = brightness(light[1]);
            return plain(vec3f(arrives.b * select(0.0, brightness(light[0]) / all, all > 1e-5)));
        }
    }
}
