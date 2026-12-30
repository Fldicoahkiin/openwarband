//! Prints what surfaces of authors cost. It judges nothing: that depends on the graphics card.

use openwarband_render::{
    Affine, Api, BodyValues, Camera, DeviceOptions, Draw, Effects, Frame, Indices, JointRange,
    Light, LightKind, Material, MeshData, Renderer, Shadows, SurfaceCode, SurfaceFile, TargetDesc,
    TargetFormat, Vertex, one_by_one,
};
use std::time::Instant;

const EMBER: &str = include_str!("../../../examples/plugins/ember/surfaces/ember.wgsl");

/// A ball of 18,432 triangles, half a metre wide.
fn ball() -> (Vec<Vertex>, Vec<u32>) {
    const ACROSS: u32 = 128;
    const DOWN: u32 = 72;
    let mut vertices = vec![];
    for k in 0..=DOWN {
        for i in 0..=ACROSS {
            let around = std::f32::consts::TAU * i as f32 / ACROSS as f32;
            let up = std::f32::consts::PI * (k as f32 / DOWN as f32 - 0.5);
            let normal = [around.cos() * up.cos(), around.sin() * up.cos(), up.sin()];
            vertices.push(Vertex {
                position: normal.map(|v| v * 0.45),
                normal,
                tangent: [0.0; 4],
                uv: [0.0; 2],
                color: [255; 4],
                joints: [0; 4],
                weights: [0.0; 4],
            });
        }
    }
    let corner = |i: u32, k: u32| k * (ACROSS + 1) + i;
    let cells = (0..DOWN).flat_map(|k| (0..ACROSS).map(move |i| (i, k)));
    let indices = cells.flat_map(|(i, k)| {
        let [a, b, c, d] = [corner(i, k), corner(i + 1, k), corner(i + 1, k + 1), corner(i, k + 1)];
        [a, b, c, a, c, d]
    });
    (vertices, indices.collect())
}

fn middle(mut values: Vec<f32>) -> f32 {
    values.sort_by(f32::total_cmp);
    values[values.len() / 2]
}

/// Milliseconds of the graphics card for a picture of these places, and of the processor.
fn cost(renderer: &mut Renderer, surface: bool, api: Api, places: &[[f32; 3]]) -> [f32; 3] {
    let (vertices, indices) = ball();
    let data = MeshData { vertices: &vertices, indices: Indices::U32(&indices), dynamic: false };
    let mesh = renderer.create_mesh(&data).unwrap();
    let file = SurfaceFile::parse("ember", EMBER).unwrap();
    let made = Instant::now();
    let surface =
        surface.then(|| renderer.create_surface(SurfaceCode::new(&file, api, one_by_one).unwrap()));
    let material = renderer.create_material(&Material { surface, ..Material::default() }).unwrap();
    let made = made.elapsed().as_secs_f32() * 1e3;
    let size = TargetDesc { size: [1920, 1080], format: TargetFormat::Bgra8, shared: false };
    let target = renderer.create_target(&size).unwrap();
    let draws: Vec<Draw> = places
        .iter()
        .map(|&[x, y, z]| Draw {
            mesh,
            material,
            transform: Affine([[1.0, 0.0, 0.0, x], [0.0, 1.0, 0.0, y], [0.0, 0.0, 1.0, z]]),
            color: [1.0; 4],
            joints: JointRange::default(),
            uv_offset: [0.0; 2],
        })
        .collect();
    let numbers = [[1.0, 1.0, 0.25, 0.02], [0.05, 0.0, 0.0, 0.0]];
    let values = |i: usize| BodyValues {
        draw: i as u32,
        seed: 0.1 * i as f32,
        time: [1.0; 2],
        now: &numbers,
        before: &numbers,
    };
    let values: Vec<_> = (0..draws.len()).filter(|_| surface.is_some()).map(values).collect();
    let lights = [Light {
        kind: LightKind::Directional,
        place: [0.4, -0.6, 0.7],
        color: [3.0; 3],
        range: 0.0,
        casts_shadow: true,
    }];
    let camera =
        Camera::look_at([0.0, -1.2, 0.0].into(), [0.0; 3].into(), 0.9, 16.0 / 9.0, 0.05, 200.0);
    let effects = Effects { shadows: Some(Shadows::default()), ..Effects::default() };
    let (mut card, mut processor) = (vec![], vec![]);
    for index in 0..120 {
        let frame = Frame {
            draws: &draws,
            values: &values,
            lights: &lights,
            effects,
            index,
            ..Frame::new(camera)
        };
        let report = renderer.render(target, &frame).unwrap();
        renderer.wait().unwrap();
        if index >= 20 {
            card.push(renderer.gpu_times().iter().map(|(_, time)| time).sum());
            processor.push(report.cpu.as_secs_f32() * 1e3);
        }
    }
    renderer.destroy_target(target).unwrap();
    [middle(card), middle(processor), made]
}

#[test]
#[ignore = "needs a graphics card, and prints times"]
fn what_surfaces_cost() {
    let one = [[0.0, 0.0, 0.0]];
    let many: Vec<[f32; 3]> =
        (0..100).map(|i| [(i % 10) as f32 - 4.5, 4.0 + (i / 10) as f32, -0.6]).collect();
    let apis = [
        Api::Vulkan,
        #[cfg(windows)]
        Api::Direct3d11,
    ];
    for api in apis {
        let options = DeviceOptions { api, steady: true, ..DeviceOptions::default() };
        let mut renderer = Renderer::new(&options).unwrap();
        for (name, places) in
            [("one that fills most of the picture", &one[..]), ("a hundred", &many)]
        {
            for surface in [false, true] {
                let [card, processor, made] = cost(&mut renderer, surface, api, places);
                println!(
                    "{api:?}, {name}, surface {surface}: card {card:.2} ms, processor {processor:.2} ms, made in {made:.0} ms"
                );
            }
        }
    }
}
