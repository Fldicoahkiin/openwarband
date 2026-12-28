//! Small files that ask for a lot. Each has to be refused before the memory is used, and none may
//! take long.

#[path = "support/memory.rs"]
mod memory;

use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use wse3_model::{Error, Files, Image, ImageData, NoFiles, Readers, Result, Rig, Source};

/// What a file of a megabyte may take at most, to be read and to give one pose.
const SECONDS: f32 = if cfg!(debug_assertions) { 20.0 } else { 3.0 };
const TIMES: usize = 160;

/// Reads a file and says how many bytes it took at most.
fn measured(name: &str, bytes: &[u8], files: &dyn Files) -> (Result<()>, usize) {
    let read = || {
        let model = Readers::default().read(&Source::new(name, bytes, files))?;
        // What a file asks for may also come when it is played.
        let mut pose = model.rest();
        for clip in model.clips.iter().take(2) {
            clip.apply(&model, clip.end * 0.5, &mut pose);
        }
        Rig::new(&model).solve(&pose);
        Ok(())
    };
    timed(name, bytes.len(), read)
}

/// The same for a model and a motion for it: how long they take to be read, matched and played.
fn together(name: &str, model: &[u8], motion: &[u8]) {
    let read = || {
        let readers = Readers::default();
        let model = readers.read(&Source::new("model", model, &NoFiles))?;
        let motion = readers.read(&Source::new("motion", motion, &NoFiles))?;
        let (clip, _) = motion.clips[0].bind(&motion, &model);
        let mut pose = model.rest();
        clip.apply(&model, clip.end * 0.5, &mut pose);
        Rig::new(&model).solve(&pose);
        Ok(())
    };
    let size = model.len() + motion.len();
    let (result, most) = timed(name, size, read);
    result.unwrap();
    assert!(most <= TIMES * size, "{name} took {} times its size", most / size);
}

fn timed(name: &str, size: usize, read: impl Fn() -> Result<()>) -> (Result<()>, usize) {
    let (result, most, seconds) = memory::watched(read);
    println!(
        "{name}: {} bytes, {:.1} MB at most, {:.0} times the file, {seconds:.2} s, {}",
        size,
        most as f32 / 1e6,
        most as f32 / size as f32,
        result.as_ref().err().map_or("read".into(), |error| error.to_string()),
    );
    assert!(seconds < SECONDS, "{name} took {seconds} s");
    (result, most)
}

/// The file has to be refused for its size. Small ones may use 64 MB as well, and a list that grows
/// is there three times over for a moment.
fn refused(name: &str, bytes: &[u8], files: &dyn Files) {
    assert!(bytes.len() < 1 << 20);
    let (result, most) = measured(name, bytes, files);
    assert!(matches!(result, Err(Error::TooLarge(_))), "{name} was not refused for its size");
    assert!(most < 192 << 20, "{name} took {most} bytes");
}

fn gltf(root: serde_json::Value) -> Vec<u8> {
    let mut root = root;
    root["asset"] = json!({ "version": "2.0" });
    serde_json::to_vec(&root).unwrap()
}

/// A folder in which every name is the same large file, and that counts how often it is read.
struct Large(AtomicUsize);

impl Files for Large {
    fn read(&self, _: &str, limit: u64) -> std::io::Result<Vec<u8>> {
        self.0.fetch_add(1, Relaxed);
        let length = 8 << 20;
        if length > limit {
            return Err(std::io::ErrorKind::FileTooLarge.into());
        }
        Ok(vec![0; length as usize])
    }
}

#[test]
fn an_image_that_is_named_often_is_read_once() {
    let images: Vec<_> =
        (0..40).map(|n| json!({ "uri": if n % 2 == 0 { "a.png" } else { "./A.png" } })).collect();
    let files = Large(AtomicUsize::new(0));
    let (result, most) = measured("one-image.gltf", &gltf(json!({ "images": images })), &files);
    result.unwrap();
    assert_eq!(files.0.load(Relaxed), 1);
    assert!(most < 40 << 20);
}

#[test]
fn images_beyond_the_limit_are_an_error_and_not_missing() {
    struct Endless;
    impl Files for Endless {
        fn read(&self, _: &str, _: u64) -> std::io::Result<Vec<u8>> {
            Err(std::io::ErrorKind::FileTooLarge.into())
        }
    }
    refused("large-image.gltf", &gltf(json!({ "images": [{ "uri": "a.png" }] })), &Endless);
}

#[test]
fn morphs_are_counted_for_every_node() {
    // An empty target takes three bytes, and every node has morphs of its own.
    let targets = vec![json!({}); 2_000];
    let nodes = vec![json!({ "mesh": 0 }); 1_000];
    let file = gltf(json!({
        "accessors": [{ "componentType": 5126, "count": 3, "type": "VEC3" }],
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 }, "targets": targets }] }],
        "nodes": nodes,
    }));
    refused("morphs.gltf", &file, &NoFiles);
}

#[test]
fn a_mesh_is_counted_for_every_node() {
    let primitives: Vec<_> = (0..2_000)
        .map(|n| json!({ "attributes": { "POSITION": 0, "NORMAL": 0, format!("_{n}"): 0 }, "indices": 1 }))
        .collect();
    let file = gltf(json!({
        "accessors": [
            { "componentType": 5126, "count": 3, "type": "VEC3" },
            { "componentType": 5125, "count": 0, "type": "SCALAR", "bufferView": 0 },
        ],
        "bufferViews": [{ "buffer": 0, "byteLength": 0 }],
        "buffers": [{ "uri": "data:;base64," }],
        "meshes": [{ "primitives": primitives }],
        "nodes": vec![json!({ "mesh": 0 }); 4_000],
    }));
    refused("placements.gltf", &file, &NoFiles);
}

#[test]
fn triangles_without_indices_are_counted() {
    // Every primitive shares the vertices and gets a list of its own.
    let primitives = vec![json!({ "attributes": { "POSITION": 0, "NORMAL": 0 } }); 1_000];
    let file = gltf(json!({
        "accessors": [{ "componentType": 5126, "count": 60_000, "type": "VEC3" }],
        "meshes": [{ "primitives": primitives }],
        "nodes": [{ "mesh": 0 }],
    }));
    refused("no-indices.gltf", &file, &NoFiles);
}

#[test]
fn strips_are_counted_as_triangles() {
    let mut primitives =
        vec![json!({ "attributes": { "POSITION": 0, "NORMAL": 0 }, "mode": 5 }); 300];
    primitives
        .extend(vec![json!({ "attributes": { "POSITION": 0, "NORMAL": 0 }, "mode": 6 }); 300]);
    let file = gltf(json!({
        "accessors": [{ "componentType": 5126, "count": 50_000, "type": "VEC3" }],
        "meshes": [{ "primitives": primitives }],
        "nodes": [{ "mesh": 0 }],
    }));
    refused("strips.gltf", &file, &NoFiles);
}

#[test]
fn a_long_name_is_not_copied_to_every_part() {
    let primitives: Vec<_> = (0..2_000)
        .map(|n| json!({ "attributes": { "POSITION": 0, "NORMAL": 0, format!("_{n}"): 0 } }))
        .collect();
    let file = gltf(json!({
        "accessors": [{ "componentType": 5126, "count": 3, "type": "VEC3" }],
        "meshes": [{ "name": "x".repeat(200_000), "primitives": primitives }],
        "nodes": [{ "mesh": 0 }],
    }));
    let (result, most) = measured("long-name.gltf", &file, &NoFiles);
    result.unwrap();
    assert!(most < 40 << 20);
}

#[test]
fn flat_normals_are_counted_with_every_shape() {
    // A few vertices in many triangles, and many shapes that move them.
    let mut binary = Vec::new();
    [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0]
        .iter()
        .for_each(|v| binary.extend(v.to_le_bytes()));
    binary.extend([0u8, 1, 2].repeat(20_000));
    let text = {
        let digits = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut text = String::new();
        for part in binary.chunks(3) {
            let bits = part.iter().fold(0u32, |bits, b| bits << 8 | u32::from(*b))
                << (8 * (3 - part.len()));
            (0..4).for_each(|n| text.push(digits[(bits >> (18 - 6 * n) & 63) as usize] as char));
        }
        text
    };
    let file = gltf(json!({
        "accessors": [
            { "componentType": 5126, "count": 3, "type": "VEC3", "bufferView": 0 },
            { "componentType": 5121, "count": 60_000, "type": "SCALAR", "bufferView": 1 },
        ],
        "bufferViews": [{ "buffer": 0, "byteLength": 36 }, { "buffer": 0, "byteOffset": 36, "byteLength": 60_000 }],
        "buffers": [{ "uri": format!("data:;base64,{text}") }],
        "meshes": [{ "primitives": [{
            "attributes": { "POSITION": 0 },
            "indices": 1,
            "targets": vec![json!({ "POSITION": 0 }); 500],
        }] }],
        "nodes": [{ "mesh": 0 }],
    }));
    refused("flat-shapes.gltf", &file, &NoFiles);
}

#[test]
fn many_different_things_do_not_take_long() {
    // Lists that are searched for each of their entries get slow with the square of their length.
    let primitives: Vec<_> = (0..5_000)
        .map(|n| json!({ "attributes": { "POSITION": 0, format!("_{n}"): 0 }, "mode": 0 }))
        .collect();
    let names: Vec<_> = (0..60_000).map(|n| format!("X{n}")).collect();
    let file = gltf(json!({
        "accessors": [{ "componentType": 5126, "count": 3, "type": "VEC3" }],
        "meshes": [{ "primitives": primitives }],
        "nodes": [{ "mesh": 0 }],
        "extensionsUsed": names,
    }));
    measured("different.gltf", &file, &NoFiles).0.unwrap();
}

#[test]
fn many_missing_files_do_not_take_long() {
    let images: Vec<_> = (0..40_000).map(|n| json!({ "uri": format!("{n}") })).collect();
    refused("missing.gltf", &gltf(json!({ "images": images })), &NoFiles);
}

/// Fills a file up to a megabyte with one small thing after the other.
fn fill(
    before: &[u8],
    after: &[u8],
    comma: &[u8],
    thing: impl Fn(usize) -> Vec<u8>,
) -> (Vec<u8>, usize) {
    fill_to(1_000_000, before, after, comma, thing)
}

fn fill_to(
    size: usize,
    before: &[u8],
    after: &[u8],
    comma: &[u8],
    thing: impl Fn(usize) -> Vec<u8>,
) -> (Vec<u8>, usize) {
    let mut file = before.to_vec();
    let mut count = 0;
    while file.len() + after.len() < size {
        if count > 0 {
            file.extend(comma);
        }
        file.extend(thing(count));
        count += 1;
    }
    file.extend(after);
    (file, count)
}

/// Reads such a file, whether it can be read or not.
fn bounded(name: &str, file: &[u8], files: &dyn Files) {
    let (_, most) = measured(name, file, files);
    assert!(most <= TIMES * file.len(), "{name} took {} times its size", most / file.len());
}

/// Lists of the JSON part: the name, and what is around it.
const LISTS: [(&str, &str, &str); 23] = [
    ("scenes", "", ""),
    ("nodes", "", ""),
    ("meshes", "", ""),
    ("accessors", "", ""),
    ("bufferViews", "", ""),
    ("buffers", "", ""),
    ("materials", "", ""),
    ("textures", "", ""),
    ("images", "", ""),
    ("samplers", "", ""),
    ("skins", "", ""),
    ("animations", "", ""),
    ("cameras", "", ""),
    ("extensionsUsed", "", ""),
    ("children", r#""nodes":[{"#, "}]"),
    ("weights", r#""nodes":[{"#, "}]"),
    ("weights", r#""meshes":[{"#, "}]"),
    ("primitives", r#""nodes":[{"mesh":0}],"meshes":[{"#, "}]"),
    ("targetNames", r#""meshes":[{"extras":{"#, "}}]"),
    (
        "targets",
        r#""nodes":[{"mesh":0}],"meshes":[{"primitives":[{"attributes":{"POSITION":0},"#,
        "}]}]",
    ),
    ("joints", r#""nodes":[{}],"skins":[{"#, "}]"),
    ("channels", r#""nodes":[{}],"animations":[{"samplers":[{"input":1,"output":0}],"#, "}]"),
    ("samplers", r#""animations":[{"#, "}]"),
];

/// Things that others refer to.
const SHARED: &str = r#"{"asset":{"version":"2.0"},"#;
const ACCESSORS: &str = r#""accessors":[{"componentType":5126,"count":3,"type":"VEC3"},{"componentType":5126,"count":3,"type":"SCALAR"},{"componentType":5126,"count":30000,"type":"SCALAR"},{"componentType":5126,"count":30000,"type":"VEC4"}]"#;

#[test]
fn any_list_of_a_gltf_file_can_be_long() {
    let things = ["{}", "[]", "0", "\"\"", "null", "[0]", "{\"name\":\"\"}"];
    for (list, before, after) in LISTS {
        for thing in things {
            let shared = if list == "accessors" { String::new() } else { format!("{ACCESSORS},") };
            let start = format!("{SHARED}{shared}{before}\"{list}\":[");
            let (file, _) =
                fill(start.as_bytes(), format!("]{after}}}").as_bytes(), b",", |_| thing.into());
            bounded(&format!("{list} of {thing}"), &file, &NoFiles);
        }
    }
    // A new list has to be added above.
    for line in include_str!("../src/format/gltf/json.rs").lines() {
        let Some((field, kind)) = line.trim().split_once(": ") else { continue };
        if !(line.starts_with("    ")
            && (kind.starts_with("Vec<") || kind.starts_with("Option<Vec<")))
        {
            continue;
        }
        let words: Vec<&str> = field.trim_start_matches("pub ").split('_').collect();
        let mut name = words[0].to_owned();
        for word in &words[1..] {
            name.push_str(&word[..1].to_uppercase());
            name.push_str(&word[1..]);
        }
        let known = LISTS.iter().any(|(list, ..)| *list == name) || name == "names";
        assert!(known, "the list `{name}` is not tested");
    }
}

#[test]
fn anything_in_a_gltf_file_can_be_named_often() {
    let mesh = r#""meshes":[{"primitives":[{"attributes":{"POSITION":0},"targets":[{"POSITION":0},{}]}]}]"#;
    let clip = |channels: &str| {
        format!(
            r#"{{"channels":[{channels}],"samplers":[{{"input":2,"output":3}},{{"input":1,"output":0}}]}}"#
        )
    };
    let channel = |sampler: usize, path: &str| {
        format!(r#"{{"sampler":{sampler},"target":{{"node":0,"path":"{path}"}}}}"#)
    };
    let (long, short) = (channel(0, "rotation"), channel(1, "translation"));
    let cases: Vec<(&str, String, &str, Box<dyn Fn(usize) -> String>)> = vec![
        ("a mesh", format!("{mesh},\"nodes\":["), "]", Box::new(|_| r#"{"mesh":0}"#.into())),
        (
            "a skin",
            format!(r#"{mesh},"skins":[{{"joints":[0]}}],"nodes":["#),
            "]",
            Box::new(|_| r#"{"mesh":0,"skin":0}"#.into()),
        ),
        (
            "vertices",
            r#""nodes":[{"mesh":0}],"meshes":[{"primitives":["#.into(),
            "]}]",
            Box::new(|_| r#"{"attributes":{"POSITION":0}}"#.into()),
        ),
        (
            "vertices in other words",
            r#""nodes":[{"mesh":0}],"meshes":[{"primitives":["#.into(),
            "]}]",
            Box::new(|n| format!(r#"{{"attributes":{{"POSITION":0,"_{n}":0}}}}"#)),
        ),
        (
            "a target",
            r#""nodes":[{"mesh":0}],"meshes":[{"primitives":[{"attributes":{"POSITION":0},"targets":["#.into(),
            "]}]}]",
            Box::new(|_| r#"{"POSITION":0}"#.into()),
        ),
        (
            "matrices",
            r#""nodes":[{}],"skins":["#.into(),
            "]",
            Box::new(|_| r#"{"joints":[0,0,0],"inverseBindMatrices":0}"#.into()),
        ),
        (
            "long keys",
            r#""nodes":[{}],"animations":[{"samplers":[{"input":2,"output":3}],"channels":["#.into(),
            "]}]",
            Box::new(move |_| long.clone()),
        ),
        ("a motion", r#""nodes":[{}],"animations":["#.into(), "]", Box::new(move |_| clip(&short))),
        ("a child", r#""nodes":["#.into(), "]", Box::new(|_| r#"{"children":[0]}"#.into())),
        (
            "the next node",
            r#""nodes":["#.into(),
            ",{}]",
            Box::new(|n| format!(r#"{{"children":[{}]}}"#, n + 1)),
        ),
        ("an image", r#""images":[{}],"textures":["#.into(), "]", Box::new(|_| r#"{"source":0}"#.into())),
        ("a view", r#""bufferViews":[{}],"images":["#.into(), "]", Box::new(|_| r#"{"bufferView":0}"#.into())),
        ("a file", r#""images":["#.into(), "]", Box::new(|n| format!(r#"{{"uri":"{}"}}"#, n % 3000))),
        ("a buffer", r#""buffers":["#.into(), "]", Box::new(|_| r#"{"uri":"a"}"#.into())),
        (
            "a texture",
            r#""textures":[{}],"materials":["#.into(),
            "]",
            Box::new(|_| r#"{"normalTexture":{"index":0},"occlusionTexture":{"index":0}}"#.into()),
        ),
    ];
    for (name, before, after, thing) in cases {
        let start = format!("{SHARED}{ACCESSORS},{before}");
        let end = format!("{after}}}");
        let (file, _) = fill(start.as_bytes(), end.as_bytes(), b",", |n| thing(n).into_bytes());
        bounded(&format!("{name}, many times"), &file, &Large(AtomicUsize::new(0)));
    }
}

/// Half a file of one thing and half of another: what is long and what is many are slow together
/// where neither is on its own.
#[test]
fn two_long_lists_of_a_gltf_file_do_not_multiply() {
    let vertices = r#"{"attributes":{"POSITION":0}}"#;
    let moved = r#"{"attributes":{"POSITION":0},"targets":[{}]}"#;
    let channel = |path: &str, node: usize| {
        format!(r#"{{"sampler":0,"target":{{"node":{node},"path":"{path}"}}}}"#)
    };
    type Thing = Box<dyn Fn(usize) -> String>;
    let cases: Vec<(&str, &str, Thing, &str, Thing, &str)> = vec![
        (
            "many meshes under many nodes",
            r#""meshes":[{"primitives":["#,
            Box::new(|_| vertices.into()),
            r#"]}],"nodes":["#,
            Box::new(|_| r#"{"mesh":0}"#.into()),
            "]",
        ),
        (
            "many meshes and many motions of their morphs",
            r#""nodes":[{"mesh":0}],"meshes":[{"primitives":["#,
            Box::new(|_| moved.into()),
            r#"]}],"animations":[{"samplers":[{"input":1,"output":1}],"channels":["#,
            Box::new(move |_| channel("weights", 0)),
            "]}]",
        ),
        (
            "many morphs and many motions of them",
            r#""nodes":[{"mesh":0}],"meshes":[{"primitives":[{"attributes":{"POSITION":0},"targets":["#,
            Box::new(|_| "{}".into()),
            r#"]}]}],"animations":[{"samplers":[{"input":1,"output":2}],"channels":["#,
            Box::new(move |_| channel("weights", 0)),
            "]}]",
        ),
        (
            "a deep skeleton and many skins with its last joint",
            r#""nodes":["#,
            Box::new(|n| format!(r#"{{"children":[{}]}}"#, n + 1)),
            r#",{}],"skins":["#,
            Box::new(|_| r#"{"joints":[9999]}"#.into()),
            "]",
        ),
        (
            "a deep skeleton and many motions",
            r#""nodes":["#,
            Box::new(|n| format!(r#"{{"children":[{}]}}"#, n + 1)),
            r#",{}],"animations":[{"samplers":[{"input":1,"output":0}],"channels":["#,
            Box::new(move |n| channel("translation", n)),
            "]}]",
        ),
    ];
    for (name, before, first, middle, second, after) in cases {
        let start = format!("{SHARED}{ACCESSORS},{before}");
        let (half, _) = fill_to(500_000, start.as_bytes(), &[], b",", |n| first(n).into_bytes());
        let half = [&half, middle.as_bytes()].concat();
        let end = format!("{after}}}");
        let (file, _) = fill(&half, end.as_bytes(), b",", |n| second(n).into_bytes());
        bounded(name, &file, &NoFiles);
    }
}

/// One mesh with many vertices or joints that take no room in the file, under many nodes.
#[test]
fn a_mesh_is_looked_through_once_for_all_its_nodes() {
    let zeros = |count: usize, kind: &str| {
        format!(r#"{{"componentType":5126,"count":{count},"type":"{kind}"}}"#)
    };
    let sets: Vec<String> =
        (0..5_000).map(|n| format!(r#""JOINTS_{n}":1,"WEIGHTS_{n}":1"#)).collect();
    let cases = [
        ("a large mesh under many nodes", 200_000, r#""JOINTS_0":1,"WEIGHTS_0":1"#.to_owned()),
        ("a vertex with many joints under many nodes", 3, sets.join(",")),
    ];
    for (name, count, joints) in cases {
        let start = format!(
            r#"{SHARED}"accessors":[{},{}],"skins":[{{"joints":[0]}}],"meshes":[{{"primitives":[{{"mode":0,"attributes":{{"POSITION":0,"NORMAL":0,{joints}}}}}]}}],"nodes":["#,
            zeros(count, "VEC3"),
            zeros(count, "VEC4"),
        );
        let node = |_| br#"{"mesh":0,"skin":0}"#.to_vec();
        let (file, _) = fill_to(700_000, start.as_bytes(), b"]}", b",", node);
        bounded(name, &file, &NoFiles);
    }
}

/// The parts of a PMX file after its header, each with its number first.
#[derive(Clone)]
struct Pmx([Vec<u8>; 10]);

const VERTICES: usize = 0;
const CORNERS: usize = 1;
const TEXTURES: usize = 2;
const MATERIALS: usize = 3;
const BONES: usize = 4;
const MORPHS: usize = 5;
const GROUPS: usize = 6;
const BODIES: usize = 7;
const JOINTS: usize = 8;
const SOFT: usize = 9;

fn number(n: usize) -> [u8; 4] {
    (n as u32).to_le_bytes()
}

impl Pmx {
    /// A vertex, a bone, a body and nothing else. Indices take two bytes, and one for vertices.
    fn new() -> Self {
        let mut parts: [Vec<u8>; 10] = std::array::from_fn(|_| number(0).to_vec());
        parts[VERTICES] = [&number(1)[..], &vertex(0)].concat();
        parts[BONES] = [&number(1)[..], &bone(-1, 0, &[])].concat();
        Self(parts)
    }

    fn file(&self) -> Vec<u8> {
        let mut file = b"PMX ".to_vec();
        file.extend(2.1f32.to_le_bytes());
        file.extend([8, 1, 0, 1, 2, 2, 2, 2, 2]);
        file.extend([0; 16]);
        self.0.iter().for_each(|part| file.extend(part));
        file
    }

    /// The file with one part full of small things.
    fn full(mut self, part: usize, thing: impl Fn(usize) -> Vec<u8>) -> Vec<u8> {
        let (mut things, count) = fill(&[0; 4], &[], &[], thing);
        things[..4].copy_from_slice(&number(count));
        self.0[part] = things;
        self.file()
    }

    /// The file with one thing in a part that has a list of small things of its own.
    fn inside(
        mut self,
        part: usize,
        before: &[u8],
        after: &[u8],
        thing: impl Fn(usize) -> Vec<u8>,
    ) -> Vec<u8> {
        let (mut things, count) = fill(&[0; 4], &[], &[], thing);
        things[..4].copy_from_slice(&number(count));
        self.0[part] = [&number(1)[..], before, &things, after].concat();
        self.file()
    }
}

fn vertex(kind: u8) -> Vec<u8> {
    let joints = match kind {
        0 => 2,
        1 => 8,
        3 => 44,
        _ => 24,
    };
    [&[0; 32][..], &[kind], &vec![0; joints], &[0; 4]].concat()
}

/// Without names. The rest has to fit the flags. No bone is where its parent is, so that IK has
/// something to turn.
fn bone(parent: i16, flags: u16, rest: &[u8]) -> Vec<u8> {
    let mut out = vec![0; 8];
    let along = f32::from(parent);
    [along.sin(), along, 0.0].iter().for_each(|v| out.extend(v.to_le_bytes()));
    out.extend(parent.to_le_bytes());
    out.extend([0; 4]);
    out.extend((flags | 1).to_le_bytes());
    out.extend([255; 2]);
    out.extend(rest);
    out
}

/// What a bone with an IK chain has after its flags, up to the number of links.
fn chain(end: usize) -> Vec<u8> {
    [&(end as u16).to_le_bytes()[..], &u32::MAX.to_le_bytes(), &0.001f32.to_le_bytes()].concat()
}

#[test]
fn any_list_of_a_pmx_file_can_be_long() {
    let plain = Pmx::new;
    let link = |node: usize| [&(node as u16).to_le_bytes()[..], &[0]].concat();
    let bone_with = |links: &[u8]| [chain(0), links.to_vec()].concat();
    let morph = |kind: u8| vec![0, 0, 0, 0, 0, 0, 0, 0, 4, kind];
    let mut files = vec![
        ("corners".to_owned(), plain().full(CORNERS, |_| vec![0])),
        ("textures".into(), plain().full(TEXTURES, |_| vec![0; 4])),
        (
            "different textures".into(),
            plain().full(TEXTURES, |n| {
                let name = format!("{}", n % 3000);
                [&number(name.len())[..], name.as_bytes()].concat()
            }),
        ),
        ("materials".into(), plain().full(MATERIALS, |_| vec![0; 8 + 65 + 4 + 2 + 2 + 4 + 4])),
        ("bones".into(), plain().full(BONES, |_| bone(-1, 0, &[]))),
        ("bones in a line".into(), plain().full(BONES, |n| bone(n as i16 - 1, 0, &[]))),
        (
            "bones in a line, the last one first".into(),
            plain().full(BONES, |n| bone(n as i16 + 1, 0, &[])),
        ),
        (
            "grants".into(),
            plain().full(BONES, |n| {
                let source = [&(n as u16 + 1).to_le_bytes()[..], &1.0f32.to_le_bytes()].concat();
                bone(n as i16 - 1, 0x300, &source)
            }),
        ),
        (
            "IK chains".into(),
            plain().full(BONES, |n| {
                let links = [&number(1)[..], &link(n / 2)].concat();
                bone(n as i16 - 1, 0x20, &[chain(n), links].concat())
            }),
        ),
        ("one link many times".into(), {
            let mut file = plain();
            let (mut links, count) = fill(&[0; 4], &[], &[], |_| link(1));
            links[..4].copy_from_slice(&number(count));
            let first = bone(-1, 0x20, &[chain(2), links].concat());
            file.0[BONES] = [&number(3)[..], &first, &bone(0, 0, &[]), &bone(1, 0, &[])].concat();
            file.file()
        }),
        ("a chain with every bone".into(), {
            let mut file = plain();
            let count = 25_000;
            let links: Vec<u8> = (1..count - 1).flat_map(link).collect();
            let mut bones = number(count).to_vec();
            bones.extend(bone(
                -1,
                0x20,
                &[chain(count - 1), number(count - 2).to_vec(), links].concat(),
            ));
            (1..count).for_each(|n| bones.extend(bone(n as i16 - 1, 0, &[])));
            file.0[BONES] = bones;
            file.file()
        }),
        ("a deep skeleton and many chains from its top to its end".into(), {
            // The links are too many for the way between them, so every chain is left out, and each
            // of them has to be paid for.
            let depth = 15_000usize;
            let links = [&number(2)[..], &link(0), &link(1)].concat();
            let reach = [chain(depth - 1), links].concat();
            let mut bones = number(0).to_vec();
            (0..depth).for_each(|n| bones.extend(bone(n as i16 - 1, 0, &[])));
            let (mut bones, count) = fill(&bones, &[], &[], |_| bone(-1, 0x20, &reach));
            bones[..4].copy_from_slice(&number(depth + count));
            let mut file = plain();
            file.0[BONES] = bones;
            file.file()
        }),
        (
            "a chain without links".into(),
            plain().full(BONES, |_| bone(-1, 0x20, &bone_with(&number(0)))),
        ),
        ("groups".into(), plain().full(GROUPS, |_| vec![0; 13])),
        ("entries of a group".into(), plain().inside(GROUPS, &[0; 9], &[], |_| vec![0; 3])),
        ("bodies".into(), plain().full(BODIES, |_| vec![0; 8 + 2 + 1 + 2 + 1 + 36 + 20 + 1])),
        ("joints".into(), plain().full(JOINTS, |_| vec![0; 8 + 1 + 4 + 96])),
        ("soft bodies".into(), plain().full(SOFT, |_| vec![0; SOFT_BODY + 8])),
        ("anchors".into(), plain().inside(SOFT, &[0; SOFT_BODY], &[0; 4], |_| vec![0; 4])),
        ("pins".into(), plain().inside(SOFT, &[0; SOFT_BODY + 4], &[], |_| vec![0])),
    ];
    for kind in 0..=4 {
        files.push((format!("vertices of kind {kind}"), plain().full(VERTICES, |_| vertex(kind))));
    }
    for kind in 0..=10u8 {
        let part = match kind {
            0 | 9 => 2 + 4,
            1 => 1 + 12,
            2 => 2 + 28,
            3..=7 => 1 + 16,
            8 => 2 + 113,
            _ => 2 + 25,
        };
        let empty = [morph(kind), number(0).to_vec()].concat();
        files.push((format!("morphs of kind {kind}"), plain().full(MORPHS, |_| empty.clone())));
        files.push((
            format!("parts of a morph of kind {kind}"),
            plain().inside(MORPHS, &morph(kind), &[], |_| vec![0; part]),
        ));
    }
    let next = |n: usize| [&((n + 1) as u16).to_le_bytes()[..], &1.0f32.to_le_bytes()].concat();
    files.push((
        "groups in groups".into(),
        // Each one sets the next one twice.
        plain().full(MORPHS, |n| [morph(0), number(2).to_vec(), next(n), next(n)].concat()),
    ));
    for (name, file) in files {
        bounded(&name, &file, &NoFiles);
    }
    let lists = include_str!("../src/format/pmx.rs").matches("count::<").count();
    assert_eq!(lists, 17, "a new list has to be added above");
}

/// Names, shape, material, group, mask, flags and settings of a soft body.
const SOFT_BODY: usize = 8 + 1 + 2 + 1 + 2 + 1 + 20 + 48 + 24 + 16 + 12;

/// A VMD file with a megabyte of one part.
fn vmd(part: usize, thing: impl Fn(usize) -> Vec<u8>) -> Vec<u8> {
    let (mut things, count) = fill(&[0; 4], &[], &[], thing);
    things[..4].copy_from_slice(&number(count));
    let mut file = b"Vocaloid Motion Data 0002\0\0\0\0\0".to_vec();
    file.extend([0; 20]);
    file.extend(vec![0; part * 4]);
    file.extend(things);
    file.extend(vec![0; (5 - part.min(5)) * 4]);
    file
}

#[test]
fn any_list_of_a_vmd_file_can_be_long() {
    let named = |n: usize, field: usize, rest: usize| {
        let mut thing = format!("{n}").into_bytes();
        thing.resize(field, 0);
        // The frame comes after the name.
        thing.extend(number(n));
        thing.extend(vec![20; rest]);
        thing
    };
    let framed = |n: usize, size: usize| [&number(n)[..], &vec![20; size - 4]].concat();
    let files = [
        ("keys of a bone", vmd(0, |n| [&[0; 15][..], &number(n), &[20; 92]].concat())),
        ("keys of a bone, all at once", vmd(0, |_| vec![0; 111])),
        ("keys of many bones", vmd(0, |n| named(n, 15, 92))),
        ("keys of a morph", vmd(1, |n| [&[0; 15][..], &number(n), &[0; 4]].concat())),
        ("keys of many morphs", vmd(1, |n| named(n, 15, 4))),
        ("keys of the camera", vmd(2, |n| framed(n, 61))),
        ("cuts of the camera", vmd(2, |n| framed(n * 2, 61))),
        ("keys of the light", vmd(3, |n| framed(n, 28))),
        ("keys of the shadow", vmd(4, |n| framed(n, 9))),
        ("keys of switches", vmd(5, |n| [&number(n)[..], &[0; 5]].concat())),
        ("many switches", {
            let (mut things, count) = fill(&[0; 13], &[], &[], |n| {
                let mut name = format!("{n}").into_bytes();
                name.resize(21, 0);
                name
            });
            things[0] = 1;
            things[9..13].copy_from_slice(&number(count));
            [&b"Vocaloid Motion Data 0002\0\0\0\0\0"[..], &[0; 20 + 20], &things].concat()
        }),
    ];
    for (name, file) in files {
        bounded(name, &file, &NoFiles);
    }
    let lists = include_str!("../src/format/vmd.rs").matches("count::<").count();
    assert_eq!(lists, 7, "a new list has to be added above");
}

/// Two megabytes each time: many bones or morphs in the model, and a motion for each of them.
#[test]
fn a_long_model_and_a_long_motion_do_not_multiply() {
    let text = |n: usize| format!("{n}").into_bytes();
    let named =
        |name: &[u8], rest: &[u8]| [&number(name.len())[..], name, &number(0), rest].concat();
    // The part of a bone after its names.
    let plain = |flags: u16, rest: &[u8]| bone(-1, flags, rest)[8..].to_vec();
    let axis = [&1.0f32.to_le_bytes()[..], &[0; 8]].concat();
    let goal = [chain(0), number(1).to_vec(), vec![0, 0, 0]].concat();
    let source = [&[0u8, 0][..], &1.0f32.to_le_bytes()].concat();
    let model = |part: usize, thing: &dyn Fn(usize) -> Vec<u8>| Pmx::new().full(part, thing);
    let key = |name: Vec<u8>, rest: usize| {
        let mut key = name;
        key.resize(15, 0);
        key.extend(vec![20; 4 + rest]);
        key
    };
    let motion = |name: &dyn Fn(usize) -> Vec<u8>| vmd(0, |n| key(name(n), 92));
    let morph = |n: usize| named(&text(n), &[4, 0, 0, 0, 0, 0]);
    let switches = {
        let (mut things, count) = fill(&[0; 13], &[], &[], |n| {
            let mut name = text(n);
            name.resize(21, 0);
            name
        });
        things[0] = 1;
        things[9..13].copy_from_slice(&number(count));
        [&b"Vocaloid Motion Data 0002\0\0\0\0\0"[..], &[0; 20 + 20], &things].concat()
    };
    let each = |n: usize| text(n);
    let same = |_: usize| text(0);
    let other = |n: usize| format!("x{n}").into_bytes();
    let cases: [(&str, Vec<u8>, Vec<u8>); 9] = [
        ("bones", model(BONES, &|n| named(&text(n), &plain(0, &[]))), motion(&each)),
        (
            "bones with a fixed axis",
            model(BONES, &|n| named(&text(n), &plain(0x400, &axis))),
            motion(&each),
        ),
        (
            "bones with a fixed axis, and all keys for one",
            model(BONES, &|n| named(&text(n), &plain(0x400, &axis))),
            motion(&same),
        ),
        (
            "bones with one name",
            model(BONES, &|_| named(&text(0), &plain(0x400, &axis))),
            motion(&each),
        ),
        (
            "bones that the motion does not have",
            model(BONES, &|n| named(&text(n), &plain(0, &[]))),
            motion(&other),
        ),
        ("grants", model(BONES, &|n| named(&text(n), &plain(0x100, &source))), motion(&each)),
        ("IK chains", model(BONES, &|n| named(&text(n), &plain(0x20, &goal))), motion(&each)),
        (
            "IK chains and switches for them",
            model(BONES, &|n| named(&text(n), &plain(0x20, &goal))),
            switches,
        ),
        ("morphs", model(MORPHS, &morph), vmd(1, |n| key(text(n), 4))),
    ];
    for (name, model, motion) in cases {
        together(&format!("{name}, with a motion"), &model, &motion);
    }
}

/// An FBX file in its text form. The memory of ufbx itself is not in the count: it has the same limit
/// twice, for what it keeps and for what it needs on the way.
fn fbx(objects: &str, links: &str) -> Vec<u8> {
    format!(
        "; FBX 7.4.0 project file\nFBXHeaderExtension: {{\nFBXVersion: 7400\n}}\nObjects: {{\n{objects}}}\nConnections: {{\n{links}}}\n"
    )
    .into_bytes()
}

fn repeat(size: usize, thing: impl Fn(usize) -> String) -> (String, usize) {
    let (text, count) = fill_to(size, &[], &[], &[], |n| thing(n).into_bytes());
    (String::from_utf8(text).unwrap(), count)
}

#[test]
fn any_list_of_an_fbx_file_can_be_long() {
    const WHOLE: usize = 990_000;
    const HALF: usize = 480_000;
    let kinds = [
        ("Model", "Mesh"),
        ("Model", "LimbNode"),
        ("Geometry", "Mesh"),
        ("Geometry", "Shape"),
        ("NodeAttribute", "LimbNode"),
        ("Material", ""),
        ("Texture", ""),
        ("Video", "Clip"),
        ("Deformer", "Skin"),
        ("Deformer", "Cluster"),
        ("Deformer", "BlendShapeChannel"),
        ("AnimationStack", ""),
        ("AnimationLayer", ""),
        ("AnimationCurveNode", ""),
        ("AnimationCurve", ""),
        ("Pose", "BindPose"),
        ("Constraint", ""),
        ("Unknown", ""),
    ];
    for (class, kind) in kinds {
        let thing = |n: usize| format!("{class}: {}, \"{class}::\", \"{kind}\" {{\n}}\n", n + 1);
        bounded(&format!("{class} {kind}"), &fbx(&repeat(WHOLE, thing).0, ""), &NoFiles);
    }
    let triangle =
        "Vertices: *9 {\na: 0,0,0,1,0,0,0,1,0\n}\nPolygonVertexIndex: *3 {\na: 0,1,-3\n}\n";
    let mesh = format!("Geometry: 9, \"Geometry::\", \"Mesh\" {{\n{triangle}}}\n");
    let model = |n: usize| format!("Model: {}, \"Model::\", \"Mesh\" {{\n}}\n", n + 1000);
    let link = |from: usize, to: usize| format!("C: \"OO\",{from},{to}\n");
    let numbers = |thing: &str| repeat(WHOLE, |_| thing.into());

    let (points, count) = numbers("0,1,2,");
    let vertices = |list: &str, count: usize, corners: &str, of: usize| {
        format!(
            "Geometry: 9, \"Geometry::\", \"Mesh\" {{\nVertices: *{count} {{\na: {list}\n}}\nPolygonVertexIndex: *{of} {{\na: {corners}\n}}\n}}\n{}",
            model(0)
        )
    };
    let shown = link(9, 1000) + &link(1000, 0);
    bounded(
        "points",
        &fbx(&vertices(points.trim_end_matches(','), count * 3, "0,1,-3", 3), &shown),
        &NoFiles,
    );
    let (corners, count) = numbers("0,1,-3,");
    bounded(
        "triangles",
        &fbx(&vertices("0,0,0,1,0,0,0,1,0", 9, &(corners + "0"), count * 3 + 1), &shown),
        &NoFiles,
    );
    let (corners, count) = numbers("0,1,2,");
    bounded(
        "one polygon",
        &fbx(&vertices("0,0,0,1,0,0,0,1,0", 9, &(corners + "-1"), count * 3 + 1), &shown),
        &NoFiles,
    );
    let claimed = fbx(&vertices("0", 2_000_000_000, "0,1,-3", 3), &shown);
    bounded("points that are not there", &[claimed, vec![b'\n'; 900_000]].concat(), &NoFiles);
    let (nested, count) = numbers("X: {\n");
    bounded("things in things", &fbx(&(nested + &"}\n".repeat(count)), ""), &NoFiles);
    let (properties, _) = numbers("P: \"a\", \"b\", \"\", \"\",1\n");
    let one = format!("Model: 1, \"Model::\", \"Null\" {{\nProperties70: {{\n{properties}}}\n}}\n");
    bounded("properties", &fbx(&one, &link(1, 0)), &NoFiles);
    bounded(
        "one link",
        &fbx(&(mesh.clone() + &model(0)), &repeat(WHOLE, |_| link(9, 1000)).0),
        &NoFiles,
    );

    // Long lists that refer to each other.
    let (models, count) = repeat(HALF, model);
    let of = |to: &dyn Fn(usize) -> String| (0..count).map(to).collect::<String>();
    bounded(
        "a deep tree",
        &fbx(&models, &of(&|n| link(n + 1000, if n == 0 { 0 } else { n + 999 }))),
        &NoFiles,
    );
    let instances = of(&|n| link(9, n + 1000) + &link(n + 1000, 0));
    bounded("one mesh under many nodes", &fbx(&(mesh.clone() + &models), &instances), &NoFiles);
    let material = "Material: 8, \"Material::\", \"\" {\n}\n";
    let same = of(&|_| link(8, 1000));
    bounded(
        "one material many times",
        &fbx(&(mesh.clone() + material + &model(0)), &(shown.clone() + &same)),
        &NoFiles,
    );

    // A skin with many bones, on many copies of a mesh.
    let cluster = |n: usize| {
        format!(
            "Deformer: {}, \"SubDeformer::\", \"Cluster\" {{\nIndexes: *1 {{\na: 0\n}}\nWeights: *1 {{\na: 1\n}}\n}}\n",
            n + 100_000
        )
    };
    let (clusters, bones) = repeat(HALF / 2, cluster);
    let skin = "Deformer: 7, \"Deformer::\", \"Skin\" {\n}\n";
    let (copies, shown_by) = repeat(HALF / 3, model);
    let mut links = link(7, 9) + &link(999, 0);
    (0..bones).for_each(|n| links += &(link(n + 100_000, 7) + &link(999, n + 100_000)));
    (0..shown_by).for_each(|n| links += &(link(9, n + 1000) + &link(n + 1000, 0)));
    let bone = "Model: 999, \"Model::b\", \"LimbNode\" {\n}\n";
    bounded(
        "many bones and many copies",
        &fbx(&[&mesh, skin, bone, &clusters, &copies].concat(), &links),
        &NoFiles,
    );

    // Many controls of one large shape.
    let (offsets, moved) = repeat(HALF / 2, |n| format!("{},", n % 3));
    let (places, _) = repeat(moved * 6 - 1, |_| "0,0,1,".into());
    let shape = format!(
        "Geometry: 6, \"Geometry::\", \"Shape\" {{\nIndexes: *{moved} {{\na: {}\n}}\nVertices: *{} {{\na: {}\n}}\n}}\n",
        offsets.trim_end_matches(','),
        moved * 3,
        places.trim_end_matches(','),
    );
    let channel = |n: usize| {
        format!("Deformer: {}, \"SubDeformer::\", \"BlendShapeChannel\" {{\n}}\n", n + 100_000)
    };
    let (channels, controls) = repeat(HALF / 2, channel);
    let mut links = shown.clone() + &link(5, 9);
    (0..controls).for_each(|n| links += &(link(n + 100_000, 5) + &link(6, n + 100_000)));
    let blend = "Deformer: 5, \"Deformer::\", \"BlendShape\" {\n}\n";
    bounded(
        "many controls of one shape",
        &fbx(&[&mesh, blend, &shape, &model(0), &channels].concat(), &links),
        &NoFiles,
    );

    // A pivot has to be sampled, and the file says for how long.
    let turning = r#"Model: 1, "Model::a", "Null" {
Properties70: {
P: "RotationPivot", "Vector3D", "Vector", "",1,1,1
}
}
AnimationStack: 2, "AnimStack::", "" {
Properties70: {
P: "LocalStop", "KTime", "Time", "",4000000000000000000
}
}
AnimationLayer: 3, "AnimLayer::", "" {
}
AnimationCurveNode: 4, "AnimCurveNode::", "" {
}
AnimationCurve: 5, "AnimCurve::", "" {
KeyTime: *2 {
a: 0,46186158000
}
KeyVer: 4008
KeyValueFloat: *2 {
a: 0,90
}
KeyAttrFlags: *1 {
a: 260
}
KeyAttrDataFloat: *4 {
a: 0,0,0,0
}
KeyAttrRefCount: *1 {
a: 2
}
}
"#;
    let links = "C: \"OO\",1,0\nC: \"OO\",3,2\nC: \"OO\",4,3\nC: \"OP\",4,1, \"Lcl Rotation\"\nC: \"OP\",5,4, \"d|X\"\n";
    refused("a motion of a thousand days", &fbx(turning, links), &NoFiles);
}

#[test]
fn any_list_of_a_bvh_file_can_be_long() {
    const WHOLE: usize = 990_000;
    const HALF: usize = 480_000;
    let motion = "MOTION\nFrames: 1\nFrame Time: 0.1\n0\n";
    let frames = |count: usize| format!("MOTION\nFrames: {count}\nFrame Time: 0.1\n");
    let joint = "JOINT a\n{\nOFFSET 0 1 0\nCHANNELS 1 Xrotation\n}\n";
    let root = "HIERARCHY\nROOT r\n{\nOFFSET 0 0 0\n";
    let (wide, _) = repeat(WHOLE, |_| joint.into());
    bounded("joints", format!("{root}{wide}}}\n{motion}").as_bytes(), &NoFiles);
    let deep = |size: usize| repeat(size, |_| joint.trim_end_matches("}\n").into());
    let (nested, count) = deep(WHOLE);
    let close = "}\n".repeat(count + 1);
    bounded("joints in joints", format!("{root}{nested}{close}{motion}").as_bytes(), &NoFiles);
    let (ends, _) = repeat(WHOLE, |_| "End Site\n{\nOFFSET 0 1 0\n}\n".into());
    bounded("ends", format!("{root}{ends}}}\n{motion}").as_bytes(), &NoFiles);
    let (offsets, _) = repeat(WHOLE, |_| "OFFSET 0 1 0\n".into());
    bounded("offsets", format!("{root}{offsets}}}\n{motion}").as_bytes(), &NoFiles);
    let one = format!("{root}CHANNELS 1 Xrotation\n}}\n");
    let (numbers, count) = repeat(WHOLE, |_| "0 ".into());
    bounded("frames", format!("{one}{}{numbers}", frames(count)).as_bytes(), &NoFiles);
    let more = usize::MAX;
    bounded(
        "frames that are not there",
        format!("{one}{}{numbers}", frames(more)).as_bytes(),
        &NoFiles,
    );
    let none = format!("{root}}}\n{}{numbers}", frames(more));
    bounded("frames of nothing", none.as_bytes(), &NoFiles);
    let blank = "\n".repeat(WHOLE);
    let channels = format!("{root}CHANNELS {more} Xrotation\n}}\n{motion}{blank}");
    bounded("channels that are not there", channels.as_bytes(), &NoFiles);
    for (name, (joints, count), close) in [
        ("many joints with many frames", repeat(HALF, |_| joint.into()), 1),
        ("deep joints with many frames", deep(HALF), 0),
    ] {
        let close = "}\n".repeat(if close == 1 { 1 } else { count + 1 });
        let (numbers, values) = repeat(HALF, |_| "9 ".into());
        let file = format!("{root}{joints}{close}{}{numbers}", frames(values / count));
        bounded(name, file.as_bytes(), &NoFiles);
    }
}

#[test]
fn any_list_of_an_smd_file_can_be_long() {
    const WHOLE: usize = 990_000;
    const HALF: usize = 480_000;
    let start = "version 1\nnodes\n0 \"a\" -1\nend\n";
    let part = |name: &str, lines: &str| format!("{name}\n{lines}end\n");
    let still = part("skeleton", "time 0\n0 0 0 0 0 0 0\n");
    let place = |n: usize| format!("{n} 0 1 0 0 0 0\n");
    let case = |name: &str, file: String| bounded(name, file.as_bytes(), &NoFiles);
    let bones = |size: usize, parent: &dyn Fn(usize) -> i64| {
        let (nodes, count) = repeat(size, |n| format!("{n} \"\" {}\n", parent(n)));
        (format!("version 1\n{}", part("nodes", &nodes)), count)
    };
    case("bones", bones(WHOLE, &|_| -1).0);
    case("bones on bones", bones(WHOLE, &|n| n as i64 - 1).0);
    case("bones in a ring", bones(WHOLE, &|n| if n == 0 { 9 } else { n as i64 - 1 }).0);
    let (times, _) = repeat(WHOLE, |n| format!("time {n}\n"));
    case("times", format!("{start}{}", part("skeleton", &times)));
    let (keys, _) = repeat(WHOLE, |n| format!("time {n}\n{}", place(0)));
    case("keys", format!("{start}{}", part("skeleton", &keys)));
    let (keys, _) = repeat(WHOLE, |_| place(0));
    case("keys at one time", format!("{start}{}", part("skeleton", &keys)));
    let (parts, _) = repeat(WHOLE, |_| "skeleton\nend\n".into());
    case("parts", format!("{start}{parts}"));
    let corner = "0 0 0 0 0 0 1 0 0\n";
    let (faces, _) = repeat(WHOLE, |_| format!("m\n{}", corner.repeat(3)));
    case("triangles", format!("{start}{still}{}", part("triangles", &faces)));
    let (faces, _) = repeat(WHOLE, |n| format!("{n}\n{}", corner.repeat(3)));
    case("materials", format!("{start}{still}{}", part("triangles", &faces)));
    let (faces, _) = repeat(WHOLE, |n| format!("{n}.png\n{}", corner.repeat(3)));
    case("images", format!("{start}{still}{}", part("triangles", &faces)));
    let (links, count) = repeat(WHOLE, |_| "0 1 ".into());
    let face = format!("m\n0 0 0 0 0 0 1 0 0 {count} {links}\n{}", corner.repeat(2));
    case("links of a vertex", format!("{start}{still}{}", part("triangles", &face)));
    let face = format!("m\n0 0 0 0 0 0 1 0 0 {} 0 1\n", i64::MAX);
    let blank = "\n".repeat(WHOLE);
    case("links that are not there", format!("{start}{still}{}{blank}", part("triangles", &face)));

    let (nodes, count) = bones(HALF, &|n| n as i64 - 1);
    let (links, linked) = repeat(HALF, |n| format!("{} 1 ", n * 7 % count));
    let face = format!("m\n0 0 0 0 0 0 1 0 0 {linked} {links}\n{}", corner.repeat(2));
    case("a vertex that follows many bones", format!("{nodes}{}", part("triangles", &face)));
    let (places, _) = repeat(HALF, |n| if n < count { place(n) } else { String::new() });
    let file = format!(
        "{nodes}{}",
        part("skeleton", &format!("time 0\n{places}time 60000\n{}", place(0)))
    );
    case("a deep skeleton that moves", file);
}

#[test]
fn any_list_of_an_obj_file_can_be_long() {
    const WHOLE: usize = 990_000;
    const HALF: usize = 480_000;
    let points = "v 0 0 0\nv 1 0 0\nv 0 1 0\n";
    let lines = [
        ("v 0 0 0\n", "f 1 2 3\n"),
        ("vt 0 0\n", "f 1/1 2/1 3/1\n"),
        ("vn 0 0 1\n", "f 1//1 2//1 3//1\n"),
        ("f 1 2 3\n", ""),
        ("f -1 -2 -3\n", ""),
        ("g a\n", "f 1 2 3\n"),
        ("usemtl a\n", "f 1 2 3\n"),
        ("mtllib a\n", "f 1 2 3\n"),
        ("s 1\n", "f 1 2 3\n"),
        ("l 1 2\n", ""),
        ("p 1\n", ""),
        ("# a\n", ""),
        ("o a\nf 1 2 3\n", ""),
        ("g a\nf 1 2 3\n", ""),
        ("usemtl a\nf 1 2 3\n", ""),
    ];
    let case = |name: &str, file: String| bounded(name, file.as_bytes(), &NoFiles);
    for (line, end) in lines {
        case(line.trim(), format!("{points}{}{end}", repeat(WHOLE, |_| line.into()).0));
    }
    for word in ["o", "g", "usemtl", "s"] {
        let (parts, _) = repeat(WHOLE, |n| format!("{word} {n}\nf 1 2 3\n"));
        case(&format!("many of {word}"), format!("{points}{parts}"));
    }
    let face = "f 1 2 3\n";
    let (names, _) = repeat(WHOLE, |_| "a ".into());
    case("a line that names one file 490,000 times", format!("{points}mtllib {names}\n{face}"));
    case("a line that names many files", {
        let (names, _) = repeat(WHOLE, |n| format!("{n} "));
        format!("{points}mtllib {names}\n{face}")
    });
    let (long, _) = repeat(HALF, |_| "a".into());
    let (short, _) = repeat(HALF, |n| format!("mtllib {}\n", n % 4000));
    case("a long name and many short ones", format!("{points}mtllib {long}\n{short}{face}"));
    let (short, _) = repeat(HALF, |n| format!("{} ", n % 4000));
    case("a long name among short ones", format!("{points}mtllib {long} {short}\n{face}"));
    let (corners, _) = repeat(WHOLE, |_| "1 2 3 ".into());
    case("one face", format!("{points}f {corners}\n"));
    let (corners, _) = repeat(HALF, |_| "1 2 3 ".into());
    let (names, _) = repeat(HALF, |n| format!("usemtl {n}\nf 1 2 3\n"));
    case("one face and many materials", format!("{points}f {corners}\n{names}"));

    struct Same(Vec<u8>);
    impl Files for Same {
        fn read(&self, _: &str, _: u64) -> std::io::Result<Vec<u8>> {
            Ok(self.0.clone())
        }
    }
    let object = format!("{points}mtllib a.mtl\nf 1 2 3\n");
    for line in ["newmtl {}\n", "newmtl a\nKd 1 1 1\n", "newmtl {}\nmap_Kd {}.png\n", "map_Kd a\n"]
    {
        let (materials, _) = repeat(WHOLE, |n| line.replace("{}", &n.to_string()));
        let materials = format!("newmtl z\n{materials}");
        let name = format!("materials: {}", line.trim());
        let read = || {
            Readers::default()
                .read(&Source::new("a.obj", object.as_bytes(), &Same(materials.clone().into())))
                .map(drop)
        };
        let (_, most) = timed(&name, materials.len(), read);
        assert!(most <= TIMES * materials.len(), "{name}");
    }
}

/// Reads an image and compares what that took with what a file of its size may have.
fn unpacked(name: &str, bytes: &[u8]) -> Result<()> {
    let image = Image { name: name.into(), data: ImageData::Encoded(bytes.into()) };
    let (result, most) = timed(name, bytes.len(), || image.decode(false).map(drop));
    // Buffers for a row or a block come on top.
    let allowed = (bytes.len() * 256).clamp(192 << 20, 1 << 30) + (8 << 20);
    assert!(most <= allowed, "{name} took {most} bytes instead of {allowed}");
    result
}

#[test]
fn an_image_with_sixteen_bits_for_each_channel_counts_with_all_of_them() {
    let png = |side: u32| {
        let image = image::ImageBuffer::from_pixel(side, side, image::Rgba([500u16, 9, 7, 60_000]));
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba16(image)
            .write_to(&mut out, image::ImageFormat::Png)
            .unwrap();
        out.into_inner()
    };
    unpacked("a png of 4096 x 4096 with 16 bits", &png(4096)).unwrap();
    let large = png(5000);
    assert!(large.len() < 1_000_000);
    let error = unpacked("a png of 5000 x 5000 with 16 bits", &large).unwrap_err().to_string();
    assert!(error.contains("5000 x 5000 texels take 300000000 bytes"), "{error}");
}

#[test]
#[ignore = "needs Python with Pillow"]
fn images_take_no_more_than_their_size_allows() {
    let folder = std::env::temp_dir().join(format!("wse3-images-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let python = std::env::var("WSE3_PYTHON").unwrap_or("python".into());
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/reference/images.py");
    let done = std::process::Command::new(python).arg("-I").arg(script).arg(&folder).status();
    assert!(done.unwrap().success());
    let mut read = 0;
    for entry in std::fs::read_dir(&folder).unwrap() {
        let path = entry.unwrap().path();
        let bytes = std::fs::read(&path).unwrap();
        read += usize::from(unpacked(&path.file_name().unwrap().to_string_lossy(), &bytes).is_ok());
    }
    std::fs::remove_dir_all(&folder).unwrap();
    // Every kind is read up to 4096 x 4096.
    assert!(read >= 48, "only {read} were read");
}
