//! Shadows of lamps, and steps of a pack, on a real device.

use glam::{Affine3A, Mat3, Quat, Vec3};
use openwarband_render::{
    Affine, Api, Camera, DeviceOptions, Draw, EffectValues, Effects, Frame, Indices, JointRange,
    LampShadows, Light, LightKind, Material, MeshData, MeshId, Output, Pack, Previous, Renderer,
    TargetDesc, TargetFormat, TargetId, ToneCurve, Vertex, Visuals, VisualsCode, VisualsId,
    one_by_one,
};
use std::{path::Path, sync::Arc};

const SIZE: u32 = 256;
const LAMP: Vec3 = Vec3::new(0.0, 0.0, 2.0);

struct Bench {
    renderer: Renderer,
    target: TargetId,
    square: MeshId,
}

impl Bench {
    fn new(api: Api) -> Self {
        let options = DeviceOptions { api, validation: true, steady: true, ..Default::default() };
        let mut renderer = Renderer::new(&options).unwrap();
        assert!(renderer.adapter().validation, "{api:?} validation is not on, see README.md");
        let desc = TargetDesc { size: [SIZE; 2], format: TargetFormat::Rgba8, shared: false };
        let target = renderer.create_target(&desc).unwrap();
        // From -1 to 1, facing up.
        let corners = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].map(|[x, y]| Vertex {
            position: [x, y, 0.0],
            normal: [0.0, 0.0, 1.0],
            tangent: [0.0; 4],
            uv: [x, y],
            color: [255; 4],
            joints: [0; 4],
            weights: [0.0; 4],
        });
        let indices = Indices::U16(&[0, 1, 2, 0, 2, 3]);
        let square = MeshData { vertices: &corners, indices, dynamic: false };
        let square = renderer.create_mesh(&square).unwrap();
        Self { renderer, target, square }
    }

    /// A level square with this half of an edge.
    fn draw(&mut self, middle: Vec3, half: f32, turn: Quat) -> Draw {
        let material = Material { reflectance: [0.0; 3], two_sided: true, ..Material::default() };
        let place =
            Affine3A::from_scale_rotation_translation(Vec3::splat(half), Quat::IDENTITY, middle);
        Draw {
            mesh: self.square,
            material: self.renderer.create_material(&material).unwrap(),
            transform: Affine::from(Affine3A::from_quat(turn) * place),
            color: [1.0; 4],
            joints: JointRange::default(),
            uv_offset: [0.0; 2],
        }
    }

    fn pack(&mut self) -> (Arc<Pack>, VisualsId) {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/visuals/evening");
        let pack = Arc::new(Pack::read(Path::new(folder)).unwrap());
        let code = VisualsCode::new(pack.clone(), self.renderer.adapter().api, one_by_one).unwrap();
        let id = self.renderer.create_visuals(&code).unwrap();
        (pack, id)
    }

    /// A pack of one function that writes `color` at a certain time.
    fn step(&mut self, when: &str, body: &str) -> VisualsId {
        let name = std::thread::current().name().unwrap_or("step").replace("::", "-");
        let folder =
            std::env::temp_dir().join(format!("openwarband-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let list = format!(
            "return {{ name = \"one\", effects = {{ {{ file = \"one.wgsl\", steps = {{ {{ run = \"one\", {when}, writes = {{ \"color\" }} }} }} }} }} }}"
        );
        std::fs::write(folder.join("visuals.lua"), list).unwrap();
        let shader = format!("fn one(p: Pixel) -> vec4f {{\n    return {body};\n}}\n");
        std::fs::write(folder.join("one.wgsl"), shader).unwrap();
        let pack = Pack::read(&folder);
        std::fs::remove_dir_all(&folder).unwrap();
        self.put(pack.unwrap())
    }

    fn put(&mut self, pack: Pack) -> VisualsId {
        let api = self.renderer.adapter().api;
        let code = VisualsCode::new(Arc::new(pack), api, one_by_one).unwrap();
        self.renderer.create_visuals(&code).unwrap()
    }

    fn pixels(&mut self, frame: &Frame) -> Vec<[u8; 4]> {
        self.renderer.render(self.target, frame).unwrap();
        let bytes = self.renderer.read(self.target).unwrap();
        bytes.as_chunks().0.to_vec()
    }
}

/// Whatever a test looks at, the validation layer must have had nothing to say.
impl Drop for Bench {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            assert_eq!(self.renderer.messages(), [""; 0]);
        }
    }
}

fn camera(turn: Quat) -> Camera {
    let straight = Camera::look_at(Vec3::new(0.0, -5.0, 3.0), Vec3::ZERO, 0.6, 1.0, 0.1, 100.0);
    let turned = |v: [f32; 3]| (turn * Vec3::from(v)).to_array();
    Camera {
        position: turned(straight.position),
        right: turned(straight.right),
        up: turned(straight.up),
        forward: turned(straight.forward),
        ..straight
    }
}

fn lamp(turn: Quat) -> [Light; 1] {
    let (kind, place) = (LightKind::Point, (turn * LAMP).to_array());
    [Light { kind, place, color: [8.0; 3], range: 50.0, casts_shadow: true }]
}

fn frame<'f>(turn: Quat, lights: &'f [Light], draws: &'f [Draw]) -> Frame<'f> {
    Frame {
        lights,
        draws,
        effects: Effects::NONE,
        output: Output { tone_curve: ToneCurve::None, ..Output::default() },
        ..Frame::new(camera(turn))
    }
}

const SHADES: Visuals = Visuals {
    steps: None,
    effects: &[],
    lamps: Some(LampShadows { count: 2, resolution: 1024 }),
    brightest: 0.0,
    still: 0,
    room: false,
};

/// Where the camera sees the level plane, for each pixel.
fn floor() -> Vec<Vec3> {
    let camera = camera(Quat::IDENTITY);
    let [right, up, forward] = [camera.right, camera.up, camera.forward].map(Vec3::from);
    let place = |pixel: u32| (pixel as f32 + 0.5) / SIZE as f32;
    let ray = |x: u32, y: u32| {
        let across = camera.left_edge + (camera.right_edge - camera.left_edge) * place(x);
        let above = camera.top_edge + (camera.bottom_edge - camera.top_edge) * place(y);
        forward + (right * across + up * above) / camera.near
    };
    let eye = Vec3::from(camera.position);
    let seen = |ray: Vec3| eye - ray * (eye.z / ray.z);
    (0..SIZE).flat_map(|y| (0..SIZE).map(move |x| (x, y))).map(|(x, y)| seen(ray(x, y))).collect()
}

/// Runs a check on both backends. Direct3D 11 needs Windows.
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
    a_lamp_casts_the_shadow_that_its_place_says
    maps_that_were_kept_show_what_new_ones_would
    lamps_that_ask_for_none_cast_no_shadows
    a_lamp_is_held_back_where_it_is_too_bright
    steps_that_change_nothing_leave_the_picture
    an_effect_that_is_off_does_nothing
    a_step_can_make_the_finished_picture
    a_step_in_place_of_smoothing_gets_pictures_that_are_moved
    a_part_of_the_picture_is_seen_alone
}

/// A small square halfway to a lamp has a shadow twice its size, on every side of the lamp.
fn a_lamp_casts_the_shadow_that_its_place_says(api: Api) {
    let mut bench = Bench::new(api);
    let quarter = std::f32::consts::FRAC_PI_2;
    let turns = [0.0, 1.0, 2.0, 3.0].map(|n| Quat::from_rotation_x(n * quarter));
    let turns = turns.into_iter().chain([1.0, 3.0].map(|n| Quat::from_rotation_y(n * quarter)));
    let points = floor();
    for turn in turns {
        let draws =
            [bench.draw(Vec3::ZERO, 4.0, turn), bench.draw(Vec3::Z * LAMP.z * 0.5, 0.25, turn)];
        let lights = lamp(turn);
        let plain = bench.pixels(&frame(turn, &lights, &draws));
        let shaded = bench.pixels(&Frame { visuals: Some(SHADES), ..frame(turn, &lights, &draws) });
        let (mut dark, mut lit) = (0, 0);
        for ((point, plain), shaded) in points.iter().zip(&plain).zip(&shaded) {
            let aside = point.x.abs().max(point.y.abs());
            // What stands in front of the floor, and the edge of the shadow, are left out.
            let sight = Vec3::from(camera(Quat::IDENTITY).position);
            let at_square = sight + (*point - sight) * ((sight.z - 1.0) / sight.z);
            if at_square.x.abs().max(at_square.y.abs()) < 0.3 || plain[0] == 0 {
                continue;
            }
            if aside < 0.44 {
                assert!(shaded[0] < 2, "{turn}: {point} is {shaded:?} in the shadow");
                dark += 1;
            } else if aside > 0.56 {
                assert!(
                    shaded[0].abs_diff(plain[0]) < 3,
                    "{turn}: {point} is {shaded:?}, not {plain:?}"
                );
                lit += 1;
            }
        }
        assert!(dark > 500 && lit > 10_000, "{turn}: {dark} and {lit}");
    }
}

/// What stands still is drawn once. Every picture has to look as if everything had been drawn again.
fn maps_that_were_kept_show_what_new_ones_would(api: Api) {
    let run = |still: usize| {
        let mut bench = Bench::new(api);
        let floor = bench.draw(Vec3::ZERO, 4.0, Quat::IDENTITY);
        let table = bench.draw(Vec3::new(0.6, 0.2, 0.7), 0.3, Quat::IDENTITY);
        let walks = bench.draw(Vec3::ZERO, 0.2, Quat::IDENTITY);
        let lights = lamp(Quat::IDENTITY);
        let mut before: Option<Vec<Affine>> = None;
        let mut pictures = vec![];
        for index in 0..12u32 {
            let x = index as f32 * 0.12 - 0.8;
            let place = Affine3A::from_scale_rotation_translation(
                Vec3::splat(0.2),
                Quat::IDENTITY,
                Vec3::new(x, -0.3, 0.9),
            );
            // The table is carried away in the middle.
            let table = if index < 6 {
                table
            } else {
                Draw {
                    transform: Affine::from(place * Affine3A::from_translation(Vec3::Y * 4.0)),
                    ..table
                }
            };
            let draws = [floor, table, Draw { transform: place.into(), ..walks }];
            let transforms = before.clone();
            let previous =
                transforms.as_ref().map(|transforms| Previous { transforms, joints: &[] });
            let visuals = Some(Visuals { still, ..SHADES });
            let time = index as f32 / 30.0;
            let frame =
                Frame { visuals, previous, index, time, ..frame(Quat::IDENTITY, &lights, &draws) };
            pictures.push(bench.pixels(&frame));
            before = Some(draws.iter().map(|draw| draw.transform).collect());
        }
        pictures
    };
    let (kept, new) = (run(2), run(0));
    assert!(kept[0] != kept[5] && kept[5] != kept[11]);
    for (n, (kept, new)) in kept.iter().zip(&new).enumerate() {
        let other = kept.iter().zip(new).filter(|(a, b)| a != b).count();
        assert_eq!(other, 0, "picture {n}");
    }
}

fn lamps_that_ask_for_none_cast_no_shadows(api: Api) {
    let mut bench = Bench::new(api);
    let draws =
        [bench.draw(Vec3::ZERO, 4.0, Quat::IDENTITY), bench.draw(Vec3::Z, 0.25, Quat::IDENTITY)];
    let lights = lamp(Quat::IDENTITY).map(|light| Light { casts_shadow: false, ..light });
    let plain = bench.pixels(&frame(Quat::IDENTITY, &lights, &draws));
    let same =
        bench.pixels(&Frame { visuals: Some(SHADES), ..frame(Quat::IDENTITY, &lights, &draws) });
    assert!(plain.iter().zip(&same).all(|(a, b)| a[0].abs_diff(b[0]) <= 1));
}

fn a_lamp_is_held_back_where_it_is_too_bright(api: Api) {
    let mut bench = Bench::new(api);
    let draws = [bench.draw(Vec3::ZERO, 4.0, Quat::IDENTITY)];
    let lights = lamp(Quat::IDENTITY);
    let mut middle = |brightest: f32| {
        let visuals = Some(Visuals { lamps: None, brightest, ..SHADES });
        let pixels = bench.pixels(&Frame { visuals, ..frame(Quat::IDENTITY, &lights, &draws) });
        f32::from(pixels[(SIZE * SIZE / 2 + SIZE / 2) as usize][0]) / 255.0
    };
    let light = |number: f32| ((number + 0.055) / 1.055).powf(2.4);
    let plain = light(middle(0.0));
    // From 2 m above, a lamp of 8 gives this much of white.
    let arrives = 8.0 / std::f32::consts::PI / 4.0;
    for brightest in [0.2, 0.4, 0.8] {
        let half = brightest / 2.0;
        let share = half * (2.0 - (1.0 - arrives / half).exp()) / arrives;
        let found = light(middle(brightest)) / plain;
        assert!((found - share).abs() < 0.02, "{brightest}: {found} and not {share}");
    }
    // Far more than arrives changes nothing.
    assert!((light(middle(4.0)) / plain - 1.0).abs() < 0.01);
}

/// The numbers of the example, with some of them changed.
fn numbers(pack: &Pack, on: bool, changes: &[(&str, &[f32])]) -> Vec<EffectValues> {
    let effect = |effect: &openwarband_render::PackEffect| {
        let numbers = effect.values.iter().flat_map(|value| {
            let other = changes.iter().find(|(name, _)| *name == value.name);
            other.map_or(value.start.clone(), |(_, numbers)| numbers.to_vec())
        });
        EffectValues { on, numbers: numbers.collect() }
    };
    pack.effects.iter().map(effect).collect()
}

fn steps_that_change_nothing_leave_the_picture(api: Api) {
    let mut bench = Bench::new(api);
    let (pack, id) = bench.pack();
    let draws = [bench.draw(Vec3::ZERO, 4.0, Quat::IDENTITY)];
    let lights = lamp(Quat::IDENTITY);
    for encoded in [false, true] {
        let frame = Frame { encoded, ..frame(Quat::IDENTITY, &lights, &draws) };
        let plain = bench.pixels(&frame);
        let idle =
            numbers(&pack, true, &[("haze", &[0.0]), ("corners", &[0.0]), ("tint", &[1.0; 3])]);
        let visuals = Visuals { steps: Some(id), effects: &idle, lamps: None, ..SHADES };
        let same = bench.pixels(&Frame { visuals: Some(visuals), ..frame });
        assert!(plain.iter().zip(&same).all(|(a, b)| a[0].abs_diff(b[0]) <= 1), "{encoded}");
        // Half of the light, whatever the picture holds.
        let half =
            numbers(&pack, true, &[("haze", &[0.0]), ("corners", &[0.0]), ("tint", &[0.5; 3])]);
        let visuals = Visuals { effects: &half, ..visuals };
        let darker = bench.pixels(&Frame { visuals: Some(visuals), ..frame });
        let curve = |byte: u8| (f32::from(byte) / 255.0).powf(2.2);
        let middle = (SIZE * SIZE / 2 + SIZE / 2) as usize;
        let share = curve(darker[middle][0]) / curve(plain[middle][0]);
        assert!(plain[middle][0] < 250 && (share - 0.5).abs() < 0.03, "{encoded}: {share}");
    }
}

fn a_step_can_make_the_finished_picture(api: Api) {
    let mut bench = Bench::new(api);
    let id = bench
        .step("instead = \"picture\"", "vec4f(vec3f(0.5, 1.0, 2.0) * view.exposure / 4.0, 1.0)");
    let draws = [bench.draw(Vec3::ZERO, 4.0, Quat::IDENTITY)];
    let lights = lamp(Quat::IDENTITY);
    let on = [EffectValues { on: true, numbers: vec![] }];
    let visuals = Some(Visuals { steps: Some(id), effects: &on, lamps: None, ..SHADES });
    for encoded in [false, true] {
        // Nothing of this touches it but for the exposure, which it asks for.
        let output = Output { exposure: 4.0, contrast: 3.0, saturation: 0.0, ..Output::default() };
        let plain = frame(Quat::IDENTITY, &lights, &draws);
        let pixels = bench.pixels(&Frame { encoded, visuals, output, ..plain });
        let [red, green, blue, _] = pixels[0];
        assert!(
            red.abs_diff(187) <= 2 && green == 255 && blue == 255,
            "{encoded}: {:?}",
            pixels[0]
        );
        assert!(pixels.iter().all(|pixel| *pixel == pixels[0]));
    }
}

fn a_step_in_place_of_smoothing_gets_pictures_that_are_moved(api: Api) {
    let mut bench = Bench::new(api);
    let moved = "vec4f(vec3f(select(0.0, 1.0, any(view.shift != vec2f(0.0)))), 1.0)";
    let id = bench.step("instead = \"smoothing\"", moved);
    let draws = [bench.draw(Vec3::ZERO, 4.0, Quat::IDENTITY)];
    let lights = lamp(Quat::IDENTITY);
    let transforms = [draws[0].transform];
    let previous = Some(Previous { transforms: &transforms, joints: &[] });
    for on in [true, false] {
        let effects = [EffectValues { on, numbers: vec![] }];
        let visuals = Some(Visuals { steps: Some(id), effects: &effects, lamps: None, ..SHADES });
        let plain = frame(Quat::IDENTITY, &lights, &draws);
        let pixels = bench.pixels(&Frame { visuals, previous, index: 5, ..plain });
        assert_eq!(pixels[0][0] == 255, on, "{:?}", pixels[0]);
    }
}

fn a_part_of_the_picture_is_seen_alone(api: Api) {
    let mut bench = Bench::new(api);
    let id = bench.put(Pack::default().with_views().unwrap());
    let draws = [bench.draw(Vec3::ZERO, 4.0, Quat::IDENTITY)];
    let lights = lamp(Quat::IDENTITY);
    let plain = frame(Quat::IDENTITY, &lights, &draws);
    let mut seen = |what: f32| {
        let effects = [EffectValues { on: what > 0.0, numbers: vec![what, 0.0, 0.0] }];
        let visuals = Some(Visuals { steps: Some(id), effects: &effects, ..SHADES });
        bench.pixels(&Frame { visuals, ..plain })[(SIZE * SIZE / 2 + SIZE / 2) as usize]
    };
    // The floor lies level, and is seen from above.
    let away = Vec3::from(plain.camera.position).length();
    let grey = (255.0 * 10.0 / (10.0 + away)).round() as u8;
    let depth = seen(1.0);
    assert!(depth[..3].iter().all(|byte| byte.abs_diff(grey) <= 2), "{depth:?} {grey}");
    let normal = seen(2.0);
    assert!(normal[0].abs_diff(128) <= 2 && normal[2] >= 253, "{normal:?}");
    let moves = seen(3.0);
    assert!(moves[..2].iter().all(|byte| byte.abs_diff(128) <= 2), "{moves:?}");
    assert!(seen(4.0)[0] > 0);
}

fn an_effect_that_is_off_does_nothing(api: Api) {
    let mut bench = Bench::new(api);
    let (pack, id) = bench.pack();
    let draws = [bench.draw(Vec3::ZERO, 4.0, Quat::from_mat3(&Mat3::IDENTITY))];
    let lights = lamp(Quat::IDENTITY);
    let plain = bench.pixels(&frame(Quat::IDENTITY, &lights, &draws));
    let off = numbers(&pack, false, &[]);
    let visuals = Some(Visuals { steps: Some(id), effects: &off, lamps: None, ..SHADES });
    let same = bench.pixels(&Frame { visuals, ..frame(Quat::IDENTITY, &lights, &draws) });
    assert!(plain.iter().zip(&same).all(|(a, b)| a[0].abs_diff(b[0]) <= 1));
    bench.renderer.destroy_visuals(id).unwrap();
    assert_eq!(bench.pixels(&frame(Quat::IDENTITY, &lights, &draws)), plain);
}
