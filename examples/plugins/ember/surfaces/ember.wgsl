//! charge = 0.0, 0.0 .. 1.0   how far it is wound up | 蓄力到什么程度
//! ember = 1.0, 0.25, 0.02    colour of what glows in the cracks | 裂缝里透出的颜色
//! swell = 0.05, 0 .. 0.15    metres that it swells when it is wound up all the way | 蓄满时鼓起多少米
//! reach = 0.15               no point moves further than this | 任何一点最多移动多少米

// Bumps that crawl. The place at rest does not move with the body, so the pattern sticks to it.
fn bumps(at: vec3f) -> f32 {
    return rough_noise(at * 5.0 + vec3f(0.0, 0.0, object.time * 0.3 + object.seed * 50.0));
}

fn displace(v: Vertex) -> vec3f {
    return v.normal * swell * charge * bumps(v.rest_position);
}

fn surface(p: Point) -> Surface {
    var s = p.material;
    // Cracks run where the noise is near its middle.
    let place = p.rest_position * 7.0 + noise3(p.rest_position * 3.0) * 0.6 + object.seed * 50.0;
    let far = abs(noise(place) - 0.5);
    let crack = 1.0 - smoothstep(0.0, 0.015 + 0.03 * charge, far);
    s.color *= mix(1.0, 0.3, crack);
    s.roughness = mix(0.55, 0.25, charge);
    // Red at the edges, and nearly white where it is hottest.
    let heat = crack * charge;
    s.emission = mix(ember, vec3f(1.0, 0.5, 0.15), heat * heat) * heat * 3.0;
    return s;
}
