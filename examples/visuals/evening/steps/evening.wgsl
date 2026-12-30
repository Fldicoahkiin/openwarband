//! haze = 0.15, 0 .. 1          how much light spreads over the picture | 光散开多少
//! corners = 0.35, 0 .. 1       how dark the corners get | 四角变暗多少
//! tint = 1.0, 0.93, 0.82       colour of the light | 光的颜色

// The picture at a quarter of its size. Each pixel is the mean of four places, which lie between four pixels each.
fn shrink(p: Pixel) -> vec4f {
    var sum = vec3f(0.0);
    for (var i = 0; i < 4; i++) {
        let corner = vec2f(f32(i & 1), f32(i >> 1u)) * 2.0 - 1.0;
        let held = textureSampleLevel(color, smooth_sampler, p.uv + corner * view.texel, 0.0).rgb;
        sum += light_of(held);
    }
    return vec4f(sum / 4.0, 1.0);
}

fn warm(p: Pixel) -> vec4f {
    // Nine places in the small picture, far enough from each other to be a blur.
    var around = vec3f(0.0);
    for (var x = -1; x <= 1; x++) {
        for (var y = -1; y <= 1; y++) {
            let shift = vec2f(f32(x), f32(y)) * 0.012 * vec2f(view.size.y / view.size.x, 1.0);
            around += textureSampleLevel(small, smooth_sampler, p.uv + shift, 0.0).rgb / 9.0;
        }
    }
    let light = mix(light_at(p.at), around, haze) * tint;
    let away = length(p.uv - 0.5) * 1.414;
    return vec4f(light * (1.0 - corners * away * away), 1.0);
}
