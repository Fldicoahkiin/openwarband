//! From light to a picture: the glow of what is brighter than white, contrast, and an eye that gets
//! used to dark and to bright places.

use openwarband_render::{
    Adaptation, Affine, Api, Bloom, Camera, DeviceOptions, Draw, Effects, Frame, Indices,
    JointRange, Material, MeshData, Output, Previous, Renderer, TargetDesc, TargetFormat, TargetId,
    ToneCurve, Vertex,
};

const SIZE: u32 = 256;

struct Bench {
    renderer: Renderer,
    target: TargetId,
}

/// Looks at the plane Y 0 so that a metre is a pixel, from the top left corner on.
fn camera() -> Camera {
    let half = SIZE as f32 / 2.0;
    Camera {
        position: [half, -1000.0, -half],
        right: [1.0, 0.0, 0.0],
        up: [0.0, 0.0, 1.0],
        forward: [0.0, 1.0, 0.0],
        left_edge: -half / 1000.0,
        right_edge: half / 1000.0,
        bottom_edge: -half / 1000.0,
        top_edge: half / 1000.0,
        near: 1.0,
        far: 2000.0,
    }
}

impl Bench {
    fn new(api: Api, format: TargetFormat) -> Self {
        let options = DeviceOptions { api, validation: true, ..Default::default() };
        let mut renderer = Renderer::new(&options).unwrap();
        assert!(renderer.adapter().validation, "{api:?} validation is not on, see README.md");
        let desc = TargetDesc { size: [SIZE; 2], format, shared: false };
        let target = renderer.create_target(&desc).unwrap();
        Self { renderer, target }
    }

    /// A rectangle of this light, by its left and top edge and its size in pixels.
    fn patch(&mut self, [x, y, width, height]: [f32; 4], light: [f32; 3]) -> Draw {
        let vertex = |x: f32, y: f32| Vertex {
            position: [x, 0.0, -y],
            normal: [0.0, -1.0, 0.0],
            tangent: [0.0; 4],
            uv: [0.0; 2],
            color: [255; 4],
            joints: [0; 4],
            weights: [0.0; 4],
        };
        let vertices = [
            vertex(x, y + height),
            vertex(x + width, y + height),
            vertex(x + width, y),
            vertex(x, y),
        ];
        let indices = Indices::U16(&[0, 1, 2, 0, 2, 3]);
        let data = MeshData { vertices: &vertices, indices, dynamic: false };
        let [r, g, b] = light;
        let (color, unlit, two_sided) = ([r, g, b, 1.0], true, true);
        let material = Material { color, unlit, two_sided, ..Material::default() };
        Draw {
            mesh: self.renderer.create_mesh(&data).unwrap(),
            material: self.renderer.create_material(&material).unwrap(),
            transform: Affine::IDENTITY,
            color: [1.0; 4],
            joints: JointRange::default(),
            uv_offset: [0.0; 2],
        }
    }

    fn bytes(&mut self, draws: &[Draw], bloom: Option<Bloom>, exposure: f32) -> Vec<u8> {
        let frame = Frame {
            background: [0.0, 0.0, 0.0, 1.0],
            effects: Effects { bloom, ..Effects::NONE },
            output: Output { exposure, tone_curve: ToneCurve::None, ..Output::default() },
            draws,
            ..Frame::new(camera())
        };
        self.renderer.render(self.target, &frame).unwrap();
        self.renderer.read(self.target).unwrap()
    }

    /// What bloom adds to the red of each pixel of an HDR target.
    fn added(&mut self, draws: &[Draw], bloom: Bloom) -> Vec<f32> {
        let red = |bytes: Vec<u8>| {
            let pixels = bytes.as_chunks::<8>().0;
            pixels.iter().map(|p| half(u16::from_le_bytes([p[0], p[1]]))).collect::<Vec<_>>()
        };
        let [with, without] = [Some(bloom), None].map(|bloom| red(self.bytes(draws, bloom, 1.0)));
        with.iter().zip(without).map(|(a, b)| a - b).collect()
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            assert_eq!(self.renderer.messages(), [""; 0]);
        }
    }
}

/// A half float that is not negative.
fn half(bits: u16) -> f32 {
    match bits >> 10 & 31 {
        0 => f32::from(bits & 1023) * 2f32.powi(-24),
        power => f32::from(1024 + (bits & 1023)) * 2f32.powi(i32::from(power) - 25),
    }
}

macro_rules! on_each_backend {
    ($($name:ident)*) => {
        mod vulkan {
            $(#[test] #[ignore = "needs a graphics card"]
            fn $name() { super::$name(openwarband_render::Api::Vulkan) })*
        }
        #[cfg(windows)]
        mod d3d11 {
            $(#[test] #[ignore = "needs a graphics card"]
            fn $name() { super::$name(openwarband_render::Api::Direct3d11) })*
        }
    };
}
on_each_backend! {
    up_to_white_no_bit_changes
    light_above_white_spreads_to_all_sides_and_none_gets_lost
    a_small_light_does_not_pulse_when_it_moves
    embers_glow_although_only_their_red_is_above_white
    contrast_and_saturation_turn_around_middle_grey
    film_shows_the_light_that_is_white_as_white
    an_eye_changes_nothing_in_the_light_that_it_is_used_to
    an_eye_gets_used_to_the_light_faster_than_to_the_dark
}

fn up_to_white_no_bit_changes(api: Api) {
    for format in [TargetFormat::Rgba8, TargetFormat::Rgba16Float] {
        let mut bench = Bench::new(api, format);
        // Sixteen steps from black to white in each colour, and all of them at half the exposure of
        // the light that they have.
        let draws: Vec<Draw> = (0..48)
            .map(|n| {
                let level = (n % 16 + 1) as f32 / 16.0 * 2.0;
                let light = [0, 1, 2].map(|channel| if channel == n / 16 { level } else { 0.6 });
                let place = [(n % 16) as f32 * 16.0, (n / 16) as f32 * 80.0, 16.0, 80.0];
                bench.patch(place, light)
            })
            .collect();
        let bloom = Bloom { strength: 1.0, spread: 1.0 };
        let plain = bench.bytes(&draws, None, 0.5);
        assert!(plain == bench.bytes(&draws, Some(bloom), 0.5), "{format:?}");
        // Twice as bright, half of it is above white.
        assert!(plain != bench.bytes(&draws, Some(bloom), 1.0));
    }
}

/// What a pixel gives to its surroundings, by hand: the part above white, with a soft beginning, and
/// no more than 2 of any colour.
fn spread(light: [f32; 3]) -> [f32; 3] {
    let most = light.into_iter().fold(0.0, f32::max);
    let over = (most - 1.0).max(0.0);
    light.map(|c| c * over * over / ((over + 0.5) * most)).map(|c| c / (1.0 + c / 2.0))
}

fn light_above_white_spreads_to_all_sides_and_none_gets_lost(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba16Float);
    let draws = [bench.patch([120.0, 120.0, 16.0, 16.0], [5.0, 5.0, 5.0])];
    let added = bench.added(&draws, Bloom { strength: 0.25, spread: 0.7 });
    let at = |x: i32, y: i32| added[((128 + y) * SIZE as i32 + 128 + x) as usize];
    let out: Vec<f32> = [0, 8, 12, 20, 28].map(|x| at(x, 0)).to_vec();
    println!("away from the middle: {out:?}");
    assert!(out.windows(2).all(|pair| pair[0] > pair[1]) && out[4] > 0.0);
    for far in [10, 16, 24] {
        // The pixels on the other side of the middle begin one earlier.
        let sides = [at(far, 0), at(-far - 1, 0), at(0, far), at(0, -far - 1)];
        let mean = sides.iter().sum::<f32>() / 4.0;
        assert!(sides.iter().all(|side| (side - mean).abs() < 0.03 * mean), "{far}: {sides:?}");
    }
    // Of all pixels with a light of 5.
    let above = spread([5.0; 3])[0];
    let whole = 0.25 * above * 16.0 * 16.0;
    let sum: f32 = added.iter().sum();
    println!("{sum} of {whole}");
    assert!((0.85..1.05).contains(&(sum / whole)), "{sum} of {whole}");
}

fn a_small_light_does_not_pulse_when_it_moves(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba16Float);
    // Two pixels wide, so that it always covers two of them.
    let sums: Vec<f32> = (0..16)
        .map(|n| {
            let draws =
                [bench.patch([120.0 + n as f32, 121.0 + n as f32 / 2.0, 2.0, 2.0], [20.0; 3])];
            bench.added(&draws, Bloom::default()).iter().sum()
        })
        .collect();
    let mean = sums.iter().sum::<f32>() / 16.0;
    let most = sums.iter().map(|sum| (sum - mean).abs() / mean).fold(0.0, f32::max);
    println!("{most:.3} of the light at most: {sums:?}");
    assert!(most < 0.15);
}

fn embers_glow_although_only_their_red_is_above_white(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba16Float);
    let draws = [bench.patch([120.0, 120.0, 16.0, 16.0], [2.5, 0.2, 0.02])];
    let bytes = bench.bytes(&draws, Some(Bloom::default()), 1.0);
    let pixel = bytes.as_chunks::<8>().0[(100 * SIZE + 128) as usize];
    let [r, g, b] = [0, 2, 4].map(|i| half(u16::from_le_bytes([pixel[i], pixel[i + 1]])));
    let [red, green, blue] = spread([2.5, 0.2, 0.02]);
    println!("{r} {g} {b}, and {red} {green} {blue} at the ember");
    // At its edge less red is held back, so the glow lies between the ember's own colour and this.
    assert!(r > 0.0005);
    assert!((0.075..green / red + 0.005).contains(&(g / r)), "{}", g / r);
    assert!((0.007..blue / red + 0.0005).contains(&(b / r)), "{}", b / r);
}

/// How a target stores light, from 0 to 255.
fn shown(light: f32) -> f32 {
    let light = light.clamp(0.0, 1.0);
    255.0 * if light <= 0.003_130_8 { light * 12.92 } else { 1.055 * light.powf(1.0 / 2.4) - 0.055 }
}

fn contrast_and_saturation_turn_around_middle_grey(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba8);
    let lights = [[0.18; 3], [0.02; 3], [0.6; 3], [0.3, 0.1, 0.05]];
    let draws: Vec<Draw> =
        (0..4).map(|n| bench.patch([n as f32 * 64.0, 0.0, 64.0, 256.0], lights[n])).collect();
    let (contrast, saturation) = (1.3, 0.5);
    let output = Output { tone_curve: ToneCurve::None, contrast, saturation, ..Output::default() };
    let frame = Frame { effects: Effects::NONE, output, draws: &draws, ..Frame::new(camera()) };
    bench.renderer.render(bench.target, &frame).unwrap();
    let bytes = bench.renderer.read(bench.target).unwrap();
    for (n, light) in lights.iter().enumerate() {
        let got = bytes.as_chunks::<4>().0[128 * SIZE as usize + n * 64 + 32];
        // By hand: brightness to a power around 0.18, the colour with it, and half way to grey.
        let bright = 0.2126 * light[0] + 0.7152 * light[1] + 0.0722 * light[2];
        let wanted = 0.18 * (bright / 0.18f32).powf(contrast);
        for (got, light) in got.iter().zip(light) {
            let value = shown(wanted + (light * wanted / bright - wanted) * saturation);
            assert!((f32::from(*got) - value).abs() <= 1.0, "{light}: {got} and not {value}");
        }
    }
}

fn film_shows_the_light_that_is_white_as_white(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba8);
    let lights = [0.18, 1.0, 3.0, 3.5, 9.0];
    let draws: Vec<Draw> =
        (0..5).map(|n| bench.patch([n as f32 * 50.0, 0.0, 50.0, 256.0], [lights[n]; 3])).collect();
    // By hand: x / (1 + x), and the same times 1 + x / 3.5².
    for (white, wanted) in [
        (f32::INFINITY, [0.152_542, 0.5, 0.75, 0.777_778, 0.9]),
        (3.5, [0.154_784, 0.540_816, 0.933_673, 1.0, 1.0]),
    ] {
        let output = Output { tone_curve: ToneCurve::Film, white, ..Output::default() };
        let frame = Frame { effects: Effects::NONE, output, draws: &draws, ..Frame::new(camera()) };
        bench.renderer.render(bench.target, &frame).unwrap();
        let bytes = bench.renderer.read(bench.target).unwrap();
        for (n, wanted) in wanted.into_iter().enumerate() {
            let got = f32::from(bytes[(128 * SIZE as usize + n * 50 + 25) * 4]);
            assert!((got - shown(wanted)).abs() <= 1.0, "{} at {white}: {got}", lights[n]);
        }
    }
}

/// What a grey wall that fills the picture looks like from frame to frame, 60 of them a second.
fn walls(bench: &mut Bench, lights: &[f32], adaptation: Option<Adaptation>) -> Vec<u8> {
    let show = |(n, light): (usize, &f32)| {
        let draws = [bench.patch([0.0, 0.0, 256.0, 256.0], [*light; 3])];
        let output = Output { tone_curve: ToneCurve::None, adaptation, ..Output::default() };
        let still = [Affine::IDENTITY];
        let frame = Frame {
            effects: Effects::NONE,
            output,
            draws: &draws,
            time: n as f32 / 60.0,
            previous: (n > 0).then_some(Previous { transforms: &still, joints: &[] }),
            ..Frame::new(camera())
        };
        bench.renderer.render(bench.target, &frame).unwrap();
        let bytes = bench.renderer.read(bench.target).unwrap();
        bytes[(128 * SIZE as usize + 128) * 4]
    };
    lights.iter().enumerate().map(show).collect()
}

const EYE: Adaptation = Adaptation { dark: -5.0, bright: -2.0, seconds: 0.4 };

fn an_eye_changes_nothing_in_the_light_that_it_is_used_to(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba8);
    // From -4.9 to -2.1.
    let lights: Vec<f32> = (0..30).map(|n| 2f32.powf(-4.9 + 2.8 * n as f32 / 29.0)).collect();
    assert_eq!(walls(&mut bench, &lights, Some(EYE)), walls(&mut bench, &lights, None));
}

fn an_eye_gets_used_to_the_light_faster_than_to_the_dark(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba8);
    // A second in front of a wall at -7, two of one at 0, and four of the first again.
    let steps = |light: f32, seconds: usize| std::iter::repeat_n(light, seconds * 60);
    let lights: Vec<f32> =
        steps(1.0 / 128.0, 1).chain(steps(1.0, 2)).chain(steps(1.0 / 128.0, 4)).collect();
    let seen = walls(&mut bench, &lights, Some(EYE));
    let near = |n: usize, stops: f32| {
        let wanted = shown(2f32.powf(stops));
        let text = format!("frame {n}: {} and not {wanted}", seen[n]);
        assert!((f32::from(seen[n]) - wanted).abs() <= 3.0, "{text}");
    };
    // The first picture sees at once, and so -7 looks as -5.
    near(0, -5.0);
    near(59, -5.0);
    // Dazzled at first. What is left of the way is from 4 stops too much to none: a third of the
    // logarithm after 0.4 seconds.
    assert_eq!(seen[60], 255);
    near(60 + 24, (-2.0 + 4.0 * (-1.0f32 - 1.0 / 24.0).exp()).min(0.0));
    near(179, -2.0);
    // Blind at first, and after 0.4 seconds more than two thirds of the way are left.
    assert!(seen[180] < 25 && seen[180 + 24] < seen[180 + 72] && seen[180 + 72] < seen[419] + 1);
    near(180 + 72, -5.0 - 4.0 * (-1.0f32 - 1.0 / 72.0).exp());
}
