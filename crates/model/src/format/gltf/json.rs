//! The JSON part of a glTF file, as far as it is used.

use serde::{
    Deserialize, Deserializer,
    de::{MapAccess, Visitor, value::MapAccessDeserializer},
};
use serde_json::value::RawValue;
use std::{collections::BTreeMap, fmt, marker::PhantomData};

/// The largest thing that an empty object in the file can become, together with its counterpart in
/// the model.
pub const LARGEST: usize = size_of::<Material>() + size_of::<crate::Material>();

/// A list of structs that are written as objects. Serde would also take arrays for them, of which
/// an empty one takes as little room in the file as a number and as much in memory as an object.
fn objects<'de, D, T>(input: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct Object<T>(T);
    struct Fields<T>(PhantomData<T>);
    impl<'de, T: Deserialize<'de>> Visitor<'de> for Fields<T> {
        type Value = Object<T>;

        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("an object")
        }

        fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Object<T>, A::Error> {
            T::deserialize(MapAccessDeserializer::new(map)).map(Object)
        }
    }
    impl<'de, T: Deserialize<'de>> Deserialize<'de> for Object<T> {
        fn deserialize<D: Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
            input.deserialize_map(Fields(PhantomData))
        }
    }
    let list = Vec::<Object<T>>::deserialize(input)?;
    Ok(list.into_iter().map(|Object(value)| value).collect())
}

fn name<'de, D: Deserializer<'de>>(input: D) -> Result<String, D::Error> {
    let mut name = String::deserialize(input)?;
    crate::names::shorten(&mut name);
    Ok(name)
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Root {
    pub asset: Asset,
    pub scenes: Vec<serde::de::IgnoredAny>,
    #[serde(deserialize_with = "objects")]
    pub nodes: Vec<Node>,
    #[serde(deserialize_with = "objects")]
    pub meshes: Vec<Mesh>,
    #[serde(deserialize_with = "objects")]
    pub accessors: Vec<Accessor>,
    #[serde(deserialize_with = "objects")]
    pub buffer_views: Vec<BufferView>,
    #[serde(deserialize_with = "objects")]
    pub buffers: Vec<Buffer>,
    #[serde(deserialize_with = "objects")]
    pub materials: Vec<Material>,
    #[serde(deserialize_with = "objects")]
    pub textures: Vec<Texture>,
    #[serde(deserialize_with = "objects")]
    pub images: Vec<Image>,
    #[serde(deserialize_with = "objects")]
    pub samplers: Vec<Sampler>,
    #[serde(deserialize_with = "objects")]
    pub skins: Vec<Skin>,
    #[serde(deserialize_with = "objects")]
    pub animations: Vec<Animation>,
    pub cameras: Vec<serde::de::IgnoredAny>,
    pub extensions_used: Vec<String>,
    pub extensions_required: Vec<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Asset {
    pub version: String,
    pub generator: String,
    pub copyright: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Node {
    #[serde(deserialize_with = "name")]
    pub name: String,
    pub children: Vec<usize>,
    pub matrix: Option<[f32; 16]>,
    pub translation: Option<[f32; 3]>,
    pub rotation: Option<[f32; 4]>,
    pub scale: Option<[f32; 3]>,
    pub mesh: Option<usize>,
    pub skin: Option<usize>,
    pub weights: Option<Vec<f32>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Mesh {
    #[serde(deserialize_with = "name")]
    pub name: String,
    #[serde(deserialize_with = "objects")]
    pub primitives: Vec<Primitive>,
    pub weights: Vec<f32>,
    #[serde(rename = "extras", deserialize_with = "target_names")]
    target_names: Vec<String>,
}

/// The names of morph targets, which most programs store beside the format's own data.
fn target_names<'de, D: Deserializer<'de>>(input: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    struct Name(#[serde(deserialize_with = "name")] String);
    #[derive(Deserialize)]
    struct Extras {
        #[serde(rename = "targetNames")]
        names: Vec<Name>,
    }
    // Anything else may be there as well.
    let extras = Box::<RawValue>::deserialize(input)?;
    let extras: Option<Extras> = serde_json::from_str(extras.get()).ok();
    Ok(extras
        .map_or(Vec::new(), |extras| extras.names.into_iter().map(|Name(name)| name).collect()))
}

impl Mesh {
    pub fn target_name(&self, target: usize) -> String {
        self.target_names.get(target).cloned().unwrap_or_else(|| format!("target {target}"))
    }

    /// The most morph targets that any part has.
    pub fn targets(&self) -> usize {
        self.primitives.iter().map(|primitive| primitive.targets.len()).max().unwrap_or(0)
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Primitive {
    pub attributes: BTreeMap<String, usize>,
    pub indices: Option<usize>,
    pub material: Option<usize>,
    pub mode: Option<u32>,
    pub targets: Vec<BTreeMap<String, usize>>,
    pub extensions: PrimitiveExtensions,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct PrimitiveExtensions {
    #[serde(rename = "KHR_draco_mesh_compression")]
    pub draco: Option<Draco>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Draco {
    pub buffer_view: usize,
    pub attributes: BTreeMap<String, u32>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Accessor {
    pub buffer_view: Option<usize>,
    pub byte_offset: usize,
    pub component_type: u32,
    pub normalized: bool,
    pub count: usize,
    #[serde(rename = "type")]
    pub kind: String,
    pub sparse: Option<Sparse>,
}

#[derive(Deserialize)]
pub struct Sparse {
    pub count: usize,
    pub indices: SparseIndices,
    pub values: SparseValues,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SparseIndices {
    pub buffer_view: usize,
    #[serde(default)]
    pub byte_offset: usize,
    pub component_type: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SparseValues {
    pub buffer_view: usize,
    #[serde(default)]
    pub byte_offset: usize,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct BufferView {
    pub buffer: usize,
    pub byte_offset: usize,
    pub byte_length: usize,
    pub byte_stride: Option<usize>,
    pub extensions: BufferViewExtensions,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct BufferViewExtensions {
    #[serde(rename = "EXT_meshopt_compression", alias = "KHR_meshopt_compression")]
    pub meshopt: Option<Meshopt>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Meshopt {
    pub buffer: usize,
    #[serde(default)]
    pub byte_offset: usize,
    pub byte_length: usize,
    pub byte_stride: usize,
    pub count: usize,
    pub mode: String,
    #[serde(default)]
    pub filter: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Buffer {
    pub uri: Option<String>,
}

#[derive(Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Material {
    #[serde(deserialize_with = "name")]
    pub name: String,
    pub pbr_metallic_roughness: Metal,
    pub normal_texture: Option<TextureInfo>,
    pub occlusion_texture: Option<TextureInfo>,
    pub emissive_texture: Option<TextureInfo>,
    pub emissive_factor: [f32; 3],
    pub alpha_mode: Option<String>,
    pub alpha_cutoff: f32,
    pub double_sided: bool,
    pub extensions: MaterialExtensions,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            name: String::new(),
            pbr_metallic_roughness: Metal::default(),
            normal_texture: None,
            occlusion_texture: None,
            emissive_texture: None,
            emissive_factor: [0.0; 3],
            alpha_mode: None,
            alpha_cutoff: 0.5,
            double_sided: false,
            extensions: MaterialExtensions::default(),
        }
    }
}

#[derive(Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Metal {
    pub base_color_factor: [f32; 4],
    pub base_color_texture: Option<TextureInfo>,
    pub metallic_factor: f32,
    pub roughness_factor: f32,
    pub metallic_roughness_texture: Option<TextureInfo>,
}

impl Default for Metal {
    fn default() -> Self {
        Self {
            base_color_factor: [1.0; 4],
            base_color_texture: None,
            metallic_factor: 1.0,
            roughness_factor: 1.0,
            metallic_roughness_texture: None,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct MaterialExtensions {
    #[serde(rename = "KHR_materials_pbrSpecularGlossiness")]
    pub specular_glossiness: Option<Gloss>,
    #[serde(rename = "KHR_materials_unlit")]
    pub unlit: Option<serde::de::IgnoredAny>,
    #[serde(rename = "KHR_materials_emissive_strength")]
    pub emissive_strength: Option<EmissiveStrength>,
    #[serde(rename = "KHR_materials_ior")]
    pub ior: Option<Ior>,
    #[serde(rename = "KHR_materials_specular")]
    pub specular: Option<Specular>,
}

#[derive(Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Gloss {
    pub diffuse_factor: [f32; 4],
    pub diffuse_texture: Option<TextureInfo>,
    pub specular_factor: [f32; 3],
    pub glossiness_factor: f32,
    pub specular_glossiness_texture: Option<TextureInfo>,
}

impl Default for Gloss {
    fn default() -> Self {
        Self {
            diffuse_factor: [1.0; 4],
            diffuse_texture: None,
            specular_factor: [1.0; 3],
            glossiness_factor: 1.0,
            specular_glossiness_texture: None,
        }
    }
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub struct EmissiveStrength {
    #[serde(default = "one")]
    pub emissive_strength: f32,
}

#[derive(Deserialize, Clone, Copy)]
pub struct Ior {
    #[serde(default = "glass")]
    pub ior: f32,
}

fn one() -> f32 {
    1.0
}

fn glass() -> f32 {
    1.5
}

#[derive(Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Specular {
    pub specular_factor: f32,
    pub specular_color_factor: [f32; 3],
    pub specular_texture: Option<serde::de::IgnoredAny>,
    pub specular_color_texture: Option<serde::de::IgnoredAny>,
}

impl Default for Specular {
    fn default() -> Self {
        Self {
            specular_factor: 1.0,
            specular_color_factor: [1.0; 3],
            specular_texture: None,
            specular_color_texture: None,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextureInfo {
    pub index: usize,
    #[serde(default)]
    pub tex_coord: usize,
    /// Of a normal texture.
    #[serde(default = "one")]
    pub scale: f32,
    /// Of an occlusion texture.
    #[serde(default = "one")]
    pub strength: f32,
    #[serde(default)]
    pub extensions: TextureInfoExtensions,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct TextureInfoExtensions {
    #[serde(rename = "KHR_texture_transform")]
    pub transform: Option<TextureTransform>,
}

#[derive(Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TextureTransform {
    pub offset: [f32; 2],
    pub rotation: f32,
    pub scale: [f32; 2],
    pub tex_coord: Option<usize>,
}

impl Default for TextureTransform {
    fn default() -> Self {
        Self { offset: [0.0; 2], rotation: 0.0, scale: [1.0; 2], tex_coord: None }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Texture {
    source: Option<usize>,
    pub sampler: Option<usize>,
    extensions: TextureExtensions,
}

impl Texture {
    /// The best version that can be read.
    pub fn image(&self) -> Option<usize> {
        let TextureExtensions { basis, webp, dds } = &self.extensions;
        [basis, webp, dds].into_iter().flatten().find_map(|e| e.source).or(self.source)
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct TextureExtensions {
    #[serde(rename = "KHR_texture_basisu")]
    basis: Option<TextureSource>,
    #[serde(rename = "EXT_texture_webp")]
    webp: Option<TextureSource>,
    #[serde(rename = "MSFT_texture_dds")]
    dds: Option<TextureSource>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct TextureSource {
    source: Option<usize>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Image {
    #[serde(deserialize_with = "name")]
    pub name: String,
    pub uri: Option<String>,
    pub buffer_view: Option<usize>,
}

#[derive(Deserialize, Default, Clone, Copy)]
#[serde(default, rename_all = "camelCase")]
pub struct Sampler {
    pub mag_filter: Option<u32>,
    pub wrap_s: Option<u32>,
    pub wrap_t: Option<u32>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Skin {
    pub joints: Vec<usize>,
    pub inverse_bind_matrices: Option<usize>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Animation {
    #[serde(deserialize_with = "name")]
    pub name: String,
    #[serde(deserialize_with = "objects")]
    pub channels: Vec<Channel>,
    #[serde(deserialize_with = "objects")]
    pub samplers: Vec<AnimationSampler>,
}

#[derive(Deserialize)]
pub struct Channel {
    pub sampler: usize,
    pub target: Target,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Target {
    pub node: Option<usize>,
    #[serde(deserialize_with = "name")]
    pub path: String,
}

#[derive(Deserialize)]
pub struct AnimationSampler {
    pub input: usize,
    pub output: usize,
    #[serde(default)]
    pub interpolation: Option<String>,
}
