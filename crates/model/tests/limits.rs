//! Small files that ask for a lot. Each has to be refused before the memory is used, and none may
//! take long.

use serde_json::json;
use std::{
    alloc::{GlobalAlloc, Layout, System},
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
    time::Instant,
};
use wse3_model::{Error, Files, NoFiles, Readers, Result, Rig, Source};

/// What a file of a megabyte may take at most, to be read and to give one pose.
const SECONDS: f32 = if cfg!(debug_assertions) { 20.0 } else { 3.0 };
const TIMES: usize = 160;

/// Counts what is allocated, and the most there was at one time.
struct Counting;

static NOW: AtomicUsize = AtomicUsize::new(0);
static MOST: AtomicUsize = AtomicUsize::new(0);

// SAFETY: every call goes to the system's allocator as it came.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        MOST.fetch_max(NOW.fetch_add(layout.size(), Relaxed) + layout.size(), Relaxed);
        // SAFETY: as above.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        NOW.fetch_sub(layout.size(), Relaxed);
        // SAFETY: as above.
        unsafe { System.dealloc(at, layout) }
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

/// One test at a time, so that the count belongs to it.
static TURN: Mutex<()> = Mutex::new(());

/// Reads a file and says how many bytes it took at most.
fn measured(name: &str, bytes: &[u8], files: &dyn Files) -> (Result<()>, usize) {
    let _turn = TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let start = Instant::now();
    let before = NOW.load(Relaxed);
    MOST.store(before, Relaxed);
    let result = Readers::default().read(&Source::new(name, bytes, files)).map(|model| {
        // What a file asks for may also come when it is played.
        let mut pose = model.rest();
        for clip in model.clips.iter().take(2) {
            clip.apply(&model, clip.end * 0.5, &mut pose);
        }
        Rig::new(&model).solve(&pose);
    });
    let most = MOST.load(Relaxed) - before;
    let seconds = start.elapsed().as_secs_f32();
    println!(
        "{name}: {} bytes, {:.1} MB at most, {:.0} times the file, {seconds:.2} s, {}",
        bytes.len(),
        most as f32 / 1e6,
        most as f32 / bytes.len() as f32,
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
