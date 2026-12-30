//! Compressed parts of GLB files against the decoders of the formats' authors, which are written in
//! C++. Runs with `--features official`, which needs CMake and a C++ compiler, and on Windows
//! `RUSTFLAGS=-Ctarget-feature=-crt-static`.
#![cfg(feature = "official")]

mod support;

use serde_json::{Map, Value, json};
use std::path::Path;
use support::{files, folder, gltf::compare};

/// Everything that is compressed in a file, unpacked by the official libraries, in the form that
/// `gltf.py` reads. Nothing if there is nothing to unpack.
fn unpack(path: &Path) -> Option<Vec<u8>> {
    let bytes = std::fs::read(path).unwrap();
    let length = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let root: Value = serde_json::from_slice(&bytes[20..20 + length]).unwrap();
    let binary = &bytes[28 + length..];
    let number = |v: &Value, key: &str| v[key].as_u64().unwrap_or(0) as usize;
    let mut out: Vec<u8> = Vec::new();
    let mut put = |data: &[u8]| {
        out.extend(data);
        json!([out.len() - data.len(), data.len()])
    };
    let (mut views, mut draco) = (Map::new(), Map::new());
    let all = root["bufferViews"].as_array().unwrap();
    for (n, view) in all.iter().enumerate() {
        let packed = &view["extensions"]["EXT_meshopt_compression"];
        if packed.is_null() {
            continue;
        }
        let start = number(packed, "byteOffset");
        let data = &binary[start..start + number(packed, "byteLength")];
        let (count, stride) = (number(packed, "count"), number(packed, "byteStride"));
        let filter = packed["filter"].as_str().unwrap_or("NONE");
        views.insert(
            n.to_string(),
            put(&meshopt(data, count, stride, packed["mode"].as_str(), filter)),
        );
    }
    let meshes = root["meshes"].as_array().unwrap();
    for primitive in meshes.iter().flat_map(|mesh| mesh["primitives"].as_array().unwrap()) {
        let packed = &primitive["extensions"]["KHR_draco_mesh_compression"];
        if packed.is_null() {
            continue;
        }
        let index = number(packed, "bufferView");
        let start = number(&all[index], "byteOffset");
        let data = &binary[start..start + number(&all[index], "byteLength")];
        let mesh = draco_decoder::decode_mesh_with_config_sync(data).unwrap();
        let mut parts = Map::new();
        let kind =
            if mesh.config.index_length() == mesh.config.index_count() * 2 { "<u2" } else { "<u4" };
        let indices = put(&mesh.data[..mesh.config.index_length() as usize]);
        parts.insert("indices".into(), json!([indices, kind, 1]));
        for attribute in mesh.config.attributes() {
            use draco_decoder::AttributeDataType as Type;
            let kind = match attribute.data_type() {
                Type::Int8 => "i1",
                Type::UInt8 => "u1",
                Type::Int16 => "<i2",
                Type::UInt16 => "<u2",
                Type::Int32 => "<i4",
                Type::UInt32 => "<u4",
                Type::Float32 => "<f4",
            };
            let start = attribute.offset() as usize;
            let place = put(&mesh.data[start..start + attribute.lenght() as usize]);
            parts.insert(attribute.unique_id().to_string(), json!([place, kind, attribute.dim()]));
        }
        draco.insert(index.to_string(), Value::Object(parts));
    }
    if views.is_empty() && draco.is_empty() {
        return None;
    }
    let mut file = serde_json::to_vec(&json!({ "views": views, "draco": draco })).unwrap();
    file.push(b'\n');
    file.extend(out);
    Some(file)
}

fn meshopt(data: &[u8], count: usize, stride: usize, mode: Option<&str>, filter: &str) -> Vec<u8> {
    macro_rules! vertices {
        ($size:literal) => {
            meshopt::decode_vertex_buffer::<[u8; $size]>(data, count).unwrap().into_flattened()
        };
    }
    match (mode, stride) {
        (Some("ATTRIBUTES"), _) => {
            let mut out = match stride {
                4 => vertices!(4),
                8 => vertices!(8),
                12 => vertices!(12),
                16 => vertices!(16),
                _ => panic!("a stride of {stride} bytes"),
            };
            let words = |out: &[u8]| -> Vec<[i16; 4]> {
                out.chunks_exact(8)
                    .map(|b| [0, 2, 4, 6].map(|n| i16::from_le_bytes([b[n], b[n + 1]])))
                    .collect()
            };
            let back = |values: Vec<[i16; 4]>| {
                values.iter().flatten().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>()
            };
            match (filter, stride) {
                ("NONE", _) => {}
                ("OCTAHEDRAL", 4) => {
                    let mut values: Vec<[i8; 4]> =
                        out.chunks_exact(4).map(|b| [0, 1, 2, 3].map(|n| b[n] as i8)).collect();
                    meshopt::decode_filter_oct(&mut values);
                    out = values.iter().flatten().map(|v| *v as u8).collect();
                }
                ("OCTAHEDRAL", 8) => {
                    let mut values = words(&out);
                    meshopt::decode_filter_oct(&mut values);
                    out = back(values);
                }
                ("QUATERNION", 8) => {
                    let mut values = words(&out);
                    meshopt::decode_filter_quat(&mut values);
                    out = back(values);
                }
                // Every number is unpacked on its own.
                ("EXPONENTIAL", _) => {
                    let mut values: Vec<[u32; 1]> = out
                        .chunks_exact(4)
                        .map(|b| [u32::from_le_bytes(b.try_into().unwrap())])
                        .collect();
                    meshopt::decode_filter_exp(&mut values);
                    out = values.iter().flat_map(|[v]| v.to_le_bytes()).collect();
                }
                _ => panic!("the filter {filter} with {stride} bytes"),
            }
            out
        }
        (Some("TRIANGLES"), 2) => {
            let indices = meshopt::decode_index_buffer::<u16>(data, count).unwrap();
            indices.iter().flat_map(|i| i.to_le_bytes()).collect()
        }
        (Some("TRIANGLES"), 4) => {
            let indices = meshopt::decode_index_buffer::<u32>(data, count).unwrap();
            indices.iter().flat_map(|i| i.to_le_bytes()).collect()
        }
        _ => panic!("the mode {mode:?} with {stride} bytes"),
    }
}

#[test]
#[ignore = "needs OPENWARBAND_MODELS and Python with numpy"]
fn compressed_meshes_are_what_the_official_decoders_make_of_them() {
    let mut found = 0;
    for path in files(&folder("OPENWARBAND_MODELS"), &["glb"]) {
        let Some(unpacked) = unpack(&path) else { continue };
        let file =
            std::env::temp_dir().join(format!("openwarband-unpacked-{}", std::process::id()));
        std::fs::write(&file, unpacked).unwrap();
        let [compared, all] = compare(&path, Some(&file));
        std::fs::remove_file(&file).unwrap();
        assert_eq!(compared, all);
        found += 1;
    }
    assert!(found > 0);
}

/// The C++ library takes the older `.basis` container. The compressed data is the same, so this
/// puts that of a KTX2 file into one. Both layouts are in
/// <https://github.com/BinomialLLC/basis_universal/wiki>.
fn as_basis(ktx: &[u8]) -> Vec<u8> {
    let u32_at = |at: usize| u32::from_le_bytes(ktx[at..at + 4].try_into().unwrap());
    let u64_at = |at: usize| u64::from_le_bytes(ktx[at..at + 8].try_into().unwrap()) as usize;
    let (width, height, levels) = (u32_at(20), u32_at(24), u32_at(40).max(1));
    assert_eq!(u32_at(44), 1, "BasisLZ");
    let global = u64_at(64);
    let counts = u32_at(global);
    let [endpoints, selectors, tables] = [4, 8, 12].map(|at| u32_at(global + at));
    let images = global + 20;
    let mut codebooks = images + levels as usize * 20;
    let mut out = Vec::new();
    let mut put = |value: u32, bytes: usize| out.extend(&value.to_le_bytes()[..bytes]);
    let alpha = u32_at(images + 16) > 0;
    let slices = levels * if alpha { 2 } else { 1 };
    let (header, slice) = (77, 23);
    let first = header + slices * slice;
    let data = first + endpoints + selectors + tables;
    // Signature, version, size of this header, and checksums that nobody looks at.
    put(0x4273, 2);
    put(0x13, 2);
    put(header, 2);
    put(0, 2);
    put(0, 4);
    put(0, 2);
    put(slices, 3);
    put(1, 3);
    put(0, 1);
    put(if alpha { 5 } else { 1 }, 2);
    put(0, 1);
    put(0, 3);
    [0; 3].iter().for_each(|zero| put(*zero, 4));
    put(counts & 0xffff, 2);
    put(first, 4);
    put(endpoints, 3);
    put(counts >> 16, 2);
    put(first + endpoints, 4);
    put(selectors, 3);
    put(first + endpoints + selectors, 4);
    put(tables, 4);
    put(header, 4);
    put(0, 4);
    put(0, 4);
    let mut packed: Vec<u8> = Vec::new();
    for level in 0..levels {
        let start = u64_at(80 + level as usize * 24);
        let image = images + level as usize * 20;
        let [w, h] = [width, height].map(|side| (side >> level).max(1));
        for part in 0..slices / levels {
            let (offset, length) =
                (u32_at(image + 4 + part as usize * 8), u32_at(image + 8 + part as usize * 8));
            put(0, 3);
            put(level, 1);
            put(part, 1);
            [w, h, w.div_ceil(4), h.div_ceil(4)].iter().for_each(|v| put(*v, 2));
            put(data + packed.len() as u32, 4);
            put(length, 4);
            put(0, 2);
            packed.extend(&ktx[start + offset as usize..][..length as usize]);
        }
    }
    for length in [endpoints, selectors, tables] {
        out.extend(&ktx[codebooks..codebooks + length as usize]);
        codebooks += length as usize;
    }
    out.extend(packed);
    let length = out.len() as u32 - header;
    out[8..12].copy_from_slice(&length.to_le_bytes());
    out
}

#[test]
#[ignore = "needs OPENWARBAND_MODELS"]
fn ktx2_images_are_what_the_official_transcoder_makes_of_them() {
    use basis_universal::transcoding::{TranscodeParameters, Transcoder, TranscoderTextureFormat};
    use openwarband_model::ImageData;
    let mut found = 0;
    for path in files(&folder("OPENWARBAND_MODELS"), &["glb"]) {
        for image in support::open(&path).images {
            let ImageData::Encoded(bytes) = &image.data else { continue };
            if !bytes.starts_with(b"\xabKTX 20") {
                continue;
            }
            let basis = as_basis(bytes);
            let mut transcoder = Transcoder::new();
            transcoder.prepare_transcoding(&basis).unwrap();
            let pixels = image.decode(false, &openwarband_model::Room::default()).unwrap();
            for (level, texels) in pixels.levels.iter().enumerate() {
                let expected = transcoder
                    .transcode_image_level(
                        &basis,
                        TranscoderTextureFormat::RGBA32,
                        TranscodeParameters { level_index: level as u32, ..Default::default() },
                    )
                    .unwrap();
                assert!(*texels == expected, "{} level {level}", image.name);
            }
            println!("{}: {:?}, {} levels", image.name, pixels.size, pixels.levels.len());
            found += 1;
        }
    }
    assert!(found > 0);
}
