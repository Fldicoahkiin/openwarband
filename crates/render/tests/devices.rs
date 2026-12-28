//! The library's interface on a real device, with pictures simple enough to work out by hand.

use wse3_render::{
    Affine, Alpha, Api, Camera, DeviceOptions, Draw, Effects, Error, Fog, Frame, Indices,
    JointRange, Light, LightKind, Material, MeshData, MeshId, Output, PixelFormat, Renderer,
    TargetDesc, TargetFormat, TargetId, TextureSource, TextureUse, Vertex,
};

const SIZE: u32 = 64;

/// A square of side 1 facing -Y, with its lower left corner here.
fn square(x: f32, z: f32) -> [Vertex; 4] {
    [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]].map(|[u, v]| Vertex {
        position: [x + u, 0.0, z + v],
        normal: [0.0, -1.0, 0.0],
        tangent: [0.0; 4],
        uv: [u, 1.0 - v],
        color: [255; 4],
        joints: [0; 4],
        weights: [0.0; 4],
    })
}

/// Looks along +Y at the plane Y 0, so that X and Z from -1 to 1 fill the picture.
fn camera() -> Camera {
    Camera {
        position: [0.0, -10.0, 0.0],
        right: [1.0, 0.0, 0.0],
        up: [0.0, 0.0, 1.0],
        forward: [0.0, 1.0, 0.0],
        left_edge: -0.1,
        right_edge: 0.1,
        bottom_edge: -0.1,
        top_edge: 0.1,
        near: 1.0,
        far: 100.0,
    }
}

/// A frame lit so that a surface shows its own colour.
fn frame(draws: &[Draw]) -> Frame<'_> {
    Frame {
        sky: [1.0; 3],
        ground: [1.0; 3],
        background: [0.0; 4],
        effects: Effects::NONE,
        output: Output { exposure: 1.0, tone_curve: false },
        draws,
        ..Frame::new(camera())
    }
}

struct Bench {
    renderer: Renderer,
    target: TargetId,
}

impl Bench {
    fn new(api: Api, format: TargetFormat) -> Self {
        let options = DeviceOptions { api, validation: true, ..Default::default() };
        let mut renderer = Renderer::new(&options).unwrap();
        // Without it, having no messages would mean nothing.
        assert!(renderer.adapter().validation, "{api:?} validation is not on, see README.md");
        let desc = TargetDesc { size: [SIZE; 2], format, shared: false };
        let target = renderer.create_target(&desc).unwrap();
        Self { renderer, target }
    }

    fn mesh(&mut self, vertices: &[Vertex], dynamic: bool) -> MeshId {
        let indices = Indices::U16(&[0, 1, 2, 0, 2, 3]);
        self.renderer.create_mesh(&MeshData { vertices, indices, dynamic }).unwrap()
    }

    fn draw(&mut self, mesh: MeshId, material: &Material) -> Draw {
        Draw {
            mesh,
            material: self.renderer.create_material(material).unwrap(),
            transform: Affine::IDENTITY,
            color: [1.0; 4],
            joints: JointRange::default(),
            uv_offset: [0.0; 2],
        }
    }

    /// Four bytes of an 8-bit target after drawing a frame.
    fn pixels(&mut self, frame: &Frame) -> Vec<[u8; 4]> {
        self.renderer.render(self.target, frame).unwrap();
        let bytes = self.renderer.read(self.target).unwrap();
        assert_eq!(self.renderer.messages(), [""; 0]);
        bytes.as_chunks().0.to_vec()
    }

    /// The colour of an `Rgba16Float` target in the middle of the upper right quarter.
    fn radiance(&mut self, frame: &Frame) -> [f32; 3] {
        self.renderer.render(self.target, frame).unwrap();
        let bytes = self.renderer.read(self.target).unwrap();
        let pixel = &bytes.as_chunks::<8>().0[at(0.75, 0.25)];
        [0, 2, 4].map(|i| half(u16::from_le_bytes([pixel[i], pixel[i + 1]])))
    }
}

fn half(bits: u16) -> f32 {
    f32::from(1024 + (bits & 1023)) * 2f32.powi(i32::from(bits >> 10 & 31) - 25)
}

/// Index of the pixel at a share of the width and height, from the top left.
fn at(x: f32, y: f32) -> usize {
    (y * SIZE as f32) as usize * SIZE as usize + (x * SIZE as f32) as usize
}

fn close(a: [f32; 3], b: [f32; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.002)
}

/// Runs a check on both backends. Direct3D 11 needs Windows.
macro_rules! on_each_backend {
    ($($name:ident)*) => {
        mod vulkan {
            $(#[test] #[ignore = "needs a graphics card"]
            fn $name() { super::$name(wse3_render::Api::Vulkan) })*
        }
        #[cfg(windows)]
        mod d3d11 {
            $(#[test] #[ignore = "needs a graphics card"]
            fn $name() { super::$name(wse3_render::Api::Direct3d11) })*
        }
    };
}
on_each_backend! {
    up_is_up_and_textures_start_at_the_top_left
    an_hdr_target_receives_linear_light
    a_dynamic_mesh_keeps_its_latest_vertices
    transparent_surfaces_blend_from_far_to_near
    destroyed_resources_are_unknown_and_harmless
    bad_input_is_an_error_and_leaves_the_renderer_usable
}

fn up_is_up_and_textures_start_at_the_top_left(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba8);
    // As many texels as the square has pixels, in four colours.
    let half = SIZE / 2;
    let colors = [[[255, 0, 0, 255], [0, 255, 0, 255]], [[0, 0, 255, 255], [255; 4]]];
    let texel = |i: u32| colors[(i / half * 2 / half) as usize][(i % half * 2 / half) as usize];
    let texels: Vec<u8> = (0..half * half).flat_map(texel).collect();
    let source =
        TextureSource::Pixels { size: [half; 2], format: PixelFormat::Rgba8, levels: &[&texels] };
    let texture = bench.renderer.create_texture(source, TextureUse::Color).unwrap();
    let mesh = bench.mesh(&square(0.0, 0.0), false);
    let draw = bench.draw(mesh, &Material { base_color: Some(texture), ..Default::default() });
    let pixels = bench.pixels(&frame(&[draw]));
    // The square fills the upper right quarter.
    assert_eq!(pixels[at(0.25, 0.25)], [0, 0, 0, 0]);
    assert_eq!(pixels[at(0.75, 0.75)], [0, 0, 0, 0]);
    assert_eq!(pixels[at(0.52, 0.02)], [255, 0, 0, 255]);
    assert_eq!(pixels[at(0.98, 0.02)], [0, 255, 0, 255]);
    assert_eq!(pixels[at(0.52, 0.48)], [0, 0, 255, 255]);
    assert_eq!(pixels[at(0.98, 0.48)], [255, 255, 255, 255]);
}

fn an_hdr_target_receives_linear_light(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba16Float);
    let mesh = bench.mesh(&square(0.0, 0.0), false);
    let color = [0.5, 0.25, 1.0, 1.0];
    let draw = bench.draw(mesh, &Material { color, ..Default::default() });
    let draws = [draw];
    let mut frame = frame(&draws);
    assert!(close(bench.radiance(&frame), [0.5, 0.25, 1.0]));

    // Straight on: colour / pi * irradiance. At 60 degrees: half of it.
    let sun = |place| Light {
        kind: LightKind::Directional,
        place,
        color: [std::f32::consts::PI * 4.0; 3],
        range: 0.0,
        casts_shadow: false,
    };
    (frame.sky, frame.ground) = ([0.0; 3], [0.0; 3]);
    let lights = [sun([0.0, -1.0, 0.0])];
    frame.lights = &lights;
    assert!(close(bench.radiance(&frame), [2.0, 1.0, 4.0]));
    let lights = [sun([0.75f32.sqrt(), -0.5, 0.0])];
    frame.lights = &lights;
    assert!(close(bench.radiance(&frame), [1.0, 0.5, 2.0]));

    // Fog of half a metre's density over ten metres leaves almost only fog.
    frame.fog = Fog { color: [0.2, 0.3, 0.4], density: 5.0 };
    assert!(close(bench.radiance(&frame), [0.2, 0.3, 0.4]));
}

fn a_dynamic_mesh_keeps_its_latest_vertices(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba8);
    let mesh = bench.mesh(&square(-1.0, 0.0), true);
    let draws = [bench.draw(mesh, &Material::default())];
    let frame = frame(&draws);
    let corners = |pixels: &[[u8; 4]]| {
        [(0.25, 0.25), (0.75, 0.25), (0.75, 0.75)].map(|(x, y)| pixels[at(x, y)][0])
    };
    assert_eq!(corners(&bench.pixels(&frame)), [255, 0, 0]);
    bench.renderer.update_mesh(mesh, &square(0.0, 0.0)).unwrap();
    for _ in 0..4 {
        assert_eq!(corners(&bench.pixels(&frame)), [0, 255, 0]);
    }
    bench.renderer.update_mesh(mesh, &square(0.0, 0.0)).unwrap();
    bench.renderer.render(bench.target, &frame).unwrap();
    bench.renderer.update_mesh(mesh, &square(0.0, -1.0)).unwrap();
    assert_eq!(corners(&bench.pixels(&frame)), [0, 0, 255]);
}

fn transparent_surfaces_blend_from_far_to_near(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba16Float);
    let mesh = bench.mesh(&square(0.0, 0.0), false);
    let glass = |color| Material { color, alpha: Alpha::Blend, ..Default::default() };
    let mut near = bench.draw(mesh, &glass([1.0, 0.0, 0.0, 0.5]));
    let mut far = bench.draw(mesh, &glass([0.0, 1.0, 0.0, 0.5]));
    let wall = bench.draw(mesh, &Material { color: [0.0, 0.0, 1.0, 1.0], ..Default::default() });
    near.transform.0[1][3] = -0.02;
    far.transform.0[1][3] = -0.01;
    // Handed over near to far, with the opaque wall last.
    let blended = bench.radiance(&frame(&[near, far, wall]));
    assert!(close(blended, [0.5, 0.25, 0.25]), "{blended:?}");
}

fn destroyed_resources_are_unknown_and_harmless(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba8);
    for shade in 0..8u8 {
        let texels = [shade * 30, 0, 0, 255];
        let source =
            TextureSource::Pixels { size: [1, 1], format: PixelFormat::Rgba8, levels: &[&texels] };
        let texture = bench.renderer.create_texture(source, TextureUse::Color).unwrap();
        let mesh = bench.mesh(&square(0.0, 0.0), false);
        let draw = bench.draw(mesh, &Material { base_color: Some(texture), ..Default::default() });
        // The material keeps the texture until it goes itself.
        bench.renderer.destroy_texture(texture).unwrap();
        assert_eq!(bench.pixels(&frame(&[draw]))[at(0.75, 0.25)], texels);
        bench.renderer.render(bench.target, &frame(&[draw])).unwrap();
        bench.renderer.destroy_material(draw.material).unwrap();
        bench.renderer.destroy_mesh(mesh).unwrap();
        assert!(matches!(bench.renderer.destroy_mesh(mesh), Err(Error::Invalid(_))));
        let stale = bench.renderer.render(bench.target, &frame(&[draw]));
        assert!(matches!(stale, Err(Error::Invalid(_))));
    }
    bench.renderer.wait().unwrap();
    assert_eq!(bench.renderer.messages(), [""; 0]);
}

fn bad_input_is_an_error_and_leaves_the_renderer_usable(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba8);
    let indices = Indices::U32(&[0, 1, 9]);
    let vertices = &square(0.0, 0.0);
    let outside = MeshData { vertices, indices, dynamic: false };
    assert!(matches!(bench.renderer.create_mesh(&outside), Err(Error::Invalid(_))));

    let mut skinned = square(0.0, 0.0);
    for vertex in &mut skinned {
        vertex.joints[0] = 5;
        vertex.weights[0] = 1.0;
    }
    let mesh = bench.mesh(&skinned, false);
    let mut draw = bench.draw(mesh, &Material::default());
    let joints = [Affine::IDENTITY; 6];
    draw.joints = JointRange { first: 1, count: 6 };
    let draws = [draw];
    let mut frame = frame(&draws);
    frame.joints = &joints;
    let result = bench.renderer.render(bench.target, &frame);
    assert!(matches!(result, Err(Error::Invalid(_))), "reads past the joints");

    draw.joints.first = 0;
    let draws = [draw];
    frame.draws = &draws;
    assert_eq!(bench.pixels(&frame)[at(0.75, 0.25)], [255; 4]);
}

/// Hosts and their overlays create devices whenever they like.
#[cfg(windows)]
#[test]
#[ignore = "needs a graphics card"]
fn renderers_of_both_backends_can_start_at_the_same_time() {
    let start = |api: Api| {
        std::thread::spawn(move || {
            let options = DeviceOptions { api, ..Default::default() };
            (0..40).filter_map(|_| Renderer::new(&options).err()).collect::<Vec<_>>()
        })
    };
    let threads = [Api::Vulkan, Api::Direct3d11, Api::Vulkan, Api::Direct3d11].map(start);
    let errors: Vec<_> = threads.into_iter().flat_map(|t| t.join().unwrap()).collect();
    assert!(errors.is_empty(), "{errors:?}");
}

#[cfg(windows)]
#[test]
#[ignore = "needs a graphics card"]
fn another_device_can_draw_into_and_read_a_shared_target() {
    for format in [TargetFormat::Bgra8, TargetFormat::Rgba16Float] {
        let mut owner = Bench::new(Api::Direct3d11, format);
        let desc = TargetDesc { size: [SIZE; 2], format, shared: true };
        let shared = owner.renderer.create_target(&desc).unwrap();
        let handle = owner.renderer.shared_handle(shared).unwrap();

        let mut guest = Bench::new(Api::Direct3d11, format);
        guest.target = guest.renderer.open_target(handle).unwrap();
        let mesh = guest.mesh(&square(0.0, 0.0), false);
        let color = [1.0, 0.0, 0.0, 1.0];
        let draw = guest.draw(mesh, &Material { color, ..Default::default() });
        guest.renderer.render(guest.target, &frame(&[draw])).unwrap();
        guest.renderer.wait().unwrap();

        let seen = owner.renderer.read(shared).unwrap();
        let wide = seen.len() / (SIZE * SIZE) as usize;
        let pixel = &seen[at(0.75, 0.25) * wide..][..wide];
        // Blue comes first in Bgra8. 0x3c00 is 1 in half precision.
        let expected: &[u8] = match format {
            TargetFormat::Bgra8 => &[0, 0, 255, 255],
            _ => &[0, 0x3c, 0, 0, 0, 0, 0, 0x3c],
        };
        assert_eq!(pixel, expected);
    }
}
