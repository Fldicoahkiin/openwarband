//! Strokes over scenes that are simple enough to follow each ray by hand.

use glam::Vec3;
use openwarband_render::{
    Affine, Alpha, Api, Camera, DeviceOptions, Draw, Effects, Error, Fog, Frame, Indices,
    JointRange, Material, MeshData, Output, Over, PixelFormat, Previous, Renderer, Stroke,
    StrokeCorner, StrokeKind, TargetDesc, TargetFormat, TargetId, TextureId, TextureSource,
    TextureUse, ToneCurve, TransparentOrder, Vertex,
};

const SIZE: u32 = 128;
const FOV: f32 = 0.9;

fn over<'a>(strokes: &'a [Stroke<'a>]) -> Over<'a> {
    Over { strokes, ..Over::default() }
}

struct Bench {
    renderer: Renderer,
    target: TargetId,
}

/// A parallelogram: a corner and the two edges from it. It faces where their cross product points.
#[derive(Clone, Copy)]
struct Face(Vec3, Vec3, Vec3);

impl Face {
    fn corners(&self) -> [Vec3; 4] {
        let Self(at, u, v) = *self;
        [at, at + u, at + u + v, at + v]
    }

    /// How far along a ray it is met.
    fn meet(&self, eye: Vec3, way: Vec3) -> Option<f32> {
        let Self(at, u, v) = *self;
        let normal = u.cross(v);
        let distance = (at - eye).dot(normal) / way.dot(normal);
        let offset = eye + way * distance - at;
        let shares = [offset.dot(u) / u.length_squared(), offset.dot(v) / v.length_squared()];
        let hit = distance > 0.0 && shares.iter().all(|share| (0.0..=1.0).contains(share));
        hit.then_some(distance)
    }
}

impl Bench {
    fn new(api: Api) -> Self {
        let options = DeviceOptions { api, validation: true, ..Default::default() };
        let mut renderer = Renderer::new(&options).unwrap();
        assert!(renderer.adapter().validation, "{api:?} validation is not on, see README.md");
        let desc = TargetDesc { size: [SIZE; 2], format: TargetFormat::Rgba8, shared: false };
        let target = renderer.create_target(&desc).unwrap();
        Self { renderer, target }
    }

    fn face(&mut self, face: Face, color: [u8; 4], alpha: Alpha) -> Draw {
        let vertices = face.corners().map(|position| Vertex {
            position: position.into(),
            normal: face.1.cross(face.2).normalize().into(),
            tangent: [0.0; 4],
            uv: [0.0; 2],
            color,
            joints: [0; 4],
            weights: [1.0, 0.0, 0.0, 0.0],
        });
        let indices = Indices::U16(&[0, 1, 2, 0, 2, 3]);
        let data = MeshData { vertices: &vertices, indices, dynamic: false };
        let (unlit, two_sided, writes_depth) = (true, true, true);
        let material = Material { unlit, two_sided, writes_depth, alpha, ..Material::default() };
        Draw {
            mesh: self.renderer.create_mesh(&data).unwrap(),
            material: self.renderer.create_material(&material).unwrap(),
            transform: Affine::IDENTITY,
            color: [1.0; 4],
            joints: JointRange::default(),
            uv_offset: [0.0; 2],
        }
    }

    fn picture(&mut self, frame: &Frame, strokes: &[Stroke]) -> Vec<[u8; 4]> {
        self.renderer.render_over(self.target, frame, over(strokes)).unwrap();
        self.renderer.read(self.target).unwrap().as_chunks().0.to_vec()
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            assert_eq!(self.renderer.messages(), [""; 0]);
        }
    }
}

fn look(eye: Vec3, at: Vec3) -> Camera {
    Camera::look_at(eye, at, FOV, 1.0, 0.08, 900.0)
}

fn frame<'a>(camera: Camera, draws: &'a [Draw]) -> Frame<'a> {
    Frame {
        effects: Effects::NONE,
        output: Output { tone_curve: ToneCurve::None, ..Output::default() },
        draws,
        order: TransparentOrder::AsGiven,
        ..Frame::new(camera)
    }
}

fn corners(face: Face, color: [f32; 4]) -> Vec<StrokeCorner> {
    let [a, b, c, d] = face.corners();
    [a, b, c, a, c, d].map(|p| StrokeCorner { position: p.into(), color, uv: [0.0; 2] }).to_vec()
}

/// Where the ray through the middle of a pixel goes, with a length of 1 along the camera's axis.
fn ray(camera: &Camera, pixel: usize) -> Vec3 {
    let (x, y) = (pixel % SIZE as usize, pixel / SIZE as usize);
    let edge = (FOV / 2.0).tan();
    let share = |i: usize| ((i as f32 + 0.5) / SIZE as f32 * 2.0 - 1.0) * edge;
    let [right, up, forward] = [camera.right, camera.up, camera.forward].map(Vec3::from);
    forward + right * share(x) - up * share(y)
}

/// What a ray meets first: the place and the number of the face.
fn first(faces: &[Face], camera: &Camera, pixel: usize) -> Option<(Vec3, usize)> {
    let (eye, way) = (Vec3::from(camera.position), ray(camera, pixel));
    let hits = faces.iter().enumerate().filter_map(|(i, face)| Some((face.meet(eye, way)?, i)));
    let (distance, i) = hits.min_by(|a, b| a.0.total_cmp(&b.0))?;
    Some((eye + way * distance, i))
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
    far_from_any_surface_strokes_look_like_transparent_meshes
    strokes_hide_behind_surfaces_and_fade_in_front_of_them
    marks_follow_a_step_and_end_where_the_ground_does
    marks_are_seen_from_within_and_not_from_below
    what_is_less_than_half_there_hides_no_strokes
    marks_look_the_same_far_from_the_origin
    meshes_with_joints_are_no_surfaces
    thin_marks_do_not_flicker
    pictures_lie_on_strokes_as_on_meshes
    letters_have_a_black_rim
    strokes_can_be_brighter_than_white
    bad_strokes_are_errors
    sixty_thousand_corners_take_their_time
}

const DOWN: Vec3 = Vec3::new(0.0, 0.0, -1.0);

fn far_from_any_surface_strokes_look_like_transparent_meshes(api: Api) {
    let mut bench = Bench::new(api);
    let camera = look(Vec3::new(1.0, -4.0, 2.0), Vec3::ZERO);
    let wall = Face(Vec3::new(-9.0, 9.0, -9.0), Vec3::X * 18.0, Vec3::Z * 18.0);
    let wall = bench.face(wall, [90, 140, 200, 255], Alpha::Opaque);
    let first = Face(Vec3::new(-1.0, 0.0, -1.0), Vec3::X * 1.5, Vec3::Z * 1.5);
    let second = Face(Vec3::new(-0.4, -0.5, -0.3), Vec3::X * 1.5, Vec3::Z * 1.2);
    let one = bench.face(first, [204, 51, 26, 153], Alpha::Blend);
    let other = bench.face(second, [102, 153, 51, 204], Alpha::Add);
    let one_drawn = corners(first, [204, 51, 26, 153].map(|v| v as f32 / 255.0));
    let other_drawn = corners(second, [102, 153, 51, 204].map(|v| v as f32 / 255.0));
    let strokes = [
        Stroke::new(StrokeKind::Mix { soft: 0.3 }, &one_drawn),
        Stroke::new(StrokeKind::Add { soft: 0.3 }, &other_drawn),
    ];
    for effects in
        [Effects::NONE, Effects { ambient_occlusion: Some(Default::default()), ..Effects::NONE }]
    {
        let fog = Fog { color: [0.4, 0.5, 0.6], density: 0.08, ..Fog::default() };
        let (all, only) = ([wall, one, other], [wall]);
        let meshes = bench.picture(&Frame { effects, fog, ..frame(camera, &all) }, &[]);
        let bare = bench.picture(&Frame { effects, fog, ..frame(camera, &only) }, &[]);
        let drawn = bench.picture(&Frame { effects, fog, ..frame(camera, &only) }, &strokes);
        let covered = meshes.iter().zip(&bare).filter(|(a, b)| a != b).count();
        let apart = |a: &[u8; 4], b: &[u8; 4]| a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max();
        let most = meshes.iter().zip(&drawn).filter_map(|(a, b)| apart(a, b)).max().unwrap();
        println!("{covered} pixels, {most} of 255 apart at most");
        assert!(covered > 2000 && most <= 1);
    }
}

fn strokes_hide_behind_surfaces_and_fade_in_front_of_them(api: Api) {
    let mut bench = Bench::new(api);
    let camera = look(Vec3::new(0.0, -5.0, 0.0), Vec3::ZERO);
    let wall = Face(Vec3::new(-9.0, 0.0, -9.0), Vec3::X * 18.0, Vec3::Z * 18.0);
    let draws = [bench.face(wall, [0, 0, 0, 255], Alpha::Opaque)];
    // Two metres before the wall on the left, two behind it on the right.
    let slanted = Face(Vec3::new(-2.0, -2.0, -2.0), Vec3::new(4.0, 4.0, 0.0), Vec3::Z * 4.0);
    let white = corners(slanted, [1.0; 4]);
    let linear = |v: u8| (f32::from(v) / 255.0).powf(2.2);
    for soft in [0.0, 1.0] {
        let strokes = [Stroke::new(StrokeKind::Mix { soft }, &white)];
        let picture = bench.picture(&frame(camera, &draws), &strokes);
        let row = (SIZE * SIZE / 2) as usize;
        for (pixel, got) in picture.iter().enumerate().skip(row).take(SIZE as usize) {
            let way = ray(&camera, pixel);
            let Some(distance) = slanted.meet(camera.position.into(), way) else { continue };
            // Along the camera's axis the wall is 5 metres away.
            let gap = 5.0 - distance;
            let wanted = match soft {
                0.0 => f32::from(gap > 0.0),
                soft => (gap / soft).clamp(0.0, 1.0),
            };
            let got = linear(got[0]);
            assert!((got - wanted).abs() < 0.02, "soft {soft}, gap {gap}: {got}, not {wanted}");
        }
    }
}

/// A floor, a step of 30 cm, a ledge two metres deep behind it, and a wall.
fn steps(at: Vec3) -> [Face; 6] {
    let across = Vec3::X * 8.0;
    [
        Face(at + Vec3::new(-4.0, -3.0, 0.0), across, Vec3::Y * 3.0),
        Face(at + Vec3::new(-4.0, 0.0, 0.0), across, Vec3::Z * 0.3),
        Face(at + Vec3::new(-4.0, 0.0, 0.3), across, Vec3::Y),
        Face(at + Vec3::new(-4.0, 1.0, -2.0), across, Vec3::Y * 9.0),
        // A slope on the left, over the floor.
        Face(at + Vec3::new(-4.0, -3.0, 0.7), Vec3::new(2.0, 0.0, -0.7), Vec3::Y * 2.0),
        Face(at + Vec3::new(1.0, -3.0, 0.0), Vec3::Y * 3.0, Vec3::Z * 1.5),
    ]
}

fn marks_follow_a_step_and_end_where_the_ground_does(api: Api) {
    let mut bench = Bench::new(api);
    let faces = steps(Vec3::ZERO);
    let camera = look(Vec3::new(-0.8, -3.2, 2.6), Vec3::new(-0.6, 0.0, 0.1));
    let draws = faces.map(|face| bench.face(face, [255; 4], Alpha::Opaque));
    let reach = 0.9;
    let mark = Face(Vec3::new(-2.5, -1.6, 0.05), Vec3::X * 4.0, Vec3::Y * 3.0);
    let black = corners(mark, [0.0, 0.0, 0.0, 1.0]);
    // Which way a script winds its triangles makes no difference.
    let turned: Vec<_> =
        black.as_chunks::<3>().0.iter().flat_map(|[a, b, c]| [*a, *c, *b]).collect();
    for black in [black, turned] {
        let strokes = [Stroke::new(StrokeKind::Mark { reach }, &black)];
        let picture = bench.picture(&frame(camera, &draws), &strokes);
        let mut seen = [[0; 2]; 6];
        for (pixel, got) in picture.iter().enumerate() {
            let Some((place, i)) = first(&faces, &camera, pixel) else { continue };
            let height = (place.z - 0.05).abs();
            // Nobody can tell on which side a ray along an edge goes by.
            let inside = |grow: f32| {
                place.x > -2.5 - grow
                    && place.x < 1.5 + grow
                    && place.y > -1.6 - grow
                    && place.y < 1.4 + grow
            };
            let near = [1usize, SIZE as usize].iter().any(|step| {
                let other = |p: usize| first(&faces, &camera, p).map(|(_, i)| i);
                pixel >= *step && other(pixel - step) != Some(i)
                    || pixel + step < picture.len() && other(pixel + step) != Some(i)
            });
            if inside(0.04) != inside(-0.04) || near {
                continue;
            }
            // On the wall at the side it ends 18 to 28 centimetres above the triangle.
            let steep = matches!(i, 1 | 5);
            let whole = height < if steep { 0.17 } else { 0.62 };
            let none = height > if steep { 0.29 } else { reach };
            let wanted = match (inside(0.0), whole, none) {
                (true, true, _) => 0..=0,
                (false, ..) | (_, _, true) => 255..=255,
                _ => 0..=255,
            };
            assert!(wanted.contains(&got[0]), "face {i} at {place}: {}", got[0]);
            seen[i][usize::from(got[0] == 0)] += 1;
        }
        println!("bare and painted pixels of each face: {seen:?}");
        // Floor, front of the step, top of the step, slope and wall are painted; the depth is not.
        assert!([0, 1, 2, 4, 5].iter().all(|&i: &usize| seen[i][1] > 20));
        assert!(seen[3][1] == 0 && seen[3][0] > 100);
    }
}

fn marks_are_seen_from_within_and_not_from_below(api: Api) {
    let mut bench = Bench::new(api);
    let floor = Face(Vec3::new(-9.0, -9.0, 0.0), Vec3::X * 18.0, Vec3::Y * 18.0);
    let table = Face(Vec3::new(-2.0, 0.5, 0.6), Vec3::X * 4.0, Vec3::Y * 4.0);
    let draws = [floor, table].map(|face| bench.face(face, [255; 4], Alpha::Opaque));
    let mark = corners(
        Face(Vec3::new(-5.0, -5.0, 0.0), Vec3::X * 10.0, Vec3::Y * 10.0),
        [0.0, 0.0, 0.0, 1.0],
    );
    let strokes = [Stroke::new(StrokeKind::Mark { reach: 1.0 }, &mark)];
    // Half a metre above the floor, in the middle of what the mark can reach.
    let camera = look(Vec3::new(0.0, -0.5, 0.45), Vec3::new(0.0, 1.5, 0.45));
    let picture = bench.picture(&frame(camera, &draws), &strokes);
    let mut seen = [0; 2];
    for (pixel, got) in picture.iter().enumerate() {
        let Some((place, i)) = first(&[floor, table], &camera, pixel) else { continue };
        if place.y > 4.3 || place.x.abs() > 1.9 {
            continue;
        }
        assert_eq!(got[0], if i == 0 { 0 } else { 255 }, "face {i} at {place}");
        seen[i] += 1;
    }
    println!("floor and lower side of the table: {seen:?} pixels");
    assert!(seen.iter().all(|&count| count > 1000));
}

/// Dust and a mark on the ground behind a pane, such as a card with blades of grass on it.
fn what_is_less_than_half_there_hides_no_strokes(api: Api) {
    let mut bench = Bench::new(api);
    let camera = look(Vec3::new(0.0, -4.0, 1.5), Vec3::ZERO);
    let ground = Face(Vec3::new(-9.0, -9.0, 0.0), Vec3::X * 18.0, Vec3::Y * 18.0);
    let ground = bench.face(ground, [90, 120, 60, 255], Alpha::Opaque);
    let pane = Face(Vec3::new(-0.7, -1.0, 0.0), Vec3::X * 1.4, Vec3::Z * 1.2);
    let dust = corners(
        Face(Vec3::new(-2.0, 1.0, 0.0), Vec3::X * 4.0, Vec3::Z * 2.0),
        [0.8, 0.7, 0.6, 0.5],
    );
    let mark = corners(
        Face(Vec3::new(-2.0, -0.8, 0.1), Vec3::X * 4.0, Vec3::Y * 1.2),
        [0.1, 0.1, 0.1, 0.9],
    );
    let strokes = [
        Stroke::new(StrokeKind::Mark { reach: 0.5 }, &mark),
        Stroke::new(StrokeKind::Mix { soft: 0.1 }, &dust),
    ];
    let bare = bench.picture(&frame(camera, &[ground]), &strokes);
    let empty = bench.picture(&frame(camera, &[ground]), &[]);
    // With nothing on it, it is as if there were no pane.
    let clear = bench.face(pane, [40, 200, 40, 0], Alpha::Blend);
    let seen = bench.picture(&frame(camera, &[ground, clear]), &strokes);
    assert!(seen == bare, "a pane that is clear leaves a gap");
    // Where it covers less than half, the strokes go over it, and where it covers more it hides them.
    for (alpha, hides) in [(100, false), (160, true)] {
        let pane = bench.face(pane, [40, 200, 40, alpha], Alpha::Blend);
        let draws = [ground, pane];
        let [with, without] =
            [&strokes[..], &[]].map(|strokes| bench.picture(&frame(camera, &draws), strokes));
        let changed = |a: &[[u8; 4]], b: &[[u8; 4]], n: usize| a[n] != b[n];
        let pixels = 0..(SIZE * SIZE) as usize;
        // Pixels with strokes that the pane covers.
        let behind: Vec<_> =
            pixels.filter(|&n| changed(&bare, &empty, n) && changed(&without, &empty, n)).collect();
        let through = behind.iter().filter(|&&n| changed(&with, &without, n)).count();
        println!("alpha {alpha}: {through} of {} pixels", behind.len());
        assert!(behind.len() > 500);
        assert_eq!(through, if hides { 0 } else { behind.len() });
    }
}

fn meshes_with_joints_are_no_surfaces(api: Api) {
    let mut bench = Bench::new(api);
    let camera = look(Vec3::new(0.0, -3.0, 1.5), Vec3::ZERO);
    let floor = Face(Vec3::new(-9.0, -9.0, 0.0), Vec3::X * 18.0, Vec3::Y * 18.0);
    let board = Face(Vec3::new(-0.5, -0.5, 0.1), Vec3::X, Vec3::Y);
    let mut draws = [floor, board].map(|face| bench.face(face, [255; 4], Alpha::Opaque));
    let everywhere = Face(Vec3::new(-9.0, -9.0, 0.12), Vec3::X * 18.0, Vec3::Y * 18.0);
    let black = corners(everywhere, [0.0, 0.0, 0.0, 1.0]);
    let joints = [Affine::IDENTITY];
    let middle = (SIZE * SIZE / 2 + SIZE / 2) as usize;
    let mut seen = |kind, count, effects| {
        draws[1].joints = JointRange { first: 0, count };
        let strokes = [Stroke::new(kind, &black)];
        let frame = Frame { effects, joints: &joints, ..frame(camera, &draws) };
        bench.picture(&frame, &strokes)[middle][0]
    };
    let effects = Effects { ambient_occlusion: Some(Default::default()), ..Effects::NONE };
    let (mark, soft) = (StrokeKind::Mark { reach: 0.5 }, StrokeKind::Mix { soft: 100.0 });
    assert_eq!([seen(mark, 0, effects), seen(mark, 1, effects)], [0, 255]);
    // Two centimetres in front of the board there is next to nothing left of it.
    assert_eq!([seen(soft, 0, effects) > 250, seen(soft, 1, effects) == 0], [true, true]);
    // Without the image of normals everything is a surface.
    assert_eq!(seen(mark, 1, Effects::NONE), 0);
}

fn marks_look_the_same_far_from_the_origin(api: Api) {
    let mut bench = Bench::new(api);
    let mut picture = |at: Vec3| {
        let draws = steps(at).map(|face| bench.face(face, [255; 4], Alpha::Opaque));
        let camera = look(at + Vec3::new(-1.0, -3.0, 2.5), at + Vec3::new(-0.5, 0.0, 0.0));
        let line =
            Face(at + Vec3::new(-2.0, -1.0, 0.0625), Vec3::new(3.0, 1.5, 0.0), Vec3::Y * 0.125);
        let line = corners(line, [0.0, 0.0, 0.0, 1.0]);
        let strokes = [Stroke::new(StrokeKind::Mark { reach: 0.6 }, &line)];
        bench.picture(&frame(camera, &draws), &strokes)
    };
    let (here, there) = (picture(Vec3::ZERO), picture(Vec3::new(1024.0, 512.0, 32.0)));
    let painted = here.iter().filter(|p| p[0] < 128).count();
    let apart = here.iter().zip(&there).filter(|(a, b)| a[0].abs_diff(b[0]) > 8).count();
    println!("{painted} pixels painted, {apart} differ a kilometre away");
    assert!(painted > 400 && apart * 50 < painted);
}

fn thin_marks_do_not_flicker(api: Api) {
    let mut bench = Bench::new(api);
    let camera = look(Vec3::new(-0.4, -3.6, 1.6), Vec3::new(-0.4, -0.4, 0.0));
    let draws = steps(Vec3::ZERO).map(|face| bench.face(face, [255; 4], Alpha::Opaque));
    let transforms = draws.map(|draw| draw.transform);
    // Two centimetres wide, which is about a pixel.
    let line =
        |from: Vec3, way: Vec3, width: Vec3| corners(Face(from, way, width), [0.0, 0.0, 0.0, 1.0]);
    let mut cracks = line(Vec3::new(-2.0, -1.4, 0.05), Vec3::new(2.8, 2.2, 0.0), Vec3::Y * 0.02);
    cracks.extend(line(Vec3::new(-1.0, -2.0, 0.05), Vec3::new(0.3, 2.9, 0.0), Vec3::X * 0.02));
    // The same lines as triangles close to the surfaces: over the floor and the step, and down the
    // front of the step, where the cracks cross it.
    let at =
        |c: &StrokeCorner| StrokeCorner { position: [c.position[0], c.position[1], 0.31], ..*c };
    let mut raised: Vec<_> = cracks.iter().map(at).collect();
    for left in [-0.2437, -0.7931] {
        raised.extend(line(Vec3::new(left, -0.005, 0.0), Vec3::X * 0.0225, Vec3::Z * 0.3));
    }
    let effects = Effects { temporal_antialiasing: true, ..Effects::NONE };
    let previous = Some(Previous { transforms: &transforms, joints: &[] });
    let mut change = |kind, corners| {
        let strokes = [Stroke::new(kind, corners)];
        let mut pictures = (0..64).map(|index| {
            // White all around, so that only the cracks can change.
            let frame =
                Frame { background: [1.0; 4], index, effects, previous, ..frame(camera, &draws) };
            bench.picture(&frame, &strokes)
        });
        let mut last = pictures.by_ref().nth(39).unwrap();
        let (mut most, mut dark) = (0, 0);
        for picture in pictures {
            let apart = picture.iter().zip(&last).map(|(a, b)| a[0].abs_diff(b[0])).max();
            most = most.max(apart.unwrap());
            dark = picture.iter().filter(|p| p[0] < 250).count();
            last = picture;
        }
        (dark, most)
    };
    let marks = change(StrokeKind::Mark { reach: 0.6 }, &cracks);
    let plain = change(StrokeKind::Mix { soft: 0.0 }, &raised);
    println!("pixels and their greatest change: {marks:?} as marks, {plain:?} as plain triangles");
    // The surface that they lie on adds no unrest of its own.
    assert!(marks.0 > 60 && plain.0 > 60 && marks.1 <= plain.1 + 6);
}

/// Prints how long a picture with as many triangles as the action mod may draw takes, at 1920 by
/// 1080. Nothing but the machine decides how much that is.
fn sixty_thousand_corners_take_their_time(api: Api) {
    let options = DeviceOptions { api, ..Default::default() };
    let mut renderer = Renderer::new(&options).unwrap();
    let desc = TargetDesc { size: [1920, 1080], format: TargetFormat::Bgra8, shared: false };
    let target = renderer.create_target(&desc).unwrap();
    let mut bench = Bench { renderer, target };
    let draws = steps(Vec3::ZERO).map(|face| bench.face(face, [255; 4], Alpha::Opaque));
    let eye = Vec3::new(-0.8, -4.0, 2.2);
    let camera = Camera::look_at(eye, Vec3::new(-0.6, 0.0, 0.3), FOV, 16.0 / 9.0, 0.08, 900.0);
    let (mut cracks, mut dust, mut trails) = (vec![], vec![], vec![]);
    // Lines of 10 by 2 centimetres that lead away from four places, 1.4 metres at most.
    for i in 0..2500 {
        let (turn, away) = (i as f32 * 2.4, 0.1 + (i % 13) as f32 * 0.1);
        let way = Vec3::new(turn.cos(), turn.sin(), 0.0);
        let middle = Vec3::new(-2.0 + (i % 4) as f32, -1.2 + (i % 3) as f32 * 0.6, 0.05);
        let side = Vec3::new(-way.y, way.x, 0.0) * 0.02;
        cracks.extend(corners(Face(middle + way * away, way * 0.1, side), [0.0, 0.0, 0.0, 0.8]));
        let near = middle + way * away * 0.3 + Vec3::Z * 0.2;
        trails.extend(corners(Face(near, way * 0.06, Vec3::Z * 0.06), [0.8, 0.2, 0.1, 0.5]));
    }
    // Puffs of twenty triangles, 40 centimetres wide.
    for i in 0..5000 {
        let turn = (i % 20) as f32 * std::f32::consts::TAU / 20.0;
        let puff = (i / 20) as f32;
        let at = Vec3::new((puff * 2.4).cos(), (puff * 2.4).sin() * 0.6 - 0.6, 0.2);
        let rim = |turn: f32| at + (Vec3::X * turn.cos() + Vec3::Z * turn.sin()) * 0.2;
        for (position, alpha) in [(at, 0.3), (rim(turn), 0.0), (rim(turn + 0.315), 0.0)] {
            dust.push(StrokeCorner {
                position: position.into(),
                color: [0.6, 0.5, 0.4, alpha],
                uv: [0.0; 2],
            });
        }
    }
    dust = dust.repeat(2);
    let strokes = [
        Stroke::new(StrokeKind::Mark { reach: 1.0 }, &cracks),
        Stroke::new(StrokeKind::Add { soft: 0.1 }, &trails),
        Stroke::new(StrokeKind::Mix { soft: 0.1 }, &dust),
    ];
    let count: usize = strokes.iter().map(|stroke| stroke.corners.len()).sum();
    let mut middle = |strokes: &[Stroke]| {
        let (mut drawing, mut calling) = (vec![], vec![]);
        for _ in 0..200 {
            let frame = frame(camera, &draws);
            let report = bench.renderer.render_over(bench.target, &frame, over(strokes)).unwrap();
            calling.push(report.cpu.as_secs_f32() * 1e3);
            let times = bench.renderer.gpu_times();
            drawing.extend(times.iter().filter(|(name, _)| *name == "strokes").map(|t| t.1));
        }
        [&mut drawing, &mut calling].map(|list| {
            list.sort_by(f32::total_cmp);
            list.get(list.len() / 2).copied().unwrap_or_default()
        })
    };
    for (name, strokes) in [
        ("nothing", &strokes[..0]),
        ("cracks", &strokes[..1]),
        ("trails", &strokes[1..2]),
        ("dust", &strokes[2..]),
        ("all of them", &strokes[..]),
    ] {
        let [drawing, calling] = middle(strokes);
        println!("{name}: {drawing:.3} ms on the graphics card, {calling:.3} ms on the processor");
    }
    assert_eq!(count, 60_000);
}

/// Four squares of different colours and alphas.
fn four_colors(bench: &mut Bench) -> TextureId {
    let colors = [[255, 0, 0, 255], [0, 255, 0, 128], [0, 0, 255, 64], [255, 255, 255, 0]];
    let pixel = |n: usize| colors[(n / 32 / 16) * 2 + n % 32 / 16];
    let pixels: Vec<u8> = (0..32 * 32).flat_map(pixel).collect();
    let levels: &[&[u8]] = &[&pixels];
    let source = TextureSource::Pixels { size: [32; 2], format: PixelFormat::Rgba8, levels };
    bench.renderer.create_texture(source, TextureUse::Color).unwrap()
}

fn pictures_lie_on_strokes_as_on_meshes(api: Api) {
    let mut bench = Bench::new(api);
    let picture = four_colors(&mut bench);
    let camera = look(Vec3::new(0.0, -4.0, 0.0), Vec3::ZERO);
    let face = Face(Vec3::new(-1.0, 0.0, -1.0), Vec3::X * 2.0, Vec3::Z * 2.0);
    let mut corners = corners(face, [0.9, 0.8, 0.7, 0.9]);
    for corner in &mut corners {
        corner.uv = [corner.position[0] / 2.0 + 0.5, 0.5 - corner.position[2] / 2.0];
    }
    let gray = Frame { background: [0.2, 0.2, 0.2, 1.0], ..frame(camera, &[]) };
    let stroke =
        Stroke { picture: Some(picture), ..Stroke::new(StrokeKind::Mix { soft: 0.0 }, &corners) };
    let seen = bench.picture(&gray, &[stroke]);
    // The middle of each square, and what comes out by hand: sRGB to light, mixed, and back.
    let light = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    let squares = [
        ([48, 48], [1.0, 0.0, 0.0], 1.0),
        ([80, 48], [0.0, 1.0, 0.0], 128.0 / 255.0),
        ([48, 80], [0.0, 0.0, 1.0], 64.0 / 255.0),
        ([80, 80], [1.0, 1.0, 1.0], 0.0),
    ];
    let plain = bench.picture(&gray, &[])[0];
    for ([x, y], color, alpha) in squares {
        let got = seen[y * SIZE as usize + x];
        if alpha == 0.0 {
            assert_eq!(got, plain, "{x} {y}");
            continue;
        }
        let alpha = alpha * 0.9;
        for ((got, color), tint) in got.iter().zip(color).zip([0.9, 0.8, 0.7]) {
            let mixed = light(color) * light(tint) * alpha + 0.2 * (1.0 - alpha);
            let wanted = shown(mixed);
            assert!(wanted.abs_diff(*got) <= 1, "{x} {y}: {got} and not {wanted}");
        }
    }
    // A picture that is gone is an error, and one in its place is not mistaken for it.
    bench.renderer.destroy_texture(picture).unwrap();
    let render = bench.renderer.render_over(bench.target, &gray, over(&[stroke]));
    assert!(matches!(render, Err(Error::Invalid(_))));
    let other = four_colors(&mut bench);
    let stroke = Stroke { picture: Some(other), ..stroke };
    assert_eq!(bench.picture(&gray, &[stroke]), seen);
}

fn letters_have_a_black_rim(api: Api) {
    let mut bench = Bench::new(api);
    // Four columns of a font: a letter, half of one in its band, the band alone, and nothing.
    let columns = [[255, 255, 255, 255], [0, 0, 0, 128], [0, 0, 0, 0], [255, 255, 255, 0]];
    let pixels: Vec<u8> = (0..32 * 32).flat_map(|n: usize| columns[n % 32 / 8]).collect();
    let levels: &[&[u8]] = &[&pixels];
    let source = TextureSource::Pixels { size: [32; 2], format: PixelFormat::Rgba8, levels };
    let picture = bench.renderer.create_texture(source, TextureUse::Data).unwrap();
    let camera = look(Vec3::new(0.0, -4.0, 0.0), Vec3::ZERO);
    let face = Face(Vec3::new(-1.0, 0.0, -1.0), Vec3::X * 2.0, Vec3::Z * 2.0);
    let mut corners = corners(face, [1.0; 4]);
    for corner in &mut corners {
        corner.uv = [corner.position[0] / 2.0 + 0.5, 0.5 - corner.position[2] / 2.0];
    }
    let gray = Frame { background: [0.2, 0.2, 0.2, 1.0], ..frame(camera, &[]) };
    let stroke = Stroke { picture: Some(picture), ..Stroke::new(StrokeKind::Letters, &corners) };
    let seen = bench.picture(&gray, &[stroke]);
    let plain = bench.picture(&gray, &[])[0];
    let at = |column: usize| seen[SIZE as usize * 64 + 40 + 16 * column];
    assert_eq!([at(0), at(2), at(3)], [[255; 4], [0, 0, 0, 255], plain]);
    let [half, ..] = at(1);
    assert!(half > 100 && half < 255, "{half}");
}

/// How a target stores light, from 0 to 255.
fn shown(light: f32) -> u8 {
    let light = light.clamp(0.0, 1.0);
    let value =
        if light <= 0.003_130_8 { light * 12.92 } else { 1.055 * light.powf(1.0 / 2.4) - 0.055 };
    (value * 255.0).round() as u8
}

fn strokes_can_be_brighter_than_white(api: Api) {
    let mut bench = Bench::new(api);
    let camera = look(Vec3::new(0.0, -4.0, 0.0), Vec3::ZERO);
    let face = Face(Vec3::new(-2.0, 0.0, -2.0), Vec3::X * 4.0, Vec3::Z * 4.0);
    let middle = (SIZE * SIZE / 2 + SIZE / 2) as usize;
    // Three times as bright as white, seen a quarter as bright.
    let color = 1.055 * 3.0f32.powf(1.0 / 2.4) - 0.055;
    for kind in [StrokeKind::Mix { soft: 0.0 }, StrokeKind::Add { soft: 0.0 }] {
        let white = corners(face, [color, 0.5, 1.0, 1.0]);
        let output = Output { exposure: 0.25, tone_curve: ToneCurve::None, ..Output::default() };
        let dark = Frame { output, background: [0.0; 4], ..frame(camera, &[]) };
        let seen = bench.picture(&dark, &[Stroke::new(kind, &white)])[middle];
        assert!(seen[0].abs_diff(shown(0.75)) <= 1, "{kind:?}: {seen:?}");
        assert!(seen[2].abs_diff(shown(0.25)) <= 1, "{kind:?}: {seen:?}");
    }
}

fn bad_strokes_are_errors(api: Api) {
    let mut bench = Bench::new(api);
    let camera = look(Vec3::Y * -5.0, Vec3::ZERO);
    let face = corners(Face(DOWN, Vec3::X, Vec3::Z), [1.0; 4]);
    for (kind, count) in [
        (StrokeKind::Mix { soft: 0.0 }, 4),
        (StrokeKind::Mix { soft: -1.0 }, 3),
        (StrokeKind::Mark { reach: f32::NAN }, 3),
        (StrokeKind::Add { soft: f32::INFINITY }, 3),
    ] {
        let strokes = [Stroke::new(kind, &face[..count])];
        let result = bench.renderer.render_over(bench.target, &frame(camera, &[]), over(&strokes));
        assert!(matches!(result, Err(Error::Invalid(_))), "{kind:?}");
    }
    let picture = Some(four_colors(&mut bench));
    let mark = Stroke { picture, ..Stroke::new(StrokeKind::Mark { reach: 1.0 }, &face) };
    let render = bench.renderer.render_over(bench.target, &frame(camera, &[]), over(&[mark]));
    assert!(matches!(render, Err(Error::Invalid(_))));
    // Triangles without an area, and none at all.
    let nothing = [StrokeCorner { position: [0.0; 3], color: [1.0; 4], uv: [0.0; 2] }; 3];
    let strokes = [
        Stroke::new(StrokeKind::Mark { reach: 1.0 }, &nothing),
        Stroke::new(StrokeKind::Mix { soft: 1.0 }, &nothing),
        Stroke::new(StrokeKind::Mix { soft: 1.0 }, &[]),
    ];
    let picture = bench.picture(&frame(camera, &[]), &strokes);
    assert!(picture.iter().all(|p| *p == [0, 0, 0, 255]));
}
