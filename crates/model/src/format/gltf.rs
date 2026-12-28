//! glTF 2.0 and GLB, after the specification and the extension registry of Khronos:
//! <https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html>.

mod data;
mod json;

use crate::{
    AlphaMode, Certainty, Clip, Curve, CurveShape, Error, Filter, Finish, Image, ImageData,
    Influences, LossKind, Losses, Material, Mesh, Model, Morph, MorphEffect, Node, NormalMap,
    Panel, Placement, Reader, Result, Shape, Skin, Source, Space, Surface, Texture, TextureRef,
    Track, Transform, Turn, UvTransform, Vector, WeightTrack, Wrap, names,
};
use data::Data;
use glam::{Affine3A, Mat4, Quat, Vec2, Vec3, Vec4};
use json::Root;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::Arc,
};

const SPACE: Space = Space::GLTF;

pub struct Gltf;

fn damaged(what: impl Into<String>) -> Error {
    Error::Damaged { format: "glTF", what: what.into(), at: None }
}

impl Reader for Gltf {
    fn name(&self) -> &str {
        "glTF"
    }

    fn extensions(&self) -> &[&str] {
        &["glb", "gltf", "vrm"]
    }

    fn recognize(&self, source: &Source) -> Certainty {
        if source.bytes.starts_with(b"glTF") {
            return Certainty::Yes;
        }
        let start =
            source.bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(source.bytes).trim_ascii_start();
        let named = |key: &[u8]| start.windows(key.len()).any(|w| w == key);
        if start.first() == Some(&b'{') && named(b"\"asset\"") {
            Certainty::Yes
        } else {
            Certainty::No
        }
    }

    fn read(&self, source: &Source) -> Result<Model> {
        let mut losses = Losses::default();
        let (json, binary) = split(source.bytes, &mut losses)?;
        // `{}` takes two bytes in the file, and an empty name or a number not many more.
        let objects = json.iter().filter(|byte| **byte == b'{').count();
        source.spend_on::<u8>(objects, json::LARGEST, "the JSON part")?;
        source.spend_on::<u64>(json.len(), 0, "the JSON part")?;
        let root: Root = serde_json::from_slice(json)
            .map_err(|error| damaged(format!("the JSON part: {error}")))?;
        if !root.asset.version.starts_with("2.") {
            return Err(damaged(format!(
                "version `{}`; only version 2 is known. Convert the file with a current program",
                root.asset.version
            )));
        }
        if root.nodes.len() > source.limits.nodes {
            return Err(Error::TooLarge(format!("{}: {} nodes", source.name, root.nodes.len())));
        }
        let data = Data::new(source, &root, binary);
        Build {
            root: &root,
            data: &data,
            model: Model { losses, ..Model::default() },
            images: Vec::new(),
            targets: root.meshes.iter().map(json::Mesh::targets).collect(),
            meshes: Vec::new(),
        }
        .build()
    }
}

/// The JSON and the binary part of either kind of file.
fn split<'a>(bytes: &'a [u8], losses: &mut Losses) -> Result<(&'a [u8], Option<&'a [u8]>)> {
    if !bytes.starts_with(b"glTF") {
        return Ok((bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes), None));
    }
    let word = |at: usize| {
        let b = bytes.get(at..at + 4).ok_or_else(|| damaged("the file ends in its header"))?;
        Ok::<_, Error>(u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
    };
    if word(4)? != 2 {
        return Err(damaged(format!("GLB version {}; only version 2 is known", word(4)?)));
    }
    if word(8)? != bytes.len() {
        losses.add(
            LossKind::Repaired,
            "a file length that is not the length in the header",
            "It does not matter as long as every part is whole.",
            "Export the file again.",
        );
    }
    let (mut json, mut binary, mut at) = (None, None, 12);
    while at + 8 <= bytes.len() {
        let (length, kind) = (word(at)?, word(at + 4)?);
        let part = (at + 8).checked_add(length).and_then(|end| bytes.get(at + 8..end)).ok_or_else(
            || damaged(format!("a part of {length} bytes goes beyond the end of the file")),
        )?;
        match kind {
            0x4e4f_534a if json.is_none() => json = Some(part),
            0x004e_4942 if binary.is_none() => binary = Some(part),
            0x4e4f_534a | 0x004e_4942 => return Err(damaged("a part comes twice")),
            kind => losses.add(
                LossKind::Unread,
                format_args!("a part of the unknown kind {kind:#x}"),
                "This version does not know what it does.",
                "Compare the picture with the program that made the file.",
            ),
        }
        at += 8 + length.next_multiple_of(4);
    }
    Ok((json.ok_or_else(|| damaged("there is no JSON part"))?, binary))
}

struct Build<'a> {
    root: &'a Root,
    data: &'a Data<'a>,
    model: Model,
    /// For each image of the file, that of the model.
    images: Vec<usize>,
    /// For each mesh of the file, how many morphs every node with it has.
    targets: Vec<usize>,
    /// For each mesh of the file, those of the model.
    meshes: Vec<Option<Vec<usize>>>,
}

impl Build<'_> {
    fn build(mut self) -> Result<Model> {
        self.extensions()?;
        self.model.about.copyright = self.root.asset.copyright.clone();
        self.model.about.generator = self.root.asset.generator.clone();
        self.images()?;
        self.materials();
        self.nodes()?;
        self.skins()?;
        let firsts = self.placements()?;
        self.animations(&firsts)?;
        Ok(self.model)
    }

    fn lose(&mut self, kind: LossKind, what: impl std::fmt::Display, effect: &str, remedy: &str) {
        self.model.losses.add(kind, what, effect, remedy);
    }

    fn extensions(&mut self) -> Result<()> {
        let root = self.root;
        let required: HashSet<&str> = root.extensions_required.iter().map(String::as_str).collect();
        let used: HashSet<&str> = root.extensions_used.iter().map(String::as_str).collect();
        // Those that are required have to be in the other list as well, but some files forget.
        let forgotten =
            root.extensions_required.iter().filter(|name| !used.contains(name.as_str()));
        for name in root.extensions_used.iter().chain(forgotten) {
            let (effect, remedy) = match name.as_str() {
                "KHR_draco_mesh_compression"
                | "EXT_meshopt_compression"
                | "KHR_meshopt_compression"
                | "KHR_mesh_quantization"
                | "KHR_texture_basisu"
                | "KHR_texture_transform"
                | "EXT_texture_webp"
                | "MSFT_texture_dds"
                | "KHR_materials_emissive_strength"
                | "KHR_materials_ior"
                | "KHR_materials_pbrSpecularGlossiness"
                | "KHR_materials_specular"
                | "KHR_materials_unlit" => continue,
                "EXT_texture_avif" => {
                    ("Textures use their PNG or JPEG version.", "Save the textures as PNG or WebP.")
                }
                "KHR_materials_transmission"
                | "KHR_materials_volume"
                | "KHR_materials_diffuse_transmission" => (
                    "Glass and liquids are as opaque as their colour says.",
                    "Lower the alpha of the material.",
                ),
                "KHR_materials_clearcoat" => {
                    ("The layer of varnish is missing.", "Lower the roughness of the material.")
                }
                "KHR_materials_sheen" => {
                    ("The soft shine of cloth is missing.", "Nothing is needed for most models.")
                }
                "KHR_materials_anisotropy"
                | "KHR_materials_iridescence"
                | "KHR_materials_dispersion" => (
                    "The surface reflects light evenly and in its own colour.",
                    "Nothing is needed for most models.",
                ),
                "KHR_materials_variants" => {
                    ("Only the first set of materials is there.", "Export one file for each set.")
                }
                "KHR_lights_punctual" | "EXT_lights_image_based" => {
                    ("The lights are missing.", "Place them in the scene.")
                }
                "EXT_mesh_gpu_instancing" => (
                    "Repeated meshes appear once.",
                    "Turn the instances into real objects before the export.",
                ),
                "KHR_animation_pointer" => {
                    ("Only nodes and morphs move.", "Animate a morph or a bone instead.")
                }
                "KHR_node_visibility" => {
                    ("Hidden nodes are shown.", "Delete them before the export.")
                }
                "MSFT_audio_emitter" | "KHR_audio" => {
                    ("The sounds are missing.", "Add them to the mod as files.")
                }
                "MSFT_lod" => {
                    ("Only the finest version is there.", "Export the coarser versions as files.")
                }
                "VRM" | "VRMC_vrm" => (
                    "The list of human bones and the expressions are missing.",
                    "Name bones and expressions in the animation file.",
                ),
                "VRMC_springBone" | "VRMC_node_constraint" => (
                    "Hair and clothes do not swing.",
                    "Name the bones that swing in the animation file.",
                ),
                "VRMC_materials_mtoon" => (
                    "Materials look like ordinary ones, without steps between light and shadow.",
                    "Set the toon ramp in the material.",
                ),
                name if required.contains(name) => {
                    return Err(Error::Unknown(format!(
                        "the file needs the glTF extension `{}`, which is not known",
                        names::short(name)
                    )));
                }
                _ => (
                    "This version does not know what it does.",
                    "Compare the picture with the program that made the file.",
                ),
            };
            self.model.losses.add(
                LossKind::Unread,
                format_args!("the extension {name}"),
                effect,
                remedy,
            );
        }
        for (count, what, effect) in [
            (root.cameras.len(), "cameras", "The file's own views are not available."),
            (
                root.scenes.len().saturating_sub(1),
                "further scenes",
                "Everything is read as one scene.",
            ),
        ] {
            if count > 0 {
                self.lose(
                    LossKind::Unread,
                    format_args!("{count} {what}"),
                    effect,
                    "Nothing is needed for a model.",
                );
            }
        }
        Ok(())
    }

    fn images(&mut self) -> Result<()> {
        let (root, data) = (self.root, self.data);
        // Files name the same image more than once.
        let mut known = HashMap::new();
        for (n, image) in root.images.iter().enumerate() {
            let place = (image.uri.as_deref(), image.buffer_view);
            if let Some(same) = known.get(&place) {
                self.images.push(*same);
                continue;
            }
            known.insert(place, self.model.images.len());
            self.images.push(self.model.images.len());
            let bytes = match place {
                (Some(uri), _) => data.uri(uri)?,
                (None, Some(view)) => {
                    let bytes = data.view(view)?;
                    data.source.spend(bytes.len() as u64, "an image")?;
                    Ok(Arc::from(bytes))
                }
                (None, None) => Err("it names no file".into()),
            };
            let shown = image.uri.as_deref().filter(|uri| !uri.starts_with("data:"));
            let mut name = match shown {
                _ if !image.name.is_empty() => image.name.clone(),
                Some(uri) => uri.to_owned(),
                None => format!("image {n}"),
            };
            names::shorten(&mut name);
            let bytes = match bytes {
                Ok(bytes) => ImageData::Encoded(bytes),
                Err(why) => {
                    self.lose(
                        LossKind::Missing,
                        format_args!("the image `{name}` ({why})"),
                        "The surface has its plain colour.",
                        "Put the image next to the model, or export as GLB with images inside.",
                    );
                    ImageData::Missing(shown.unwrap_or_default().to_owned())
                }
            };
            self.model.images.push(Image { name, data: bytes });
        }
        let mut strange = false;
        for texture in &root.textures {
            let sampler =
                texture.sampler.and_then(|s| root.samplers.get(s)).copied().unwrap_or_default();
            let mut wrap = |mode: Option<u32>| match mode {
                Some(33071) => Wrap::Clamp,
                Some(33648) => Wrap::Mirror,
                mode => {
                    strange |= mode.is_some_and(|mode| mode != 10497);
                    Wrap::Repeat
                }
            };
            let image =
                texture.image().and_then(|n| self.images.get(n)).copied().unwrap_or_else(|| {
                    self.model.images.push(Image {
                        name: "no image".into(),
                        data: ImageData::Missing(String::new()),
                    });
                    self.model.images.len() - 1
                });
            self.model.textures.push(Texture {
                image,
                wrap: [wrap(sampler.wrap_s), wrap(sampler.wrap_t)],
                filter: if sampler.mag_filter == Some(9728) {
                    Filter::Nearest
                } else {
                    Filter::Smooth
                },
            });
        }
        if strange {
            self.lose(
                LossKind::Repaired,
                "an unknown way for a texture to go on beyond its edge",
                "The texture repeats.",
                "Export the file again.",
            );
        }
        Ok(())
    }

    fn materials(&mut self) {
        for material in &self.root.materials {
            let extensions = &material.extensions;
            let ior = extensions.ior.map_or(1.5, |e| e.ior);
            let mut reflectance = Vec3::splat(((ior - 1.0) / (ior + 1.0)).powi(2));
            if let Some(specular) = &extensions.specular {
                let color = Vec3::from(specular.specular_color_factor);
                reflectance = (reflectance * color).min(Vec3::ONE) * specular.specular_factor;
                if specular.specular_texture.is_some() || specular.specular_color_texture.is_some()
                {
                    self.model.losses.add(
                        LossKind::Unread,
                        "textures of KHR_materials_specular",
                        "Surfaces that are no metal reflect evenly.",
                        "Put the difference into the roughness texture.",
                    );
                }
            }
            let metal = &material.pbr_metallic_roughness;
            let (color, texture, finish) = match &extensions.specular_glossiness {
                Some(gloss) => (
                    gloss.diffuse_factor,
                    gloss.diffuse_texture.as_ref(),
                    Finish::Gloss {
                        specular: gloss.specular_factor.into(),
                        glossiness: gloss.glossiness_factor,
                        texture: gloss.specular_glossiness_texture.as_ref().map(reference),
                    },
                ),
                None => (
                    metal.base_color_factor,
                    metal.base_color_texture.as_ref(),
                    Finish::Metal {
                        metallic: metal.metallic_factor,
                        roughness: metal.roughness_factor,
                        texture: metal.metallic_roughness_texture.as_ref().map(reference),
                        reflectance,
                    },
                ),
            };
            let strength = extensions.emissive_strength.map_or(1.0, |e| e.emissive_strength);
            self.model.materials.push(Material {
                name: material.name.clone(),
                color: color.into(),
                texture: texture.map(reference),
                finish,
                normal: material.normal_texture.as_ref().map(|texture| NormalMap {
                    texture: reference(texture),
                    strength: texture.scale,
                    green_up: true,
                }),
                occlusion: material.occlusion_texture.as_ref().map(|t| (reference(t), t.strength)),
                emission: Vec3::from(material.emissive_factor) * strength,
                emission_texture: material.emissive_texture.as_ref().map(reference),
                alpha: match material.alpha_mode.as_deref() {
                    Some("MASK") => AlphaMode::Mask(material.alpha_cutoff),
                    Some("BLEND") => AlphaMode::Blend,
                    Some("OPAQUE") | None => AlphaMode::Opaque,
                    Some(mode) => {
                        self.model.losses.add(
                            LossKind::Repaired,
                            format_args!("the unknown kind of transparency `{mode}`"),
                            "The surface is opaque.",
                            "Export the file again.",
                        );
                        AlphaMode::Opaque
                    }
                },
                two_sided: material.double_sided,
                unlit: extensions.unlit.is_some(),
                ..Material::default()
            });
        }
    }

    fn nodes(&mut self) -> Result<()> {
        for node in &self.root.nodes {
            let rest = match node.matrix {
                Some(matrix) => {
                    let matrix = Mat4::from_cols_array(&matrix);
                    let (scale, rotation, translation) = matrix.to_scale_rotation_translation();
                    let parts = Mat4::from_scale_rotation_translation(scale, rotation, translation);
                    let largest =
                        matrix.to_cols_array().iter().fold(1e-6f32, |m, v| m.max(v.abs()));
                    if !parts.abs_diff_eq(matrix, largest * 1e-3) {
                        self.model.losses.add(
                            LossKind::Changed,
                            format_args!("the slanted axes of the node `{}`", node.name),
                            "They are at right angles now.",
                            "Apply the transforms before the export.",
                        );
                    }
                    Transform { translation, rotation, scale }
                }
                None => Transform {
                    translation: node.translation.map_or(Vec3::ZERO, Vec3::from),
                    rotation: node.rotation.map_or(Quat::IDENTITY, Quat::from_array),
                    scale: node.scale.map_or(Vec3::ONE, Vec3::from),
                },
            };
            self.model.nodes.push(Node {
                name: node.name.clone(),
                rest: Transform {
                    translation: SPACE.point(rest.translation),
                    rotation: SPACE.rotation(rest.rotation),
                    scale: SPACE.factors(rest.scale),
                },
                ..Node::default()
            });
        }
        for (parent, node) in self.root.nodes.iter().enumerate() {
            for child in &node.children {
                let child = self.model.nodes.get_mut(*child).ok_or_else(|| {
                    damaged(format!("node {parent} has a child that does not exist"))
                })?;
                child.parent = Some(parent);
            }
        }
        Ok(())
    }

    fn skins(&mut self) -> Result<()> {
        for skin in &self.root.skins {
            let count = skin.joints.len();
            self.data.source.spend_on::<Affine3A>(count, size_of::<usize>(), "a skin")?;
            let mut inverse_bind = vec![Affine3A::IDENTITY; count];
            if let Some(accessor) = skin.inverse_bind_matrices {
                let matrices = self.data.rows::<16>(accessor)?;
                if matrices.len() < count {
                    return Err(damaged("a skin has fewer matrices than joints"));
                }
                for (bind, matrix) in inverse_bind.iter_mut().zip(matrices) {
                    *bind = SPACE.affine(Affine3A::from_mat4(Mat4::from_cols_array(&matrix)));
                }
            }
            self.model.skins.push(Skin { joints: skin.joints.clone(), inverse_bind });
        }
        Ok(())
    }

    /// Meshes and where they are. For each node, the first of its morphs.
    fn placements(&mut self) -> Result<Vec<Option<usize>>> {
        self.meshes = vec![None; self.root.meshes.len()];
        let mut firsts = vec![None; self.root.nodes.len()];
        for (n, node) in self.root.nodes.iter().enumerate() {
            let Some(mesh) = node.mesh else { continue };
            let gltf = self
                .root
                .meshes
                .get(mesh)
                .ok_or_else(|| damaged(format!("node {n} has a mesh that does not exist")))?;
            let meshes = match &self.meshes[mesh] {
                Some(meshes) => meshes.clone(),
                None => {
                    let meshes = self.mesh(gltf)?;
                    self.meshes[mesh] = Some(meshes.clone());
                    meshes
                }
            };
            let first = self.model.placements.len();
            let targets = self.targets[mesh];
            let shapes = meshes.len() * size_of::<(usize, usize)>();
            let source = self.data.source;
            source.spend_on::<Placement>(meshes.len(), size_of::<usize>(), "meshes of a node")?;
            source.spend_on::<Morph>(targets, names::LONGEST + shapes, "morphs of a node")?;
            for mesh in meshes {
                self.model.placements.push(Placement { mesh, node: Some(n), skin: node.skin });
            }
            if targets > 0 {
                firsts[n] = Some(self.model.morphs.len());
            }
            let weights = node.weights.as_ref().unwrap_or(&gltf.weights);
            for target in 0..targets {
                let shapes = (first..self.model.placements.len())
                    .filter(|p| {
                        self.model.meshes[self.model.placements[*p].mesh].shapes.len() > target
                    })
                    .map(|p| (p, target))
                    .collect();
                self.model.morphs.push(Morph {
                    name: gltf.target_name(target),
                    other_name: String::new(),
                    panel: Panel::Other,
                    rest: weights.get(target).copied().unwrap_or(0.0),
                    effect: MorphEffect::Shapes(shapes),
                });
            }
        }
        let unused = self.meshes.iter().filter(|meshes| meshes.is_none()).count();
        if unused > 0 {
            self.lose(
                LossKind::Unread,
                format_args!("{unused} meshes that no node shows"),
                "Nothing is missing from the picture.",
                "Delete them before the export.",
            );
        }
        Ok(firsts)
    }

    /// Joins primitives that share their vertices.
    fn mesh(&mut self, gltf: &json::Mesh) -> Result<Vec<usize>> {
        let mut meshes = Vec::new();
        let mut known = HashMap::new();
        for primitive in &gltf.primitives {
            let vertices = (&primitive.attributes, &primitive.targets);
            let same = known.get(&vertices).filter(|_| primitive.extensions.draco.is_none());
            let index = match same {
                Some(index) => *index,
                None => {
                    let mut mesh = self.vertices(gltf, primitive)?;
                    mesh.name = gltf.name.clone();
                    self.model.meshes.push(mesh);
                    let index = self.model.meshes.len() - 1;
                    meshes.push(index);
                    if primitive.extensions.draco.is_none() {
                        known.insert(vertices, index);
                    }
                    index
                }
            };
            if primitive.extensions.draco.is_some() {
                continue;
            }
            let count = self.model.meshes[index].positions.len();
            let indices = match primitive.indices {
                Some(accessor) => self.data.indices(accessor)?,
                None => {
                    self.data.source.spend_on::<u32>(count, 0, "a list of all vertices")?;
                    (0..count as u32).collect()
                }
            };
            if matches!(primitive.mode, Some(5 | 6)) {
                self.data.source.spend_on::<[u32; 3]>(indices.len(), 0, "triangles of a strip")?;
            }
            // Once more for the list that they are added to.
            self.data.source.spend_on::<u32>(indices.len(), 0, "triangles")?;
            let Some(triangles) = triangles(primitive.mode, indices)? else {
                self.lose(
                    LossKind::Unread,
                    "points and lines",
                    "They are not drawn.",
                    "Give them thickness as triangles.",
                );
                continue;
            };
            self.surface(index, triangles, primitive.material);
        }
        for index in &meshes {
            let mesh = &mut self.model.meshes[*index];
            mesh.convert(&SPACE);
            if mesh.normals.is_empty() && !mesh.indices.is_empty() {
                if mesh.indices.iter().any(|i| *i as usize >= mesh.positions.len()) {
                    return Err(damaged(format!(
                        "the mesh `{}` has a corner that does not exist",
                        mesh.name
                    )));
                }
                self.data.source.spend(mesh.picked_size(&mesh.indices), "flat normals")?;
                mesh.flat_normals();
                self.model.losses.add(
                    LossKind::Changed,
                    format_args!("the mesh `{}` has no normals", mesh.name),
                    "It is faceted, as the format asks.",
                    "Export with normals for a smooth surface.",
                );
            }
        }
        Ok(meshes)
    }

    fn surface(&mut self, mesh: usize, triangles: Vec<u32>, material: Option<usize>) {
        let mesh = &mut self.model.meshes[mesh];
        mesh.surfaces.push(Surface {
            first: mesh.indices.len() as u32,
            count: triangles.len() as u32,
            material,
        });
        mesh.indices.extend(triangles);
    }

    fn vertices(&mut self, gltf: &json::Mesh, primitive: &json::Primitive) -> Result<Mesh> {
        let data = self.data;
        let mut mesh = Mesh::default();
        // Draco holds some of the attributes, and all of the indices.
        let draco = primitive.extensions.draco.as_ref().map(|d| data.draco(d)).transpose()?;
        let rows = |name: &str| -> Result<Option<Vec<[f32; 4]>>> {
            let Some(accessor) = primitive.attributes.get(name) else { return Ok(None) };
            if let Some(values) =
                draco.as_ref().map(|d| d.rows(data, name, *accessor)).transpose()?.flatten()
            {
                return Ok(Some(values));
            }
            data.rows_of_4(*accessor).map(Some)
        };
        let three = |rows: Vec<[f32; 4]>| rows.into_iter().map(|[x, y, z, _]| [x, y, z]).collect();
        mesh.positions = rows("POSITION")?
            .map(three)
            .ok_or_else(|| damaged(format!("the mesh `{}` has no positions", gltf.name)))?;
        let count = mesh.positions.len();
        mesh.normals = rows("NORMAL")?.map(three).unwrap_or_default();
        // The format's third direction points up in the image, and the engine's down.
        mesh.tangents = rows("TANGENT")?.unwrap_or_default();
        mesh.tangents.iter_mut().for_each(|t| t[3] = -t[3]);
        while let Some(uvs) = rows(&format!("TEXCOORD_{}", mesh.uvs.len()))? {
            mesh.uvs.push(uvs.into_iter().map(|[u, v, ..]| [u, v]).collect());
        }
        mesh.colors = rows("COLOR_0")?.unwrap_or_default();
        let mut sets = Vec::new();
        while let (Some(joints), Some(weights)) =
            (rows(&format!("JOINTS_{}", sets.len()))?, rows(&format!("WEIGHTS_{}", sets.len()))?)
        {
            sets.push((joints, weights));
        }
        if !sets.is_empty() {
            if sets.iter().any(|(j, w)| j.len() != count || w.len() != count) {
                return Err(damaged(format!(
                    "the mesh `{}` has joints for some vertices only",
                    gltf.name
                )));
            }
            mesh.influences = Influences::new(count);
            let mut loose = 0;
            for vertex in 0..count {
                let all = sets.iter().flat_map(|(joints, weights)| {
                    (0..4).map(move |n| (joints[vertex][n] as u16, weights[vertex][n]))
                });
                loose += usize::from(!mesh.influences.push(all));
            }
            if loose > 0 {
                self.lose(
                    LossKind::Repaired,
                    format_args!("{loose} vertices without a weight in the mesh `{}`", gltf.name),
                    "They follow the first joint that they name.",
                    "Give them weights.",
                );
            }
        }
        for name in primitive.attributes.keys() {
            let known =
                ["POSITION", "NORMAL", "TANGENT", "COLOR_0", "TEXCOORD_", "JOINTS_", "WEIGHTS_"];
            if !known.iter().any(|k| name.starts_with(k)) {
                self.lose(
                    LossKind::Unread,
                    format_args!("the vertex data {name}"),
                    "Only a shader made for it can use it.",
                    "Put it into a further set of texture coordinates.",
                );
            }
        }
        for (n, target) in primitive.targets.iter().enumerate() {
            mesh.shapes.push(self.shape(target, gltf.target_name(n), count)?);
        }
        if let Some(draco) = draco {
            let (first, count) = (0, draco.indices.len() as u32);
            mesh.surfaces.push(Surface { first, count, material: primitive.material });
            mesh.indices = draco.indices;
        }
        Ok(mesh)
    }

    fn shape(
        &mut self,
        target: &BTreeMap<String, usize>,
        name: String,
        count: usize,
    ) -> Result<Shape> {
        let data = self.data;
        let rows = |name: &str| -> Result<Vec<[f32; 3]>> {
            let values =
                target.get(name).map(|a| data.rows::<3>(*a)).transpose()?.unwrap_or_default();
            if values.is_empty() || values.len() == count {
                Ok(values)
            } else {
                Err(damaged("a morph target has another number of vertices than its mesh"))
            }
        };
        let (positions, normals) = (rows("POSITION")?, rows("NORMAL")?);
        // Most vertices do not take part in an expression.
        let moves = |values: &[[f32; 3]], v: usize| values.get(v).is_some_and(|d| *d != [0.0; 3]);
        let vertices: Vec<u32> = (0..count)
            .filter(|v| moves(&positions, *v) || moves(&normals, *v))
            .map(|v| v as u32)
            .collect();
        let pick = |values: Vec<[f32; 3]>| {
            if values.is_empty() {
                values
            } else {
                vertices.iter().map(|v| values[*v as usize]).collect()
            }
        };
        let (positions, normals) = (pick(positions), pick(normals));
        if target.keys().any(|k| k.starts_with("TEXCOORD") || k.starts_with("COLOR")) {
            self.lose(
                LossKind::Unread,
                "colours and texture coordinates of morph targets",
                "Only positions and normals change.",
                "Use a second material or an animated texture.",
            );
        }
        Ok(Shape { name, vertices, positions, normals, uvs: None })
    }

    fn animations(&mut self, firsts: &[Option<usize>]) -> Result<()> {
        for (n, animation) in self.root.animations.iter().enumerate() {
            let mut clip = Clip {
                name: if animation.name.is_empty() {
                    format!("clip {n}")
                } else {
                    animation.name.clone()
                },
                start: f32::MAX,
                ..Clip::default()
            };
            let mut tracks: BTreeMap<usize, Track> = BTreeMap::new();
            for channel in &animation.channels {
                let sampler = animation.samplers.get(channel.sampler).ok_or_else(|| {
                    damaged(format!("the motion `{}` lacks a sampler", clip.name))
                })?;
                let Some(node) = channel.target.node else {
                    self.lose(
                        LossKind::Unread,
                        "a motion of something that is no node",
                        "It stays as it is at rest.",
                        "Animate a morph or a bone instead.",
                    );
                    continue;
                };
                let times: Vec<f32> =
                    self.data.rows::<1>(sampler.input)?.into_iter().map(|[t]| t).collect();
                let (Some(first), Some(last)) = (times.first(), times.last()) else { continue };
                clip.start = clip.start.min(*first);
                clip.end = clip.end.max(*last);
                // The times and the values once more, wider than in the file.
                self.data.source.spend_on::<[f32; 16]>(times.len(), 0, "keys")?;
                let keys =
                    Keys { times, mode: sampler.interpolation.as_deref().unwrap_or("LINEAR") };
                let track = || Track { node, ..Track::default() };
                match channel.target.path.as_str() {
                    "translation" => {
                        let values = self.data.rows::<3>(sampler.output)?;
                        let curve = keys.curve(values, |v| SPACE.point(v.into()), &clip.name)?;
                        tracks.entry(node).or_insert_with(track).translation =
                            Some(Vector::Whole(curve));
                    }
                    "rotation" => {
                        let values = self.data.rows::<4>(sampler.output)?;
                        let curve = keys.curve(
                            values,
                            |q| SPACE.rotation(Quat::from_vec4(Vec4::from(q))),
                            &clip.name,
                        )?;
                        tracks.entry(node).or_insert_with(track).rotation =
                            Some(Turn::Whole(curve));
                    }
                    "scale" => {
                        let values = self.data.rows::<3>(sampler.output)?;
                        let curve = keys.curve(values, |v| SPACE.factors(v.into()), &clip.name)?;
                        tracks.entry(node).or_insert_with(track).scale = Some(Vector::Whole(curve));
                    }
                    "weights" => {
                        let Some(first) = firsts.get(node).copied().flatten() else {
                            self.lose(
                                LossKind::Repaired,
                                "a motion of morphs that the mesh does not have",
                                "It has no effect.",
                                "Export the file again.",
                            );
                            continue;
                        };
                        self.weights(&mut clip, first, node, sampler, &keys)?;
                    }
                    path => self.lose(
                        LossKind::Unread,
                        format_args!("a motion of `{path}`"),
                        "It stays as it is at rest.",
                        "Animate a morph or a bone instead.",
                    ),
                }
            }
            clip.start = clip.start.min(clip.end);
            clip.tracks = tracks.into_values().collect();
            self.model.clips.push(clip);
        }
        Ok(())
    }

    fn weights(
        &self,
        clip: &mut Clip,
        first: usize,
        node: usize,
        sampler: &json::AnimationSampler,
        keys: &Keys,
    ) -> Result<()> {
        let targets = self.root.nodes[node].mesh.map_or(0, |mesh| self.targets[mesh]);
        let values = self.data.rows::<1>(sampler.output)?;
        let parts = if keys.mode == "CUBICSPLINE" { 3 } else { 1 };
        if values.len() < keys.times.len().saturating_mul(targets).saturating_mul(parts) {
            return Err(damaged(format!("the motion `{}` has too few weights", clip.name)));
        }
        // For every target a list of times, one of values, and two of tangents.
        self.data.source.spend_on::<[f32; 4]>(keys.times.len(), 0, "times")?;
        self.data.source.spend_on::<[f32; 4]>(
            keys.times.len().saturating_mul(targets),
            0,
            "weights",
        )?;
        self.data.source.spend_on::<WeightTrack>(targets, 0, "weights")?;
        for target in 0..targets {
            // For each key: what arrives at all targets, then the values, then what leaves.
            let own: Vec<[f32; 1]> =
                (0..keys.times.len() * parts).map(|n| values[n * targets + target]).collect();
            clip.weights.push(WeightTrack {
                morph: first + target,
                curve: keys.curve(own, |[w]| w, &clip.name)?,
            });
        }
        Ok(())
    }
}

struct Keys<'a> {
    times: Vec<f32>,
    mode: &'a str,
}

impl Keys<'_> {
    fn curve<const N: usize, T>(
        &self,
        values: Vec<[f32; N]>,
        f: impl Fn([f32; N]) -> T,
        name: &str,
    ) -> Result<Curve<T>> {
        let count = self.times.len();
        let parts = if self.mode == "CUBICSPLINE" { 3 } else { 1 };
        if values.len() < count * parts {
            return Err(damaged(format!("the motion `{name}` has fewer values than keys")));
        }
        let every =
            |part: usize| values.iter().skip(part).step_by(3).take(count).map(|v| f(*v)).collect();
        let (values, shape) = match self.mode {
            "STEP" => (values.iter().take(count).map(|v| f(*v)).collect(), CurveShape::Step),
            "CUBICSPLINE" => (every(1), CurveShape::Hermite { arrive: every(0), leave: every(2) }),
            "LINEAR" => (values.iter().take(count).map(|v| f(*v)).collect(), CurveShape::Linear),
            mode => {
                return Err(damaged(format!("the unknown interpolation `{}`", names::short(mode))));
            }
        };
        Ok(Curve { times: self.times.clone(), values, shape })
    }
}

fn reference(texture: &json::TextureInfo) -> TextureRef {
    let transform = texture.extensions.transform.as_ref();
    TextureRef {
        texture: texture.index,
        set: transform.and_then(|t| t.tex_coord).unwrap_or(texture.tex_coord),
        transform: transform.map_or(UvTransform::default(), |t| UvTransform {
            scale: Vec2::from(t.scale),
            rotation: t.rotation,
            offset: Vec2::from(t.offset),
        }),
    }
}

/// Lists, strips and fans as a list. Nothing for points and lines.
fn triangles(mode: Option<u32>, mut indices: Vec<u32>) -> Result<Option<Vec<u32>>> {
    Ok(match mode.unwrap_or(4) {
        4 => {
            indices.truncate(indices.len() / 3 * 3);
            Some(indices)
        }
        5 => Some(
            indices
                .windows(3)
                .enumerate()
                .flat_map(|(n, w)| if n % 2 == 0 { [w[0], w[1], w[2]] } else { [w[1], w[0], w[2]] })
                .collect(),
        ),
        6 => Some(
            indices
                .get(1..)
                .unwrap_or_default()
                .windows(2)
                .flat_map(|w| [indices[0], w[0], w[1]])
                .collect(),
        ),
        0..=3 => None,
        mode => return Err(damaged(format!("the unknown kind of primitive {mode}"))),
    })
}
