//! PMX 2.0 and 2.1, the models of MikuMikuDance, after the description that comes with PMXEditor
//! and its translation: <https://gist.github.com/felixjones/f8a06bd48f9da9a4539f>.

use crate::{
    AlphaMode, Body, BodyMode, BodyShape, BoneOffset, Certainty, Constraint, Error, Finish, Grant,
    Group, GroupEntry, Ik, IkLink, Image, ImageData, Impulse, Influences, Joint, JointKind,
    LossKind, Material, MaterialOffset, Mesh, Model, Morph, MorphEffect, Node, Outline, Panel,
    Placement, Ramp, Reader, Result, Shape, Skin, Source, Space, Sphere, SphereMap, SphereMode,
    Surface, Texture, TextureRef, Toon, Transform, bytes::Bytes, clip::turn, model::linear, names,
};
use glam::{Affine3A, Quat, Vec3, Vec4};

const SPACE: Space = Space::MMD;

pub struct Pmx;

impl Reader for Pmx {
    fn name(&self) -> &str {
        "PMX"
    }

    fn extensions(&self) -> &[&str] {
        &["pmx"]
    }

    fn recognize(&self, source: &Source) -> Certainty {
        if source.bytes.starts_with(b"PMX ") { Certainty::Yes } else { Certainty::No }
    }

    fn read(&self, source: &Source) -> Result<Model> {
        let mut file = File::new(source)?;
        file.about()?;
        file.vertices()?;
        file.textures()?;
        file.materials()?;
        file.bones()?;
        file.morphs()?;
        file.groups()?;
        file.bodies()?;
        file.joints()?;
        file.soft_bodies()?;
        file.finish()
    }
}

/// How many bytes an index takes, and the sizes of other lists.
#[derive(Clone, Copy)]
struct Sizes {
    vertex: usize,
    texture: usize,
    material: usize,
    bone: usize,
    morph: usize,
    body: usize,
}

struct File<'a> {
    source: &'a Source<'a>,
    bytes: Bytes<'a>,
    version: f32,
    utf8: bool,
    extras: usize,
    sizes: Sizes,
    mesh: Mesh,
    /// Materials that take the first further vector of a vertex as its colour.
    colored: Vec<bool>,
    /// Places of the bones in the file's axes and unit.
    places: Vec<Vec3>,
    model: Model,
}

/// What a bone becomes: a node, its rules, its place and its bind matrix.
type BoneParts = (Node, [Constraint; 3], [Affine3A; 2]);

/// The smallest size of things that hold two names.
const NAMES: usize = 8;

impl<'a> File<'a> {
    fn new(source: &'a Source<'a>) -> Result<Self> {
        let mut bytes = Bytes::new("PMX", source);
        bytes.take(4)?;
        let version = bytes.f32()?;
        if !(2.0..2.2).contains(&version) {
            return Err(bytes.damaged(format!("version {version}; known are 2.0 and 2.1")));
        }
        let count = usize::from(bytes.u8()?);
        let globals = bytes.take(count)?;
        let &[encoding, extras, vertex, texture, material, bone, morph, body, ..] = globals else {
            return Err(bytes.damaged("the header is too short"));
        };
        let sizes = [vertex, texture, material, bone, morph, body];
        if sizes.iter().any(|size| ![1, 2, 4].contains(size)) || extras > 4 || encoding > 1 {
            return Err(bytes.damaged("the header has numbers that are not allowed"));
        }
        let [vertex, texture, material, bone, morph, body] = sizes.map(usize::from);
        Ok(Self {
            source,
            bytes,
            version,
            utf8: encoding == 1,
            extras: usize::from(extras),
            sizes: Sizes { vertex, texture, material, bone, morph, body },
            mesh: Mesh::default(),
            colored: Vec::new(),
            places: Vec::new(),
            model: Model::default(),
        })
    }

    fn text(&mut self) -> Result<String> {
        let length = self.bytes.count::<u8>(1, "bytes of text")?;
        let bytes = self.bytes.take(length)?;
        Ok(if self.utf8 {
            String::from_utf8_lossy(bytes).into_owned()
        } else {
            encoding_rs::UTF_16LE.decode_without_bom_handling(bytes).0.into_owned()
        })
    }

    /// The two names that most things have.
    fn names(&mut self) -> Result<(String, String)> {
        let mut names = (self.text()?, self.text()?);
        names::shorten(&mut names.0);
        names::shorten(&mut names.1);
        Ok(names)
    }

    /// An index into a list, or nothing if it is -1.
    fn index(&mut self, size: usize) -> Result<Option<usize>> {
        let index = match size {
            1 => i32::from(self.bytes.i8()?),
            2 => i32::from(self.bytes.i16()?),
            _ => self.bytes.i32()?,
        };
        Ok(usize::try_from(index).ok())
    }

    /// Vertices are counted without a sign.
    fn vertex_index(&mut self) -> Result<u32> {
        let index = match self.sizes.vertex {
            1 => u32::from(self.bytes.u8()?),
            2 => u32::from(self.bytes.u16()?),
            _ => self.bytes.u32()?,
        };
        if index as usize >= self.mesh.positions.len() {
            return Err(self.bytes.damaged(format!("vertex {index} does not exist")));
        }
        Ok(index)
    }

    fn lose(&mut self, kind: LossKind, what: impl std::fmt::Display, effect: &str, remedy: &str) {
        self.model.losses.add(kind, what, effect, remedy);
    }

    /// Values that the format does not have.
    fn strange(&mut self, count: usize, what: &str) {
        if count > 0 {
            self.lose(
                LossKind::Repaired,
                format_args!("{count} {what} of an unknown kind"),
                "The usual kind is taken.",
                "Save the model again with PMXEditor.",
            );
        }
    }

    fn about(&mut self) -> Result<()> {
        let (name, other_name) = self.names()?;
        self.model.name = name;
        let comment = self.text()?;
        let other_comment = self.text()?;
        if self.model.name.is_empty() {
            self.model.name = other_name;
        }
        self.model.about.comment =
            match (comment.trim().is_empty(), other_comment.trim().is_empty()) {
                (false, false) if comment != other_comment => {
                    format!("{comment}\n\n{other_comment}")
                }
                (true, _) => other_comment,
                _ => comment,
            };
        Ok(())
    }

    fn vertices(&mut self) -> Result<()> {
        let least = 32 + self.extras * 16 + 1 + self.sizes.bone + 4;
        let count = self.bytes.count::<[f32; 24]>(least, "vertices")?;
        let mesh = &mut self.mesh;
        mesh.extras = vec![Vec::with_capacity(count); self.extras];
        mesh.uvs = vec![Vec::with_capacity(count)];
        mesh.influences = Influences::new(count);
        let mut loose = 0;
        for vertex in 0..count {
            let position = self.bytes.vec3()?;
            let normal = self.bytes.vec3()?;
            let uv = self.bytes.vec2()?;
            self.mesh.positions.push(position.into());
            self.mesh.normals.push(normal.into());
            self.mesh.uvs[0].push(uv.into());
            for n in 0..self.extras {
                let extra = self.bytes.vec4()?;
                self.mesh.extras[n].push(extra.into());
            }
            let kind = self.bytes.u8()?;
            let mut joints = [(0u16, 0.0f32); 4];
            let slots = match kind {
                0 => 1,
                1 | 3 => 2,
                2 | 4 => 4,
                _ => {
                    return Err(self
                        .bytes
                        .damaged(format!("vertex {vertex} has the unknown kind {kind}")));
                }
            };
            let mut known = [false; 4];
            for slot in 0..slots {
                if let Some(bone) = self.index(self.sizes.bone)? {
                    joints[slot].0 = u16::try_from(bone).map_err(|_| {
                        self.bytes.damaged(format!("vertex {vertex} follows bone {bone}"))
                    })?;
                    known[slot] = true;
                }
            }
            match slots {
                1 => joints[0].1 = 1.0,
                2 => {
                    let weight = self.bytes.f32()?;
                    (joints[0].1, joints[1].1) = (weight, 1.0 - weight);
                }
                _ => {
                    for joint in &mut joints {
                        joint.1 = self.bytes.f32()?;
                    }
                }
            }
            if kind == 3 {
                let center = self.bytes.vec3()?;
                let ends = [self.bytes.vec3()?, self.bytes.vec3()?];
                self.mesh.spheres.push(Sphere {
                    vertex: vertex as u32,
                    center,
                    ends,
                    joints: [joints[0].0, joints[1].0],
                    weight: joints[0].1,
                });
            }
            if kind == 4 {
                self.mesh.dual.push(vertex as u32);
            }
            let followed = (0..slots).filter(|slot| known[*slot]).map(|slot| joints[slot]);
            loose += usize::from(!self.mesh.influences.push(followed));
            let outline = self.bytes.f32()?;
            self.mesh.outline.push(outline);
        }
        if loose > 0 {
            self.lose(
                LossKind::Repaired,
                format_args!("{loose} vertices without a bone or a weight"),
                "They follow the first bone that they name, or that of the model.",
                "Give them weights in PMXEditor.",
            );
        }
        let count = self.bytes.count::<u32>(self.sizes.vertex, "corners of triangles")?;
        self.mesh.indices.reserve(count);
        for _ in 0..count {
            let vertex = self.vertex_index()?;
            self.mesh.indices.push(vertex);
        }
        self.mesh.indices.truncate(count / 3 * 3);
        Ok(())
    }

    fn textures(&mut self) -> Result<()> {
        for _ in 0..self.bytes.count::<(Image, Texture)>(4, "textures")? {
            let path = self.text()?;
            let data = match self.source.beside(&path)? {
                Ok(bytes) => ImageData::Encoded(bytes),
                Err(error) => {
                    self.lose(
                        LossKind::Missing,
                        format_args!("the image `{path}` ({error})"),
                        "The surface has its plain colour.",
                        "Keep the folders of the model together.",
                    );
                    ImageData::Missing(path.clone())
                }
            };
            self.model.images.push(Image { name: path, data });
            self.model.textures.push(Texture {
                image: self.model.images.len() - 1,
                wrap: Default::default(),
                filter: Default::default(),
            });
        }
        Ok(())
    }

    fn materials(&mut self) -> Result<()> {
        let mut first = 0u32;
        let (mut shared, mut strange) = (false, 0);
        for _ in 0..self
            .bytes
            .count::<(Material, Surface)>(NAMES + 71 + 2 * self.sizes.texture, "materials")?
        {
            let (name, other_name) = self.names()?;
            let color = self.bytes.vec4()?;
            let specular = self.bytes.vec3()?;
            let exponent = self.bytes.f32()?;
            let ambient = self.bytes.vec3()?;
            let flags = self.bytes.u8()?;
            let outline = Outline { color: linear(self.bytes.vec4()?), size: self.bytes.f32()? };
            let texture = self.index(self.sizes.texture)?;
            let sphere = self.index(self.sizes.texture)?;
            let mode = match self.bytes.u8()? {
                1 => Some(SphereMode::Multiply),
                2 => Some(SphereMode::Add),
                3 => Some(SphereMode::Layer),
                kind => {
                    strange += usize::from(kind != 0);
                    None
                }
            };
            let ramp = match self.bytes.u8()? {
                0 => self.index(self.sizes.texture)?.map_or(Ramp::None, Ramp::Texture),
                1 => {
                    shared = true;
                    Ramp::Shared(self.bytes.u8()?.min(9) + 1)
                }
                kind => {
                    return Err(self
                        .bytes
                        .damaged(format!("the material `{name}` has the unknown ramp {kind}")));
                }
            };
            let comment = self.text()?;
            let count = self.bytes.u32()?;
            let end =
                first.checked_add(count).filter(|end| *end as usize <= self.mesh.indices.len());
            let Some(end) = end else {
                return Err(self
                    .bytes
                    .damaged(format!("the material `{name}` has more triangles than there are")));
            };
            if flags & 0xc0 != 0 {
                self.lose(
                    LossKind::Changed,
                    "materials that draw points or lines",
                    "They are drawn as surfaces.",
                    "Hide the material, or give the lines a thickness.",
                );
            }
            self.colored.push(flags & 0x20 != 0);
            self.mesh.surfaces.push(Surface {
                first,
                count: count / 3 * 3,
                material: Some(self.model.materials.len()),
            });
            first = end;
            self.model.materials.push(Material {
                name,
                other_name,
                color: linear(color),
                texture: texture.map(TextureRef::new),
                finish: Finish::Highlight {
                    specular: linear(specular.extend(1.0)).truncate(),
                    exponent,
                    texture: None,
                },
                alpha: AlphaMode::Ordered,
                two_sided: flags & 1 != 0,
                casts_shadow: flags & 4 != 0,
                receives_shadow: flags & 8 != 0,
                toon: Some(Toon {
                    ambient: linear(ambient.extend(1.0)).truncate(),
                    ramp,
                    sphere: sphere.zip(mode).map(|(texture, mode)| SphereMap { texture, mode }),
                    outline: (flags & 0x10 != 0).then_some(outline),
                    ground_shadow: flags & 2 != 0,
                }),
                comment,
                ..Material::default()
            });
        }
        self.strange(strange, "sphere maps");
        if shared {
            self.lose(
                LossKind::Missing,
                "colour ramps that belong to MMD (toon01.bmp to toon10.bmp)",
                "The material names one by its number, and the renderer needs its own.",
                "Give the material a ramp of its own to be sure of its look.",
            );
        }
        Ok(())
    }

    fn bones(&mut self) -> Result<()> {
        let count = self.bytes.count::<BoneParts>(NAMES + 18 + 2 * self.sizes.bone, "bones")?;
        if count > self.source.limits.nodes {
            return Err(Error::TooLarge(format!("{}: {count} bones", self.source.name)));
        }
        let mut tails = Vec::with_capacity(count);
        for node in 0..count {
            let (name, other_name) = self.names()?;
            self.places.push(self.bytes.vec3()?);
            let parent = self.index(self.sizes.bone)?;
            let layer = self.bytes.i32()?;
            let flags = self.bytes.u16()?;
            tails.push(if flags & 1 != 0 {
                (self.index(self.sizes.bone)?, Vec3::ZERO)
            } else {
                (None, self.bytes.vec3()?)
            });
            if flags & 0x300 != 0 {
                let source = self.index(self.sizes.bone)?;
                let share = self.bytes.f32()?;
                if let Some(source) = source {
                    self.model.constraints.push(Constraint::Grant(Grant {
                        node,
                        source,
                        share,
                        rotation: flags & 0x100 != 0,
                        translation: flags & 0x200 != 0,
                        own_only: flags & 0x80 != 0,
                    }));
                }
            }
            if flags & 0x400 != 0 {
                let axis = SPACE.turning(self.bytes.vec3()?);
                self.model.constraints.push(Constraint::Axis { node, axis });
            }
            let mut handles = None;
            if flags & 0x800 != 0 {
                handles = Some([
                    SPACE.direction(self.bytes.vec3()?),
                    SPACE.direction(self.bytes.vec3()?),
                ]);
            }
            if flags & 0x2000 != 0 {
                let key = self.bytes.i32()?;
                self.model.constraints.push(Constraint::Outside { node, key });
            }
            if flags & 0x20 != 0 {
                self.ik(node)?;
            }
            self.model.nodes.push(Node {
                name,
                other_name,
                parent,
                layer,
                after_physics: flags & 0x1000 != 0,
                handles,
                ..Node::default()
            });
        }
        for (n, (tail, offset)) in tails.into_iter().enumerate() {
            let place = self.places[n];
            let above = self.model.nodes[n].parent.and_then(|parent| self.places.get(parent));
            let node = &mut self.model.nodes[n];
            node.rest = Transform {
                translation: SPACE.point(place - above.copied().unwrap_or(Vec3::ZERO)),
                ..Transform::IDENTITY
            };
            let end = match tail {
                Some(tail) => self.places.get(tail).map(|end| *end - place),
                None => Some(offset),
            };
            node.tail = end.filter(|end| *end != Vec3::ZERO).map(|end| SPACE.point(end));
        }
        if count > 0 {
            self.lose(
                LossKind::Unread,
                "which bones MMD shows and lets one move by hand",
                "Nothing changes in the picture.",
                "Nothing is needed.",
            );
        }
        Ok(())
    }

    fn ik(&mut self, goal: usize) -> Result<()> {
        let effector = self.index(self.sizes.bone)?;
        let iterations = self.bytes.u32()?;
        let step = self.bytes.f32()?;
        let mut links = Vec::new();
        for _ in 0..self.bytes.count::<IkLink>(self.sizes.bone + 1, "links of an IK chain")? {
            let node = self.index(self.sizes.bone)?;
            let limits = if self.bytes.u8()? != 0 {
                let (low, high) = (self.bytes.vec3()?, self.bytes.vec3()?);
                Some(SPACE.limits(low, high, true))
            } else {
                None
            };
            links.extend(node.map(|node| IkLink { node, limits }));
        }
        if let Some(effector) = effector {
            self.model.constraints.push(Constraint::Ik(Ik {
                goal,
                effector,
                iterations,
                step,
                links,
            }));
        }
        Ok(())
    }

    fn morphs(&mut self) -> Result<()> {
        let mut strange = 0;
        for _ in 0..self.bytes.count::<(Morph, Shape)>(NAMES + 6, "morphs")? {
            let (name, other_name) = self.names()?;
            let panel = match self.bytes.u8()? {
                0 => Panel::Hidden,
                1 => Panel::Brows,
                2 => Panel::Eyes,
                3 => Panel::Mouth,
                kind => {
                    strange += usize::from(kind != 4);
                    Panel::Other
                }
            };
            let kind = self.bytes.u8()?;
            let effect = self.morph(&name, kind)?;
            let morph = Morph { name, other_name, panel, rest: 0.0, effect };
            self.model.morphs.push(morph);
        }
        self.strange(strange, "places of morphs in the editor");
        Ok(())
    }

    fn morph(&mut self, name: &str, kind: u8) -> Result<MorphEffect> {
        let sizes = self.sizes;
        let least = match kind {
            0 | 9 => sizes.morph + 4,
            1 => sizes.vertex + 12,
            2 => sizes.bone + 28,
            3..=7 => sizes.vertex + 16,
            8 => sizes.material + 113,
            10 => sizes.body + 25,
            _ => {
                return Err(self
                    .bytes
                    .damaged(format!("the morph `{name}` has the unknown kind {kind}")));
            }
        };
        // The largest part of any kind but one.
        let count = if kind == 8 {
            self.bytes.count::<MaterialOffset>(least, "parts of a morph")?
        } else {
            self.bytes.count::<BoneOffset>(least, "parts of a morph")?
        };
        Ok(match kind {
            0 | 9 => {
                let mut members = Vec::with_capacity(count);
                for _ in 0..count {
                    let morph = self.index(sizes.morph)?;
                    let factor = self.bytes.f32()?;
                    members.extend(morph.map(|morph| (morph, factor)));
                }
                if kind == 0 { MorphEffect::Group(members) } else { MorphEffect::Flip(members) }
            }
            1 | 3..=7 => {
                let mut shape = Shape { name: name.to_owned(), ..Shape::default() };
                let mut uvs = Vec::new();
                for _ in 0..count {
                    shape.vertices.push(self.vertex_index()?);
                    if kind == 1 {
                        shape.positions.push(self.bytes.vec3()?.into());
                    } else {
                        uvs.push(self.bytes.vec4()?.into());
                    }
                }
                if kind != 1 {
                    shape.uvs = Some((usize::from(kind) - 3, uvs));
                }
                self.mesh.shapes.push(shape);
                MorphEffect::Shapes(vec![(0, self.mesh.shapes.len() - 1)])
            }
            2 => {
                let mut offsets = Vec::with_capacity(count);
                for _ in 0..count {
                    let node = self.index(sizes.bone)?;
                    let translation = SPACE.point(self.bytes.vec3()?);
                    let rotation = SPACE.rotation(self.bytes.quat()?);
                    offsets.extend(node.map(|node| BoneOffset { node, translation, rotation }));
                }
                MorphEffect::Bones(offsets)
            }
            8 => {
                let mut offsets = Vec::with_capacity(count);
                for _ in 0..count {
                    offsets.push(MaterialOffset {
                        material: self.index(sizes.material)?,
                        multiply: self.bytes.u8()? == 0,
                        color: self.bytes.vec4()?,
                        specular: self.bytes.vec3()?,
                        exponent: self.bytes.f32()?,
                        ambient: self.bytes.vec3()?,
                        outline_color: self.bytes.vec4()?,
                        outline_size: self.bytes.f32()?,
                        texture: self.bytes.vec4()?,
                        sphere: self.bytes.vec4()?,
                        ramp: self.bytes.vec4()?,
                    });
                }
                MorphEffect::Materials(offsets)
            }
            _ => {
                let mut impulses = Vec::with_capacity(count);
                for _ in 0..count {
                    let body = self.index(sizes.body)?;
                    let local = self.bytes.u8()? != 0;
                    let velocity = SPACE.point(self.bytes.vec3()?);
                    let torque = SPACE.turning(self.bytes.vec3()?);
                    impulses.extend(body.map(|body| Impulse { body, local, velocity, torque }));
                }
                MorphEffect::Impulses(impulses)
            }
        })
    }

    fn groups(&mut self) -> Result<()> {
        for _ in 0..self.bytes.count::<Group>(NAMES + 5, "groups")? {
            let (name, other_name) = self.names()?;
            let special = self.bytes.u8()? != 0;
            let mut entries = Vec::new();
            for _ in 0..self.bytes.count::<GroupEntry>(2, "entries of a group")? {
                entries.extend(if self.bytes.u8()? == 0 {
                    self.index(self.sizes.bone)?.map(GroupEntry::Node)
                } else {
                    self.index(self.sizes.morph)?.map(GroupEntry::Morph)
                });
            }
            self.model.groups.push(Group { name, other_name, special, entries });
        }
        Ok(())
    }

    fn turned(&mut self) -> Result<Quat> {
        // Around Z first, then X, then Y.
        Ok(SPACE.rotation(turn([2, 0, 1], self.bytes.vec3()?.into())))
    }

    fn bodies(&mut self) -> Result<()> {
        let mut strange = 0;
        for _ in 0..self.bytes.count::<Body>(NAMES + 61 + self.sizes.bone, "bodies")? {
            let (name, other_name) = self.names()?;
            let node = self.index(self.sizes.bone)?;
            let group = self.bytes.u8()?;
            let collides_with = self.bytes.u16()?;
            let kind = self.bytes.u8()?;
            let size = self.bytes.vec3()? * SPACE.scale;
            let shape = match kind {
                0 => BodyShape::Ball { radius: size.x },
                1 => BodyShape::Box { half: SPACE.factors(size) },
                2 => BodyShape::Capsule { radius: size.x, height: size.y },
                _ => {
                    return Err(self
                        .bytes
                        .damaged(format!("the body `{name}` has the unknown shape {kind}")));
                }
            };
            let body = Body {
                name,
                other_name,
                node,
                shape,
                translation: SPACE.point(self.bytes.vec3()?),
                rotation: self.turned()?,
                mass: self.bytes.f32()?,
                linear_damping: self.bytes.f32()?,
                angular_damping: self.bytes.f32()?,
                bounce: self.bytes.f32()?,
                friction: self.bytes.f32()?,
                mode: match self.bytes.u8()? {
                    0 => BodyMode::Follow,
                    1 => BodyMode::Physics,
                    kind => {
                        strange += usize::from(kind != 2);
                        BodyMode::Turn
                    }
                },
                group,
                collides_with,
            };
            self.model.bodies.push(body);
        }
        self.strange(strange, "ways in which bodies move");
        Ok(())
    }

    fn joints(&mut self) -> Result<()> {
        for _ in 0..self.bytes.count::<Joint>(NAMES + 97 + 2 * self.sizes.body, "joints")? {
            let (name, other_name) = self.names()?;
            let kind = match self.bytes.u8()? {
                0 => JointKind::Spring,
                1 => JointKind::Free,
                2 => JointKind::Ball,
                3 => JointKind::Cone,
                4 => JointKind::Slider,
                5 => JointKind::Hinge,
                kind => {
                    return Err(self
                        .bytes
                        .damaged(format!("the joint `{name}` has the unknown kind {kind}")));
                }
            };
            let bodies = [self.index(self.sizes.body)?, self.index(self.sizes.body)?];
            let translation = SPACE.point(self.bytes.vec3()?);
            let rotation = self.turned()?;
            let linear_limits = SPACE.limits(self.bytes.vec3()?, self.bytes.vec3()?, false);
            let angular_limits = SPACE.limits(self.bytes.vec3()?, self.bytes.vec3()?, true);
            // A force per unit of length becomes one per metre. The force itself keeps MMD's unit.
            let linear_spring = SPACE.factors(self.bytes.vec3()?) / SPACE.scale;
            let angular_spring = SPACE.factors(self.bytes.vec3()?);
            self.model.joints.push(Joint {
                name,
                other_name,
                kind,
                bodies,
                translation,
                rotation,
                linear_limits,
                angular_limits,
                linear_spring,
                angular_spring,
            });
        }
        Ok(())
    }

    fn soft_bodies(&mut self) -> Result<()> {
        if self.version < 2.1 || self.bytes.left() == 0 {
            return Ok(());
        }
        let count = self.bytes.count::<u8>(NAMES + 100, "soft bodies")?;
        for _ in 0..count {
            self.text()?;
            self.text()?;
            self.bytes.u8()?;
            self.index(self.sizes.material)?;
            // Group, mask, flags, three counts and sizes, the model of the air, and 25 settings.
            self.bytes.take(1 + 2 + 1 + 4 + 4 + 4 + 4 + 4 + 12 * 4 + 6 * 4 + 4 * 4 + 3 * 4)?;
            let anchors =
                self.bytes.count::<u8>(self.sizes.body + self.sizes.vertex + 1, "anchors")?;
            self.bytes.take(anchors * (self.sizes.body + self.sizes.vertex + 1))?;
            let pins = self.bytes.count::<u8>(self.sizes.vertex, "pins")?;
            self.bytes.take(pins * self.sizes.vertex)?;
        }
        if count > 0 {
            self.lose(
                LossKind::Unread,
                format_args!("{count} soft bodies"),
                "Cloth that was made with them follows its bones only.",
                "Use rigid bodies and joints, or name the bones that swing in the animation file.",
            );
        }
        Ok(())
    }

    fn finish(mut self) -> Result<Model> {
        if self.bytes.left() > 0 {
            let left = self.bytes.left();
            self.lose(
                LossKind::Unread,
                format_args!("{left} bytes after the end of the model"),
                "It is not known what they are for.",
                "Save the model again with PMXEditor.",
            );
        }
        if self.colored.contains(&true) && self.extras > 0 {
            self.mesh.colors = vec![[1.0; 4]; self.mesh.positions.len()];
            for (surface, _) in
                self.mesh.surfaces.iter().zip(&self.colored).filter(|(_, colored)| **colored)
            {
                for index in &self.mesh.indices[surface.first as usize..][..surface.count as usize]
                {
                    let color = self.mesh.extras[0][*index as usize];
                    self.mesh.colors[*index as usize] = linear(Vec4::from(color)).into();
                }
            }
        }
        let bones = self.places.len();
        let joints = self
            .mesh
            .influences
            .joints
            .iter()
            .chain(self.mesh.spheres.iter().flat_map(|s| &s.joints));
        if let Some(bone) = joints.max().filter(|bone| usize::from(**bone) >= bones) {
            return Err(self
                .bytes
                .damaged(format!("a vertex follows bone {bone}, and there are {bones}")));
        }
        self.mesh.name.clone_from(&self.model.name);
        self.mesh.convert(&SPACE);
        self.model.skins.push(Skin {
            joints: (0..bones).collect(),
            inverse_bind: self
                .places
                .iter()
                .map(|place| Affine3A::from_translation(-SPACE.point(*place)))
                .collect(),
        });
        self.model.meshes.push(self.mesh);
        let skin = (bones > 0).then_some(0);
        self.model.placements.push(Placement { mesh: 0, node: None, skin });
        Ok(self.model)
    }
}
