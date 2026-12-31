//! Looks over a remaster, and writes it with textures that a graphics card reads as they are.

use anyhow::{Context, Result, bail, ensure};
use openwarband_assets::Library;
use openwarband_remaster::{
    Pack,
    picture::{self, About, Reads},
    shape,
};
use openwarband_render::PixelFormat;
use openwarband_table::{Words, say, short};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
use texture_compressor::{Effort, Format, ImageView, Settings, encode_parallel};

/// Bytes that a pack may come to, one of its models, and one of the texts that go with it.
const MOST: u64 = 64 << 30;
const MOST_MODEL: u64 = 256 << 20;
const MOST_TEXT: u64 = 1 << 20;
/// How far a side of the box around a model may be off: in metres, and as a share of the side.
const OFF: [f32; 2] = [0.03, 0.03];

/// The numbers that Vulkan has for the blocks.
const BC5: u32 = 141;
const BC7: u32 = 145;
const BC7_SRGB: u32 = 146;

fn said(words: &Words) -> [&str; 2] {
    [&words.en, &words.zh]
}

/// The corners of the box around points.
fn around(points: impl Iterator<Item = [f32; 3]>) -> [[f32; 3]; 2] {
    points.fold([[f32::INFINITY; 3], [f32::NEG_INFINITY; 3]], |[low, high], point| {
        let each = |f: fn(f32, f32) -> f32, a: [f32; 3]| std::array::from_fn(|c| f(a[c], point[c]));
        [each(f32::min, low), each(f32::max, high)]
    })
}

/// The box around the finest level of a mesh of the game.
fn original(library: &Library, name: &str) -> Option<[[f32; 3]; 2]> {
    let parts = library.meshes(name).ok()?;
    let read = parts.iter().filter_map(|part| part.archive.geometry(part.mesh, None).ok());
    let points: Vec<_> = read.flat_map(|part| part.vertices).map(|v| v.position).collect();
    (!points.is_empty()).then(|| around(points.into_iter()))
}

/// How far the sides of two boxes are apart at most, in metres, and whether that is too much.
fn apart(old: [[f32; 3]; 2], new: [[f32; 3]; 2]) -> (f32, bool) {
    let mut most = 0.0f32;
    let mut wrong = false;
    for c in 0..3 {
        let room = OFF[0].max((old[1][c] - old[0][c]) * OFF[1]);
        for end in 0..2 {
            let off = (old[end][c] - new[end][c]).abs();
            most = most.max(off);
            wrong |= off > room;
        }
    }
    (most, wrong)
}

/// Reads everything that a pack has, and says what is wrong with it. With the game, also what does not fit it.
pub fn check(folder: &Path, library: Option<&Library>) -> Result<Value> {
    let pack = Pack::open(folder).with_context(|| nothing(folder))?;
    let mut problems: Vec<Words> =
        pack.problems.iter().map(|problem| say!("{problem}", "{problem}")).collect();
    let mut meshes = BTreeMap::new();
    for (name, path) in &pack.meshes {
        let shape = match shape::read(path, name) {
            Ok(shape) => shape,
            Err(why) => {
                problems.push(why);
                continue;
            }
        };
        let triangles = |parts: &Vec<shape::Part>| parts.iter().map(|p| p.indices.len() / 3).sum();
        let levels: BTreeMap<usize, usize> =
            shape.levels.iter().map(|(level, parts)| (*level, triangles(parts))).collect();
        for object in &shape.unused {
            problems.push(say!(
                "{name}.glb: the object `{object}` is no level of this mesh",
                "{name}.glb：物体 `{object}` 不是这个网格的哪一级"
            ));
        }
        for wanted in [1, 2] {
            if !levels.contains_key(&wanted) {
                problems.push(say!(
                    "{name}.glb has no `{name}.lod{wanted}`",
                    "{name}.glb 里没有 `{name}.lod{wanted}`"
                ));
            }
        }
        let parts = || shape.levels.iter().flat_map(|(_, parts)| parts);
        let mut materials: Vec<&str> = parts().map(|part| &*part.material).collect();
        materials.sort_unstable();
        materials.dedup();
        for material in &materials {
            let known = material.strip_prefix("materials/").unwrap_or(material);
            let is_original = library.is_some_and(|own| own.any_material(material).is_some());
            if !is_original && !pack.materials.contains_key(&known.to_ascii_lowercase()) {
                let material = short(material);
                problems.push(say!(
                    "{name}.glb needs the material `{material}`, which is not in the pack, and none of the game",
                    "{name}.glb 要用材质 `{material}`，包里没有，也不是游戏的材质"
                ));
            }
        }
        let mut about = json!({ "triangles": levels, "materials": materials });
        if let Some(library) = library {
            let points = shape.levels[0].1.iter().flat_map(|part| &part.vertices);
            let new = around(points.map(|vertex| vertex.position));
            match original(library, name) {
                None => {
                    problems.push(say!("the game has no mesh `{name}`", "游戏里没有网格 `{name}`"))
                }
                Some(old) => {
                    let (off, wrong) = apart(old, new);
                    about["metres_off"] = json!(off);
                    let own = library.meshes(name).unwrap_or_default();
                    let own: BTreeSet<_> = own.iter().map(|part| &part.mesh.material).collect();
                    about["original_materials"] = json!(own);
                    if wrong {
                        let cm = off * 100.0;
                        problems.push(say!(
                            "{name}.glb is {cm:.1} cm off the original at one side: {new:?} instead of {old:?}",
                            "{name}.glb 有一边和原版差 {cm:.1} 厘米：现在是 {new:?}，原版是 {old:?}"
                        ));
                    }
                }
            }
        }
        meshes.insert(name, about);
    }
    if let Some(library) = library {
        for name in pack.replace.keys().filter(|name| library.any_material(name).is_none()) {
            problems.push(say!(
                "replace.lua: the game has no material `{name}`",
                "replace.lua：游戏里没有材质 `{name}`"
            ));
        }
        for name in pack.textures.keys().filter(|name| library.texture(name).is_err()) {
            problems.push(say!("the game has no texture `{name}`", "游戏里没有贴图 `{name}`"));
        }
    }
    let mut pictures = BTreeMap::new();
    for (name, path, reads) in all_pictures(&pack) {
        match picture::read(&path, reads, picture::LONGEST) {
            Ok(image) => {
                let bytes: usize = image.levels.iter().map(Vec::len).sum();
                let format = format!("{:?}", image.format);
                pictures.insert(
                    name,
                    json!({ "size": image.size, "format": format, "megabytes": bytes as f64 / 1e6 }),
                );
            }
            Err(why) => problems.push(why),
        }
    }
    let replace: BTreeMap<_, _> = pack
        .replace
        .iter()
        .map(|(old, new)| (old, json!({ "material": new.material, "metres": new.metres })))
        .collect();
    Ok(json!({
        "pack": pack.name,
        "meshes": meshes,
        "pictures": pictures,
        "replace": replace,
        "problems": problems.iter().map(said).collect::<Vec<_>>(),
    }))
}

fn read(path: &Path, most: u64) -> Result<Vec<u8>> {
    openwarband_remaster::bytes(path, most).map_err(|why| anyhow::anyhow!("{why}"))
}

fn nothing(folder: &Path) -> String {
    let shown = folder.display();
    say!(
        "{shown} has no `remaster` folder, and no meshes, materials or textures either",
        "{shown} 里没有 `remaster` 文件夹，也没有 meshes、materials 或 textures"
    )
    .to_string()
}

/// Every picture of a pack with its place in the pack, without the ending.
fn all_pictures(pack: &Pack) -> Vec<(String, PathBuf, Reads)> {
    let mut out = vec![];
    for (name, made) in &pack.materials {
        let mut add = |kind: &str, path: &Path, reads| {
            out.push((format!("materials/{name}/{kind}"), path.to_owned(), reads));
        };
        add("color", &made.color, Reads::Color);
        let more = [
            ("normal", &made.normal, Reads::Slopes),
            ("orm", &made.orm, Reads::Numbers),
            ("emission", &made.emission, Reads::Color),
        ];
        for (kind, path, reads) in more {
            path.iter().for_each(|path| add(kind, path, reads));
        }
    }
    let textures = pack.textures.iter();
    out.extend(
        textures.map(|(name, path)| (format!("textures/{name}"), path.clone(), Reads::Color)),
    );
    out
}

/// Writes a pack anew into an empty folder. Its textures are at most `side` pixels long, and compressed. All sizes are
/// known before the first of them is unpacked.
pub fn pack(folder: &Path, out: &Path, side: u32, mut say_so: impl FnMut(&str)) -> Result<Value> {
    let pack = Pack::open(folder).with_context(|| nothing(folder))?;
    if let Some(problem) = pack.problems.first() {
        bail!("{problem}");
    }
    if out.exists() && fs::read_dir(out)?.next().is_some() {
        let shown = out.display();
        bail!("{}", say!("{shown} is not empty", "{shown} 不是空的"));
    }
    let pictures = all_pictures(&pack);
    let mut bytes = 0;
    for (_, path, reads) in &pictures {
        let about = picture::about(path, *reads).map_err(|why| anyhow::anyhow!("{why}"))?;
        if about.size.iter().any(|edge| edge % 4 != 0) {
            let (shown, [width, height]) = (path.display(), about.size);
            bail!(
                "{}",
                say!(
                    "{shown} has {width} × {height} pixels, and both have to be multiples of 4",
                    "{shown} 是 {width} × {height} 像素，两边都要是 4 的倍数"
                )
            );
        }
        // Everything is compressed in the end, and has all smaller levels then.
        bytes += About { packed: true, levels: usize::MAX, ..about }.bytes(side);
    }
    for path in pack.meshes.values() {
        bytes += fs::metadata(path)?.len();
    }
    if bytes > MOST {
        let (gb, most) = (bytes >> 30, MOST >> 30);
        bail!(
            "{}",
            say!(
                "it would come to {gb} GB, and {most} are the most",
                "一共要 {gb} GB，最多 {most} GB"
            )
        );
    }
    let inner = out.join("remaster");
    let write = |name: &str, bytes: &[u8]| -> Result<()> {
        let path = inner.join(name);
        fs::create_dir_all(path.parent().context("a file has a folder")?)?;
        fs::write(&path, bytes).with_context(|| path.display().to_string())
    };
    for (name, path) in &pack.meshes {
        // One that cannot be read is better found here than by those who play with it.
        shape::read(path, name).map_err(|why| anyhow::anyhow!("{why}"))?;
        write(&format!("meshes/{name}.glb"), &read(path, MOST_MODEL)?)?;
    }
    for entry in fs::read_dir(&pack.folder)?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        // Who made it and under which licence goes with it.
        let kept =
            [".lua", ".txt", ".md"].iter().any(|end| name.to_ascii_lowercase().ends_with(end));
        if kept && entry.file_type().is_ok_and(|kind| kind.is_file()) {
            write(&name, &read(&entry.path(), MOST_TEXT)?)?;
        }
    }
    let mut written = 0;
    for (n, (name, path, reads)) in pictures.iter().enumerate() {
        say_so(&format!("{}/{} {name}", n + 1, pictures.len()));
        let file = compressed(path, *reads, side)?;
        written += file.len();
        write(&format!("{name}.ktx2"), &file)?;
    }
    Ok(json!({
        "folder": out,
        "meshes": pack.meshes.len(),
        "pictures": pictures.len(),
        "megabytes": written as f64 / 1e6,
    }))
}

/// A picture as a KTX2 file: BC5 for slopes, which need two numbers, and BC7 for everything else.
fn compressed(path: &Path, reads: Reads, side: u32) -> Result<Vec<u8>> {
    let image = picture::read(path, reads, side).map_err(|why| anyhow::anyhow!("{why}"))?;
    let number = match reads {
        Reads::Slopes => BC5,
        Reads::Color => BC7_SRGB,
        Reads::Numbers | Reads::OldSlopes => BC7,
    };
    let wanted = if number == BC5 { PixelFormat::Bc5 } else { PixelFormat::Bc7 };
    if image.format == wanted {
        return Ok(ktx2(number, image.size, &image.levels));
    }
    let mut levels = vec![];
    for level in 0..image.levels.len() {
        let [width, height] = image.level_size(level);
        let pixels = image.plain(level);
        let blocks = if number == BC5 {
            let slopes: Vec<u8> =
                pixels.as_chunks::<4>().0.iter().flat_map(|[x, y, ..]| [*x, *y]).collect();
            let view = ImageView::rg8(&slopes, width, height, width as usize * 2)?;
            encode_parallel(view, &Settings::new(Format::Bc5, Effort::Quality))?
        } else {
            let view = ImageView::rgba8(&pixels, width, height, width as usize * 4)?;
            encode_parallel(view, &Settings::new(Format::Bc7, Effort::Balanced))?
        };
        levels.push(blocks);
    }
    ensure!(!levels.is_empty(), "{} has no pixels", path.display());
    Ok(ktx2(number, image.size, &levels))
}

/// A file with blocks of 16 bytes, the largest level first in `levels`. Khronos, "KTX File Format Specification", 2.0,
/// and "Khronos Data Format Specification", 1.4, sections 5.6 and 5.12.
fn ktx2(format: u32, size: [u32; 2], levels: &[Vec<u8>]) -> Vec<u8> {
    const INDEX: usize = 80;
    let samples: &[[u32; 4]] = if format == BC5 {
        // 64 bits for red, and 64 for green.
        &[[63 << 16, 0, 0, u32::MAX], [1 << 24 | 63 << 16 | 64, 0, 0, u32::MAX]]
    } else {
        &[[127 << 16, 0, 0, u32::MAX]]
    };
    let model = if format == BC5 { 132 } else { 134 };
    let transfer = if format == BC7_SRGB { 2 } else { 1 };
    let block = 24 + 16 * samples.len() as u32;
    // Blocks of 4 by 4 pixels, with 16 bytes each.
    let mut words =
        vec![block + 4, 0, block << 16 | 2, transfer << 16 | 1 << 8 | model, 0x0303, 16, 0];
    words.extend(samples.as_flattened());
    let description = words.iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<u8>>();

    let start = INDEX + levels.len() * 24;
    let mut at = (start + description.len()).next_multiple_of(16);
    let mut out = b"\xabKTX 20\xbb\r\n\x1a\n".to_vec();
    let header = [format, 1, size[0], size[1], 0, 0, 1, levels.len() as u32, 0];
    let index = [start as u32, description.len() as u32, 0, 0];
    out.extend(header.iter().chain(&index).flat_map(|word| word.to_le_bytes()));
    // Nothing is shared between levels.
    out.extend([0; 16]);
    // The smallest level comes first in the file, and the largest first in the index.
    let mut places = vec![];
    for level in levels.iter().rev() {
        places.push([at as u64, level.len() as u64, level.len() as u64]);
        at = (at + level.len()).next_multiple_of(16);
    }
    out.extend(places.iter().rev().flatten().flat_map(|number| number.to_le_bytes()));
    out.extend(&description);
    for (level, [at, ..]) in levels.iter().rev().zip(&places) {
        out.resize(*at as usize, 0);
        out.extend(level);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// A picture with soft colours, as PNG.
    fn painted(path: &Path, edge: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut encoder = png::Encoder::new(fs::File::create(path).unwrap(), edge, edge);
        encoder.set_color(png::ColorType::Rgba);
        let pixels: Vec<u8> = (0..edge * edge).flat_map(|n| pixel(n % edge, n / edge)).collect();
        encoder.write_header().unwrap().write_image_data(&pixels).unwrap();
    }

    #[test]
    fn what_is_packed_looks_the_same() {
        let id = std::process::id();
        let scratch = Scratch(std::env::temp_dir().join(format!("openwarband-packing-{id}")));
        let from = scratch.0.join("from");
        let wood = from.join("remaster/materials/wood");
        let wave = |x: u32| ((x as f32 * 0.05).sin() * 60.0 + 128.0) as u8;
        painted(&wood.join("color.png"), 64, |x, y| [wave(x), wave(y), wave(x + y), 255]);
        painted(&wood.join("normal.png"), 64, |x, y| [wave(x), wave(y), 230, 255]);
        painted(&wood.join("orm.png"), 64, |x, y| [255, wave(x + 2 * y), 0, 255]);
        fs::write(from.join("remaster/replace.lua"), "return { [\"planks\"] = \"wood\" }").unwrap();
        fs::write(from.join("remaster/CREDITS.txt"), "me").unwrap();

        let out = scratch.0.join("out");
        pack(&from, &out, 32, |_| ()).unwrap();
        let packed = Pack::open(&out).unwrap();
        assert!(packed.problems.is_empty(), "{:?}", packed.problems);
        assert_eq!(packed.replace["planks"].material, "wood");
        assert_eq!(fs::read(out.join("remaster/CREDITS.txt")).unwrap(), b"me");
        let (old, new) = (Pack::open(&from).unwrap(), packed);
        let kinds = [PixelFormat::Bc7, PixelFormat::Bc5, PixelFormat::Bc7];
        for ((was, is), kind) in all_pictures(&old).iter().zip(all_pictures(&new)).zip(kinds) {
            let was = picture::read(&was.1, was.2, 32).unwrap();
            let is = picture::read(&is.1, is.2, 4096).unwrap();
            assert_eq!((is.format, is.size, is.levels.len()), (kind, [32, 32], 6));
            // BC5 has no third number, since it follows from the other two.
            let counted = if kind == PixelFormat::Bc5 { 2 } else { 4 };
            let (was, is) = (was.plain(0), is.plain(0));
            let pixels = was.as_chunks::<4>().0.iter().zip(is.as_chunks::<4>().0);
            let square = |(a, b): (&[u8; 4], &[u8; 4])| {
                (0..counted).map(|c| f32::from(a[c].abs_diff(b[c])).powi(2)).sum::<f32>()
            };
            let mean = pixels.map(square).sum::<f32>() / (was.len() / 4 * counted) as f32;
            assert!(mean < 6.0, "{kind:?} is {mean} off");
        }
    }

    #[test]
    fn a_folder_with_something_in_it_is_left_alone() {
        let id = std::process::id();
        let scratch = Scratch(std::env::temp_dir().join(format!("openwarband-packing-full-{id}")));
        painted(&scratch.0.join("materials/wood/color.png"), 4, |_, _| [9; 4]);
        let why = pack(&scratch.0, &scratch.0, 1024, |_| ()).unwrap_err().to_string();
        assert!(why.contains("is not empty"), "{why}");
        assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 1);
    }

    #[test]
    fn boxes_are_compared_side_by_side() {
        let old = [[-1.0, -1.0, 0.0], [1.0, 2.0, 0.5]];
        let turned = [[-1.0, -2.0, 0.0], [1.0, 1.0, 0.5]];
        assert_eq!(apart(old, turned), (1.0, true));
        // 3 % of the three metres from front to back, and 3 cm in height.
        let near = [[-1.0, -1.08, 0.0], [1.0, 2.0, 0.52]];
        assert!(!apart(old, near).1);
        assert!(apart(old, [[-1.0, -1.0, 0.0], [1.0, 2.0, 0.54]]).1);
    }
}
