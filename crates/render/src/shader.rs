//! WGSL to the two shader formats the backends consume.
//!
//! Resource bindings are read from the shader itself, so a pipeline is described by its source
//! and entry points alone. Vulkan uses the group and binding numbers as they are written.
//! Direct3D 11 has one flat list of registers per resource class; they are handed out in
//! (group, binding) order.

use crate::{Error, Result};
use naga::{AddressSpace, ImageClass, ShaderStage, TypeInner, valid::ModuleInfo};
use openwarband_surface::validate;
use std::{
    collections::{BTreeMap, BTreeSet},
    hash::{DefaultHasher, Hash, Hasher},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SlotKind {
    Uniform,
    Storage,
    /// Storage that the shader writes to.
    Work,
    Texture,
    /// A mip level of a texture that the shader writes to.
    Image,
    Sampler,
}

/// One binding of a group.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Slot {
    pub binding: u32,
    pub kind: SlotKind,
    /// Direct3D 11 register within the class of `kind`.
    pub register: u32,
}

/// Bindings per group, indexed by group number.
pub(crate) type Layout = Vec<Vec<Slot>>;

pub(crate) struct Shader {
    pub name: String,
    /// Tells it from others, which may have the same name.
    pub mark: u64,
    module: naga::Module,
    info: ModuleInfo,
    pub layout: Layout,
    /// What Direct3D 11 runs, for shaders that are compiled ahead of time.
    #[cfg(windows)]
    pub ready: BTreeMap<&'static str, Vec<u8>>,
    /// It has a part that somebody else wrote, who may use any variables and any loops.
    pub foreign: bool,
}

impl Shader {
    /// The source may be in parts that build on each other.
    pub fn parse(name: &str, parts: &[&str]) -> Result<Self> {
        let source = &parts.concat();
        let error = |message| Error::Shader { name: name.into(), message };
        let module = naga::front::wgsl::parse_str(source)
            .map_err(|e| error(e.emit_to_string_with_path(source, name)))?;
        let info =
            validate(&module).map_err(|e| error(e.emit_to_string_with_path(source, name)))?;
        check_variables(&module).map_err(error)?;
        let layout = layout(&module).map_err(error)?;
        Ok(Self::made((name, source), module, info, layout, false))
    }

    /// A shader with a part that somebody else wrote. `bound` puts an end to its loops.
    pub fn with_foreign(
        name: &str,
        parts: &[&str],
        bound: impl FnOnce(&mut naga::Module),
    ) -> Result<Self> {
        let source = &parts.concat();
        let error = |message| Error::Shader { name: name.into(), message };
        let mut module = naga::front::wgsl::parse_str(source)
            .map_err(|e| error(e.emit_to_string_with_path(source, name)))?;
        bound(&mut module);
        let info =
            validate(&module).map_err(|e| error(e.emit_to_string_with_path(source, name)))?;
        let layout = layout(&module).map_err(error)?;
        Ok(Self::made((name, source), module, info, layout, true))
    }

    fn made(
        (name, source): (&str, &str),
        module: naga::Module,
        info: ModuleInfo,
        layout: Layout,
        foreign: bool,
    ) -> Self {
        let mut mark = DefaultHasher::new();
        source.hash(&mut mark);
        Self {
            name: name.into(),
            mark: mark.finish(),
            module,
            info,
            layout,
            #[cfg(windows)]
            ready: BTreeMap::new(),
            foreign,
        }
    }

    fn error(&self, message: impl ToString) -> Error {
        Error::Shader { name: self.name.clone(), message: message.to_string() }
    }

    pub fn spirv(&self, stage: ShaderStage, entry: &str) -> Result<Vec<u32>> {
        use naga::{
            back::spv,
            proc::{BoundsCheckPolicies, BoundsCheckPolicy},
        };
        // Direct3D 11 reads 0 outside of a texture, and skips what is written there. So does Vulkan with this, and
        // it skips by itself what is written.
        let checked = BoundsCheckPolicies {
            index: BoundsCheckPolicy::Restrict,
            buffer: BoundsCheckPolicy::Restrict,
            image_load: BoundsCheckPolicy::ReadZeroSkipWrite,
            binding_array: BoundsCheckPolicy::Restrict,
        };
        // The Vulkan viewport is flipped instead of the shader output.
        let mut options = spv::Options {
            lang_version: (1, 6),
            // Every loop of our own ends. Counting its steps would only cost time.
            force_loop_bounding: self.foreign,
            // Our own stay within what they read.
            bounds_check_policies: if self.foreign { checked } else { Default::default() },
            ..Default::default()
        };
        options.flags.remove(spv::WriterFlags::ADJUST_COORDINATE_SPACE);
        // On macOS the driver writes the names into Metal, where some of them, such as `level`, mean something else.
        if cfg!(target_os = "macos") {
            options.flags.remove(spv::WriterFlags::DEBUG);
        }
        let pipeline = spv::PipelineOptions { shader_stage: stage, entry_point: entry.into() };
        let words = spv::write_vec(&self.module, &self.info, &options, Some(&pipeline));
        let words = words.map_err(|e| self.error(e))?;
        if self.foreign {
            without_needless_layouts(&words).map_err(|e| self.error(e))
        } else {
            Ok(words)
        }
    }

    /// HLSL for shader model 5.0 and the name its entry point ended up with.
    #[cfg(any(windows, test))]
    pub fn hlsl(&self, stage: ShaderStage, entry: &str) -> Result<(String, String)> {
        use naga::back::hlsl;
        let mut binding_map = hlsl::BindingMap::new();
        for (group, slots) in (0..).zip(&self.layout) {
            for slot in slots {
                binding_map.insert(
                    naga::ResourceBinding { group, binding: slot.binding },
                    hlsl::BindTarget {
                        register: slot.register,
                        // Direct3D checks buffers and textures itself, but for uniform ones and variables.
                        restrict_indexing: self.foreign,
                        ..Default::default()
                    },
                );
            }
        }
        let options = hlsl::Options {
            shader_model: hlsl::ShaderModel::V5_0,
            binding_map,
            restrict_indexing: self.foreign,
            force_loop_bounding: self.foreign,
            ..Default::default()
        };
        let pipeline =
            hlsl::PipelineOptions { entry_point: Some((stage, entry.into())), multisampled: false };
        let mut text = String::new();
        let reflection = hlsl::Writer::new(&mut text, &options, &pipeline)
            .write(&self.module, &self.info, None)
            .map_err(|e| self.error(e))?;
        // Only the requested entry point is written, so there is one name.
        let name = match reflection.entry_point_names.into_iter().next() {
            Some(Ok(name)) => name,
            Some(Err(e)) => return Err(self.error(e)),
            None => return Err(self.error("no entry point was written")),
        };
        Ok((direct_samplers(&text).map_err(|e| self.error(e))?, name))
    }
}

/// Rejects variables that are structures or arrays.
///
/// naga gives every such type the memory layout it has in buffers, and Vulkan forbids a layout on
/// variables outside of buffers (VUID-StandaloneSpirv-None-10684,
/// <https://github.com/gfx-rs/wgpu/issues/7696>). Values of these types are fine, so shaders
/// build a structure in the expression that returns it.
fn check_variables(module: &naga::Module) -> std::result::Result<(), String> {
    let laid_out =
        |ty| matches!(module.types[ty].inner, TypeInner::Struct { .. } | TypeInner::Array { .. });
    let entry_points = module.entry_points.iter().map(|entry| &entry.function);
    let functions = module.functions.iter().map(|(_, function)| function).chain(entry_points);
    let locals = functions.flat_map(|f| f.local_variables.iter().map(|(_, v)| (&v.name, v.ty)));
    let own = |space| matches!(space, AddressSpace::Private | AddressSpace::WorkGroup);
    let globals = module.global_variables.iter().map(|(_, v)| v).filter(|v| own(v.space));
    match locals.chain(globals.map(|v| (&v.name, v.ty))).find(|&(_, ty)| laid_out(ty)) {
        Some((name, _)) => Err(format!(
            "variable {} is a structure or an array",
            name.as_deref().unwrap_or("without a name")
        )),
        None => Ok(()),
    }
}

/// Takes the memory layout from types that are in no buffer.
///
/// naga gives every structure and array one, and Vulkan forbids it on variables outside of buffers, see
/// [`check_variables`]. A type that is in both cannot be told apart, and is an error.
fn without_needless_layouts(words: &[u32]) -> std::result::Result<Vec<u32>, String> {
    const HEADER: usize = 5;
    const MATRIX: u32 = 24;
    const ARRAY: u32 = 28;
    const RUNTIME_ARRAY: u32 = 29;
    const STRUCT: u32 = 30;
    const POINTER: u32 = 32;
    const DECORATE: u32 = 71;
    const MEMBER_DECORATE: u32 = 72;
    // RowMajor, ColMajor, ArrayStride, MatrixStride and Offset.
    const LAYOUT: [u32; 5] = [4, 5, 6, 7, 35];
    // Uniform, PushConstant and StorageBuffer.
    const BUFFERS: [u32; 3] = [2, 9, 12];
    let instructions = || {
        let mut rest = words.get(HEADER..).unwrap_or_default();
        std::iter::from_fn(move || {
            let count = (*rest.first()? >> 16) as usize;
            let (one, after) = rest.split_at_checked(count.max(1))?;
            rest = after;
            Some(one)
        })
    };
    let mut parts: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    let (mut stored, mut open): (_, Vec<u32>) = (BTreeSet::new(), vec![]);
    // Structures and arrays, and types of variables outside of buffers.
    let (mut laid_out, mut variables) = (BTreeSet::new(), vec![]);
    for one in instructions() {
        match (one[0] & 0xffff, &one[1..]) {
            (MATRIX, [id, column, ..]) => _ = parts.insert(*id, vec![*column]),
            (ARRAY | RUNTIME_ARRAY, [id, inner, ..]) => {
                parts.insert(*id, vec![*inner]);
                laid_out.insert(*id);
            }
            (STRUCT, [id, members @ ..]) => {
                parts.insert(*id, members.to_vec());
                laid_out.insert(*id);
            }
            (POINTER, [_, class, inner]) if BUFFERS.contains(class) => open.push(*inner),
            (POINTER, [_, _, inner]) => variables.push(*inner),
            _ => {}
        }
    }
    while let Some(id) = open.pop() {
        if stored.insert(id) {
            open.extend(parts.get(&id).into_iter().flatten());
        }
    }
    if variables.iter().any(|id| stored.contains(id) && laid_out.contains(id)) {
        return Err("a variable has the type of something in a buffer".into());
    }
    let mut out = words[..HEADER].to_vec();
    for one in instructions() {
        let layout = match (one[0] & 0xffff, &one[1..]) {
            (DECORATE, [id, what, ..]) | (MEMBER_DECORATE, [id, _, what, ..]) => {
                LAYOUT.contains(what) && !stored.contains(id)
            }
            _ => false,
        };
        if !layout {
            out.extend(one);
        }
    }
    Ok(out)
}

fn layout(module: &naga::Module) -> std::result::Result<Layout, String> {
    let mut found = BTreeMap::new();
    for (_, global) in module.global_variables.iter() {
        let Some(binding) = global.binding else { continue };
        let kind = match (global.space, &module.types[global.ty].inner) {
            (AddressSpace::Uniform, _) => SlotKind::Uniform,
            (AddressSpace::Storage { access }, _)
                if !access.contains(naga::StorageAccess::STORE) =>
            {
                SlotKind::Storage
            }
            (AddressSpace::Storage { .. }, _) => SlotKind::Work,
            (AddressSpace::Handle, TypeInner::Image { class: ImageClass::Storage { .. }, .. }) => {
                SlotKind::Image
            }
            (AddressSpace::Handle, TypeInner::Image { .. }) => SlotKind::Texture,
            (AddressSpace::Handle, TypeInner::Sampler { .. }) => SlotKind::Sampler,
            _ => return Err(format!("binding {binding:?} has an unsupported kind")),
        };
        found.insert((binding.group, binding.binding), kind);
    }
    let mut layout = Layout::new();
    // Registers b, t, s and u. Read-only buffers and textures share t.
    let mut next = [0; 4];
    for ((group, binding), kind) in found {
        layout.resize(layout.len().max(group as usize + 1), vec![]);
        let class = match kind {
            SlotKind::Uniform => 0,
            SlotKind::Storage | SlotKind::Texture => 1,
            SlotKind::Sampler => 2,
            SlotKind::Work | SlotKind::Image => 3,
        };
        layout[group as usize].push(Slot { binding, kind, register: next[class] });
        next[class] += 1;
    }
    Ok(layout)
}

/// Rewrites naga's sampler access for shader model 5.0.
///
/// naga targets Direct3D 12 and reads every sampler from one heap of 2048 through an index
/// buffer, declared with register spaces that `ps_5_0` rejects. Each sampler becomes an ordinary
/// `SamplerState` on the register that the binding map gave it:
///
/// ```hlsl
/// static const SamplerState name = nagaSamplerHeap[nagaGroup1SamplerIndexArray[0]];
/// SamplerState name : register(s0);
/// ```
#[cfg(any(windows, test))]
fn direct_samplers(hlsl: &str) -> std::result::Result<String, String> {
    let mut out = String::with_capacity(hlsl.len());
    for line in hlsl.lines() {
        let heap =
            ["SamplerState nagaSamplerHeap[", "SamplerComparisonState nagaComparisonSamplerHeap["];
        if heap.iter().any(|h| line.starts_with(h))
            || (line.starts_with("StructuredBuffer<uint> nagaGroup")
                && line.contains("SamplerIndexArray"))
        {
            continue;
        }
        if let Some((declaration, access)) =
            line.strip_prefix("static const Sampler").and_then(|rest| rest.split_once(" = naga"))
        {
            let register = access
                .rsplit_once("SamplerIndexArray[")
                .and_then(|(_, tail)| tail.strip_suffix("]];"))
                .ok_or_else(|| format!("unexpected sampler declaration: {line}"))?;
            out.push_str(&format!("Sampler{declaration} : register(s{register});\n"));
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    if out.contains("SamplerHeap") || out.contains("SamplerIndexArray") {
        return Err("a sampler access was not converted for shader model 5.0".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene() -> Shader {
        Shader::parse("scene", &[crate::renderer::MESH, crate::renderer::SCENE]).unwrap()
    }

    #[test]
    fn registers_are_unique_within_a_class() {
        let slots: Vec<_> = scene().layout.concat();
        for kinds in [
            &[SlotKind::Uniform][..],
            &[SlotKind::Storage, SlotKind::Texture],
            &[SlotKind::Sampler],
        ] {
            let mut registers: Vec<_> =
                slots.iter().filter(|s| kinds.contains(&s.kind)).map(|s| s.register).collect();
            let count = registers.len();
            registers.dedup();
            assert!(count > 0 && registers.len() == count);
        }
    }

    #[test]
    fn samplers_get_their_own_register() {
        let (hlsl, _) = scene().hlsl(ShaderStage::Fragment, "plain").unwrap();
        assert!(hlsl.contains("SamplerComparisonState shadow_sampler : register(s0);"), "{hlsl}");
        assert!(hlsl.contains("SamplerState surface_sampler : register(s2);"), "{hlsl}");
        assert!(!hlsl.contains("space"), "{hlsl}");
    }

    #[test]
    fn unknown_sampler_code_is_an_error() {
        let text = "float4 c = t.Sample(nagaSamplerHeap[nagaGroup0SamplerIndexArray[i]], uv);";
        assert!(direct_samplers(text).is_err());
    }

    #[test]
    fn a_variable_that_vulkan_would_reject_is_an_error() {
        let source = "struct A { x: f32 } fn f() -> A { var a: A; a.x = 1.0; return a; }";
        let error = Shader::parse("layout", &[source]).err().unwrap();
        assert!(error.to_string().contains("variable a"), "{error}");
        assert!(
            Shader::parse("layout", &["struct A { x: f32 } fn f() -> A { return A(1.0); }"])
                .is_ok()
        );
    }

    #[test]
    fn what_somebody_else_wrote_reads_only_what_is_there() {
        let source = "@group(0) @binding(0) var<uniform> numbers: array<vec4f, 8>;
            @group(0) @binding(1) var<storage, read> list: array<f32>;
            @group(0) @binding(2) var picture: texture_2d<f32>;
            @fragment fn look(@builtin(position) at: vec4f) -> @location(0) vec4f {
                let far = i32(at.x) * 100000;
                var few = array(1.0, 2.0, 3.0);
                let read = numbers[far] + list[far] + few[far];
                return read + textureLoad(picture, vec2i(far), 0);
            }";
        let mut own = Shader::with_foreign("own", &[source], |_| ()).unwrap();
        own.foreign = false;
        let foreign = Shader::with_foreign("foreign", &[source], |_| ()).unwrap();
        let hlsl = |shader: &Shader| shader.hlsl(ShaderStage::Fragment, "look").unwrap().0;
        // One for the numbers, and one for the variable.
        let checks = |text: &str| text.matches("min(uint(").count();
        assert_eq!((checks(&hlsl(&own)), checks(&hlsl(&foreign))), (0, 2), "{}", hlsl(&foreign));

        // ArrayLength of the list, and how large the picture is.
        let asks = |shader: &Shader| {
            let words = shader.spirv(ShaderStage::Fragment, "look").unwrap();
            let mut rest = &words[5..];
            let mut asks = [0; 2];
            while let Some(first) = rest.first() {
                match first & 0xffff {
                    68 => asks[0] += 1,
                    103 => asks[1] += 1,
                    _ => {}
                }
                rest = &rest[(first >> 16) as usize..];
            }
            asks
        };
        assert_eq!(asks(&own), [0, 0]);
        let [lengths, sizes] = asks(&foreign);
        assert!(lengths > 0 && sizes > 0, "{lengths} and {sizes}");
    }

    #[test]
    fn mistakes_name_the_shader() {
        let error = Shader::parse("broken", &["fn a() { b(); }"]).err().unwrap();
        assert!(error.to_string().contains("broken"));
    }
}
