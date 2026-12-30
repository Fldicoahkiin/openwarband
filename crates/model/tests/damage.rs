//! Real files with random damage. They may give an error or a model, and nothing else: no panic, no
//! endless work and no more memory than the file may have. `OPENWARBAND_ROUNDS` sets how many versions of
//! each file are read, and `OPENWARBAND_SEED` where the numbers start.

#[path = "support/memory.rs"]
mod memory;
mod support;

use openwarband_model::{Folder, Image, ImageData, NoFiles, Readers, Result, Rig, Room, Source};
use std::{collections::BTreeMap, fs, path::PathBuf, sync::Mutex};
use support::{Scratch, files, folder, model, run};

const SECONDS: f32 = if cfg!(debug_assertions) { 60.0 } else { 6.0 };

/// Where panics came from. Those of other libraries are caught, and there are none from this one.
static PANICS: Mutex<BTreeMap<String, usize>> = Mutex::new(BTreeMap::new());

/// xorshift64*
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, end: usize) -> usize {
        (self.next() >> 16) as usize % end.max(1)
    }
}

/// One to eight pieces of damage. Half of them are near the start, where files say what follows.
fn damage(bytes: &[u8], random: &mut Random) -> Vec<u8> {
    let mut out = bytes.to_vec();
    for _ in 0..1 + random.below(8) {
        let near = if random.below(2) == 0 { out.len() } else { out.len().min(20_000) };
        let at = random.below(near);
        let length = (1 + random.below(24)).min(out.len() - at);
        match random.below(9) {
            0 => out[at] ^= 1 << random.below(8),
            1 => out[at] = random.next() as u8,
            2 => out[at..at + length].fill(0xff),
            3 => out[at..at + length].fill(0),
            4 => out[at..at + length].iter_mut().for_each(|b| *b = random.next() as u8),
            // Numbers in text, which would seldom stay numbers otherwise.
            5 | 6 => {
                let digits: Vec<usize> = (at..out.len().min(at + 400))
                    .filter(|n| out[*n].is_ascii_digit())
                    .take(1 + random.below(3))
                    .collect();
                digits.into_iter().for_each(|n| out[n] = b'0' + random.below(10) as u8);
            }
            7 => {
                let from = random.below(out.len() - length);
                out.copy_within(from..from + length, at);
            }
            _ if random.below(4) == 0 => out.truncate(at),
            _ => {
                out.drain(at..at + length);
            }
        }
        if out.is_empty() {
            return vec![0];
        }
    }
    out
}

/// Everything that a program does with a model.
fn use_up(source: &Source) -> Result<()> {
    let model = Readers::default().read(source)?;
    let rig = Rig::new(&model);
    let mut pose = model.rest();
    for clip in model.clips.iter().take(2) {
        for part in [0.0, 0.37, 1.0] {
            clip.apply(&model, clip.start + (clip.end - clip.start) * part, &mut pose);
        }
    }
    let solved = rig.solve(&pose);
    for placement in 0..model.placements.len().min(8) {
        model.deform(placement, &solved);
    }
    if let Some(clip) = model.clips.first() {
        clip.bind(&model, &model);
    }
    Ok(())
}

fn number(variable: &str, or: u64) -> u64 {
    std::env::var(variable).ok().and_then(|text| text.parse().ok()).unwrap_or(or)
}

/// Runs the work with many damaged versions of a file.
fn rounds(name: &str, bytes: &[u8], work: impl Fn(&[u8]) -> Result<()>) {
    let (count, seed) = (number("OPENWARBAND_ROUNDS", 150), number("OPENWARBAND_SEED", 1));
    let (mut read, mut most, mut longest) = (0, 0, 0.0f32);
    let limit = 3 * (64 << 20).max(bytes.len() * 64);
    for round in 0..count {
        let mut random = Random((seed + round).wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let damaged = damage(bytes, &mut random);
        // A crash in C code ends the test without a word, so this says which one it was.
        let mark = std::env::temp_dir().join("openwarband-damage.txt");
        fs::write(&mark, format!("{name}, seed {}\n", seed + round)).unwrap();
        let (result, memory, seconds) = memory::watched(|| work(&damaged));
        read += u64::from(result.is_ok());
        (most, longest) = (most.max(memory), longest.max(seconds));
        assert!(memory <= limit, "{name}, seed {}: {memory} bytes", seed + round);
        assert!(seconds < SECONDS, "{name}, seed {}: {seconds} s", seed + round);
    }
    println!(
        "{name}: {} bytes, {count} versions, {read} still read, {:.0} MB and {longest:.2} s at most",
        bytes.len(),
        most as f32 / 1e6,
    );
}

fn listen() {
    std::panic::set_hook(Box::new(|panic| {
        let place = panic.location().map_or("?".into(), ToString::to_string);
        if let Ok(mut panics) = PANICS.lock() {
            *panics.entry(place).or_default() += 1;
        }
        eprintln!("{panic}");
    }));
}

fn no_panics_here() {
    let panics = std::mem::take(&mut *PANICS.lock().unwrap());
    for (place, count) in &panics {
        println!("caught {count} times: {place}");
    }
    let ours = panics.keys().any(|place| place.replace('\\', "/").contains("model/src"));
    assert!(!ours, "a panic in this library");
}

#[test]
#[ignore = "needs OPENWARBAND_MODELS, OPENWARBAND_MMD, OPENWARBAND_BVH and Python with numpy and trimesh"]
fn damaged_files_give_an_error_or_a_model() {
    listen();
    let scratch = Scratch::new("damage");
    run("convert.py", &[model("CesiumMan.glb").to_str().unwrap(), scratch.text(), "20"]);
    run("obj.py", &[model("car.glb").to_str().unwrap(), scratch.text()]);
    let plain = scratch.0.join("plain.fbx");
    let mixamo = model("mixamo.fbx");
    run("fbx_rewrite.py", &["plain", mixamo.to_str().unwrap(), plain.to_str().unwrap()]);
    let mut paths: Vec<PathBuf> =
        ["gears", "facecap", "kira", "CesiumMan", "Fox", "Parrot", "alien"]
            .iter()
            .map(|name| model(&format!("{name}.glb")))
            .collect();
    paths.extend([mixamo, plain]);
    paths.extend(["model.smd", "motion.smd", "motion.bvh", "model.obj"].map(|n| scratch.0.join(n)));
    paths.extend(files(&folder("OPENWARBAND_BVH"), &["bvh"]));
    paths.extend(files(&folder("OPENWARBAND_MMD"), &["pmx"]));
    let short = |path: &PathBuf| path.metadata().unwrap().len() < 2_000_000;
    paths.extend(files(&folder("OPENWARBAND_MMD"), &["vmd"]).into_iter().filter(short));
    for path in paths {
        let name = path.file_name().unwrap().to_string_lossy();
        let bytes = fs::read(&path).unwrap();
        let beside = Folder(path.parent().unwrap().to_owned());
        rounds(&name, &bytes, |damaged| use_up(&Source::new(&name, damaged, &beside)));
    }
    no_panics_here();
}

/// The damaged part is the motion for a model that is whole, or the other way round.
#[test]
#[ignore = "needs OPENWARBAND_MMD"]
fn a_damaged_file_does_not_harm_its_partner() {
    listen();
    let mmd = folder("OPENWARBAND_MMD");
    let first = |extension: &str| {
        let mut paths = files(&mmd, &[extension]);
        paths.sort_by_key(|path| path.metadata().unwrap().len());
        fs::read(&paths[0]).unwrap()
    };
    let (pmx, vmd) = (first("pmx"), first("vmd"));
    let both = |pmx: &[u8], vmd: &[u8]| {
        let readers = Readers::default();
        let model = readers.read(&Source::new("model.pmx", pmx, &NoFiles))?;
        let motion = readers.read(&Source::new("motion.vmd", vmd, &NoFiles))?;
        for clip in &motion.clips {
            let (clip, _) = clip.bind(&motion, &model);
            let mut pose = model.rest();
            let rig = Rig::new(&model);
            for part in [0.1, 0.9] {
                clip.apply(&model, clip.end * part, &mut pose);
                rig.solve(&pose);
            }
        }
        Ok(())
    };
    rounds("a damaged motion", &vmd, |damaged| both(&pmx, damaged));
    rounds("a damaged model", &pmx, |damaged| both(damaged, &vmd));
    no_panics_here();
}

#[test]
#[ignore = "needs OPENWARBAND_MODELS and OPENWARBAND_MMD"]
fn damaged_images_give_an_error_or_pixels() {
    listen();
    let mut images: Vec<Image> = Vec::new();
    for name in ["facecap", "kira", "car", "steampunk_camera", "readyplayer.me", "Soldier"] {
        images.extend(support::open(&model(&format!("{name}.glb"))).images);
    }
    for path in files(&folder("OPENWARBAND_MMD"), &["png", "tga", "bmp", "jpg"]) {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        images.push(Image { name, data: ImageData::Encoded(fs::read(path).unwrap().into()) });
    }
    let small = image::RgbaImage::from_fn(33, 17, |x, y| image::Rgba([x as u8, y as u8, 7, 200]));
    for format in [image::ImageFormat::Tga, image::ImageFormat::Bmp, image::ImageFormat::WebP] {
        let mut bytes = std::io::Cursor::new(Vec::new());
        small.write_to(&mut bytes, format).unwrap();
        let data = ImageData::Encoded(bytes.into_inner().into());
        images.push(Image { name: format!("small {format:?}"), data });
    }
    // One of each kind, the smallest.
    let mut kinds: BTreeMap<[u8; 4], (String, Vec<u8>)> = BTreeMap::new();
    for image in images {
        let ImageData::Encoded(bytes) = &image.data else { continue };
        let start = [bytes[0], bytes[1], bytes[2], bytes[3]];
        let kept = kinds.entry(start).or_insert_with(|| (image.name.clone(), bytes.to_vec()));
        if bytes.len() < kept.1.len() {
            *kept = (image.name, bytes.to_vec());
        }
    }
    for (name, bytes) in kinds.into_values() {
        rounds(&name, &bytes, |damaged| {
            let data = ImageData::Encoded(damaged.into());
            let image = Image { name: name.clone(), data };
            image
                .decode(true, &Room::default())
                .and(image.decode(false, &Room::default()))
                .map(drop)
        });
    }
    no_panics_here();
}
