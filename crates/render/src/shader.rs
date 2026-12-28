//! WGSL to the two shader formats the backends consume.
//!
//! Resource bindings are read from the shader itself, so a pipeline is described by its source
//! and entry points alone. Vulkan uses the group and binding numbers as they are written.
//! Direct3D 11 has one flat list of registers per resource class; they are handed out in
//! (group, binding) order.

use crate::{Error, Result};
use naga::{
    AddressSpace, ShaderStage, TypeInner,
    valid::{Capabilities, ModuleInfo, ValidationFlags, Validator},
};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SlotKind {
    Uniform,
    Storage,
    /// Storage that the shader writes to.
    Work,
    Texture,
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
    module: naga::Module,
    info: ModuleInfo,
    pub layout: Layout,
}

impl Shader {
    /// The source may be in parts that build on each other.
    pub fn parse(name: &str, parts: &[&str]) -> Result<Self> {
        let source = &parts.concat();
        let error = |message| Error::Shader { name: name.into(), message };
        let module = naga::front::wgsl::parse_str(source)
            .map_err(|e| error(e.emit_to_string_with_path(source, name)))?;
        let info = Validator::new(ValidationFlags::all(), Capabilities::empty())
            .validate(&module)
            .map_err(|e| error(e.emit_to_string_with_path(source, name)))?;
        check_variables(&module).map_err(error)?;
        let layout = layout(&module).map_err(error)?;
        Ok(Self { name: name.into(), module, info, layout })
    }

    fn error(&self, message: impl ToString) -> Error {
        Error::Shader { name: self.name.clone(), message: message.to_string() }
    }

    pub fn spirv(&self, stage: ShaderStage, entry: &str) -> Result<Vec<u32>> {
        use naga::back::spv;
        // The Vulkan viewport is flipped instead of the shader output.
        let mut options = spv::Options {
            lang_version: (1, 6),
            // Every loop here ends. Counting its steps would only cost time.
            force_loop_bounding: false,
            ..Default::default()
        };
        options.flags.remove(spv::WriterFlags::ADJUST_COORDINATE_SPACE);
        let pipeline = spv::PipelineOptions { shader_stage: stage, entry_point: entry.into() };
        spv::write_vec(&self.module, &self.info, &options, Some(&pipeline))
            .map_err(|e| self.error(e))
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
                    hlsl::BindTarget { register: slot.register, ..Default::default() },
                );
            }
        }
        let options = hlsl::Options {
            shader_model: hlsl::ShaderModel::V5_0,
            binding_map,
            restrict_indexing: false,
            force_loop_bounding: false,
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
            SlotKind::Work => 3,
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
        Shader::parse("scene", &crate::renderer::SCENE).unwrap()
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
    fn mistakes_name_the_shader() {
        let error = Shader::parse("broken", &["fn a() { b(); }"]).err().unwrap();
        assert!(error.to_string().contains("broken"));
    }
}
