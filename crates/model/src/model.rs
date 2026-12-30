//! What every reader produces. Animation, physics and drawing know nothing else about a file.

use crate::{Clip, Losses, Mesh, Transform};
use glam::{Affine3A, Quat, Vec2, Vec3, Vec4};
use std::sync::Arc;

/// Everything read from a file. Indices refer to the lists of this struct, and [`crate::Readers`]
/// has checked all of them.
#[derive(Clone, Debug, Default)]
pub struct Model {
    /// The name of the reader.
    pub format: String,
    pub name: String,
    pub about: About,
    /// Bones and every other thing with a place, in the order of the file, or for FBX from the
    /// top of the tree down. A parent may come after its children, but there are no cycles.
    pub nodes: Vec<Node>,
    /// Rules that move nodes after a motion has. [`crate::Rig`] knows their order.
    pub constraints: Vec<Constraint>,
    pub skins: Vec<Skin>,
    pub meshes: Vec<Mesh>,
    pub placements: Vec<Placement>,
    pub morphs: Vec<Morph>,
    pub materials: Vec<Material>,
    pub textures: Vec<Texture>,
    pub images: Vec<Image>,
    pub bodies: Vec<Body>,
    pub joints: Vec<Joint>,
    pub groups: Vec<Group>,
    pub clips: Vec<Clip>,
    pub losses: Losses,
}

/// What the file says about itself. Many models may not be passed on or changed, so show it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct About {
    pub copyright: String,
    pub comment: String,
    /// The program that wrote the file.
    pub generator: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Node {
    pub name: String,
    /// The same name in another language or encoding.
    pub other_name: String,
    pub parent: Option<usize>,
    /// Relative to the parent, without any motion.
    pub rest: Transform,
    /// Nodes with a lower layer are worked out first.
    pub layer: i32,
    /// Worked out after the simulation of `Model::bodies`.
    pub after_physics: bool,
    /// Where a bone ends, relative to the node.
    pub tail: Option<Vec3>,
    /// X and Z of the axes that an editor shows for a bone. They have no effect on motion.
    pub handles: Option<[Vec3; 2]>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Constraint {
    Ik(Ik),
    Grant(Grant),
    /// The node only turns around this axis.
    Axis {
        node: usize,
        axis: Vec3,
    },
    /// The node follows a node of another model, which the number names.
    Outside {
        node: usize,
        key: i32,
    },
}

/// Turns a chain of nodes until its end is where it should be.
#[derive(Clone, Debug, PartialEq)]
pub struct Ik {
    /// Where the end of the chain should be. The motion moves this node, and can switch the
    /// constraint off by its name.
    pub goal: usize,
    /// The end of the chain.
    pub effector: usize,
    pub iterations: u32,
    /// Radians that one link may turn in one iteration. The next link may turn twice as far, and
    /// so on.
    pub step: f32,
    /// From the end of the chain to its root.
    pub links: Vec<IkLink>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IkLink {
    pub node: usize,
    /// Smallest and largest angle around each of the parent's axes, in radians.
    pub limits: Option<[Vec3; 2]>,
}

/// A node that takes over a share of another node's motion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grant {
    pub node: usize,
    pub source: usize,
    /// 1 for all of it. Negative for the opposite.
    pub share: f32,
    pub rotation: bool,
    pub translation: bool,
    /// Leave out what the source itself has from a grant.
    pub own_only: bool,
}

/// The nodes that carry a mesh.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Skin {
    pub joints: Vec<usize>,
    /// For each joint, from the mesh to the space of the joint when they were tied together.
    pub inverse_bind: Vec<Affine3A>,
}

/// A mesh in the scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub mesh: usize,
    /// Carries the mesh, unless there is a skin.
    pub node: Option<usize>,
    pub skin: Option<usize>,
}

/// One control of an expression, with a weight that is 0 at rest and usually goes up to 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Morph {
    pub name: String,
    pub other_name: String,
    pub panel: Panel,
    pub rest: f32,
    pub effect: MorphEffect,
}

/// Where an editor shows a morph.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Panel {
    Hidden,
    Brows,
    Eyes,
    Mouth,
    #[default]
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MorphEffect {
    /// Placements and the shapes of their meshes.
    Shapes(Vec<(usize, usize)>),
    Bones(Vec<BoneOffset>),
    Materials(Vec<MaterialOffset>),
    /// Sets other morphs to a multiple of its own weight.
    Group(Vec<(usize, f32)>),
    /// Sets one of the morphs, picked by its own weight, and none of the others.
    Flip(Vec<(usize, f32)>),
    Impulses(Vec<Impulse>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoneOffset {
    pub node: usize,
    pub translation: Vec3,
    pub rotation: Quat,
}

/// Changes to the values of a material, multiplied with them or added to them. MMD does this before
/// it turns colours into light, so these numbers belong to sRGB values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaterialOffset {
    /// Every material if there is none.
    pub material: Option<usize>,
    pub multiply: bool,
    pub color: Vec4,
    pub specular: Vec3,
    pub exponent: f32,
    pub ambient: Vec3,
    pub outline_color: Vec4,
    pub outline_size: f32,
    pub texture: Vec4,
    pub sphere: Vec4,
    pub ramp: Vec4,
}

/// A push on a body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Impulse {
    pub body: usize,
    /// Relative to the body instead of the model.
    pub local: bool,
    pub velocity: Vec3,
    pub torque: Vec3,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    pub name: String,
    pub other_name: String,
    /// Linear, multiplied with the texture and the vertex colour.
    pub color: Vec4,
    pub texture: Option<TextureRef>,
    pub finish: Finish,
    pub normal: Option<NormalMap>,
    /// Red holds how much ambient light arrives, and the number how much of that counts.
    pub occlusion: Option<(TextureRef, f32)>,
    /// Linear light that the surface gives off, multiplied with the texture. May exceed 1.
    pub emission: Vec3,
    pub emission_texture: Option<TextureRef>,
    pub alpha: AlphaMode,
    pub two_sided: bool,
    /// Shows its colour without light or shadow.
    pub unlit: bool,
    pub casts_shadow: bool,
    pub receives_shadow: bool,
    pub toon: Option<Toon>,
    pub comment: String,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            name: String::new(),
            other_name: String::new(),
            color: Vec4::ONE,
            texture: None,
            finish: Finish::Metal {
                metallic: 0.0,
                roughness: 0.8,
                texture: None,
                reflectance: Vec3::splat(0.04),
            },
            normal: None,
            occlusion: None,
            emission: Vec3::ZERO,
            emission_texture: None,
            alpha: AlphaMode::Opaque,
            two_sided: false,
            unlit: false,
            casts_shadow: true,
            receives_shadow: true,
            toon: None,
            comment: String::new(),
        }
    }
}

/// How a surface reflects light, in the terms of the file.
#[derive(Clone, Debug, PartialEq)]
pub enum Finish {
    Metal {
        metallic: f32,
        roughness: f32,
        /// Blue holds the metallic share and green the roughness.
        texture: Option<TextureRef>,
        /// Share of light reflected straight back where the surface is no metal.
        reflectance: Vec3,
    },
    Gloss {
        /// Share of light reflected straight back.
        specular: Vec3,
        /// 1 for a mirror.
        glossiness: f32,
        /// Colour holds the reflected share and alpha the gloss.
        texture: Option<TextureRef>,
    },
    /// `specular * cos^exponent` of the angle between the normal and the half vector.
    Highlight { specular: Vec3, exponent: f32, texture: Option<TextureRef> },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NormalMap {
    pub texture: TextureRef,
    pub strength: f32,
    /// Green points up in the image, as OpenGL and glTF have it, instead of down.
    pub green_up: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AlphaMode {
    Opaque,
    /// Leaves out what has less alpha than this.
    Mask(f32),
    Blend,
    /// The file does not say, and expects what MMD does: every surface is blended by the alpha of
    /// its texture, in the order of `Mesh::surfaces`, and hides what is drawn behind it later.
    Ordered,
}

/// What MMD draws besides a texture and light.
#[derive(Clone, Debug, PartialEq)]
pub struct Toon {
    /// Colour where no light arrives. Linear.
    pub ambient: Vec3,
    pub ramp: Ramp,
    pub sphere: Option<SphereMap>,
    pub outline: Option<Outline>,
    /// Casts a shadow on the ground plane.
    pub ground_shadow: bool,
}

/// The colours from light to shadow, from the top of an image to its bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ramp {
    None,
    /// One of the ten that come with MMD, counted from 1.
    Shared(u8),
    Texture(usize),
}

/// An image looked up by the direction that a surface faces, seen from the camera.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SphereMap {
    pub texture: usize,
    pub mode: SphereMode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SphereMode {
    Multiply,
    Add,
    /// An ordinary texture on the first of `Mesh::extras`.
    Layer,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Outline {
    /// Linear.
    pub color: Vec4,
    /// In pixels, multiplied with `Mesh::outline`.
    pub size: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextureRef {
    pub texture: usize,
    /// Which of `Mesh::uvs`.
    pub set: usize,
    pub transform: UvTransform,
}

impl TextureRef {
    pub fn new(texture: usize) -> Self {
        Self { texture, set: 0, transform: UvTransform::default() }
    }
}

/// Scales texture coordinates, turns them, then moves them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UvTransform {
    pub scale: Vec2,
    /// Radians, counter-clockwise in the image.
    pub rotation: f32,
    pub offset: Vec2,
}

impl Default for UvTransform {
    fn default() -> Self {
        Self { scale: Vec2::ONE, rotation: 0.0, offset: Vec2::ZERO }
    }
}

impl UvTransform {
    pub fn apply(&self, uv: Vec2) -> Vec2 {
        let (sin, cos) = self.rotation.sin_cos();
        let v = uv * self.scale;
        Vec2::new(cos * v.x + sin * v.y, -sin * v.x + cos * v.y) + self.offset
    }
}

/// An image and how it is read.
#[derive(Clone, Debug, PartialEq)]
pub struct Texture {
    pub image: usize,
    /// Beyond the left and right edges, and beyond the upper and lower ones.
    pub wrap: [Wrap; 2],
    pub filter: Filter,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wrap {
    #[default]
    Repeat,
    Mirror,
    Clamp,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    Smooth,
    /// Shows single texels up close.
    Nearest,
}

/// An image as it is in the file. [`Image::decode`] unpacks it.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub name: String,
    pub data: ImageData,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ImageData {
    /// PNG, JPEG, WebP, TGA, BMP, KTX2 or DDS.
    Encoded(Arc<[u8]>),
    /// The file it should be in, which is not there.
    Missing(String),
    /// Two grey images of roughness and of metal, which become one as glTF has it: green is the first and
    /// blue the second. White takes the place of one that is not there.
    Joined([Option<Arc<Image>>; 2]),
}

/// A rigid body that follows a node or moves it.
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    pub name: String,
    pub other_name: String,
    pub node: Option<usize>,
    pub shape: BodyShape,
    /// At rest, in the space of the model.
    pub translation: Vec3,
    pub rotation: Quat,
    pub mode: BodyMode,
    /// One of 16 groups, and a bit for each group that it collides with.
    pub group: u8,
    pub collides_with: u16,
    pub mass: f32,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub bounce: f32,
    pub friction: f32,
}

/// In metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BodyShape {
    Ball {
        radius: f32,
    },
    /// Half its sides.
    Box {
        half: Vec3,
    },
    /// Along its own Z. The height leaves out the two half balls.
    Capsule {
        radius: f32,
        height: f32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyMode {
    /// The node moves the body.
    Follow,
    /// The body moves the node.
    Physics,
    /// The body turns the node, and the node holds the body in its place.
    Turn,
}

/// Holds two bodies together.
#[derive(Clone, Debug, PartialEq)]
pub struct Joint {
    pub name: String,
    pub other_name: String,
    pub kind: JointKind,
    pub bodies: [Option<usize>; 2],
    /// At rest, in the space of the model. The limits are along and around its axes.
    pub translation: Vec3,
    pub rotation: Quat,
    /// Metres. The bodies cannot move along an axis with equal limits, and move freely along one
    /// whose lower limit is above the upper.
    pub linear_limits: [Vec3; 2],
    /// Radians, with the same rules.
    pub angular_limits: [Vec3; 2],
    /// Force per metre and torque per radian.
    pub linear_spring: Vec3,
    pub angular_spring: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JointKind {
    /// Limits and springs on all six axes.
    Spring,
    /// Limits on all six axes.
    Free,
    Ball,
    Cone,
    Slider,
    Hinge,
}

/// Nodes and morphs that an editor shows together.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub name: String,
    pub other_name: String,
    /// Made by the program and not by the author.
    pub special: bool,
    pub entries: Vec<GroupEntry>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupEntry {
    Node(usize),
    Morph(usize),
}

/// From the sRGB values of a file. Alpha stays.
pub(crate) fn linear(color: Vec4) -> Vec4 {
    let one = |c: f32| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
    Vec4::new(one(color.x), one(color.y), one(color.z), color.w)
}

impl Model {
    pub fn node(&self, name: &str) -> Option<usize> {
        self.nodes.iter().position(|node| node.name == name)
    }

    pub fn clip(&self, name: &str) -> Option<&Clip> {
        self.clips.iter().find(|clip| clip.name == name)
    }

    /// The nodes with every parent before its children. Nodes in a cycle are left out.
    pub fn parents_first(&self) -> Vec<usize> {
        let mut children = vec![Vec::new(); self.nodes.len()];
        let mut order = Vec::with_capacity(self.nodes.len());
        for (n, node) in self.nodes.iter().enumerate() {
            match node.parent {
                Some(parent) if parent < children.len() => children[parent].push(n),
                Some(_) => {}
                None => order.push(n),
            }
        }
        let mut at = 0;
        while at < order.len() {
            order.extend(&children[order[at]]);
            at += 1;
        }
        order
    }
}
