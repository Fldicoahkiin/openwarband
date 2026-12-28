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
        Rig::new(&model).solve(&model.rest());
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
    assert!(seconds < 5.0, "{name} took {seconds} s");
    (result, most)
}

/// The file has to be refused for its size, and may use what a small file is allowed.
fn refused(name: &str, bytes: &[u8], files: &dyn Files) {
    assert!(bytes.len() < 1 << 20);
    let (result, most) = measured(name, bytes, files);
    assert!(matches!(result, Err(Error::TooLarge(_))), "{name} was not refused for its size");
    assert!(most < 160 << 20, "{name} took {most} bytes");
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
