//! What the caller hands over: resources once, and a `Frame` for every image.

use crate::{Error, Result};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4};
use std::path::Path;

macro_rules! handles {
    ($($(#[$doc:meta])* $name:ident)*) => {$(
        $(#[$doc])*
        #[repr(transparent)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub u32);
    )*};
}
handles! {
    MeshId
    TextureId
    MaterialId
    /// An image that frames are drawn into.
    TargetId
}

/// Three rows of a transform for column vectors. The fourth number of a row is the translation.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Affine(pub [[f32; 4]; 3]);

impl Affine {
    pub const IDENTITY: Self =
        Self([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]]);

    pub fn translation(&self) -> Vec3 {
        Vec3::from(self.0.map(|row| row[3]))
    }
}

impl From<glam::Affine3A> for Affine {
    fn from(m: glam::Affine3A) -> Self {
        let rows = Mat4::from(m).transpose().to_cols_array_2d();
        Self([rows[0], rows[1], rows[2]])
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    /// xyz along increasing u. w is the sign that makes `cross(normal, tangent) * w` point
    /// towards increasing v. All zero leaves normal maps out.
    pub tangent: [f32; 4],
    /// Origin at the top left of the image.
    pub uv: [f32; 2],
    /// sRGB with linear alpha.
    pub color: [u8; 4],
    /// Indices into the joints of the draw.
    pub joints: [u16; 4],
    /// All zero for a mesh without a skeleton.
    pub weights: [f32; 4],
}

#[derive(Clone, Copy, Debug)]
pub enum Indices<'a> {
    U16(&'a [u16]),
    U32(&'a [u32]),
}

/// Triangles, counter-clockwise seen from the front.
#[derive(Clone, Copy, Debug)]
pub struct MeshData<'a> {
    pub vertices: &'a [Vertex],
    pub indices: Indices<'a>,
    /// Vertices will be replaced with `Renderer::update_mesh`.
    pub dynamic: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum TextureSource<'a> {
    /// Path of a DDS file.
    File(&'a Path),
    /// Contents of a DDS file.
    Dds(&'a [u8]),
    /// Tightly packed rows, or blocks, per mip level.
    Pixels { size: [u32; 2], format: crate::PixelFormat, levels: &'a [&'a [u8]] },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureUse {
    /// sRGB colour.
    Color,
    /// Numbers, such as normals.
    Data,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Alpha {
    Opaque,
    /// Leaves out pixels with less alpha than this.
    Mask(f32),
    Blend,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    pub base_color: Option<TextureId>,
    /// Tangent space, green towards increasing v.
    pub normal: Option<TextureId>,
    /// Linear, multiplied with the texture.
    pub color: [f32; 4],
    pub alpha: Alpha,
    pub two_sided: bool,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            base_color: None,
            normal: None,
            color: [1.0; 4],
            alpha: Alpha::Opaque,
            two_sided: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetFormat {
    /// Display colour, sRGB encoded.
    Rgba8,
    /// As `Rgba8` with red and blue swapped.
    Bgra8,
    /// Linear radiance, without exposure or tone curve.
    Rgba16Float,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TargetDesc {
    pub size: [u32; 2],
    pub format: TargetFormat,
    /// Other devices can open the image by its handle. Direct3D 11 only.
    pub shared: bool,
}

/// Right-handed. The six distances describe the frustum as seen at the near plane, so it may be
/// off-centre.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub position: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub forward: [f32; 3],
    pub left_edge: f32,
    pub right_edge: f32,
    pub bottom_edge: f32,
    pub top_edge: f32,
    pub near: f32,
    pub far: f32,
}

impl Camera {
    /// Looks at a point, with Z up and a vertical field of view in radians.
    pub fn look_at(eye: Vec3, target: Vec3, fov: f32, aspect: f32, near: f32, far: f32) -> Self {
        let forward = (target - eye).normalize_or(Vec3::Y);
        let right = forward.cross(Vec3::Z).try_normalize().unwrap_or(Vec3::X);
        let top = near * (fov * 0.5).tan();
        Self {
            position: eye.into(),
            right: right.into(),
            up: right.cross(forward).into(),
            forward: forward.into(),
            left_edge: -top * aspect,
            right_edge: top * aspect,
            bottom_edge: -top,
            top_edge: top,
            near,
            far,
        }
    }

    /// World to clip space, with depth 1 at the near plane and 0 at the far plane.
    pub(crate) fn view_projection(&self) -> Result<Mat4> {
        let Self {
            left_edge: l, right_edge: r, bottom_edge: b, top_edge: t, near: n, far: f, ..
        } = *self;
        if !(n > 0.0 && f > n && f.is_finite() && r > l && t > b) {
            return Err(Error::Invalid(format!("camera frustum {self:?}")));
        }
        let [x, y, z] = [self.right, self.up, self.forward].map(Vec3::from);
        let position = Vec3::from(self.position);
        let row = |axis: Vec3| axis.extend(-axis.dot(position));
        let view = Mat4::from_cols(row(x), row(y), row(-z), Vec4::W).transpose();
        let projection = Mat4::from_cols(
            Vec4::new(2.0 * n / (r - l), 0.0, 0.0, 0.0),
            Vec4::new(0.0, 2.0 * n / (t - b), 0.0, 0.0),
            Vec4::new((r + l) / (r - l), (t + b) / (t - b), n / (f - n), -1.0),
            Vec4::new(0.0, 0.0, f * n / (f - n), 0.0),
        );
        let matrix = projection * view;
        if !matrix.is_finite() {
            return Err(Error::Invalid(format!("camera {self:?}")));
        }
        Ok(matrix)
    }
}

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightKind {
    /// `place` points towards the light, `color` is irradiance.
    Directional = 0,
    /// `place` is the position, `color` is intensity.
    Point = 1,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    pub kind: LightKind,
    pub place: [f32; 3],
    pub color: [f32; 3],
    /// Distance in metres at which a point light has faded out.
    pub range: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fog {
    pub color: [f32; 3],
    /// Per metre. The share of light that gets through is `exp(-density * distance)`.
    pub density: f32,
}

/// Steps between the scene and the target. `Rgba16Float` targets skip all of them.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Output {
    pub exposure: f32,
    pub tone_curve: bool,
}

impl Default for Output {
    fn default() -> Self {
        Self { exposure: 1.0, tone_curve: true }
    }
}

/// Part of `Frame::joints`. A count of zero draws the mesh as it is.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct JointRange {
    pub first: u32,
    pub count: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Draw {
    pub mesh: MeshId,
    pub material: MaterialId,
    pub transform: Affine,
    /// Linear, multiplied with the material and the vertex colour.
    pub color: [f32; 4],
    pub joints: JointRange,
    pub uv_offset: [f32; 2],
}

/// Everything about one image. Colours are linear.
#[derive(Clone, Copy, Debug)]
pub struct Frame<'a> {
    pub camera: Camera,
    pub lights: &'a [Light],
    /// Ambient radiance from straight up and straight down.
    pub sky: [f32; 3],
    pub ground: [f32; 3],
    pub fog: Fog,
    pub background: [f32; 4],
    /// Seconds. Nothing in the library reads a clock.
    pub time: f32,
    pub output: Output,
    /// Joint matrices of every skeleton, from the mesh's bind pose to the skeleton's space.
    pub joints: &'a [Affine],
    /// In any order.
    pub draws: &'a [Draw],
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(camera: &Camera, point: Vec3) -> Vec3 {
        camera.view_projection().unwrap().project_point3(point)
    }

    #[test]
    fn depth_is_one_at_the_near_plane_and_zero_at_the_far_plane() {
        let camera = Camera::look_at(Vec3::ZERO, Vec3::Y, 1.0, 1.0, 0.5, 100.0);
        assert!((project(&camera, Vec3::Y * 0.5).z - 1.0).abs() < 1e-6);
        assert!(project(&camera, Vec3::Y * 100.0).z.abs() < 1e-6);
    }

    #[test]
    fn right_and_up_in_the_world_are_right_and_up_in_the_image() {
        let camera = Camera::look_at(Vec3::ZERO, Vec3::Y, 1.0, 1.0, 0.5, 100.0);
        let point = project(&camera, Vec3::new(1.0, 10.0, 2.0));
        assert!(point.x > 0.0 && point.y > 0.0);
    }

    #[test]
    fn an_off_centre_frustum_puts_its_edges_at_the_edges() {
        let mut camera = Camera::look_at(Vec3::ZERO, Vec3::Y, 1.0, 1.0, 1.0, 100.0);
        (camera.left_edge, camera.right_edge) = (-0.2, 0.6);
        assert!((project(&camera, Vec3::new(-0.2, 1.0, 0.0)).x + 1.0).abs() < 1e-6);
        assert!((project(&camera, Vec3::new(6.0, 10.0, 0.0)).x - 1.0).abs() < 1e-6);
    }

    #[test]
    fn a_frustum_without_depth_is_an_error() {
        let camera = Camera::look_at(Vec3::ZERO, Vec3::Y, 1.0, 1.0, 1.0, 1.0);
        assert!(camera.view_projection().is_err());
    }
}
