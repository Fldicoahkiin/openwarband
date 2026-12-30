//! From a scene that ufbx has read, which may come from FBX or OBJ, to a model.

use crate::{
    AlphaMode, Angles, Clip, Curve, CurveShape, Error, Finish, Handles, Image, ImageData,
    Influences, LossKind, Material, Mesh, Model, Morph, MorphEffect, Node, NormalMap, Panel,
    Placement, Result, Shape, Skin, Source, Space, Span, Surface, Texture, TextureRef, Track,
    Transform, Turn, UvTransform, Vector, WeightTrack, Wrap, model::linear, names,
};
use glam::{Affine3A, Quat, Vec2, Vec3};
use std::{collections::HashMap, sync::Arc};
use ufbx::Interpolation;

/// Motions that cannot be kept as curves are sampled this often in a second.
const SAMPLES: f64 = 60.0;
/// Layers beyond the first that all samples together may go through. A minute of a hundred nodes in
/// five layers takes a tenth of it.
const MOST_LAYERS: u64 = 20_000_000;
/// No skeleton is this deep, and a tree of nodes costs time with its depth.
const DEPTH: u32 = 4096;

pub fn options<'a>(source: &Source) -> ufbx::LoadOpts<'a> {
    // Zero would mean that there is no limit.
    let limit = usize::try_from(source.left().max(1)).unwrap_or(usize::MAX);
    let memory = || ufbx::AllocatorOpts { memory_limit: limit, ..Default::default() };
    ufbx::LoadOpts {
        temp_allocator: memory(),
        result_allocator: memory(),
        load_external_files: false,
        ignore_missing_external_files: true,
        generate_missing_normals: true,
        clean_skin_weights: true,
        node_depth_limit: DEPTH,
        geometry_transform_handling: ufbx::GeometryTransformHandling::ModifyGeometry,
        inherit_mode_handling: ufbx::InheritModeHandling::HelperNodes,
        ..Default::default()
    }
}

pub fn load(
    source: &Source,
    format: &'static str,
    options: ufbx::LoadOpts,
) -> Result<ufbx::SceneRoot> {
    let scene = ufbx::load_memory(source.bytes, options).map_err(|error| match error.type_ {
        ufbx::ErrorType::MemoryLimit | ufbx::ErrorType::AllocationLimit => Error::TooLarge(
            format!("{}: takes more memory than a file of its size may", source.name),
        ),
        _ => {
            let what = match (&*error.description, error.info()) {
                ("Failed to load", "") => "its numbers or parts do not fit together".into(),
                (what, "") => what.to_owned(),
                (what, more) => format!("{what}: {more}"),
            };
            Error::Damaged { format, what, at: None }
        }
    })?;
    source.spend(scene.metadata.result_memory_used as u64, "the scene")?;
    if scene.nodes.len() > source.limits.nodes {
        return Err(Error::TooLarge(format!("{}: {} nodes", source.name, scene.nodes.len())));
    }
    Ok(scene)
}

fn vec3(v: &ufbx::Vec3) -> Vec3 {
    Vec3::new(v.x as f32, v.y as f32, v.z as f32)
}

fn quat(q: &ufbx::Quat) -> Quat {
    Quat::from_xyzw(q.x as f32, q.y as f32, q.z as f32, q.w as f32)
}

fn affine(m: &ufbx::Matrix) -> Affine3A {
    let columns =
        [m.m00, m.m10, m.m20, m.m01, m.m11, m.m21, m.m02, m.m12, m.m22, m.m03, m.m13, m.m23];
    Affine3A::from_cols_array(&columns.map(|v| v as f32))
}

fn name(element: &ufbx::Element) -> String {
    names::short(&*element.name)
}

/// Three numbers of a node that the file has by name. They are zero if they are not there.
fn property(node: &ufbx::Node, name: &str) -> [f32; 3] {
    let found = node.element.props.find_prop(name);
    found.map_or([0.0; 3], |p| [p.value_vec4.x, p.value_vec4.y, p.value_vec4.z].map(|v| v as f32))
}

/// The scene's root is no node of the file, and the first of all.
fn index(node: &ufbx::Node) -> Option<usize> {
    (node.element.typed_id as usize).checked_sub(1)
}

pub fn build(
    source: &Source,
    format: &'static str,
    scene: &ufbx::Scene,
    space: Space,
    model: Model,
) -> Result<Model> {
    let morphs = HashMap::new();
    let mut build = Build {
        source,
        format,
        scene,
        space,
        model,
        morphs,
        layers: MOST_LAYERS,
        joined: HashMap::new(),
    };
    build.about();
    build.images()?;
    build.materials()?;
    build.nodes()?;
    build.meshes()?;
    build.clips()?;
    build.unread();
    Ok(build.model)
}

struct Build<'a> {
    source: &'a Source<'a>,
    format: &'static str,
    scene: &'a ufbx::Scene,
    space: Space,
    model: Model,
    /// By the number of its channel.
    morphs: HashMap<u32, usize>,
    /// Of [`MOST_LAYERS`], those that are left.
    layers: u64,
    /// Textures made of one for roughness and one for metal.
    joined: HashMap<[Option<usize>; 2], usize>,
}

/// One version of a mesh: the same mesh may be shown with other materials.
struct Version {
    mesh: usize,
    placements: Vec<usize>,
    /// The control point that each vertex came from.
    points: Vec<u32>,
}

/// What moves a node: values for its translation, rotation and scale.
#[derive(Default)]
struct Moved<'a> {
    values: [Option<&'a ufbx::AnimValue>; 3],
    /// Something else moves it as well.
    more: bool,
}

/// Where an axis of the file goes, and what its numbers are multiplied with.
type Axis = (usize, f32);

impl<'a> Build<'a> {
    fn lose(&mut self, kind: LossKind, what: impl std::fmt::Display, effect: &str, remedy: &str) {
        self.model.losses.add(kind, what, effect, remedy);
    }

    fn about(&mut self) {
        let metadata = &self.scene.metadata;
        let text = |name: &str| {
            let property = metadata.scene_props.find_prop(name);
            property.map_or(String::new(), |property| property.value_str.to_string())
        };
        self.model.about.generator = metadata.creator.to_string();
        self.model.about.copyright = text("Author");
        self.model.about.comment = text("Comment");
        for warning in &*metadata.warnings {
            let what = warning.description.to_string();
            let effect = "It was read in the way that makes sense.";
            self.lose(LossKind::Repaired, what, effect, "Export the file again.");
        }
    }

    fn images(&mut self) -> Result<()> {
        let textures = &self.scene.textures;
        self.source.spend_on::<(Texture, Image)>(textures.len(), 0, "textures")?;
        // Several textures may have the same file.
        let mut known = HashMap::new();
        for texture in textures {
            let layered = texture.type_ != ufbx::TextureType::File;
            let file = texture.file_textures.first().filter(|_| layered).map_or(texture, |f| f);
            if layered {
                self.lose(
                    LossKind::Changed,
                    "a texture of several layers or one that is computed",
                    "Only its first image is used, if there is one.",
                    "Bake it into one image.",
                );
            }
            let next = self.model.images.len();
            let key = if file.has_file { file.file_index } else { u32::MAX };
            let image = *known.entry(key).or_insert(next);
            if image == next {
                let image = self.image(file)?;
                self.model.images.push(image);
            }
            let wrap =
                |mode| if mode == ufbx::WrapMode::Clamp { Wrap::Clamp } else { Wrap::Repeat };
            self.model.textures.push(Texture {
                image,
                wrap: [wrap(texture.wrap_u), wrap(texture.wrap_v)],
                filter: Default::default(),
            });
        }
        Ok(())
    }

    fn image(&mut self, texture: &ufbx::Texture) -> Result<Image> {
        let paths = [&texture.relative_filename, &texture.filename, &texture.absolute_filename];
        let path =
            paths.into_iter().find(|p| !p.is_empty()).map_or(String::new(), |p| p.to_string());
        let mut name = path.rsplit(['/', '\\']).next().unwrap_or_default().to_owned();
        names::shorten(&mut name);
        if !texture.content.is_empty() {
            self.source.spend(texture.content.len() as u64, "an image")?;
            return Ok(Image { name, data: ImageData::Encoded(Arc::from(&texture.content[..])) });
        }
        Ok(match self.source.beside(&path)? {
            Ok(bytes) => Image { name, data: ImageData::Encoded(bytes) },
            Err(why) => {
                self.lose(
                    LossKind::Missing,
                    format_args!("the image `{name}` ({why})"),
                    "The surface has its plain colour.",
                    "Put the image next to the model, or embed it when exporting.",
                );
                Image { name, data: ImageData::Missing(path) }
            }
        })
    }

    fn reference(&self, map: &ufbx::MaterialMap) -> Option<TextureRef> {
        let texture = map.texture.as_ref().filter(|_| map.texture_enabled)?;
        let mut out = TextureRef::new(texture.element.typed_id as usize);
        if texture.has_uv_transform {
            out.transform = downwards(&texture.uv_to_texture);
        }
        Some(out)
    }

    /// One image of two grey ones, for roughness and for metal.
    fn joined(&mut self, maps: [Option<TextureRef>; 2]) -> Option<TextureRef> {
        let first = maps.into_iter().flatten().next()?;
        let key = maps.map(|map| map.map(|map| map.texture));
        if let Some(texture) = self.joined.get(&key) {
            return Some(TextureRef { texture: *texture, ..first });
        }
        let part = |map: Option<TextureRef>| {
            let texture = self.model.textures.get(map?.texture)?;
            Some(Arc::new(self.model.images.get(texture.image)?.clone()))
        };
        let parts = maps.map(part);
        let name = parts.iter().flatten().next()?.name.clone();
        let texture = Texture {
            image: self.model.images.len(),
            ..self.model.textures.get(first.texture)?.clone()
        };
        self.model.images.push(Image { name, data: ImageData::Joined(parts) });
        self.joined.insert(key, self.model.textures.len());
        self.model.textures.push(texture);
        Some(TextureRef { texture: self.model.textures.len() - 1, ..first })
    }

    fn materials(&mut self) -> Result<()> {
        self.source.spend_on::<Material>(self.scene.materials.len(), 0, "materials")?;
        for material in &self.scene.materials {
            let material = self.material(material);
            self.model.materials.push(material);
        }
        Ok(())
    }

    fn material(&mut self, material: &ufbx::Material) -> Material {
        let (fbx, pbr) = (&material.fbx, &material.pbr);
        let one = |map: &ufbx::MaterialMap, or: f32| {
            if map.has_value { map.value_vec4.x as f32 } else { or }
        };
        let physical = material.features.pbr.enabled;
        // Older materials have the colours that programs show, as three.js takes them.
        let color = |map: &ufbx::MaterialMap, factor: &ufbx::MaterialMap| {
            let v = &map.value_vec4;
            let color = Vec3::new(v.x as f32, v.y as f32, v.z as f32);
            let color = if physical { color } else { linear(color.extend(1.0)).truncate() };
            color * one(factor, 1.0)
        };
        let (base, factor) = if physical {
            (&pbr.base_color, &pbr.base_factor)
        } else {
            (&fbx.diffuse_color, &fbx.diffuse_factor)
        };
        let texture = self.reference(base);
        // A texture takes the place of the colour, but not of its factor. MTL files are meant to
        // multiply the two, but programs write some grey next to an image that is meant alone.
        let plain = if texture.is_some() || !base.has_value {
            Vec3::splat(one(factor, 1.0))
        } else {
            color(base, factor)
        };
        let opacity = one(&pbr.opacity, 1.0).clamp(0.0, 1.0);
        let cut = self.reference(&pbr.opacity).or(self.reference(&fbx.transparency_color));
        let image = |t: Option<TextureRef>| Some(self.model.textures.get(t?.texture)?.image);
        let cut_by_alpha = cut.is_some() && image(cut) == image(texture);
        let bump = self.reference(&fbx.normal_map).or(self.reference(&pbr.normal_map));
        let emission_texture = self.reference(&fbx.emission_color);
        let emission = color(&fbx.emission_color, &fbx.emission_factor);
        let rough = [&pbr.roughness, &pbr.metalness].map(|map| self.reference(map));
        let rough = rough.map(|map| map.filter(|_| physical));
        // Two images that lie on the surface in different ways cannot become one.
        let apart =
            matches!(rough, [Some(a), Some(b)] if (a.set, a.transform) != (b.set, b.transform));
        let finish = if physical {
            // An image takes the place of the number.
            let instead = |n: usize, number: f32| if rough[n].is_some() { 1.0 } else { number };
            Finish::Metal {
                metallic: instead(1, one(&pbr.metalness, 0.0)),
                roughness: instead(0, one(&pbr.roughness, 1.0 - one(&pbr.glossiness, 0.2))),
                texture: self.joined(if apart { [rough[0], None] } else { rough }),
                reflectance: Vec3::splat(0.04),
            }
        } else {
            let exponent = one(&fbx.specular_exponent, 0.0);
            let mut specular = color(&fbx.specular_color, &fbx.specular_factor);
            if exponent <= 1.0 && specular != Vec3::ZERO {
                // Such a highlight lies over everything like fog.
                specular = Vec3::ZERO;
                self.model.losses.add(
                    LossKind::Changed,
                    "highlights as wide as the surface",
                    "They are left out: programs write them when they know of no highlight.",
                    "Set an exponent above 1.",
                );
            }
            Finish::Highlight { specular, exponent, texture: self.reference(&fbx.specular_color) }
        };
        let maps = [
            (
                cut.is_some() && !cut_by_alpha,
                "an image for opacity alone",
                "The surface is as opaque as its colour says.",
                "Put it into the alpha of the colour texture.",
            ),
            (
                apart,
                "an image of metal that lies in another way than that of roughness",
                "All of the surface is metal.",
                "Give both the same texture coordinates.",
            ),
            (
                [&pbr.glossiness, &fbx.specular_exponent]
                    .iter()
                    .any(|map| self.reference(map).is_some()),
                "an image of gloss",
                "The whole surface has one roughness.",
                "Turn it into an image of roughness, which is white where gloss is black.",
            ),
            (
                bump.is_none() && self.reference(&fbx.bump).is_some(),
                "an image of heights",
                "The surface is smooth.",
                "Turn it into a normal map.",
            ),
            (
                self.reference(&fbx.displacement).is_some(),
                "an image for displacement",
                "The surface keeps its shape.",
                "Apply it to the mesh.",
            ),
        ];
        let out = Material {
            name: name(&material.element),
            color: plain.extend(opacity),
            texture,
            finish,
            normal: bump.map(|texture| NormalMap { texture, strength: 1.0, green_up: true }),
            emission: if emission_texture.is_some() && emission == Vec3::ZERO {
                Vec3::ONE
            } else {
                emission
            },
            emission_texture,
            alpha: match (opacity < 1.0, cut_by_alpha) {
                (true, _) => AlphaMode::Blend,
                (false, true) => AlphaMode::Mask(0.5),
                (false, false) => AlphaMode::Opaque,
            },
            two_sided: material.features.double_sided.enabled,
            unlit: material.features.unlit.enabled,
            ..Material::default()
        };
        for (_, what, effect, remedy) in maps.into_iter().filter(|(there, ..)| *there) {
            self.lose(LossKind::Unread, what, effect, remedy);
        }
        out
    }

    fn nodes(&mut self) -> Result<()> {
        self.source.spend_on::<Node>(self.scene.nodes.len(), names::LONGEST, "nodes")?;
        for node in self.scene.nodes.iter().skip(1) {
            let rest = &node.local_transform;
            let mut name = name(&node.element);
            if name.is_empty() && (node.is_scale_helper || node.is_geometry_transform_helper) {
                let of = node.parent.as_ref().map_or(String::new(), |p| self::name(&p.element));
                name = format!("{of} (helper)");
            }
            self.model.nodes.push(Node {
                name,
                parent: node.parent.as_ref().and_then(|parent| index(parent)),
                rest: Transform {
                    translation: self.space.point(vec3(&rest.translation)),
                    rotation: self.space.rotation(quat(&rest.rotation)),
                    scale: self.space.factors(vec3(&rest.scale)),
                },
                ..Node::default()
            });
        }
        Ok(())
    }

    fn meshes(&mut self) -> Result<()> {
        for mesh in &self.scene.meshes {
            let mut versions: Vec<Version> = Vec::new();
            let mut known = HashMap::new();
            for node in &mesh.element.instances {
                let own = !node.materials.is_empty();
                let materials = if own { &node.materials } else { &mesh.materials };
                let what = "a mesh of a node";
                self.source.spend_on::<(Placement, Version)>(1, materials.len() * 32, what)?;
                let materials: Vec<usize> =
                    materials.iter().map(|m| m.element.typed_id as usize).collect();
                let version = match known.get(&materials) {
                    Some(version) => *version,
                    None => {
                        let Some((built, points)) = self.mesh(mesh, &materials)? else { continue };
                        self.model.meshes.push(built);
                        let mesh = self.model.meshes.len() - 1;
                        versions.push(Version { mesh, placements: Vec::new(), points });
                        known.insert(materials, versions.len() - 1);
                        versions.len() - 1
                    }
                };
                let skin = self.skin(mesh, node)?;
                let version = &mut versions[version];
                version.placements.push(self.model.placements.len());
                let placement = Placement { mesh: version.mesh, node: index(node), skin };
                self.model.placements.push(placement);
            }
            if !mesh.blend_deformers.is_empty() {
                self.shapes(mesh, &versions)?;
            }
        }
        Ok(())
    }

    /// The mesh, and the control point of each vertex. Corners that are the same in everything
    /// become one vertex.
    fn mesh(&mut self, mesh: &ufbx::Mesh, materials: &[usize]) -> Result<Option<(Mesh, Vec<u32>)>> {
        let corners = mesh.num_triangles.saturating_mul(3);
        if corners == 0 {
            return Ok(None);
        }
        let (uvs, colors) = (&mesh.uv_sets, mesh.color_sets.first());
        let tangents = mesh.vertex_tangent.exists && mesh.vertex_bitangent.exists;
        // The control point and the normal, then what the mesh has.
        let width = 4 + uvs.len() * 2 + colors.map_or(0, |_| 4) + if tangents { 4 } else { 0 };
        self.source.spend_on::<[u32; 8]>(corners, width * 8, "corners of triangles")?;
        let mut rows: Vec<u32> = Vec::with_capacity(corners * width);
        let mut out = Mesh { name: name(&mesh.element), ..Mesh::default() };
        let mut triangles = vec![0u32; mesh.max_face_triangles * 3];
        let at = |v: &ufbx::VertexVec3, corner: usize| vec3(&v.values[v.indices[corner] as usize]);
        for part in &*mesh.material_parts {
            let first = (rows.len() / width) as u32;
            for face in &*part.face_indices {
                let face = mesh.faces[*face as usize];
                let count = ufbx::triangulate_face(&mut triangles, mesh, face) as usize * 3;
                for corner in triangles[..count].iter().map(|corner| *corner as usize) {
                    let normal = at(&mesh.vertex_normal, corner).normalize_or(Vec3::Y);
                    rows.push(mesh.vertex_indices[corner]);
                    rows.extend(normal.to_array().map(f32::to_bits));
                    for set in &**uvs {
                        let uv = &set.vertex_uv.values[set.vertex_uv.indices[corner] as usize];
                        // The file counts from the lower edge of the image.
                        rows.extend([uv.x as f32, 1.0 - uv.y as f32].map(f32::to_bits));
                    }
                    if let Some(set) = colors {
                        let c = &set.vertex_color;
                        let c = &c.values[c.indices[corner] as usize];
                        rows.extend([c.x, c.y, c.z, c.w].map(|c| (c as f32).to_bits()));
                    }
                    if tangents {
                        let along = at(&mesh.vertex_tangent, corner).normalize_or(Vec3::X);
                        // In the file, the third direction points up in the image.
                        let up = normal.cross(along).dot(at(&mesh.vertex_bitangent, corner));
                        let side = if up > 0.0 { -1.0 } else { 1.0 };
                        rows.extend([along.x, along.y, along.z, side].map(f32::to_bits));
                    }
                }
            }
            let count = (rows.len() / width) as u32 - first;
            if count > 0 {
                let material = materials.get(part.index as usize).copied();
                out.surfaces.push(Surface { first, count, material });
            }
        }
        out.uvs = vec![Vec::new(); uvs.len()];
        let mut known: HashMap<&[u32], u32> = HashMap::with_capacity(mesh.num_indices);
        let mut points = Vec::new();
        for row in rows.chunks_exact(width) {
            let next = points.len() as u32;
            let vertex = *known.entry(row).or_insert(next);
            out.indices.push(vertex);
            if vertex != next {
                continue;
            }
            points.push(row[0]);
            out.positions.push(vec3(&mesh.vertices[row[0] as usize]).into());
            let mut numbers = row[1..].iter().map(|bits| f32::from_bits(*bits));
            let mut take = || numbers.next().unwrap_or_default();
            out.normals.push([take(), take(), take()]);
            out.uvs.iter_mut().for_each(|set| set.push([take(), take()]));
            if colors.is_some() {
                out.colors.push([take(), take(), take(), take()]);
            }
            if tangents {
                out.tangents.push([take(), take(), take(), take()]);
            }
        }
        self.influences(mesh, &points, &mut out);
        out.convert(&self.space);
        for (there, kind, what, effect, remedy) in [
            (
                mesh.generated_normals,
                LossKind::Changed,
                "a mesh without normals",
                "They were worked out from the smoothing groups.",
                "Export with normals.",
            ),
            (
                mesh.num_line_faces + mesh.num_point_faces > 0,
                LossKind::Unread,
                "points and lines",
                "They are not drawn.",
                "Give them thickness as triangles.",
            ),
            (
                mesh.color_sets.len() > 1,
                LossKind::Unread,
                "further sets of vertex colours",
                "Only the first one is there.",
                "Bake them into a texture.",
            ),
            (
                !mesh.cache_deformers.is_empty(),
                LossKind::Unread,
                "a mesh that moves by a cache",
                "It keeps the shape that it has in the file.",
                "Export it with bones or morphs.",
            ),
            (
                mesh.subdivision_render_levels > 0,
                LossKind::Unread,
                "a mesh that is meant to be subdivided",
                "It has the faces of the file.",
                "Apply the subdivision before the export.",
            ),
        ] {
            if there {
                self.lose(kind, what, effect, remedy);
            }
        }
        Ok(Some((out, points)))
    }

    fn influences(&mut self, mesh: &ufbx::Mesh, points: &[u32], out: &mut Mesh) {
        let Some(skin) = mesh.skin_deformers.first() else { return };
        // What no bone holds stays with the node of the mesh, which comes after the bones.
        let own = skin.clusters.len() as u16;
        out.influences = Influences::new(points.len());
        for (vertex, point) in points.iter().enumerate() {
            let entry = skin.vertices.get(*point as usize);
            let range = entry.map_or(0..0, |vertex| {
                let first = vertex.weight_begin as usize;
                first..first + vertex.num_weights as usize
            });
            match skin.weights.get(range).unwrap_or_default() {
                [] => out.influences.push([(own, 1.0)]),
                weights => {
                    let weights = weights.iter().map(|w| (w.cluster_index as u16, w.weight as f32));
                    out.influences.push(weights)
                }
            };
            let dual = match skin.skinning_method {
                ufbx::SkinningMethod::DualQuaternion => true,
                ufbx::SkinningMethod::BlendedDqLinear => entry.is_some_and(|v| v.dq_weight > 0.5),
                ufbx::SkinningMethod::Rigid | ufbx::SkinningMethod::Linear => false,
            };
            if dual {
                out.dual.push(vertex as u32);
            }
        }
        if skin.skinning_method == ufbx::SkinningMethod::BlendedDqLinear {
            self.lose(
                LossKind::Changed,
                "skinning between two methods",
                "Every vertex uses the one that is nearer.",
                "Nothing is needed for most models.",
            );
        }
        if mesh.skin_deformers.len() > 1 {
            self.lose(
                LossKind::Unread,
                "a second skin of one mesh",
                "Only the first one moves it.",
                "Join the skins before the export.",
            );
        }
    }

    fn skin(&mut self, mesh: &ufbx::Mesh, node: &ufbx::Node) -> Result<Option<usize>> {
        let Some(skin) = mesh.skin_deformers.first() else { return Ok(None) };
        let count = skin.clusters.len();
        if count >= usize::from(u16::MAX) {
            return Err(Error::TooLarge(format!("{}: {count} bones in a skin", self.source.name)));
        }
        self.source.spend_on::<(usize, Affine3A)>(count + 1, 0, "a skin")?;
        let mut out = Skin::default();
        let mut tie = |bone: &ufbx::Node, bind| {
            let bone = index(bone).ok_or_else(|| Error::Damaged {
                format: self.format,
                what: "a skin follows the scene itself".into(),
                at: None,
            })?;
            out.joints.push(bone);
            out.inverse_bind.push(self.space.affine(bind));
            Ok::<_, Error>(())
        };
        for cluster in &skin.clusters {
            match &cluster.bone_node {
                Some(bone) => tie(bone, affine(&cluster.geometry_to_bone))?,
                None => tie(node, Affine3A::IDENTITY)?,
            }
        }
        tie(node, Affine3A::IDENTITY)?;
        self.model.skins.push(out);
        Ok(Some(self.model.skins.len() - 1))
    }

    /// Shapes for each version of a mesh, and the morphs that control them.
    fn shapes(&mut self, mesh: &ufbx::Mesh, versions: &[Version]) -> Result<()> {
        // For each version, the vertices of each control point.
        let mut copies = Vec::new();
        for version in versions {
            let (count, more) = (mesh.num_vertices, version.points.len());
            self.source.spend_on::<Vec<u32>>(count, 0, "vertices of a mesh")?;
            self.source.spend_on::<u32>(more, 8, "vertices of a mesh")?;
            let mut of = vec![Vec::new(); count];
            for (vertex, point) in version.points.iter().enumerate() {
                of[*point as usize].push(vertex as u32);
            }
            copies.push(of);
        }
        for channel in mesh.blend_deformers.iter().flat_map(|deformer| &deformer.channels) {
            let Some(shape) = &channel.target_shape else { continue };
            if channel.keyframes.len() > 1 {
                self.lose(
                    LossKind::Changed,
                    "shapes on the way to another shape",
                    "The mesh goes to the last one in a straight line.",
                    "Export each of them as a morph.",
                );
            }
            let mut shapes = Vec::new();
            for (version, of) in versions.iter().zip(&copies) {
                let count = version.placements.len();
                self.source.spend_on::<(usize, usize)>(count, 0, "a morph")?;
                let shape = self.shape(channel, shape, of)?;
                let to = &mut self.model.meshes[version.mesh].shapes;
                to.push(shape);
                shapes.extend(version.placements.iter().map(|p| (*p, to.len() - 1)));
            }
            self.source.spend_on::<Morph>(1, names::LONGEST, "a morph")?;
            self.morphs.insert(channel.element.typed_id, self.model.morphs.len());
            self.model.morphs.push(Morph {
                name: name(&channel.element),
                other_name: String::new(),
                panel: Panel::Other,
                rest: channel.weight as f32,
                effect: MorphEffect::Shapes(shapes),
            });
        }
        Ok(())
    }

    /// `of` has the vertices of each control point.
    fn shape(
        &self,
        channel: &ufbx::BlendChannel,
        shape: &ufbx::BlendShape,
        of: &[Vec<u32>],
    ) -> Result<Shape> {
        // Any number of channels may name the same shape.
        self.source.spend(shape.offset_vertices.len() as u64 * 16, "a shape")?;
        let copies = |point: &u32| of.get(*point as usize).map_or(&[][..], Vec::as_slice);
        let count = shape.offset_vertices.iter().map(|point| copies(point).len()).sum();
        self.source.spend_on::<[f32; 8]>(count, names::LONGEST, "a shape")?;
        let mut out = Shape { name: name(&channel.element), ..Shape::default() };
        let turns = shape.normal_offsets.iter().any(|normal| vec3(normal) != Vec3::ZERO);
        for (n, point) in shape.offset_vertices.iter().enumerate() {
            out.vertices.extend(copies(point));
            let offset = shape.position_offsets.get(n).map_or(Vec3::ZERO, vec3);
            out.positions.resize(out.vertices.len(), self.space.point(offset).into());
            if turns {
                let turn = shape.normal_offsets.get(n).map_or(Vec3::ZERO, vec3);
                out.normals.resize(out.vertices.len(), self.space.direction(turn).into());
            }
        }
        Ok(out)
    }

    fn clips(&mut self) -> Result<()> {
        let rate = self.scene.settings.frames_per_second as f32;
        for stack in &self.scene.anim_stacks {
            let range = range(self.scene, stack);
            let mut clip = Clip {
                name: name(&stack.element),
                start: range[0] as f32,
                end: range[1] as f32,
                rate: (rate.is_finite() && rate > 0.0).then_some(rate),
                ..Clip::default()
            };
            let mut nodes: HashMap<u32, Moved> = HashMap::new();
            for prop in stack.layers.iter().flat_map(|layer| &*layer.anim_props) {
                self.source.spend_on::<(Track, Moved, WeightTrack)>(1, 0, "a motion")?;
                self.prop(prop, &mut nodes, &mut clip)?;
            }
            let mut nodes: Vec<(u32, Moved)> = nodes.into_iter().collect();
            nodes.sort_unstable_by_key(|(id, _)| *id);
            for (id, moved) in nodes {
                let node: &ufbx::Node = &self.scene.nodes[id as usize];
                let Some(index) = index(node) else { continue };
                if separable(node, &moved) {
                    clip.tracks.push(self.track(node, index, &moved)?);
                } else {
                    clip.tracks.extend(self.sampled(stack, range, node, index)?);
                }
            }
            self.model.clips.push(clip);
        }
        Ok(())
    }

    fn prop(
        &mut self,
        prop: &'a ufbx::AnimProp,
        nodes: &mut HashMap<u32, Moved<'a>>,
        clip: &mut Clip,
    ) -> Result<()> {
        if let Some(channel) = ufbx::as_blend_channel(&prop.element) {
            let morph = self.morphs.get(&channel.element.typed_id);
            if let (Some(morph), Some(curve)) = (morph, &prop.anim_value.curves[0]) {
                let curve = self.curve(curve, 0.01)?;
                clip.weights.push(WeightTrack { morph: *morph, curve });
            }
            return Ok(());
        }
        let Some(node) = ufbx::as_node(&prop.element) else {
            self.lose(
                LossKind::Unread,
                format_args!("a motion of `{}`", &*prop.prop_name),
                "It stays as it is at rest.",
                "Animate a morph or a bone instead.",
            );
            return Ok(());
        };
        let slot = match &*prop.prop_name {
            "Lcl Translation" => Some(0),
            "Lcl Rotation" => Some(1),
            "Lcl Scaling" => Some(2),
            // Pivots and the like also change where the node is.
            name if name.contains("Pivot")
                || name.contains("Rotation")
                || name.contains("Offset") =>
            {
                None
            }
            name => {
                self.lose(
                    LossKind::Unread,
                    format_args!("a motion of `{name}` of nodes"),
                    "It stays as it is at rest.",
                    "Scale nodes down to hide them.",
                );
                return Ok(());
            }
        };
        let moved = nodes.entry(node.element.typed_id).or_default();
        // A second value for the same thing comes from another layer.
        moved.more |=
            slot.is_none_or(|slot| moved.values[slot].replace(&prop.anim_value).is_some());
        Ok(())
    }

    fn axes(&self, value: &ufbx::AnimValue, to: impl Fn(usize) -> Axis) -> Result<[Curve<f32>; 3]> {
        let mut out: [Curve<f32>; 3] = Default::default();
        let still = [value.default_value.x, value.default_value.y, value.default_value.z];
        for (file, (curve, still)) in value.curves.iter().zip(still).enumerate() {
            let (engine, factor) = to(file);
            out[engine] = match curve {
                Some(curve) if !curve.keyframes.is_empty() => self.curve(curve, factor)?,
                _ => Curve::constant(still as f32 * factor),
            };
        }
        Ok(out)
    }

    fn track(&self, node: &ufbx::Node, index: usize, moved: &Moved) -> Result<Track> {
        let space = self.space;
        let mut track = Track { node: index, ..Track::default() };
        if let Some(value) = moved.values[0] {
            let mut curves = self.axes(value, |file| {
                let (engine, sign) = space.axis(file);
                (engine, sign * space.scale)
            })?;
            // Offsets of the pivots, which do not change.
            let own = space.point(property(node, "Lcl Translation").into());
            let more = self.model.nodes[index].rest.translation - own;
            for (curve, more) in curves.iter_mut().zip(more.to_array()) {
                if more.abs() > 1e-6 {
                    curve.values.iter_mut().for_each(|v| *v += more);
                }
            }
            track.translation = Some(Vector::Axes(curves));
        }
        if let Some(value) = moved.values[1] {
            let axes = self.axes(value, |file| {
                let (engine, sign) = space.turning_axis(file);
                (engine, sign.to_radians())
            })?;
            let turned = |name: &str| {
                let angles = property(node, name).map(f32::to_radians);
                space.rotation(crate::clip::turn([0, 1, 2], angles))
            };
            let (mut order, mut outer, mut inner) = ([0, 1, 2], Quat::IDENTITY, Quat::IDENTITY);
            if node.use_rotation_space {
                order = match node.rotation_order {
                    ufbx::RotationOrder::Xyz | ufbx::RotationOrder::Spheric => [0, 1, 2],
                    ufbx::RotationOrder::Xzy => [0, 2, 1],
                    ufbx::RotationOrder::Yzx => [1, 2, 0],
                    ufbx::RotationOrder::Yxz => [1, 0, 2],
                    ufbx::RotationOrder::Zxy => [2, 0, 1],
                    ufbx::RotationOrder::Zyx => [2, 1, 0],
                };
                (outer, inner) = (turned("PreRotation"), turned("PostRotation").inverse());
            }
            let order = order.map(|file| space.axis(file).0);
            track.rotation = Some(Turn::Angles(Box::new(Angles { order, axes, outer, inner })));
        }
        if let Some(value) = moved.values[2] {
            track.scale = Some(Vector::Axes(self.axes(value, |file| (space.axis(file).0, 1.0))?));
        }
        Ok(track)
    }

    /// The motion of a node at many times. Nothing if there are too many layers for that.
    fn sampled(
        &mut self,
        stack: &ufbx::AnimStack,
        [start, end]: [f64; 2],
        node: &ufbx::Node,
        index: usize,
    ) -> Result<Option<Track>> {
        let count = ((end - start) * SAMPLES).ceil().min(1e9) as usize + 1;
        // Every sample goes through every layer.
        let layers = (count as u64).saturating_mul(stack.layers.len().saturating_sub(1) as u64);
        let Some(left) = self.layers.checked_sub(layers) else {
            self.layers = 0;
            self.lose(
                LossKind::Unread,
                "motion of nodes in more layers than can be worked out",
                "They stay at rest.",
                "Bake the motion into one layer before the export.",
            );
            return Ok(None);
        };
        self.layers = left;
        self.source.spend_on::<(f32, Transform)>(count, 24, "a motion that is sampled")?;
        self.lose(
            LossKind::Changed,
            "motion of nodes with pivots, with scale that children ignore, or in several layers",
            "It has 60 keys for each second instead of the curves of the file.",
            "Bake the motion before the export to choose the keys yourself.",
        );
        let mut times = Vec::with_capacity(count);
        let (mut places, mut turns, mut scales) = (Vec::new(), Vec::new(), Vec::new());
        for n in 0..count {
            let time = (start + n as f64 / SAMPLES).min(end);
            let local = ufbx::evaluate_transform(&stack.anim, node, time);
            times.push(time as f32);
            places.push(self.space.point(vec3(&local.translation)));
            turns.push(self.space.rotation(quat(&local.rotation)));
            scales.push(self.space.factors(vec3(&local.scale)));
        }
        let shape = || CurveShape::Linear;
        let vector = |values| {
            Some(Vector::Whole(Curve { times: times.clone(), values, shape: CurveShape::Linear }))
        };
        Ok(Some(Track {
            node: index,
            translation: vector(places),
            scale: vector(scales),
            rotation: Some(Turn::Whole(Curve {
                times: times.clone(),
                values: turns,
                shape: shape(),
            })),
        }))
    }

    fn curve(&self, curve: &ufbx::AnimCurve, factor: f32) -> Result<Curve<f32>> {
        let keys = &*curve.keyframes;
        self.source.spend_on::<(f32, f32, Handles<f32>)>(keys.len(), 0, "keys")?;
        // How a key goes on to the next one, so that of the last key does not matter.
        let all = |kind| keys.iter().rev().skip(1).all(|key| key.interpolation == kind);
        let shape = if all(Interpolation::Linear) {
            CurveShape::Linear
        } else if all(Interpolation::ConstantPrev) {
            CurveShape::Step
        } else {
            let handles = keys.iter().map(|key| Handles {
                before: (-key.left.dx, -key.left.dy * factor),
                after: (key.right.dx, key.right.dy * factor),
                span: match key.interpolation {
                    Interpolation::ConstantPrev => Span::Step,
                    Interpolation::ConstantNext => Span::Early,
                    Interpolation::Linear => Span::Linear,
                    Interpolation::Cubic => Span::Cubic,
                },
            });
            CurveShape::Handles(handles.collect())
        };
        Ok(Curve {
            times: keys.iter().map(|key| key.time as f32).collect(),
            values: keys.iter().map(|key| key.value as f32 * factor).collect(),
            shape,
        })
    }

    fn unread(&mut self) {
        let scene = self.scene;
        let goes_on = |e: &ufbx::Extrapolation| e.mode != ufbx::ExtrapolationMode::Constant;
        let endless = scene
            .anim_curves
            .iter()
            .filter(|c| goes_on(&c.pre_extrapolation) || goes_on(&c.post_extrapolation))
            .count();
        let curves =
            scene.nurbs_curves.len() + scene.nurbs_surfaces.len() + scene.line_curves.len();
        for (count, what, effect, remedy) in [
            (scene.lights.len(), "lights", "They are missing.", "Place them in the scene."),
            (
                scene.cameras.len(),
                "cameras",
                "The file's own views are not available.",
                "Nothing is needed for a model.",
            ),
            (
                curves,
                "curves and curved surfaces",
                "They are not drawn.",
                "Turn them into meshes before the export.",
            ),
            (
                scene.constraints.len(),
                "constraints",
                "Only the baked motion is there.",
                "Bake the motion before the export.",
            ),
            (
                scene.characters.len(),
                "descriptions of a human skeleton",
                "The bones are known by their names only.",
                "Name bones in the animation file.",
            ),
            (
                scene.audio_clips.len(),
                "sounds",
                "They are missing.",
                "Add them to the mod as files.",
            ),
            (
                scene.lod_groups.len(),
                "groups of coarser versions",
                "All versions are there at once.",
                "Export the coarser versions as files.",
            ),
            (
                endless,
                "curves that go on by a rule after their last key",
                "They stay at the last value.",
                "Play the motion in a loop.",
            ),
        ] {
            if count > 0 {
                self.lose(LossKind::Unread, format_args!("{count} {what}"), effect, remedy);
            }
        }
    }
}

/// When a motion starts and ends: what the file says, or else its first and its last key.
fn range(scene: &ufbx::Scene, stack: &ufbx::AnimStack) -> [f64; 2] {
    // Files leave out a start at zero, and then ufbx does not look for the end.
    let second = scene.metadata.ktime_second.max(1) as f64;
    let time = |name| stack.element.props.find_prop(name).map(|p| p.value_int as f64 / second);
    for (start, end) in [("LocalStart", "LocalStop"), ("ReferenceStart", "ReferenceStop")] {
        let (start, end) = (time(start).unwrap_or(0.0), time(end).unwrap_or(0.0));
        if start < end {
            return [start, end];
        }
    }
    let props = stack.layers.iter().flat_map(|layer| &*layer.anim_props);
    let curves = props.flat_map(|prop| prop.anim_value.curves.iter().flatten());
    let keys = curves
        .filter(|curve| !curve.keyframes.is_empty())
        .fold([f64::MAX, f64::MIN], |[a, b], c| [a.min(c.min_time), b.max(c.max_time)]);
    if keys[0] <= keys[1] { keys } else { [0.0; 2] }
}

/// Whether translation, rotation and scale can be told apart in the way that the engine puts them
/// together. A pivot adds a translation that changes with the rotation.
fn separable(node: &ufbx::Node, moved: &Moved) -> bool {
    let turns = moved.values[1].is_some() || moved.values[2].is_some();
    let pivots = ["RotationPivot", "ScalingPivot", "ScalingOffset"];
    let pivot = pivots.iter().any(|name| property(node, name) != [0.0; 3]);
    // Scale that does not go on to the children is held by a node of its own.
    let helpers =
        |parent: &ufbx::Node| parent.scale_helper.is_some() || parent.inherit_scale_node.is_some();
    let plain = !node.has_adjust_transform && !node.parent.as_ref().is_some_and(|p| helpers(p));
    plain && !moved.more && !(turns && pivot)
}

/// A transform of texture coordinates whose v goes up, for those whose v goes down.
fn downwards(m: &ufbx::Matrix) -> UvTransform {
    let [xx, xy, x] = [m.m00, -m.m01, m.m03 + m.m01].map(|v| v as f32);
    let [yx, yy, y] = [-m.m10, m.m11, 1.0 - m.m13 - m.m11].map(|v| v as f32);
    let rotation = (-yx).atan2(xx);
    let (sin, cos) = rotation.sin_cos();
    UvTransform {
        scale: Vec2::new(xx * cos - yx * sin, xy * sin + yy * cos),
        rotation,
        offset: Vec2::new(x, y),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_texture_transform_moves_the_same_texel() {
        let turn = 0.4f64;
        let m = ufbx::Matrix {
            m00: 2.0 * turn.cos(),
            m10: 2.0 * turn.sin(),
            m01: -3.0 * turn.sin(),
            m11: 3.0 * turn.cos(),
            m03: 0.25,
            m13: -0.5,
            ..Default::default()
        };
        let (u, v) = (0.3f64, 0.8f64);
        let there = [m.m00 * u + m.m01 * v + m.m03, m.m10 * u + m.m11 * v + m.m13];
        let here = downwards(&m).apply(Vec2::new(u as f32, 1.0 - v as f32));
        assert!((here - Vec2::new(there[0] as f32, 1.0 - there[1] as f32)).length() < 1e-5);
    }
}
