//! Wavefront OBJ with its MTL files, through ufbx: <https://github.com/ufbx/ufbx>.

use super::{scene, text::Words};
use crate::{Certainty, Error, LossKind, Losses, Model, Reader, Result, Source, Space};
use std::collections::HashSet;

pub struct Obj;

const WORDS: [&[u8]; 9] = [b"v", b"vt", b"vn", b"f", b"o", b"g", b"s", b"mtllib", b"usemtl"];

impl Reader for Obj {
    fn name(&self) -> &str {
        "OBJ"
    }

    fn extensions(&self) -> &[&str] {
        &["obj"]
    }

    fn recognize(&self, source: &Source) -> Certainty {
        let mut words = Words::new("OBJ", source.bytes);
        // Comments come first, and the names of materials and objects.
        for _ in 0..256 {
            match words.here() {
                Some(b"v") => {
                    let place = [(); 3].map(|()| words.here());
                    let place = place.iter().all(|word| words.parse(*word).is_ok());
                    return if place { Certainty::Yes } else { Certainty::No };
                }
                Some(word) if !word.starts_with(b"#") && !WORDS.contains(&word) => {
                    return Certainty::No;
                }
                _ => {}
            }
            if !words.next_line() {
                return Certainty::No;
            }
        }
        Certainty::Maybe
    }

    fn read(&self, source: &Source) -> Result<Model> {
        let mut losses = Losses::default();
        let materials = materials(source, &mut losses)?;
        let options = ufbx::LoadOpts {
            file_format: ufbx::FileFormat::Obj,
            obj_mtl_data: materials.as_slice().into(),
            ..scene::options(source)
        };
        let scene = scene::load(source, "OBJ", options)?;
        let assume = source.assume;
        if assume.unit.is_none() || assume.front.is_none() || assume.up.is_none() {
            losses.add(
                LossKind::Changed,
                "a file without a unit and axes",
                "One unit is taken for 1 m, Y to be up, and Z to be ahead.",
                "Name them when opening the file if that is wrong.",
            );
        }
        let front = assume.front.unwrap_or((2, 1.0));
        let space = Space::facing(front, assume.up.unwrap_or((1, 1.0)), assume.unit.unwrap_or(1.0));
        let space = space.ok_or_else(|| Error::Damaged {
            format: "OBJ",
            what: "front and up are taken to be along the same axis".into(),
            at: None,
        })?;
        scene::build(source, "OBJ", &scene, space, Model { losses, ..Model::default() })
    }
}

/// All files with materials that the model names, one after the other.
fn materials(source: &Source, losses: &mut Losses) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut words = Words::new("OBJ", source.bytes);
    let mut seen = HashSet::new();
    let mut add = |bytes: &[u8]| {
        source.spend(bytes.len() as u64, "materials")?;
        out.extend_from_slice(bytes);
        out.push(b'\n');
        Ok::<_, Error>(())
    };
    while words.next_line() {
        if words.here() != Some(b"mtllib") {
            continue;
        }
        let line = words.rest();
        if !seen.insert(line) {
            continue;
        }
        // Several names may be on one line, but one name may also have spaces.
        if let Ok(bytes) = source.beside(&String::from_utf8_lossy(line))? {
            add(&bytes)?;
            continue;
        }
        for name in line.split(u8::is_ascii_whitespace).filter(|name| !name.is_empty()) {
            // A line with one name has been looked for already.
            if name.len() < line.len() && !seen.insert(name) {
                continue;
            }
            let name = String::from_utf8_lossy(name);
            match source.beside(&name)? {
                Ok(bytes) => add(&bytes)?,
                Err(why) => losses.add(
                    LossKind::Missing,
                    format_args!("the materials `{name}` ({why})"),
                    "The surfaces are white.",
                    "Put the MTL file next to the model.",
                ),
            }
        }
    }
    Ok(out)
}
