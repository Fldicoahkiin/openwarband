//! Buffers, accessors and the compression of both.

use super::{
    damaged,
    json::{self, Root},
};
use crate::{Beside, Result, Source};
use draco_core::{DecodeLimits, MeshDecoder};
use std::{cell::OnceCell, sync::Arc};

pub struct Data<'a> {
    pub source: &'a Source<'a>,
    root: &'a Root,
    binary: Option<&'a [u8]>,
    /// Buffers from other files or from the JSON part.
    buffers: Vec<OnceCell<Arc<[u8]>>>,
    /// Unpacked buffer views.
    views: Vec<OnceCell<Vec<u8>>>,
}

/// A mesh that Draco held.
pub struct Draco<'a> {
    mesh: draco_core::Mesh,
    attributes: &'a std::collections::BTreeMap<String, u32>,
    pub indices: Vec<u32>,
}

impl<'a> Data<'a> {
    pub fn new(source: &'a Source<'a>, root: &'a Root, binary: Option<&'a [u8]>) -> Self {
        Self {
            source,
            root,
            binary,
            buffers: root.buffers.iter().map(|_| OnceCell::new()).collect(),
            views: root.buffer_views.iter().map(|_| OnceCell::new()).collect(),
        }
    }

    /// The content of a `data:` URI or of a file beside the model.
    pub fn uri(&self, uri: &str) -> Result<Beside> {
        let Some(rest) = uri.strip_prefix("data:") else {
            return self.source.beside(&unescape(uri));
        };
        let Some((_, text)) = rest.split_once(";base64,") else {
            return Ok(Err("the text in it is not base64".into()));
        };
        self.source.spend(text.len() as u64, "a file in the JSON part")?;
        Ok(base64(text.as_bytes()).map(Arc::from).ok_or("the base64 text is damaged".into()))
    }

    fn buffer(&self, index: usize) -> Result<&[u8]> {
        let buffer =
            self.root.buffers.get(index).ok_or_else(|| damaged("a buffer does not exist"))?;
        let Some(uri) = &buffer.uri else {
            return self.binary.ok_or_else(|| damaged("the binary part is missing"));
        };
        if let Some(bytes) = self.buffers[index].get() {
            return Ok(bytes);
        }
        let bytes = self.uri(uri)?.map_err(|why| {
            let shown: String = uri.chars().take(60).collect();
            damaged(format!("the buffer `{shown}`: {why}. Keep it next to the model"))
        })?;
        Ok(self.buffers[index].get_or_init(|| bytes))
    }

    fn part(&self, buffer: usize, offset: usize, length: usize) -> Result<&[u8]> {
        let bytes = self.buffer(buffer)?;
        offset.checked_add(length).and_then(|end| bytes.get(offset..end)).ok_or_else(|| {
            damaged(format!("{length} bytes at {offset} go beyond the end of buffer {buffer}"))
        })
    }

    pub fn view(&self, index: usize) -> Result<&[u8]> {
        let view = self
            .root
            .buffer_views
            .get(index)
            .ok_or_else(|| damaged("a buffer view does not exist"))?;
        let Some(packed) = &view.extensions.meshopt else {
            return self.part(view.buffer, view.byte_offset, view.byte_length);
        };
        if let Some(bytes) = self.views[index].get() {
            return Ok(bytes);
        }
        let bytes = self.meshopt(packed)?;
        Ok(self.views[index].get_or_init(|| bytes))
    }

    /// <https://github.com/KhronosGroup/glTF/tree/main/extensions/2.0/Vendor/EXT_meshopt_compression>
    fn meshopt(&self, packed: &json::Meshopt) -> Result<Vec<u8>> {
        let data = self.part(packed.buffer, packed.byte_offset, packed.byte_length)?;
        let (count, stride) = (packed.count, packed.byte_stride);
        let whole = |ok: bool| {
            if ok {
                Ok(())
            } else {
                Err(damaged("a compressed buffer view states sizes that cannot be"))
            }
        };
        whole(stride > 0 && stride <= 256)?;
        let size =
            count.checked_mul(stride).ok_or_else(|| damaged("a buffer view is too large"))?;
        self.source.spend(size as u64, "a compressed buffer view")?;
        let wrong =
            |error: meshoptimizer::Error| damaged(format!("a compressed buffer view: {error}"));
        if packed.mode == "ATTRIBUTES" {
            whole(stride % 4 == 0)?;
            let mut out = vec![0; size];
            meshoptimizer::decode_vertex_buffer(&mut out, count, stride, data, data.len())
                .map_err(wrong)?;
            match packed.filter.as_str() {
                "" | "NONE" => {}
                "OCTAHEDRAL" => {
                    whole(stride == 4 || stride == 8)?;
                    meshoptimizer::decode_filter_oct(&mut out, count, stride).map_err(wrong)?;
                }
                "QUATERNION" => {
                    whole(stride == 8)?;
                    meshoptimizer::decode_filter_quat(&mut out, count, stride).map_err(wrong)?;
                }
                "EXPONENTIAL" => {
                    meshoptimizer::decode_filter_exp(&mut out, count, stride).map_err(wrong)?
                }
                "COLOR" => {
                    whole(stride == 4 || stride == 8)?;
                    meshoptimizer::decode_filter_color(&mut out, count, stride).map_err(wrong)?;
                }
                other => return Err(damaged(format!("the unknown filter `{other}`"))),
            }
            return Ok(out);
        }
        whole(stride == 2 || stride == 4)?;
        self.source.spend_on::<u32>(count, 0, "compressed indices")?;
        let mut indices = vec![0u32; count];
        match packed.mode.as_str() {
            "TRIANGLES" => {
                whole(count % 3 == 0)?;
                meshoptimizer::decode_index_buffer(&mut indices, count, data, data.len())
                    .map_err(wrong)?;
            }
            "INDICES" => {
                meshoptimizer::decode_index_sequence(&mut indices, count, data, data.len())
                    .map_err(wrong)?;
            }
            other => return Err(damaged(format!("the unknown compression mode `{other}`"))),
        }
        Ok(indices.iter().flat_map(|i| i.to_le_bytes().into_iter().take(stride)).collect())
    }

    /// The values of an accessor, `N` for each element. Missing ones are zero.
    pub fn rows<const N: usize>(&self, index: usize) -> Result<Vec<[f32; N]>> {
        let accessor =
            self.root.accessors.get(index).ok_or_else(|| damaged("an accessor does not exist"))?;
        let width = width(&accessor.kind)?;
        self.source.spend(accessor.count as u64 * N as u64 * 4, "an accessor")?;
        let component = Component::new(accessor.component_type, accessor.normalized)?;
        let mut out = vec![[0.0; N]; accessor.count];
        if let Some(view) = accessor.buffer_view {
            let stride = self.root.buffer_views.get(view).and_then(|v| v.byte_stride);
            let bytes = self.view(view)?;
            fill(&mut out, bytes, accessor.byte_offset, stride, width, component)?;
        }
        if let Some(sparse) = &accessor.sparse {
            if sparse.count > accessor.count {
                return Err(damaged("a sparse accessor replaces more values than it has"));
            }
            self.source.spend_on::<[f32; N]>(sparse.count, 8, "a sparse accessor")?;
            let mut places = vec![[0.0f64; 1]; sparse.count];
            let kind = Component::new(sparse.indices.component_type, false)?;
            fill(
                &mut places,
                self.view(sparse.indices.buffer_view)?,
                sparse.indices.byte_offset,
                None,
                1,
                kind,
            )?;
            let mut values = vec![[0.0; N]; sparse.count];
            fill(
                &mut values,
                self.view(sparse.values.buffer_view)?,
                sparse.values.byte_offset,
                None,
                width,
                component,
            )?;
            for ([place], value) in places.into_iter().zip(values) {
                *out.get_mut(place as usize).ok_or_else(|| {
                    damaged("a sparse accessor replaces a value that does not exist")
                })? = value;
            }
        }
        Ok(out)
    }

    /// As [`Self::rows`], with a fourth value of 1 where the element has three.
    pub fn rows_of_4(&self, index: usize) -> Result<Vec<[f32; 4]>> {
        let mut rows = self.rows::<4>(index)?;
        if width(&self.root.accessors[index].kind)? == 3 {
            rows.iter_mut().for_each(|row| row[3] = 1.0);
        }
        Ok(rows)
    }

    pub fn indices(&self, index: usize) -> Result<Vec<u32>> {
        let accessor =
            self.root.accessors.get(index).ok_or_else(|| damaged("an accessor does not exist"))?;
        let Some(view) = accessor.buffer_view else {
            return Err(damaged("indices without a buffer view"));
        };
        self.source.spend_on::<u32>(accessor.count, 8, "indices")?;
        let mut out = vec![[0.0f64; 1]; accessor.count];
        let component = Component::new(accessor.component_type, false)?;
        fill(&mut out, self.view(view)?, accessor.byte_offset, None, 1, component)?;
        Ok(out.into_iter().map(|[i]| i as u32).collect())
    }

    /// <https://github.com/KhronosGroup/glTF/tree/main/extensions/2.0/Khronos/KHR_draco_mesh_compression>
    pub fn draco(&self, packed: &'a json::Draco) -> Result<Draco<'a>> {
        let data = self.view(packed.buffer_view)?;
        // Any number of meshes may name the same data, and each one is unpacked again.
        self.source.spend(data.len() as u64, "a Draco mesh")?;
        let left = self.source.left();
        let limits = DecodeLimits::default()
            .with_max_points(left / 12)
            .with_max_faces(left / 12)
            .with_max_decoded_bytes(left);
        let mesh = MeshDecoder::new()
            .decode_bytes(data, limits)
            .map_err(|error| damaged(format!("a mesh compressed with Draco: {error}")))?;
        self.source
            .spend(mesh.num_faces() as u64 * 12 + mesh.num_points() as u64 * 12, "a Draco mesh")?;
        let indices = mesh.faces().iter().flat_map(|face| face.map(|point| point.0)).collect();
        Ok(Draco { mesh, attributes: &packed.attributes, indices })
    }
}

impl Draco<'_> {
    /// An attribute, if it is compressed. The accessor says what the numbers mean.
    pub fn rows(&self, data: &Data, name: &str, accessor: usize) -> Result<Option<Vec<[f32; 4]>>> {
        let Some(id) = self.attributes.get(name) else { return Ok(None) };
        let attribute = self
            .mesh
            .attribute_by_unique_id(*id)
            .ok_or_else(|| damaged(format!("Draco does not hold the attribute {name}")))?;
        let accessor = data
            .root
            .accessors
            .get(accessor)
            .ok_or_else(|| damaged("an accessor does not exist"))?;
        let count = self.mesh.num_points();
        data.source.spend(count as u64 * 16, "an attribute from Draco")?;
        let component = Component::new(accessor.component_type, accessor.normalized)?;
        let width = usize::from(attribute.num_components()).min(4);
        let values = attribute.read_f32s(count, width);
        if values.len() != count * width {
            return Err(damaged(format!("Draco holds too few values of {name}")));
        }
        let rest = if width == 3 { [0.0, 0.0, 0.0, 1.0] } else { [0.0; 4] };
        Ok(Some(
            values
                .chunks_exact(width.max(1))
                .map(|row| {
                    let mut out = rest;
                    out.iter_mut()
                        .zip(row)
                        .for_each(|(out, v)| *out = component.scale(f64::from(*v)) as f32);
                    out
                })
                .collect(),
        ))
    }
}

/// Values in an element.
fn width(kind: &str) -> Result<usize> {
    Ok(match kind {
        "SCALAR" => 1,
        "VEC2" => 2,
        "VEC3" => 3,
        "VEC4" | "MAT2" => 4,
        "MAT3" => 9,
        "MAT4" => 16,
        other => return Err(damaged(format!("the unknown accessor type `{other}`"))),
    })
}

#[derive(Clone, Copy)]
struct Component {
    kind: Kind,
    normalized: bool,
}

#[derive(Clone, Copy)]
enum Kind {
    I8,
    U8,
    I16,
    U16,
    U32,
    F32,
}

impl Component {
    fn new(kind: u32, normalized: bool) -> Result<Self> {
        let kind = match kind {
            5120 => Kind::I8,
            5121 => Kind::U8,
            5122 => Kind::I16,
            5123 => Kind::U16,
            5125 => Kind::U32,
            5126 => Kind::F32,
            other => return Err(damaged(format!("the unknown component type {other}"))),
        };
        Ok(Self { kind, normalized })
    }

    fn size(self) -> usize {
        match self.kind {
            Kind::I8 | Kind::U8 => 1,
            Kind::I16 | Kind::U16 => 2,
            Kind::U32 | Kind::F32 => 4,
        }
    }

    /// What a stored number stands for. -128 and -127 are both -1.
    fn scale(self, value: f64) -> f64 {
        let largest = match self.kind {
            Kind::I8 => 127.0,
            Kind::U8 => 255.0,
            Kind::I16 => 32767.0,
            Kind::U16 => 65535.0,
            Kind::U32 | Kind::F32 => return value,
        };
        if self.normalized { (value / largest).max(-1.0) } else { value }
    }

    fn read(self, b: &[u8]) -> f64 {
        self.scale(match self.kind {
            Kind::I8 => f64::from(b[0] as i8),
            Kind::U8 => f64::from(b[0]),
            Kind::I16 => f64::from(i16::from_le_bytes([b[0], b[1]])),
            Kind::U16 => f64::from(u16::from_le_bytes([b[0], b[1]])),
            Kind::U32 => f64::from(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
            Kind::F32 => f64::from(f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
        })
    }
}

trait Number: Copy {
    fn of(value: f64) -> Self;
}

impl Number for f32 {
    fn of(value: f64) -> Self {
        value as f32
    }
}

impl Number for f64 {
    fn of(value: f64) -> Self {
        value
    }
}

fn fill<const N: usize, T: Number>(
    out: &mut [[T; N]],
    bytes: &[u8],
    offset: usize,
    stride: Option<usize>,
    width: usize,
    component: Component,
) -> Result<()> {
    let size = component.size();
    let stride = stride.filter(|stride| *stride > 0).unwrap_or(size * width);
    let Some(last) = out.len().checked_sub(1) else { return Ok(()) };
    let end =
        last.checked_mul(stride).and_then(|n| n.checked_add(offset)?.checked_add(size * width));
    if end.is_none_or(|end| end > bytes.len()) {
        return Err(damaged(format!(
            "an accessor has {} elements, more than its buffer view",
            out.len()
        )));
    }
    for (n, row) in out.iter_mut().enumerate() {
        let element = &bytes[offset + n * stride..];
        for (value, part) in row.iter_mut().zip(element.chunks_exact(size)).take(width) {
            *value = T::of(component.read(part));
        }
    }
    Ok(())
}

fn base64(text: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut held) = (0u32, 0);
    for byte in text.iter().filter(|b| !b.is_ascii_whitespace() && **b != b'=') {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        bits = bits << 6 | u32::from(value);
        held += 6;
        if held >= 8 {
            held -= 8;
            out.push((bits >> held) as u8);
        }
    }
    Some(out)
}

/// Replaces `%20` and the like.
fn unescape(uri: &str) -> String {
    let bytes = uri.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let code = (bytes[at] == b'%')
            .then(|| uri.get(at + 1..at + 3).and_then(|hex| u8::from_str_radix(hex, 16).ok()))
            .flatten();
        out.push(code.unwrap_or(bytes[at]));
        at += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_of_any_length_is_read() {
        assert_eq!(base64(b"TWFu"), Some(b"Man".to_vec()));
        assert_eq!(base64(b"TWE="), Some(b"Ma".to_vec()));
        assert_eq!(base64(b"T*"), None);
    }

    #[test]
    fn escaped_names_are_read() {
        assert_eq!(unescape("a%20b%2"), "a b%2");
    }
}
