//! Draws a model with `openwarband-render`, next to a post with a stripe for every 10 cm.
//!
//! picture <image.png> <model> [--motion <file>] [--clip <number>] [--time <seconds>]
//!         [--turn <degrees>] [--size <width>x<height>] [--no-ik] [--processor] [--direct3d]
//!
//! The camera stands ahead of the model and looks back at it. `--turn` walks round it, towards the
//! model's right side. A file that has only a skeleton gives sticks. Meshes with at most four joints for each vertex are skinned on the graphics
//! card, and others, or all with `--processor`, before they get there.

use glam::{Affine3A, Quat, Vec2, Vec3, Vec4};
use openwarband_model::{
    AlphaMode, Deformed, Finish, Material, Mesh, Model, PixelsFormat, Readers, Rig, Solved,
    TextureRef,
};
use openwarband_render::{self as render, MaterialId, MeshId, Renderer, TextureId};
use std::{collections::HashMap, error::Error, path::PathBuf};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Drawn at twice the size and then halved, which smooths the edges.
const SHARPER: u32 = 2;

struct Options {
    image: PathBuf,
    model: PathBuf,
    motion: Option<PathBuf>,
    clip: usize,
    time: Option<f32>,
    turn: f32,
    size: [u32; 2],
    ik: bool,
    processor: bool,
    api: render::Api,
}

fn options() -> Result<Options> {
    let mut rest = std::env::args().skip(1);
    let mut next = || rest.next().ok_or("an argument is missing");
    let mut out = Options {
        image: next()?.into(),
        model: next()?.into(),
        motion: None,
        clip: 0,
        time: None,
        turn: 30.0,
        size: [900, 1200],
        ik: true,
        processor: false,
        api: render::Api::Vulkan,
    };
    while let Ok(word) = next() {
        match word.as_str() {
            "--motion" => out.motion = Some(next()?.into()),
            "--clip" => out.clip = next()?.parse()?,
            "--time" => out.time = Some(next()?.parse()?),
            "--turn" => out.turn = next()?.parse()?,
            "--size" => {
                let size = next()?;
                let (width, height) = size.split_once('x').ok_or("a size such as 900x1200")?;
                out.size = [width.parse()?, height.parse()?];
            }
            "--no-ik" => out.ik = false,
            "--processor" => out.processor = true,
            "--direct3d" => out.api = render::Api::Direct3d11,
            other => return Err(format!("unknown argument `{other}`").into()),
        }
    }
    Ok(out)
}

fn main() -> Result<()> {
    let options = options()?;
    let readers = Readers::default();
    let mut model = readers.open(&options.model)?;
    for (set, mesh) in tangent_sets(&model) {
        model.meshes[mesh].make_tangents(set, u64::MAX);
    }
    let mut pose = model.rest();
    match &options.motion {
        Some(path) => {
            let motion = readers.open(path)?;
            let clip = motion.clips.get(options.clip).ok_or("the file has no such motion")?;
            let (clip, binding) = clip.bind(&motion, &model);
            println!("{} nodes and {} morphs move", binding.nodes, binding.morphs);
            clip.apply(&model, options.time.unwrap_or(clip.end * 0.5), &mut pose);
        }
        None if options.time.is_some() => {
            let clip = model.clips.get(options.clip).ok_or("the model has no such motion")?;
            clip.apply(&model, options.time.unwrap_or_default(), &mut pose);
        }
        None => {}
    }
    if !options.ik {
        pose.constrained.fill(false);
    }
    let solved = Rig::new(&model).solve(&pose);
    for loss in model.losses.iter() {
        println!("{loss}");
    }

    let mut renderer =
        Renderer::new(&render::DeviceOptions { api: options.api, ..Default::default() })?;
    let mut scene =
        Scene { model: &model, textures: HashMap::new(), draws: Vec::new(), joints: Vec::new() };
    let (mut low, mut high) = (Vec3::MAX, Vec3::MIN);
    for placement in 0..model.placements.len() {
        let shown = model.deform(placement, &solved);
        for point in &shown.positions {
            (low, high) = (low.min(*point), high.max(*point));
        }
        scene.placement(&mut renderer, placement, &shown, &solved, options.processor)?;
    }
    if model.placements.is_empty() {
        for (node, place) in model.nodes.iter().zip(&solved.nodes) {
            for end in [Vec3::ZERO, node.tail.unwrap_or_default()] {
                let end = place.transform_point3(end);
                (low, high) = (low.min(end), high.max(end));
            }
        }
        bones(&mut renderer, &mut scene.draws, &model, &solved)?;
    }
    if low.x > high.x {
        return Err("the file has nothing to draw".into());
    }
    println!(
        "from {low:.2} to {high:.2} m, {} draws, {} joints on the graphics card",
        scene.draws.len(),
        scene.joints.len()
    );
    ground(&mut renderer, &mut scene.draws, low, high)?;

    let middle = (low + high) * 0.5;
    let aspect = options.size[0] as f32 / options.size[1] as f32;
    let view = 30f32.to_radians();
    let size = high - low;
    // Wide enough for the longer one of the two horizontal sides, from any angle.
    let across = Vec2::new(size.x, size.y).length() / aspect;
    let away = across.max(size.z).max(0.1) * 0.62 / (view * 0.5).tan();
    let around = Quat::from_rotation_z(-options.turn.to_radians());
    let eye = middle + around * Vec3::new(0.0, away, away * 0.12);
    let target = [options.size[0] * SHARPER, options.size[1] * SHARPER];
    let id = renderer.create_target(&render::TargetDesc {
        size: target,
        format: render::TargetFormat::Rgba8,
        shared: false,
    })?;
    let mut frame = render::Frame::new(render::Camera::look_at(
        eye,
        middle,
        view,
        aspect,
        away * 0.02,
        away * 20.0,
    ));
    let sun = around * Vec3::new(0.55, 0.9, 1.0).normalize();
    let lights = [render::Light {
        kind: render::LightKind::Directional,
        place: sun.into(),
        color: [2.4, 2.3, 2.2],
        range: 0.0,
        casts_shadow: true,
    }];
    frame.lights = &lights;
    frame.sky = [0.75, 0.8, 0.9];
    frame.ground = [0.45, 0.43, 0.4];
    frame.background = [0.32, 0.36, 0.42, 1.0];
    frame.joints = &scene.joints;
    frame.draws = &scene.draws;
    // Surfaces of a model for MMD come in the order in which they cover each other.
    frame.order = render::TransparentOrder::AsGiven;
    frame.effects.temporal_antialiasing = false;
    frame.effects.shadows =
        Some(render::Shadows { distance: away * 3.0, ..render::Shadows::default() });
    renderer.render(id, &frame)?;
    let pixels = renderer.read(id)?;
    for message in renderer.messages() {
        eprintln!("{message}");
    }
    let large = image::RgbaImage::from_raw(target[0], target[1], pixels).ok_or("a short image")?;
    let filter = image::imageops::FilterType::Triangle;
    image::imageops::resize(&large, options.size[0], options.size[1], filter)
        .save(&options.image)?;
    Ok(())
}

/// Meshes with a normal map and without tangents, and the texture coordinates of the map.
fn tangent_sets(model: &Model) -> Vec<(usize, usize)> {
    let set = |mesh: &Mesh| {
        let materials = mesh.surfaces.iter().filter_map(|surface| surface.material);
        let mut maps = materials.filter_map(|material| model.materials[material].normal);
        maps.next().map(|map| map.texture.set)
    };
    let meshes = model.meshes.iter().enumerate().filter(|(_, mesh)| mesh.tangents.is_empty());
    meshes.filter_map(|(n, mesh)| Some((set(mesh)?, n))).collect()
}

/// What a texture is turned into for the renderer.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Use {
    Color,
    Normal {
        green_up: bool,
    },
    /// The share of light that is reflected.
    Specular,
}

struct Scene<'a> {
    model: &'a Model,
    textures: HashMap<(usize, Use), Option<TextureId>>,
    draws: Vec<render::Draw>,
    joints: Vec<render::Affine>,
}

impl Scene<'_> {
    fn placement(
        &mut self,
        renderer: &mut Renderer,
        placement: usize,
        shown: &Deformed,
        solved: &Solved,
        processor: bool,
    ) -> Result<()> {
        let of = self.model.placements[placement];
        let mesh = &self.model.meshes[of.mesh];
        let skin = of.skin.filter(|_| !mesh.influences.is_empty());
        let plain = solved.shapes[placement].is_empty()
            && mesh.spheres.is_empty()
            && mesh.dual.is_empty()
            && mesh.influences.most() <= 4;
        let matrices = match (skin, of.node) {
            (Some(skin), _) => self.model.skins[skin].matrices(solved),
            (None, Some(node)) => vec![solved.nodes[node]],
            (None, None) => vec![Affine3A::IDENTITY],
        };
        let mirrored = matrices[0].matrix3.determinant() < 0.0;
        let card = plain && !processor && !mirrored;
        let rest;
        let vertices = if card {
            rest = mesh.shaped([]);
            &rest
        } else {
            shown
        };
        let mut joints = render::JointRange::default();
        let mut transform = render::Affine::IDENTITY;
        if card && skin.is_some() {
            joints.first = self.joints.len() as u32;
            joints.count = matrices.len() as u32;
            self.joints.extend(matrices.into_iter().map(render::Affine::from));
        } else if card {
            transform = matrices[0].into();
        }
        for surface in &mesh.surfaces {
            let plain = Material::default();
            let material = surface.material.map_or(&plain, |n| &self.model.materials[n]);
            let range = surface.first as usize..(surface.first + surface.count) as usize;
            let indices = &mesh.indices[range];
            let draw = render::Draw {
                mesh: upload(
                    renderer,
                    mesh,
                    vertices,
                    indices,
                    material,
                    joints.count > 0,
                    mirrored,
                )?,
                material: self.material(renderer, material)?,
                transform,
                color: [1.0; 4],
                joints,
                uv_offset: [0.0; 2],
            };
            self.draws.push(draw);
        }
        Ok(())
    }

    fn material(&mut self, renderer: &mut Renderer, from: &Material) -> Result<MaterialId> {
        let model = self.model;
        let mut color = from.color;
        let mut base_color = self.texture(renderer, from.texture, Use::Color)?;
        let mut specular = None;
        let mut metal = None;
        let (reflectance, roughness) = match &from.finish {
            Finish::Metal { metallic, roughness, texture, reflectance } => {
                let mean = texture.map_or(Vec4::ONE, |texture| average(model, texture));
                let base = color.truncate();
                if *metallic > 0.0 && (texture.is_some() || from.texture.is_some()) {
                    // Metal shows its colour only in what it reflects, so texel by texel the colour
                    // goes to one image or the other.
                    let [plain, reflected] = split_metal(model, from, *metallic, *texture);
                    let usage = render::TextureUse::Color;
                    base_color = Some(create(renderer, plain, usage)?);
                    specular = Some(create(renderer, reflected, usage)?);
                    color = Vec3::ONE.extend(color.w);
                    metal = Some(render::Metal { color: [1.0; 3], share: 1.0 });
                } else {
                    color = (base * (1.0 - metallic)).extend(color.w);
                    metal = Some(render::Metal { color: base.to_array(), share: *metallic });
                }
                (reflectance.to_array(), roughness * mean.y)
            }
            Finish::Gloss { specular: reflected, glossiness, texture } => {
                let mean = texture.map_or(Vec4::ONE, |texture| average(model, texture));
                specular = self.texture(renderer, *texture, Use::Specular)?;
                (reflected.to_array(), 1.0 - glossiness * mean.w)
            }
            Finish::Highlight { specular: light, exponent, texture } => {
                specular = self.texture(renderer, *texture, Use::Specular)?;
                render::from_highlight(*exponent, light.to_array())
            }
        };
        let see_through = from.texture.map_or([false; 2], |texture| transparency(model, texture));
        let alpha = match from.alpha {
            AlphaMode::Opaque => render::Alpha::Opaque,
            AlphaMode::Mask(least) => render::Alpha::Mask(least),
            AlphaMode::Blend => render::Alpha::Blend,
            AlphaMode::Ordered if color.w < 0.999 => render::Alpha::Blend,
            AlphaMode::Ordered => match see_through {
                [false, _] => render::Alpha::Opaque,
                [true, false] => render::Alpha::Mask(0.5),
                [true, true] => render::Alpha::Blend,
            },
        };
        let normal = from.normal.map(|map| (map.texture, Use::Normal { green_up: map.green_up }));
        let normal = match normal {
            Some((texture, usage)) => self.texture(renderer, Some(texture), usage)?,
            None => None,
        };
        Ok(renderer.create_material(&render::Material {
            base_color,
            normal,
            specular,
            color: color.to_array(),
            reflectance,
            metal,
            roughness,
            alpha,
            unlit: from.unlit,
            two_sided: from.two_sided,
            writes_depth: from.alpha == AlphaMode::Ordered,
            casts_shadow: from.casts_shadow,
            receives_shadow: from.receives_shadow,
            ..render::Material::default()
        })?)
    }

    fn texture(
        &mut self,
        renderer: &mut Renderer,
        from: Option<TextureRef>,
        usage: Use,
    ) -> Result<Option<TextureId>> {
        let Some(from) = from else { return Ok(None) };
        let image = self.model.textures[from.texture].image;
        if let Some(known) = self.textures.get(&(image, usage)) {
            return Ok(*known);
        }
        let made = match texels(self.model, image) {
            Some((size, mut texels)) => {
                if usage == (Use::Normal { green_up: true }) {
                    texels.iter_mut().for_each(|texel| texel[1] = 255 - texel[1]);
                }
                let color = matches!(usage, Use::Color | Use::Specular);
                let usage =
                    if color { render::TextureUse::Color } else { render::TextureUse::Data };
                Some(create(renderer, (size, texels), usage)?)
            }
            None => None,
        };
        self.textures.insert((image, usage), made);
        Ok(made)
    }
}

type Texels = ([u32; 2], Vec<[u8; 4]>);

fn create(
    renderer: &mut Renderer,
    (size, texels): Texels,
    usage: render::TextureUse,
) -> Result<TextureId> {
    let levels = smaller(size, texels);
    let levels: Vec<&[u8]> = levels.iter().map(|level| level.as_flattened()).collect();
    let format = render::PixelFormat::Rgba8;
    let source = render::TextureSource::Pixels { size, format, levels: &levels };
    Ok(renderer.create_texture(source, usage)?)
}

/// The colour of a surface where it is no metal, and that of the metal with its share in alpha.
fn split_metal(
    model: &Model,
    from: &Material,
    metallic: f32,
    share: Option<TextureRef>,
) -> [Texels; 2] {
    let load = |texture: Option<TextureRef>| {
        let found = texture.and_then(|t| texels(model, model.textures[t.texture].image));
        found.unwrap_or(([1, 1], vec![[255; 4]]))
    };
    let (colors, shares) = (load(from.texture), load(share));
    let size = if from.texture.is_some() { colors.0 } else { shares.0 };
    let at = |(of, texels): &Texels, x: u32, y: u32| {
        texels[(y * of[1] / size[1] * of[0] + x * of[0] / size[0]) as usize]
    };
    let linear: Vec<f32> = (0..256).map(|n| (n as f32 / 255.0).powf(2.2)).collect();
    let (mut plain, mut reflected) = (Vec::new(), Vec::new());
    for y in 0..size[1] {
        for x in 0..size[0] {
            let texel = at(&colors, x, y);
            let texture = Vec3::from([0, 1, 2].map(|n| linear[usize::from(texel[n])]));
            let base = from.color.truncate() * texture;
            let metal = metallic * f32::from(at(&shares, x, y)[2]) / 255.0;
            let alpha = f32::from(texel[3]) / 255.0;
            plain.push(display((base * (1.0 - metal)).extend(alpha).to_array()));
            reflected.push(display(base.extend(metal).to_array()));
        }
    }
    [(size, plain), (size, reflected)]
}

fn texels(model: &Model, image: usize) -> Option<Texels> {
    let image = &model.images[image];
    match image.decode(false, &openwarband_model::Room::default()) {
        Ok(pixels) if pixels.format == PixelsFormat::Rgba8 => {
            let (texels, _) = pixels.levels[0].as_chunks::<4>();
            Some((pixels.size, texels.to_vec()))
        }
        Ok(pixels) => {
            eprintln!("{}: {:?} stays packed", image.name, pixels.format);
            None
        }
        Err(error) => {
            eprintln!("{}: {error}", image.name);
            None
        }
    }
}

/// The mean of all texels, from 0 to 1, as the file has them.
fn average(model: &Model, texture: TextureRef) -> Vec4 {
    let Some((_, texels)) = texels(model, model.textures[texture.texture].image) else {
        return Vec4::ONE;
    };
    let sum = texels
        .iter()
        .fold([0u64; 4], |sum, texel| [0, 1, 2, 3].map(|n| sum[n] + u64::from(texel[n])));
    Vec4::from(sum.map(|sum| sum as f32 / texels.len() as f32 / 255.0))
}

/// Whether an image has texels that let light through, and whether many do so by a part only.
fn transparency(model: &Model, texture: TextureRef) -> [bool; 2] {
    let Some((_, texels)) = texels(model, model.textures[texture.texture].image) else {
        return [false; 2];
    };
    let count = |from: u8, to: u8| texels.iter().filter(|t| (from..=to).contains(&t[3])).count();
    [count(0, 250) > 0, count(20, 235) > texels.len() / 50]
}

/// The image and all smaller versions of it.
fn smaller(size: [u32; 2], texels: Vec<[u8; 4]>) -> Vec<Vec<[u8; 4]>> {
    let mut levels = vec![texels];
    let [mut width, mut height] = size.map(|side| side as usize);
    while width > 1 || height > 1 {
        let last = &levels[levels.len() - 1];
        let next = [(width / 2).max(1), (height / 2).max(1)];
        let mut level = Vec::with_capacity(next[0] * next[1]);
        for y in 0..next[1] {
            for x in 0..next[0] {
                let at = |i: usize, j: usize| {
                    last[(y * 2 + j).min(height - 1) * width + (x * 2 + i).min(width - 1)]
                };
                let four = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)];
                level.push([0, 1, 2, 3].map(|n| {
                    (four.iter().map(|texel| u32::from(texel[n])).sum::<u32>() / 4) as u8
                }));
            }
        }
        levels.push(level);
        [width, height] = next;
    }
    levels
}

/// The vertices of one surface. Texture coordinates are moved as its material says.
fn upload(
    renderer: &mut Renderer,
    mesh: &Mesh,
    shown: &Deformed,
    indices: &[u32],
    material: &Material,
    joints: bool,
    mirrored: bool,
) -> Result<MeshId> {
    let mut known = HashMap::new();
    let mut vertices = Vec::new();
    let mut order = Vec::with_capacity(indices.len());
    let map = material.texture.or(material.normal.map(|map| map.texture));
    for index in indices {
        let v = *index as usize;
        let vertex = *known.entry(v).or_insert_with(|| {
            let uv = match map {
                Some(map) => {
                    let uv = shown.uvs.get(map.set).map_or([0.0; 2], |uvs| uvs[v]);
                    map.transform.apply(uv.into()).into()
                }
                None => [0.0; 2],
            };
            let mut vertex = render::Vertex {
                position: shown.positions[v].into(),
                normal: shown.normals[v].into(),
                tangent: shown.tangents.get(v).map_or([0.0; 4], |t| t.to_array()),
                uv,
                color: mesh.colors.get(v).map_or([255; 4], |c| display(*c)),
                joints: [0; 4],
                weights: [0.0; 4],
            };
            if joints {
                for (slot, (joint, weight)) in mesh.influences.of(v).take(4).enumerate() {
                    (vertex.joints[slot], vertex.weights[slot]) = (joint, weight);
                }
            }
            vertices.push(vertex);
            vertices.len() as u32 - 1
        });
        order.push(vertex);
    }
    if mirrored {
        order.as_chunks_mut::<3>().0.iter_mut().for_each(|triangle| triangle.swap(1, 2));
    }
    let indices = render::Indices::U32(&order);
    Ok(renderer.create_mesh(&render::MeshData { vertices: &vertices, indices, dynamic: false })?)
}

/// From linear numbers to sRGB, with alpha as it is.
fn display([r, g, b, a]: [f32; 4]) -> [u8; 4] {
    let byte = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
    let curve =
        |c: f32| if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    [byte(curve(r)), byte(curve(g)), byte(curve(b)), byte(a)]
}

/// A stick from each node to its parent, for files that have only a skeleton.
fn bones(
    renderer: &mut Renderer,
    draws: &mut Vec<render::Draw>,
    model: &Model,
    solved: &Solved,
) -> Result<()> {
    let mesh = block(renderer, Vec3::splat(-0.5), Vec3::splat(0.5))?;
    let material = renderer.create_material(&render::Material {
        color: [0.9, 0.45, 0.1, 1.0],
        ..render::Material::default()
    })?;
    for (node, place) in model.nodes.iter().zip(&solved.nodes) {
        let end = place.transform_point3(node.tail.unwrap_or_default());
        let start = Vec3::from(place.translation);
        let mut sticks = vec![(start, end)];
        if let Some(parent) = node.parent {
            sticks.push((solved.nodes[parent].translation.into(), start));
        }
        for (from, to) in sticks {
            let way: Vec3 = to - from;
            let turn = Quat::from_rotation_arc(Vec3::Z, way.normalize_or(Vec3::Z));
            let size = Vec3::new(0.025, 0.025, way.length() + 0.025);
            let place = Affine3A::from_scale_rotation_translation(size, turn, (from + to) * 0.5);
            draws.push(render::Draw {
                mesh,
                material,
                transform: place.into(),
                color: [1.0; 4],
                joints: render::JointRange::default(),
                uv_offset: [0.0; 2],
            });
        }
    }
    Ok(())
}

/// The floor under the model, and a post at its right side with a stripe for every 10 cm.
fn ground(
    renderer: &mut Renderer,
    draws: &mut Vec<render::Draw>,
    low: Vec3,
    high: Vec3,
) -> Result<()> {
    let floor = low.z.min(0.0);
    let far = (high - low).length() * 4.0;
    let mut add = |low: Vec3, high: Vec3, color: [f32; 3]| -> Result<()> {
        let mesh = block(renderer, low, high)?;
        let [r, g, b] = color;
        let material = renderer.create_material(&render::Material {
            color: [r, g, b, 1.0],
            ..render::Material::default()
        })?;
        draws.push(render::Draw {
            mesh,
            material,
            transform: render::Affine::IDENTITY,
            color: [1.0; 4],
            joints: render::JointRange::default(),
            uv_offset: [0.0; 2],
        });
        Ok(())
    };
    add(Vec3::new(-far, -far, floor - 0.01), Vec3::new(far, far, floor - 0.001), [0.35; 3])?;
    let height = ((high.z - floor) * 10.0).ceil() as usize;
    if height <= 40 {
        let ahead = (low.y + high.y) * 0.5 - 0.015;
        for stripe in 0..height {
            let from = Vec3::new(high.x + 0.08, ahead, floor + stripe as f32 * 0.1);
            let color = match stripe % 10 {
                9 => [0.8, 0.05, 0.05],
                n if n % 2 == 0 => [0.9; 3],
                _ => [0.05; 3],
            };
            add(from, from + Vec3::new(0.03, 0.03, 0.1), color)?;
        }
    }
    Ok(())
}

fn block(renderer: &mut Renderer, low: Vec3, high: Vec3) -> Result<MeshId> {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for axis in 0..3 {
        for side in [-1.0f32, 1.0] {
            let normal = Vec3::AXES[axis] * side;
            let u = Vec3::AXES[(axis + 1) % 3];
            let v = normal.cross(u);
            let first = vertices.len() as u32;
            for (a, b) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
                let place = normal * 0.5 + u * a + v * b;
                vertices.push(render::Vertex {
                    position: ((low + high) * 0.5 + place * (high - low)).into(),
                    normal: normal.into(),
                    tangent: [0.0; 4],
                    uv: [0.0; 2],
                    color: [255; 4],
                    joints: [0; 4],
                    weights: [0.0; 4],
                });
            }
            indices.extend([0, 1, 2, 0, 2, 3].map(|n| first + n));
        }
    }
    let indices = render::Indices::U32(&indices);
    Ok(renderer.create_mesh(&render::MeshData { vertices: &vertices, indices, dynamic: false })?)
}
