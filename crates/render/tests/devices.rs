//! The library's interface on a real device, with pictures simple enough to work out by hand.

use glam::Vec3;
use openwarband_render::{
    Affine, Alpha, AmbientOcclusion, Api, BodyValues, Camera, Cover, CoverSurface, Develop,
    DeviceOptions, Draw, EVERY_LIGHT, Effects, Error, Finish, Fog, Frame, Indices, Job, JointRange,
    Layer, Light, LightKind, LowFog, Material, MeshData, MeshId, Metal, Output, Over, Piece,
    PixelFormat, Previous, Renderer, Run, Shadows, SheetId, SheetKind, SkyMap, SurfaceCode,
    SurfaceFile, SurfaceId, TargetDesc, TargetFormat, TargetId, Technique, TechniqueCode,
    TextureId, TextureSource, TextureUse, ToneCurve, TransparentOrder, Vertex, one_by_one,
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
        output: Output { tone_curve: ToneCurve::None, ..Output::default() },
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
        let options = DeviceOptions { api, validation: true, steady: true, ..Default::default() };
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

/// Whatever a test looks at, the validation layer must have had nothing to say.
impl Drop for Bench {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            assert_eq!(self.renderer.messages(), [""; 0]);
        }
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
    up_is_up_and_textures_start_at_the_top_left
    an_hdr_target_receives_linear_light
    a_dynamic_mesh_keeps_its_latest_vertices
    a_vertex_can_follow_the_last_of_65536_joints
    more_joints_than_vertices_can_name_are_an_error
    transparent_surfaces_blend_from_far_to_near
    transparent_surfaces_keep_the_callers_order_if_asked
    surfaces_add_to_and_multiply_what_is_behind_them
    black_adds_nothing_even_where_surfaces_shine
    a_mask_says_how_much_covers_a_surface
    textures_can_be_brighter_than_white
    textures_can_be_blocks_of_newer_kinds
    normal_maps_can_have_two_channels
    a_normal_map_is_as_steep_as_the_material_says
    a_texture_says_where_metal_is_and_how_rough
    a_texture_says_where_it_is_glossy
    occlusion_keeps_out_ambient_light_alone
    what_glows_does_so_next_to_other_light
    normals_stay_upright_on_what_is_stretched
    only_metal_reflects_the_colour_of_its_vertices
    a_white_sky_lights_a_surface_evenly
    the_sky_map_has_its_middle_ahead_and_its_right_half_to_the_right
    corners_receive_less_ambient_light
    temporal_antialiasing_softens_edges_and_comes_to_rest
    a_cut_drops_the_history
    draws_that_nothing_sees_are_left_out
    hidden_draws_are_left_out_of_the_same_picture
    shadows_fall_only_on_what_receives_them
    a_draw_can_have_one_lamp_of_its_own
    a_technique_takes_the_place_of_physical_light
    a_technique_after_the_rest_sees_what_is_behind_it_and_in_the_mirror
    numbers_mix_as_they_do_on_a_screen
    a_picture_is_developed_by_the_brightness_that_it_has
    an_author_paints_each_body_with_its_own_values
    an_author_moves_a_surface_with_its_shadow_and_its_motion
    a_loop_without_end_does_not_stop_the_graphics_card
    a_surface_that_was_changed_is_drawn_anew
    pieces_of_a_sheet_lie_where_they_were_put_and_mix_as_numbers
    a_picture_covers_by_its_alpha_or_as_a_whole_or_shades
    a_sheet_stays_until_it_is_replaced
    letters_of_the_game_have_a_rim
    the_graphics_card_reports_its_time
    settings_that_cannot_work_are_errors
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
    frame.fog = Fog { color: [0.2, 0.3, 0.4], density: 5.0, ..Fog::default() };
    assert!(close(bench.radiance(&frame), [0.2, 0.3, 0.4]));

    // Fog that lies low is so many times as thick below its upper part, as usual above it, and in between half way
    // down.
    let plain = |density: f32| Fog { color: [0.2, 0.3, 0.4], density, ..Fog::default() };
    let mut seen = |fog: Fog| {
        frame.fog = fog;
        bench.radiance(&frame)
    };
    let low = |base: f32, depth: f32| Fog { low: LowFog { base, depth, more: 2.0 }, ..plain(0.05) };
    assert!(close(seen(low(1000.0, 1.0)), seen(plain(0.15))));
    assert!(close(seen(low(-1000.0, 1.0)), seen(plain(0.05))));
    assert!(close(seen(low(5000.0, 10_000.0)), seen(plain(0.1))));
    assert!(!close(seen(plain(0.05)), seen(plain(0.1))));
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

/// A square that hangs from one joint of a skeleton.
fn hanging(bench: &mut Bench, joint: u16, count: u32) -> Draw {
    let weights = [1.0, 0.0, 0.0, 0.0];
    let vertices = square(-1.0, 0.0).map(|v| Vertex { joints: [joint; 4], weights, ..v });
    let mesh = bench.mesh(&vertices, false);
    let joints = JointRange { first: 0, count };
    Draw { joints, ..bench.draw(mesh, &Material::default()) }
}

fn a_vertex_can_follow_the_last_of_65536_joints(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba8);
    let mut joints = vec![Affine::IDENTITY; 65_536];
    // One metre to the right, from the upper left quarter to the upper right one.
    joints[65_535].0[0][3] = 1.0;
    let draws = [hanging(&mut bench, 65_535, 65_536)];
    let pixels = bench.pixels(&Frame { joints: &joints, ..frame(&draws) });
    assert_eq!([(0.25, 0.25), (0.75, 0.25)].map(|(x, y)| pixels[at(x, y)][0]), [0, 255]);
}

fn more_joints_than_vertices_can_name_are_an_error(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba8);
    let joints = vec![Affine::IDENTITY; 65_537];
    let draws = [hanging(&mut bench, 0, 65_537)];
    let result = bench.renderer.render(bench.target, &Frame { joints: &joints, ..frame(&draws) });
    assert!(matches!(result, Err(Error::Invalid(text)) if text.contains("65536")));
}

fn transparent_surfaces_blend_from_far_to_near(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba16Float);
    // Handed over near to far, with the opaque wall last.
    let draws = sheets(&mut bench);
    let blended = bench.radiance(&frame(&draws));
    assert!(close(blended, [0.5, 0.25, 0.25]), "{blended:?}");
}

/// A sheet of red in front of a sheet of green in front of a blue wall. Both sheets let half through.
fn sheets(bench: &mut Bench) -> [Draw; 3] {
    let mesh = bench.mesh(&square(0.0, 0.0), false);
    let glass = |color| Material { color, alpha: Alpha::Blend, ..Default::default() };
    let mut near = bench.draw(mesh, &glass([1.0, 0.0, 0.0, 0.5]));
    let mut far = bench.draw(mesh, &glass([0.0, 1.0, 0.0, 0.5]));
    let wall = bench.draw(mesh, &Material { color: [0.0, 0.0, 1.0, 1.0], ..Default::default() });
    near.transform.0[1][3] = -0.02;
    far.transform.0[1][3] = -0.01;
    [near, far, wall]
}

fn transparent_surfaces_keep_the_callers_order_if_asked(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba16Float);
    let draws = sheets(&mut bench);
    let blended = bench.radiance(&Frame { order: TransparentOrder::AsGiven, ..frame(&draws) });
    // Green lies over red, though it is further away.
    assert!(close(blended, [0.25, 0.5, 0.25]), "{blended:?}");
}

fn surfaces_add_to_and_multiply_what_is_behind_them(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba16Float);
    let mesh = bench.mesh(&square(0.0, 0.0), false);
    let mut layer = |color, alpha, y| {
        let mut draw = bench.draw(mesh, &Material { color, alpha, ..Default::default() });
        draw.transform.0[1][3] = y;
        draw
    };
    let wall = layer([0.5, 0.25, 1.0, 1.0], Alpha::Opaque, 0.0);
    let glow = layer([0.2, 0.4, 0.6, 0.5], Alpha::Add, -0.01);
    let shade = layer([0.5, 1.0, 0.0, 0.5], Alpha::Multiply, -0.01);
    let added = bench.radiance(&frame(&[wall, glow]));
    let multiplied = bench.radiance(&frame(&[wall, shade]));
    assert!(close(added, [0.6, 0.45, 1.3]), "{added:?}");
    assert!(close(multiplied, [0.375, 0.25, 0.5]), "{multiplied:?}");
}

fn black_adds_nothing_even_where_surfaces_shine(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba16Float);
    let mesh = bench.mesh(&square(0.0, 0.0), false);
    let black = Material { color: [0.0, 0.0, 0.0, 1.0], alpha: Alpha::Add, ..Default::default() };
    let draws = [bench.draw(mesh, &black)];
    let effects = Effects { specular: true, ..Effects::NONE };
    let seen = bench.radiance(&Frame { effects, ..frame(&draws) });
    assert!(close(seen, [0.0; 3]), "{seen:?}");
}

/// A texture of one colour.
fn even(bench: &mut Bench, color: [u8; 4], usage: TextureUse) -> TextureId {
    let source =
        TextureSource::Pixels { size: [1, 1], format: PixelFormat::Rgba8, levels: &[&color] };
    bench.renderer.create_texture(source, usage).unwrap()
}

/// Light of one direction that shows a surface which faces it in its own colour.
fn sun(place: [f32; 3]) -> Light {
    let color = [std::f32::consts::PI; 3];
    Light { kind: LightKind::Directional, place, color, range: 0.0, casts_shadow: false }
}

/// A square whose texture runs along X, under light from its left.
fn normal_maps_can_have_two_channels(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba16Float);
    // Both lean by 30 degrees to the left: x is -0.5 and z 0.866.
    let three = even(&mut bench, [64, 128, 238, 255], TextureUse::Data);
    let two = even(&mut bench, [0, 128, 0, 64], TextureUse::Data);
    let vertices = square(0.0, 0.0).map(|v| Vertex { tangent: [1.0, 0.0, 0.0, 1.0], ..v });
    let mesh = bench.mesh(&vertices, false);
    let lights = [sun([-1.0, 0.0, 0.0])];
    let effects = Effects { normal_maps: true, ..Effects::NONE };
    let mut seen = |normal| {
        let draws = [bench.draw(mesh, &Material { normal: Some(normal), ..Default::default() })];
        let black = Frame { sky: [0.0; 3], ground: [0.0; 3], ..frame(&draws) };
        bench.radiance(&Frame { lights: &lights, effects, ..black })[0]
    };
    let seen = [seen(three), seen(two)];
    assert!(seen.iter().all(|light| (light - 0.5).abs() < 0.01), "{seen:?}");
}

/// Light from one side, on a square whose texture runs along X and down along Z.
fn a_normal_map_is_as_steep_as_the_material_says(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba16Float);
    // Half to the left, and half up in the picture, which is where less green points.
    let (left, up) = ([64, 128, 238, 255], [128, 64, 238, 255]);
    // The sign makes normal x tangent, which is up here, point down with v.
    let vertices = square(0.0, 0.0).map(|v| Vertex { tangent: [1.0, 0.0, 0.0, -1.0], ..v });
    let mesh = bench.mesh(&vertices, false);
    let effects = Effects { normal_maps: true, ..Effects::NONE };
    let mut seen = |texel, place, normal_scale| {
        let normal = Some(even(&mut bench, texel, TextureUse::Data));
        let lights = [sun(place)];
        let draws = [bench.draw(mesh, &Material { normal, normal_scale, ..Default::default() })];
        let black = Frame { sky: [0.0; 3], ground: [0.0; 3], ..frame(&draws) };
        bench.radiance(&Frame { lights: &lights, effects, ..black })[0]
    };
    let (west, above) = ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let seen = [
        seen(left, west, [1.0, 1.0]),
        seen(left, west, [2.0, 1.0]),
        seen(left, west, [0.0, 1.0]),
        seen(up, above, [1.0, 1.0]),
        seen(up, above, [1.0, -1.0]),
    ];
    // Twice as steep, 1 to the side for each 0.866 straight on.
    let wanted = [0.5, 0.756, 0.0, 0.5, 0.0];
    assert!(seen.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 0.01), "{seen:?}");
}

/// Everything that light does on a square with this material, straight on and from the side.
fn lit(bench: &mut Bench, material: &Material) -> [f32; 3] {
    let mesh = bench.mesh(&square(0.0, 0.0), false);
    let draws = [bench.draw(mesh, material)];
    let lights = [sun([-0.3, -1.0, 0.3])];
    let effects = Effects { specular: true, ..Effects::NONE };
    bench.radiance(&Frame { lights: &lights, effects, ..frame(&draws) })
}

fn a_texture_says_where_metal_is_and_how_rough(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba16Float);
    let color = [0.8, 0.4, 0.2, 1.0];
    let bronze = Material { color, roughness: 0.8, ..Default::default() };
    // Green is half of the roughness, and blue a quarter of the metal.
    let map = even(&mut bench, [0, 128, 64, 255], TextureUse::Data);
    let painted = Material { specular: Some(map), finish: Finish::Metallic(0.8), ..bronze };
    let (green, blue) = (128.0 / 255.0, 64.0 / 255.0);
    let same = Material { roughness: 0.8 * green, finish: Finish::Metallic(0.8 * blue), ..bronze };
    let seen = [lit(&mut bench, &painted), lit(&mut bench, &same)];
    assert!(close(seen[0], seen[1]), "{seen:?}");
    // Where all of it is metal, the colour is what it reflects, and where none is, it is paint.
    let metal = Material { finish: Finish::Metallic(1.0), ..bronze };
    let reflects = [0.8, 0.4, 0.2];
    let plain = Material { color: [0.0, 0.0, 0.0, 1.0], reflectance: reflects, ..bronze };
    let seen = [lit(&mut bench, &metal), lit(&mut bench, &plain)];
    assert!(close(seen[0], seen[1]), "{seen:?}");
    let seen = [Finish::Metallic(0.0), Finish::Plain]
        .map(|finish| lit(&mut bench, &Material { finish, ..bronze }));
    assert!(close(seen[0], seen[1]), "{seen:?}");
}

fn a_texture_says_where_it_is_glossy(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba16Float);
    let varnish = Material { reflectance: [0.2; 3], roughness: 0.2, ..Default::default() };
    // Half of the gloss of 0.8 is left.
    let map = even(&mut bench, [255, 255, 255, 128], TextureUse::Color);
    let painted = Material { specular: Some(map), finish: Finish::Glossy, ..varnish };
    let same = Material { roughness: 1.0 - 0.8 * 128.0 / 255.0, ..varnish };
    let seen = [lit(&mut bench, &painted), lit(&mut bench, &same), lit(&mut bench, &varnish)];
    assert!(close(seen[0], seen[1]) && !close(seen[0], seen[2]), "{seen:?}");
}

fn occlusion_keeps_out_ambient_light_alone(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba16Float);
    let occlusion = Some(even(&mut bench, [51, 255, 255, 255], TextureUse::Data));
    let mesh = bench.mesh(&square(0.0, 0.0), false);
    let mut seen = |occlusion_strength, lights: &[Light]| {
        let material = Material { occlusion, occlusion_strength, ..Default::default() };
        let draws = [bench.draw(mesh, &material)];
        bench.radiance(&Frame { lights, ..frame(&draws) })[0]
    };
    // A fifth of it arrives. The sun is as bright as the sky.
    let sun = [sun([0.0, -1.0, 0.0])];
    let seen = [seen(1.0, &[]), seen(0.5, &[]), seen(1.0, &sun)];
    let wanted = [0.2, 0.6, 1.2];
    assert!(seen.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 0.002), "{seen:?}");
}

fn what_glows_does_so_next_to_other_light(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba16Float);
    // 188 is 0.503 of the light.
    let emission_map = Some(even(&mut bench, [188, 188, 0, 255], TextureUse::Color));
    let color = [0.25, 0.25, 0.25, 1.0];
    let lamp = Material { color, emission: [3.0, 1.0, 1.0], emission_map, ..Default::default() };
    let mesh = bench.mesh(&square(0.0, 0.0), false);
    let draws = [bench.draw(mesh, &lamp)];
    let seen = bench.radiance(&frame(&draws));
    let wanted = [1.759, 0.753, 0.25];
    assert!(seen.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 0.005), "{seen:?}");
}

fn textures_can_be_brighter_than_white(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba16Float);
    // 2, 0.5, 8 and 1 as half floats.
    let texel = [0x4000u16, 0x3800, 0x4800, 0x3c00].map(u16::to_le_bytes).concat();
    let source =
        TextureSource::Pixels { size: [1, 1], format: PixelFormat::Rgba16Float, levels: &[&texel] };
    let texture = bench.renderer.create_texture(source, TextureUse::Color).unwrap();
    let mesh = bench.mesh(&square(0.0, 0.0), false);
    let draws = [bench.draw(mesh, &Material { base_color: Some(texture), ..Default::default() })];
    let seen = bench.radiance(&frame(&draws));
    assert!(close(seen, [2.0, 0.5, 8.0]), "{seen:?}");
}

fn textures_can_be_blocks_of_newer_kinds(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba16Float);
    let mesh = bench.mesh(&square(0.0, 0.0), false);
    // The first is 201, 121 and 41, and the second 255 and 128.
    let ends = [100u128, 60, 20, 127];
    let both = ends.iter().enumerate().map(|(c, end)| (end | end << 7) << (7 + 14 * c));
    let color = (1 << 6 | both.sum::<u128>() | 0b11 << 63).to_le_bytes();
    let slopes = [[255, 255, 0, 0, 0, 0, 0, 0], [128, 128, 0, 0, 0, 0, 0, 0]].concat();
    let numbers = [201.0, 121.0, 41.0].map(|c| c / 255.0);
    let kinds = [
        (PixelFormat::Bc7, &color[..], TextureUse::Data, numbers),
        (PixelFormat::Bc7, &color[..], TextureUse::Color, [0.584, 0.191, 0.022]),
        (PixelFormat::Bc5, &slopes[..], TextureUse::Data, [1.0, 128.0 / 255.0, 0.0]),
    ];
    for (format, block, usage, wanted) in kinds {
        let source = TextureSource::Pixels { size: [4, 4], format, levels: &[block] };
        let texture = bench.renderer.create_texture(source, usage).unwrap();
        let material = Material { base_color: Some(texture), ..Default::default() };
        let draws = [bench.draw(mesh, &material)];
        let seen = bench.radiance(&frame(&draws));
        assert!(close(seen, wanted), "{format:?} {usage:?}: {seen:?}");
    }
}

fn a_mask_says_how_much_covers_a_surface(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba16Float);
    let mesh = bench.mesh(&square(0.0, 0.0), false);
    let white = even(&mut bench, [255; 4], TextureUse::Color);
    // Half of the first surface, a quarter of the third, and none of the second, which is missing.
    let mask = even(&mut bench, [128, 255, 64, 255], TextureUse::Data);
    let surface =
        |color| Some(CoverSurface { base_color: white, normal: None, color, repeat: 2.0 });
    let cover = Cover {
        mask,
        mask_scale: [1.0; 2],
        mask_offset: [0.0; 2],
        surfaces: [surface([0.0, 1.0, 0.0]), None, surface([0.0, 0.0, 1.0])],
    };
    let color = [1.0, 0.0, 0.0, 1.0];
    let draws = [bench.draw(mesh, &Material { color, cover: Some(cover), ..Default::default() })];
    let (first, third) = (128.0 / 255.0, 64.0 / 255.0);
    let shares = [(1.0 - first) * (1.0 - third), first * (1.0 - third), third];
    let light = bench.radiance(&frame(&draws));
    assert!(close(light, shares), "{light:?}");
}

/// A panorama with one colour for each quarter: top left, top right, bottom left, bottom right.
fn quarters(bench: &mut Bench, colors: [[u8; 4]; 4]) -> TextureId {
    let [width, height] = [360u32, 180];
    let texel = |i: u32| colors[(i / width / 90 * 2 + i % width / 180) as usize];
    let texels: Vec<u8> = (0..width * height).flat_map(texel).collect();
    let source = TextureSource::Pixels {
        size: [width, height],
        format: PixelFormat::Rgba8,
        levels: &[&texels],
    };
    bench.renderer.create_texture(source, TextureUse::Color).unwrap()
}

/// A square that leans back by 45 degrees, twice as deep and mirrored, under light from the eye.
fn normals_stay_upright_on_what_is_stretched(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba16Float);
    let half = 0.5f32.sqrt();
    let leaning = square(0.0, 0.0).map(|v| {
        let [x, _, z] = v.position;
        Vertex { position: [x, z, z], normal: [0.0, -half, half], ..v }
    });
    let mesh = bench.mesh(&leaning, false);
    let mut draw = bench.draw(mesh, &Material { two_sided: true, ..Default::default() });
    let lights = [Light {
        kind: LightKind::Directional,
        place: [0.0, -1.0, 0.0],
        color: [std::f32::consts::PI; 3],
        range: 0.0,
        casts_shadow: false,
    }];
    let mut seen = |depth: f32, across: f32| {
        // Around the middle of the quarter that `radiance` looks at.
        draw.transform = Affine([
            [across, 0.0, 0.0, 0.5 - across * 0.5],
            [0.0, depth, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
        ]);
        let draws = [draw];
        let black = Frame { sky: [0.0; 3], ground: [0.0; 3], ..frame(&draws) };
        bench.radiance(&Frame { lights: &lights, ..black })[0]
    };
    // A slope of two in depth for one in height has its normal at 1 / sqrt(5) towards the eye.
    let seen = [seen(1.0, 1.0), seen(2.0, 1.0), seen(2.0, -1.0)];
    let wanted = [half, 0.2f32.sqrt(), 0.2f32.sqrt()];
    assert!(seen.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 0.002), "{seen:?}");
}

/// Squares with red vertices that show nothing but what they reflect of an even light.
fn only_metal_reflects_the_colour_of_its_vertices(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba16Float);
    let mesh =
        bench.mesh(&square(0.0, 0.0).map(|v| Vertex { color: [255, 0, 0, 255], ..v }), false);
    let effects = Effects { specular: true, ..Effects::NONE };
    let mut seen = |metal| {
        let color = [0.0, 0.0, 0.0, 1.0];
        let reflectance = [0.25; 3];
        let material = Material { color, reflectance, metal, roughness: 0.5, ..Default::default() };
        let draws = [bench.draw(mesh, &material)];
        bench.radiance(&Frame { effects, ..frame(&draws) })
    };
    let metal = |share| Some(Metal { color: [1.0; 3], share });
    let [none, half, all] = [seen(None), seen(metal(0.5)), seen(metal(1.0))];
    println!("{none:?} {half:?} {all:?}");
    assert!(none[0] > 0.0 && none == [none[0]; 3], "without metal, the vertices do not matter");
    assert!(all[1] < 0.01 * all[0] && all[2] < 0.01 * all[0], "all of the metal is red");
    let between = [0, 1, 2].map(|n| (none[n] + all[n]) / 2.0);
    assert!((0..3).all(|n| (half[n] - between[n]).abs() < 0.001), "half metal is half of each");
}

fn a_white_sky_lights_a_surface_evenly(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba16Float);
    let texture = quarters(&mut bench, [[255; 4]; 4]);
    let mesh = bench.mesh(&square(0.0, 0.0), false);
    let color = [0.5, 0.25, 1.0, 1.0];
    let draws = [bench.draw(mesh, &Material { color, ..Default::default() })];
    let map =
        SkyMap { texture, strength: [0.0; 3], light: [0.8, 0.8, 0.4], turn: 1.0, visible: false };
    let seen = bench.radiance(&Frame {
        sky: [0.0; 3],
        ground: [0.0; 3],
        sky_map: Some(map),
        ..frame(&draws)
    });
    assert!(close(seen, [0.4, 0.2, 0.4]), "{seen:?}");
}

fn the_sky_map_has_its_middle_ahead_and_its_right_half_to_the_right(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba8);
    let colors = [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255], [255; 4]];
    let texture = quarters(&mut bench, colors);
    let map = SkyMap { texture, strength: [1.0; 3], light: [0.0; 3], turn: 0.0, visible: true };
    let pixels = bench.pixels(&Frame { sky_map: Some(map), ..frame(&[]) });
    let seen = [(0.2, 0.2), (0.8, 0.2), (0.2, 0.8), (0.8, 0.8)].map(|(x, y)| pixels[at(x, y)]);
    assert_eq!(seen, colors);
}

/// A rectangle by its corners, counter-clockwise from the front.
fn rectangle(corners: [[f32; 3]; 4], normal: [f32; 3]) -> [Vertex; 4] {
    let [a, b, c, d] = square(0.0, 0.0);
    let [e, f, g, h] = corners;
    [(a, e), (b, f), (c, g), (d, h)].map(|(vertex, position)| Vertex { position, normal, ..vertex })
}

/// A floor that ends at a wall, seen from above at 45 degrees with their edge in the middle.
fn corners_receive_less_ambient_light(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba8);
    let floor = [[-9.0, -9.0, 0.0], [9.0, -9.0, 0.0], [9.0, 0.0, 0.0], [-9.0, 0.0, 0.0]];
    let wall = [[-9.0, 0.0, 0.0], [9.0, 0.0, 0.0], [9.0, 0.0, 9.0], [-9.0, 0.0, 9.0]];
    let floor = bench.mesh(&rectangle(floor, [0.0, 0.0, 1.0]), false);
    let wall = bench.mesh(&rectangle(wall, [0.0, -1.0, 0.0]), false);
    let material = Material::default();
    let draws = [bench.draw(floor, &material), bench.draw(wall, &material)];
    let camera = Camera::look_at(Vec3::new(0.0, -1.0, 1.0), Vec3::ZERO, 1.0, 1.0, 0.1, 50.0);
    let occlusion = AmbientOcclusion { radius: 0.6, strength: 1.0 };
    let effects = Effects { ambient_occlusion: Some(occlusion), ..Effects::NONE };
    bench.pixels(&Frame { camera, effects, ..frame(&draws) });
    let image = bench.renderer.read_layer(bench.target, Layer::AmbientOcclusion).unwrap();
    let texel = image.len() / (SIZE * SIZE) as usize;
    let share = |row: usize| f32::from(image[(row * SIZE as usize + 32) * texel]) / 255.0;
    // The edge lies between rows 31 and 32, and row 60 is further from the wall than the radius.
    let (wall, floor, open) = (share(31), share(32), share(60));
    println!("wall {wall}, floor {floor}, open floor {open}");
    // In the edge itself, the other surface is in the way of exactly half of the light.
    assert!((0.5..0.75).contains(&floor));
    // Both surfaces face the eye at the same angle.
    assert!((wall - floor).abs() < 0.04);
    assert!(open > 0.98);
}

/// A square turned a little, so that its edges run across the pixels.
fn turned(bench: &mut Bench) -> Draw {
    let mesh = bench.mesh(&square(-0.5, -0.5), false);
    let mut draw = bench.draw(mesh, &Material::default());
    let (sin, cos) = 0.3f32.sin_cos();
    draw.transform = Affine([[cos, 0.0, -sin, 0.0], [0.0, 1.0, 0.0, 0.0], [sin, 0.0, cos, 0.0]]);
    draw
}

/// Draws frames in which nothing moves, and returns the last picture.
fn still(bench: &mut Bench, draw: Draw, frames: std::ops::Range<u32>) -> Vec<[u8; 4]> {
    let (draws, transforms) = ([draw], [draw.transform]);
    let previous = Previous { transforms: &transforms, joints: &[] };
    let effects = Effects { temporal_antialiasing: true, ..Effects::NONE };
    let picture =
        |index| bench.pixels(&Frame { index, effects, previous: Some(previous), ..frame(&draws) });
    frames.map(picture).last().unwrap()
}

fn between_black_and_white(pixels: &[[u8; 4]]) -> usize {
    pixels.iter().filter(|p| (20..235).contains(&p[0])).count()
}

fn temporal_antialiasing_softens_edges_and_comes_to_rest(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba8);
    let draw = turned(&mut bench);
    assert_eq!(between_black_and_white(&bench.pixels(&frame(&[draw]))), 0);
    let early = still(&mut bench, draw, 0..40);
    let late = still(&mut bench, draw, 40..48);
    assert!(between_black_and_white(&late) > 60);
    let largest = early.iter().zip(&late).map(|(a, b)| a[0].abs_diff(b[0])).max().unwrap();
    println!("largest change of a pixel: {largest}");
    assert!(largest < 24);
}

fn a_cut_drops_the_history(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba8);
    let draw = turned(&mut bench);
    let sharp = bench.pixels(&frame(&[draw]));
    assert_ne!(still(&mut bench, draw, 0..8), sharp);
    let effects = Effects { temporal_antialiasing: true, ..Effects::NONE };
    let draws = [draw];
    let cut = Frame { index: 8, effects, previous: None, ..frame(&draws) };
    assert_eq!(bench.pixels(&cut), sharp);
}

fn draws_that_nothing_sees_are_left_out(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba8);
    let mesh = bench.mesh(&square(0.0, 0.0), false);
    let ahead = bench.draw(mesh, &Material::default());
    let (mut beside, mut behind) = (ahead, ahead);
    beside.transform.0[0][3] = 30.0;
    behind.transform.0[1][3] = -30.0;
    let draws = [beside, ahead, behind];
    let report = bench.renderer.render(bench.target, &frame(&draws)).unwrap();
    assert_eq!((report.draws, report.visible), (3, 1));
}

/// A wall slides past in front of a hundred small squares.
fn hidden_draws_are_left_out_of_the_same_picture(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba8);
    let mesh = bench.mesh(&square(0.0, 0.0), false);
    let mut wall = bench.draw(mesh, &Material::default());
    let small = Draw { material: wall.material, ..wall };
    let squares = (0..100u8).map(|i| {
        let [x, z] = [i % 10, i / 10].map(|n| f32::from(n) * 0.2 - 1.0);
        let transform = Affine([[0.15, 0.0, 0.0, x], [0.0, 1.0, 0.0, 1.0], [0.0, 0.0, 0.15, z]]);
        Draw { transform, color: [f32::from(i) / 100.0, 1.0, 0.5, 1.0], ..small }
    });
    let squares: Vec<_> = squares.collect();
    let effects = Effects { temporal_antialiasing: true, ..Effects::NONE };
    let mut pictures = |x: f32| {
        wall.transform = Affine([[1.5, 0.0, 0.0, x], [0.0, 1.0, 0.0, -2.0], [0.0, 0.0, 3.0, -1.5]]);
        let draws: Vec<_> = squares.iter().copied().chain([wall]).collect();
        let all = Frame { effects, ..frame(&draws) };
        let whole = bench.pixels(&all);
        let less = bench.pixels(&Frame { occlusion_culling: true, ..all });
        bench.renderer.wait().unwrap();
        (whole == less, bench.renderer.culled().unwrap())
    };
    let seen = [-3.0, -1.5, -0.7, -0.6, 0.0, -1.5].map(&mut pictures);
    println!("{seen:?}");
    assert_eq!(seen.map(|(same, _)| same), [true; 6]);
    assert_eq!(seen.map(|(_, culled)| culled.tested), [100, 101, 101, 101, 101, 101]);
    // From -0.6 the wall reaches over all but the first three columns or so.
    assert!(seen[0].1.drawn == 100 && seen[3].1.drawn < 60, "{seen:?}");
}

fn shadows_fall_only_on_what_receives_them(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba16Float);
    let dark = in_the_sun(&mut bench, &Material::default(), true);
    let bright = Material { receives_shadow: false, ..Default::default() };
    let bright = in_the_sun(&mut bench, &bright, true);
    assert_eq!([dark[0] < 0.01, close(bright, [1.0; 3])], [true; 2]);
}

/// How bright a square is that faces the sun, with nothing else to light it, or in the shadow of
/// something that is out of the picture.
fn in_the_sun(bench: &mut Bench, material: &Material, shaded: bool) -> [f32; 3] {
    let mesh = bench.mesh(&square(0.0, 0.0), false);
    let mut screen = bench.draw(mesh, &Material { two_sided: true, ..Default::default() });
    // Between the square and the sun, or far to the side.
    let aside = if shaded { -2.0 } else { 50.0 };
    screen.transform =
        Affine([[4.0, 0.0, 0.0, aside], [0.0, 1.0, 0.0, -20.0], [0.0, 0.0, 4.0, -2.0]]);
    let lights = [Light {
        kind: LightKind::Directional,
        place: [0.0, -1.0, 0.0],
        color: [std::f32::consts::PI; 3],
        range: 0.0,
        casts_shadow: true,
    }];
    let effects = Effects { shadows: Some(Shadows::default()), ..Effects::NONE };
    let draws = [bench.draw(mesh, material), screen];
    let black = Frame { sky: [0.0; 3], ground: [0.0; 3], ..frame(&draws) };
    bench.radiance(&Frame { lights: &lights, effects, ..black })
}

fn a_draw_can_have_one_lamp_of_its_own(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba16Float);
    let mesh = bench.mesh(&square(0.0, 0.0), false);
    let draws = [bench.draw(mesh, &Material::default())];
    // A red one and a blue one, as bright and as far away, and the green sun.
    let lamp = |color| Light {
        kind: LightKind::Point,
        place: [0.5, -2.0, 0.5],
        color,
        range: 100.0,
        casts_shadow: false,
    };
    let sun = Light {
        kind: LightKind::Directional,
        place: [0.0, -1.0, 0.0],
        color: [0.0, std::f32::consts::PI, 0.0],
        ..lamp([0.0; 3])
    };
    let lights = [sun, lamp([9.0, 0.0, 0.0]), lamp([0.0, 0.0, 9.0])];
    let mut seen = |only_light: &[u32]| {
        let black = Frame { sky: [0.0; 3], ground: [0.0; 3], ..frame(&draws) };
        bench.radiance(&Frame { lights: &lights, only_light, ..black })
    };
    let [red, green, blue] = seen(&[]);
    assert!(red > 0.5 && red == blue && (green - 1.0).abs() < 0.002, "{red} {green} {blue}");
    assert_eq!(seen(&[EVERY_LIGHT]), [red, green, blue]);
    // The sun is no lamp, and shines on everything.
    let alone = [seen(&[1]), seen(&[2])];
    let wanted = [[red, green, 0.0], [0.0, green, blue]];
    assert!(close(alone[0], wanted[0]) && close(alone[1], wanted[1]), "{alone:?}");
}

/// Shows red for the light of the sun, green for the power of its highlight, and blue from its second texture.
const TOON: &str = "fn technique(v: Varying) -> Lit {
    let lit = select(0.25, 1.0, dot(v.normal, normalize(lights[0].place.xyz)) > 0.5);
    let second = textureSample(cover_base_0, surface_sampler, v.uv).b;
    return Lit(vec3f(lit, material.gloss.a, second), vec3f(0.0), material.color.a);
}";

fn a_technique_takes_the_place_of_physical_light(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba16Float);
    let code = TechniqueCode::new("toon", &[TOON], api, one_by_one).unwrap();
    let id = bench.renderer.create_technique(code);
    assert_eq!(bench.renderer.technique("toon"), Some(id));
    let second = Some(even(&mut bench, [0, 0, 51, 255], TextureUse::Data));
    let by = Technique { id, second, around: None, gloss: [0.0; 3], power: 0.5, after: false };
    let mesh = bench.mesh(&square(0.0, 0.0), false);
    let material = Material { technique: Some(by), ..Default::default() };
    let draws = [bench.draw(mesh, &material)];
    let from = |towards| Light {
        kind: LightKind::Directional,
        place: towards,
        color: [1.0; 3],
        range: 0.0,
        casts_shadow: false,
    };
    let lights = [[from([0.0, -1.0, 0.0])], [from([1.0, 0.0, 0.0])]];
    let seen = lights.map(|lights| bench.radiance(&Frame { lights: &lights, ..frame(&draws) }));
    assert!(close(seen[0], [1.0, 0.5, 0.2]) && close(seen[1], [0.25, 0.5, 0.2]), "{seen:?}");
    // The material keeps it.
    bench.renderer.destroy_technique(id).unwrap();
    assert_eq!(bench.renderer.technique("toon"), None);
    assert!(bench.renderer.create_material(&material).is_err());
    let still = bench.radiance(&Frame { lights: &lights[0], ..frame(&draws) });
    assert!(close(still, seen[0]), "{still:?}");
}

fn a_technique_after_the_rest_sees_what_is_behind_it_and_in_the_mirror(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba16Float);
    let mut after = |text: &str| {
        let text =
            format!("fn technique(v: Varying) -> Lit {{ return Lit(vec3f(0.0), {text}, 1.0); }}");
        let code = TechniqueCode::new("after", &[&text], api, one_by_one).unwrap();
        let id = bench.renderer.create_technique(code);
        let by =
            Technique { id, second: None, around: None, gloss: [0.0; 3], power: 1.0, after: true };
        Material { technique: Some(by), ..Default::default() }
    };
    let [behind, mirrored] = [
        after("vec3f(room_behind(v.clip), seen_behind(v.clip, vec2f(0.0)).gb)"),
        after("seen_in_mirror(v.world, vec2f(0.0))"),
    ];
    let wall = bench.mesh(&square(0.0, 0.0), false);
    let blue = Material { color: [0.0, 0.25, 1.0, 1.0], ..Default::default() };
    let wall_draw = bench.draw(wall, &blue);
    // A pane two metres in front of the wall.
    let near = Affine([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, -2.0], [0.0, 0.0, 1.0, 0.0]]);
    let pane = Draw { transform: near, ..bench.draw(wall, &behind) };
    let seen = bench.radiance(&frame(&[wall_draw, pane]));
    assert!(seen.iter().zip([2.0, 0.25, 1.0]).all(|(a, b)| (a - b).abs() < 0.01), "{seen:?}");

    // Water before a wall that is red above it and green below. The eye is half a metre above the water.
    let paint = |z: f32, color: [f32; 4], bench: &mut Bench| {
        let half = [[-1.0, z], [1.0, z], [1.0, z + 1.0], [-1.0, z + 1.0]];
        let corners = square(0.0, 0.0);
        let half: [Vertex; 4] = std::array::from_fn(|n| Vertex {
            position: [half[n][0], 0.0, half[n][1]],
            ..corners[n]
        });
        let mesh = bench.mesh(&half, false);
        bench.draw(mesh, &Material { color, ..Default::default() })
    };
    let red = paint(-0.5, [1.0, 0.0, 0.0, 1.0], &mut bench);
    let green = paint(-1.5, [0.0, 1.0, 0.0, 1.0], &mut bench);
    let flat = [[-1.0, -8.0], [1.0, -8.0], [1.0, 0.0], [-1.0, 0.0]];
    let water = flat.map(|[x, y]| Vertex {
        position: [x, y, -0.5],
        normal: [0.0, 0.0, 1.0],
        ..square(0.0, 0.0)[0]
    });
    let water = bench.mesh(&water, false);
    let water = bench.draw(water, &mirrored);
    let draws = [red, green, water];
    bench.renderer.render(bench.target, &Frame { mirror: Some(-0.5), ..frame(&draws) }).unwrap();
    let bytes = bench.renderer.read(bench.target).unwrap();
    // Just below the line where the water meets the wall, whose place on the picture is that of the point.
    let clip = Vec3::new(0.0, -1.0, -0.5) - Vec3::from(camera().position);
    let top = clip.z / clip.y * camera().near / camera().top_edge;
    let pixel = &bytes.as_chunks::<8>().0[at(0.5, 0.5 - top * 0.5)];
    let seen = [0, 2, 4].map(|i| half(u16::from_le_bytes([pixel[i], pixel[i + 1]])));
    let messages = bench.renderer.messages();
    assert!(close(seen, [1.0, 0.0, 0.0]), "{seen:?} {messages:?}");
}

fn numbers_mix_as_they_do_on_a_screen(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba16Float);
    let mesh = bench.mesh(&square(0.0, 0.0), false);
    let near = Affine([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, -1.0], [0.0, 0.0, 1.0, 0.0]]);
    let wall = bench.draw(mesh, &Material { color: [1.0; 4], unlit: true, ..Default::default() });
    let glass = Material {
        color: [0.0, 0.0, 0.0, 0.5],
        alpha: Alpha::Blend,
        unlit: true,
        ..Default::default()
    };
    let glass = Draw { transform: near, ..bench.draw(mesh, &glass) };
    let draws = [wall, glass];
    let light = bench.radiance(&frame(&draws));
    let numbers = bench.radiance(&Frame { encoded: true, ..frame(&draws) });
    // Half of the number that stands for white.
    assert!(
        close(light, [0.5; 3]) && close(numbers, [0.5f32.powf(2.2); 3]),
        "{light:?} {numbers:?}"
    );
}

fn a_picture_is_developed_by_the_brightness_that_it_has(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba8);
    let mut seen = |light: f32, develop| {
        let output = Output { develop: Some(develop), ..Output::default() };
        let background = [light, light, light, 1.0];
        let picture = Frame { background, output, encoded: true, ..frame(&[]) };
        f32::from(bench.pixels(&picture)[at(0.5, 0.5)][0]) / 255.0
    };
    let number = |light: f32| light.powf(1.0 / 2.2);
    let plain = Develop::default();
    assert!((seen(0.2, plain) - number(0.2)).abs() < 0.004);
    // An eye that adapts brings the mean number of a dark and of a bright picture to 0.85, as light.
    let adapts = Develop { mean: 1.0, adapts: true, ..plain };
    for light in [0.1, 0.4] {
        let wanted = number(light * (0.85 / number(light)).clamp(0.15, 3.0));
        let seen = seen(light, adapts);
        assert!((seen - wanted).abs() < 0.004, "{light}: {seen} and not {wanted}");
    }
    // What is above the threshold gets twice as bright on each of the four ways of the blur.
    let glows = Develop { threshold: 0.25, amount: 0.01, ..plain };
    let above = (number(0.2) * (0.85 + 0.15 * 0.85 / 0.5) - 0.25).max(0.0);
    let wanted = number(0.2 + 0.01 * above * 16.0);
    let seen = seen(0.2, glows);
    assert!((seen - wanted).abs() < 0.006, "{seen} and not {wanted}");
}

/// Compiles what an author wrote.
fn surface(bench: &mut Bench, api: Api, text: &str) -> SurfaceId {
    let file = SurfaceFile::parse("test", text).unwrap();
    let on_threads = |count, job: Job| {
        std::thread::scope(|scope| (0..count).for_each(|n| _ = scope.spawn(move || job(n))));
    };
    bench.renderer.create_surface(SurfaceCode::new(&file, api, on_threads).unwrap())
}

const PAINT: &str = "//! share = 0.25, 0 .. 1\n//! glow = 0, 0, 0, 0 .. 8\n\
    fn surface(p: Point) -> Surface {\n    var s = p.material;\n    s.color *= share;\n\
    s.emission = glow;\n    return s;\n}";

fn an_author_paints_each_body_with_its_own_values(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba16Float);
    let surface = Some(surface(&mut bench, api, PAINT));
    let mesh = bench.mesh(&square(0.0, 0.0), false);
    let material = Material { color: [1.0, 0.5, 0.25, 1.0], surface, ..Default::default() };
    let mut left = bench.draw(mesh, &material);
    left.transform = Affine([[1.0, 0.0, 0.0, -1.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]]);
    let draws = [left, Draw { transform: Affine::IDENTITY, ..left }];
    // The file has the values of the left one. `share`, and `glow` behind it.
    let own = [[0.5, 0.0, 3.0, 0.0]];
    let values = [BodyValues { draw: 1, seed: 0.0, time: [0.0; 2], now: &own, before: &own }];
    bench.renderer.render(bench.target, &Frame { values: &values, ..frame(&draws) }).unwrap();
    let bytes = bench.renderer.read(bench.target).unwrap();
    let seen = [0.25, 0.75].map(|x| {
        let pixel = &bytes.as_chunks::<8>().0[at(x, 0.25)];
        [0, 2, 4].map(|i| half(u16::from_le_bytes([pixel[i], pixel[i + 1]])))
    });
    assert!(close(seen[0], [0.25, 0.125, 0.0625]), "{seen:?}");
    assert!(close(seen[1], [0.5, 3.25, 0.125]), "{seen:?}");
    // Too few numbers would be somebody else's.
    let short = [BodyValues { now: &[], before: &[], ..values[0] }];
    let short = Frame { values: &short, ..frame(&draws) };
    assert!(bench.renderer.render(bench.target, &short).is_err());
}

const MOVE: &str = "//! aside = 0, 0 .. 1\n//! reach = 1\n\
    fn displace(v: Vertex) -> vec3f { return vec3f(aside, 0.0, 0.0); }";

fn an_author_moves_a_surface_with_its_shadow_and_its_motion(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba8);
    let surface = Some(surface(&mut bench, api, MOVE));
    // It lies left of the picture, and is moved into its left half.
    let mesh = bench.mesh(&square(-2.0, 0.0), false);
    let draws = [bench.draw(mesh, &Material { surface, ..Default::default() })];
    let (all, half) = ([[1.0, 0.0, 0.0, 0.0]], [[0.75, 0.0, 0.0, 0.0]]);
    let values = [BodyValues { draw: 0, seed: 0.0, time: [0.0; 2], now: &all, before: &half }];
    let transforms = [Affine::IDENTITY];
    let previous = Some(Previous { transforms: &transforms, joints: &[] });
    let effects = Effects { temporal_antialiasing: true, ..Effects::NONE };
    let moved = Frame { values: &values, previous, effects, ..frame(&draws) };
    let pixels = bench.pixels(&moved);
    assert_eq!([0.25, 0.75].map(|x| pixels[at(x, 0.25)][0] > 200), [true, false]);
    let motion = bench.renderer.read_layer(bench.target, Layer::Motion).unwrap();
    let motion = &motion.as_chunks::<4>().0[at(0.25, 0.25)];
    let motion = half_signed(u16::from_le_bytes([motion[0], motion[1]]));
    // An eighth of the picture to the right.
    assert!((motion - 0.125).abs() < 0.001, "{motion}");

    // Between a wall and the sun, from -3.5 to 0.5 and moved by one, it takes the light away from the
    // edge of the picture at 0.96.
    let wall = bench.mesh(&square(0.0, 0.0), false);
    let mut screen = draws[0];
    screen.transform =
        Affine([[4.0, 0.0, 0.0, 4.5], [0.0, 1.0, 0.0, -20.0], [0.0, 0.0, 4.0, -2.0]]);
    let draws = [bench.draw(wall, &Material::default()), screen];
    let lights = [Light {
        kind: LightKind::Directional,
        place: [0.0, -1.0, 0.0],
        color: [std::f32::consts::PI; 3],
        range: 0.0,
        casts_shadow: true,
    }];
    let effects = Effects { shadows: Some(Shadows::default()), ..Effects::NONE };
    let mut lit = |aside: f32| {
        let now = [[aside, 0.0, 0.0, 0.0]];
        let values = [BodyValues { draw: 1, seed: 0.0, time: [0.0; 2], now: &now, before: &now }];
        let black = Frame { sky: [0.0; 3], ground: [0.0; 3], ..frame(&draws) };
        bench.pixels(&Frame { values: &values, lights: &lights, effects, ..black })[at(0.98, 0.25)]
            [0]
    };
    assert_eq!([lit(0.0), lit(1.0)], [255, 0]);
}

/// A half float with its sign.
fn half_signed(bits: u16) -> f32 {
    if bits & 0x7fff == 0 { 0.0 } else { half(bits) * if bits >> 15 == 1 { -1.0 } else { 1.0 } }
}

fn a_loop_without_end_does_not_stop_the_graphics_card(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba16Float);
    let endless = "fn surface(p: Point) -> Surface { var s = p.material; var x = p.uv.x;\n\
        loop { x = fract(x * 1.7 + 0.1); if x > 2.0 { break; } } s.color.r = x * 0.0; return s; }";
    let surface = Some(surface(&mut bench, api, endless));
    let mesh = bench.mesh(&square(0.0, 0.0), false);
    let draws = [bench.draw(mesh, &Material { surface, ..Default::default() })];
    let seen = bench.radiance(&frame(&draws));
    assert!(close(seen, [0.0, 1.0, 1.0]), "{seen:?}");
}

fn a_surface_that_was_changed_is_drawn_anew(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba16Float);
    let mesh = bench.mesh(&square(0.0, 0.0), false);
    let mut seen = |color: &str| {
        let text = format!(
            "fn surface(p: Point) -> Surface {{ var s = p.material; s.color = vec3f({color}); return s; }}"
        );
        let id = surface(&mut bench, api, &text);
        let draws = [bench.draw(mesh, &Material { surface: Some(id), ..Default::default() })];
        // Whoever still has it keeps it.
        bench.renderer.destroy_surface(id).unwrap();
        let seen = bench.radiance(&frame(&draws));
        assert!(bench.renderer.destroy_surface(id).is_err());
        let gone = Material { surface: Some(id), ..Default::default() };
        assert!(bench.renderer.create_material(&gone).is_err());
        bench.renderer.destroy_material(draws[0].material).unwrap();
        seen
    };
    assert!(close(seen("0.5, 0.0, 0.0"), [0.5, 0.0, 0.0]));
    assert!(close(seen("0.0, 0.25, 0.0"), [0.0, 0.25, 0.0]));
}

/// A finished picture with sheets over it, on black.
fn over(bench: &mut Bench, sheets: &[SheetId]) -> Vec<[u8; 4]> {
    let over = Over { sheets, ..Over::default() };
    bench.renderer.render_over(bench.target, &frame(&[]), over).unwrap();
    bench.renderer.read(bench.target).unwrap().as_chunks().0.to_vec()
}

fn pieces_of_a_sheet_lie_where_they_were_put_and_mix_as_numbers(api: Api) {
    for (format, red) in [(TargetFormat::Rgba8, 0), (TargetFormat::Bgra8, 2)] {
        let mut bench = Bench::new(api, format);
        let sheet = bench.renderer.create_sheet();
        let whole = [0.0, 0.0, 1.0, 1.0];
        let pieces = [
            Piece::upright([8.0, 16.0, 24.0, 40.0], whole, [200, 0, 0, 255]),
            // Over the lower half of the first, and beyond it.
            Piece::upright([8.0, 28.0, 32.0, 40.0], whole, [0, 100, 0, 128]),
        ];
        let run = Run { kind: SheetKind::Picture, picture: None, count: 2 };
        bench.renderer.update_sheet(sheet, &pieces, &[run]).unwrap();
        let pixels = over(&mut bench, &[sheet]);
        let seen = |x: usize, y: usize| pixels[y * SIZE as usize + x];
        assert_eq!([seen(7, 20), seen(8, 15), seen(24, 20)].map(|p| p[red]), [0; 3]);
        assert_eq!([seen(8, 16), seen(23, 27)].map(|p| [p[red], p[1]]), [[200, 0]; 2]);
        // Half of 200 and half of 100, as numbers and not as light.
        assert_eq!([seen(8, 28), seen(23, 39)].map(|p| [p[red], p[1]]), [[100, 50]; 2]);
        assert_eq!([seen(31, 39), seen(32, 39)].map(|p| [p[red], p[1]]), [[0, 50], [0, 0]]);
    }
}

fn a_picture_covers_by_its_alpha_or_as_a_whole_or_shades(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba8);
    let texel = TextureSource::Pixels {
        size: [1, 1],
        format: PixelFormat::Rgba8,
        levels: &[&[128, 255, 0, 128]],
    };
    let picture = bench.renderer.create_texture(texel, TextureUse::Data).unwrap();
    let sheet = bench.renderer.create_sheet();
    let fill = |color| Piece::upright([0.0, 0.0, 64.0, 64.0], [0.0, 0.0, 1.0, 1.0], color);
    let grey = Run { kind: SheetKind::Picture, picture: None, count: 1 };
    let mut seen = |kind| {
        let run = Run { kind, picture: Some(picture), count: 1 };
        let pieces = [fill([100, 100, 100, 255]), fill([255; 4])];
        bench.renderer.update_sheet(sheet, &pieces, &[grey, run]).unwrap();
        let pixels = over(&mut bench, &[sheet]);
        pixels[at(0.25, 0.25)].map(i32::from)
    };
    let mut near = |kind, wanted: [i32; 3]| {
        let seen = seen(kind);
        assert!(seen.iter().zip(wanted).all(|(a, b)| (a - b).abs() <= 1), "{kind:?}: {seen:?}");
    };
    near(SheetKind::Picture, [114, 178, 50]);
    near(SheetKind::Solid, [128, 255, 0]);
    // By half, since its alpha is a half.
    near(SheetKind::Shade, [75, 100, 50]);
}

fn a_sheet_stays_until_it_is_replaced(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba8);
    let texture = quarters(&mut bench, [[255; 4], [0, 0, 0, 255], [0, 0, 0, 255], [255; 4]]);
    let [below, above] = [bench.renderer.create_sheet(), bench.renderer.create_sheet()];
    let fill = |color| Piece::upright([0.0, 0.0, 64.0, 64.0], [0.0, 0.0, 1.0, 1.0], color);
    let run = |picture| [Run { kind: SheetKind::Picture, picture, count: 1 }];
    bench.renderer.update_sheet(below, &[fill([0, 0, 90, 255])], &run(None)).unwrap();
    bench.renderer.update_sheet(above, &[fill([70, 0, 0, 255])], &run(Some(texture))).unwrap();
    // The upper left quarter of the picture is white, and the upper right one black.
    let quarters = |pixels: Vec<[u8; 4]>| [pixels[at(0.25, 0.25)], pixels[at(0.75, 0.25)]];
    for _ in 0..4 {
        let seen = quarters(over(&mut bench, &[below, above]));
        assert_eq!(seen, [[70, 0, 0, 255], [0, 0, 0, 255]]);
    }
    assert_eq!(quarters(over(&mut bench, &[above, below])), [[0, 0, 90, 255]; 2]);
    bench.renderer.update_sheet(above, &[], &[]).unwrap();
    assert_eq!(quarters(over(&mut bench, &[below, above])), [[0, 0, 90, 255]; 2]);
    // A picture that is gone is an error and not a crash, and so are runs that do not fit.
    bench.renderer.update_sheet(above, &[fill([255; 4])], &run(Some(texture))).unwrap();
    bench.renderer.destroy_texture(texture).unwrap();
    let sheets = Over { sheets: &[above], ..Over::default() };
    assert!(bench.renderer.render_over(bench.target, &frame(&[]), sheets).is_err());
    assert!(bench.renderer.update_sheet(above, &[fill([255; 4])], &[]).is_err());
}

fn letters_of_the_game_have_a_rim(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba8);
    // The letter, the band around it, and nothing, as in the font of the game.
    let texels = [[255, 255, 255, 255], [49, 49, 49, 0], [255, 255, 255, 0], [255, 255, 255, 0]];
    let pixels: Vec<u8> = (0..16 * 16).flat_map(|n| texels[n % 16 / 4]).collect();
    let source =
        TextureSource::Pixels { size: [16, 16], format: PixelFormat::Rgba8, levels: &[&pixels] };
    let font = bench.renderer.create_texture(source, TextureUse::Data).unwrap();
    let sheet = bench.renderer.create_sheet();
    let mut seen = |rim| {
        let letter =
            Piece::upright([0.0, 0.0, 64.0, 64.0], [0.0, 0.0, 1.0, 1.0], [250, 240, 0, 255]);
        let run = Run { kind: SheetKind::Letters, picture: Some(font), count: 1 };
        bench.renderer.update_sheet(sheet, &[Piece { rim, ..letter }], &[run]).unwrap();
        let pixels = over(&mut bench, &[sheet]);
        [0.125, 0.375, 0.625].map(|x| pixels[at(x, 0.5)][..3].to_vec())
    };
    assert_eq!(seen([0; 4]), [vec![250, 240, 0], vec![0, 0, 0], vec![0, 0, 0]]);
    assert_eq!(seen([0, 0, 200, 255]), [vec![250, 240, 0], vec![0, 0, 200], vec![0, 0, 0]]);
}

fn the_graphics_card_reports_its_time(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba8);
    let draw = turned(&mut bench);
    bench.renderer.render(bench.target, &frame(&[draw])).unwrap();
    bench.renderer.render(bench.target, &frame(&[draw])).unwrap();
    bench.renderer.wait().unwrap();
    let times = bench.renderer.gpu_times();
    println!("{times:?}");
    assert_eq!(times.iter().map(|t| t.0).collect::<Vec<_>>(), ["scene", "output"]);
    assert!(times.iter().all(|t| (0.0..100.0).contains(&t.1)));
    assert!(times.iter().map(|t| t.1).sum::<f32>() > 0.0);
}

fn settings_that_cannot_work_are_errors(api: Api) {
    let mut bench = Bench::new(api, TargetFormat::Rgba8);
    let draw = turned(&mut bench);
    let mut fails = |frame: Frame| {
        matches!(bench.renderer.render(bench.target, &frame), Err(Error::Invalid(_)))
    };
    let shadows = |shadows| Effects { shadows: Some(shadows), ..Effects::NONE };
    let five = shadows(Shadows { cascades: 5, ..Default::default() });
    let nowhere = shadows(Shadows { distance: f32::NAN, ..Default::default() });
    let occlusion = AmbientOcclusion { radius: 0.0, strength: 1.0 };
    let flat = Effects { ambient_occlusion: Some(occlusion), ..Effects::NONE };
    let long = Previous { transforms: &[Affine::IDENTITY], joints: &[] };
    assert!(fails(Frame { effects: five, ..frame(&[]) }));
    assert!(fails(Frame { effects: nowhere, ..frame(&[]) }));
    assert!(fails(Frame { effects: flat, ..frame(&[]) }));
    assert!(fails(Frame { previous: Some(long), ..frame(&[]) }));
    assert!(!fails(frame(&[])));
    // Where things were may be left out as long as nothing asks for it.
    let unknown = Some(Previous { transforms: &[], joints: &[] });
    let smooth = Effects { temporal_antialiasing: true, ..Effects::NONE };
    assert!(!fails(Frame { previous: unknown, ..frame(&[draw]) }));
    assert!(fails(Frame { previous: unknown, effects: smooth, ..frame(&[draw]) }));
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
