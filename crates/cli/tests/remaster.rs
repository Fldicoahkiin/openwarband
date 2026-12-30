//! Packs with models and textures in place of those of the game, in a village with barrels.

mod support;

use glam::Affine3A;
use openwarband::{
    day,
    resources::Pace,
    scene::{Place, Scene},
    solid::Solid,
    stage::{Content, Stage},
    things::{Model, Moved},
};
use openwarband_assets::Library;
use openwarband_remaster::{Pack, Packs};
use openwarband_render::{DeviceOptions, Renderer};
use std::{collections::BTreeMap, fs, path::PathBuf, sync::Arc, time::Duration};

/// A folder of a test, which goes with it.
struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Folder {
    fn new(name: &str) -> Self {
        let id = std::process::id();
        Self(std::env::temp_dir().join(format!("openwarband-remaster-{name}-{id}")))
    }

    fn write(&self, file: &str, bytes: &[u8]) -> &Self {
        let path = self.0.join("remaster").join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
        self
    }

    /// A picture of one colour.
    fn paint(&self, file: &str) -> &Self {
        let mut bytes = vec![];
        let mut encoder = png::Encoder::new(&mut bytes, 4, 4);
        encoder.set_color(png::ColorType::Rgba);
        encoder.write_header().unwrap().write_image_data(&[200; 64]).unwrap();
        self.write(file, &bytes)
    }

    fn packs(&self) -> Packs {
        Packs::new(vec![Arc::new(Pack::open(&self.0).unwrap())])
    }
}

/// A barrel of one triangle, with this material.
fn barrel(material: &str) -> Vec<u8> {
    let corners = [[0.4f32, -0.5, 0.0], [-0.4, -0.5, 0.0], [0.0, 0.4, 0.0]];
    let binary: Vec<u8> = corners.as_flattened().iter().flat_map(|c| c.to_le_bytes()).collect();
    let mut json = format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"name":"barrel","mesh":0}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"material":0}}]}}],"materials":[{{"name":"{material}"}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[-0.4,-0.5,0],"max":[0.4,0.4,0]}}],"bufferViews":[{{"buffer":0,"byteLength":36}}],"buffers":[{{"byteLength":36}}]}}"#
    );
    json.push_str(&" ".repeat(json.len().next_multiple_of(4) - json.len()));
    let word = |n: usize| (n as u32).to_le_bytes();
    let head = [word(2), word(28 + json.len() + 36), word(json.len())].concat();
    [b"glTF", &head[..], b"JSON", json.as_bytes(), &word(36), b"BIN\0", &binary].concat()
}

fn village(library: &Library) -> Scene {
    let place = Place { scene: "scn_village_1".into(), ..Default::default() };
    day::visit(library, place, [64, 64]).unwrap()
}

/// How often each mesh stands there, by its name.
fn meshes(content: &Content) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for mesh in &content.catalog.meshes {
        *out.entry(mesh.name.clone()).or_default() += 1;
    }
    out
}

#[test]
#[ignore = "needs OPENWARBAND_GAME"]
fn a_pack_changes_what_is_seen_and_not_what_stops_people() {
    let library = support::library();
    let scene = village(&library);
    let folder = Folder::new("barrel");
    folder.write("meshes/barrel.glb", &barrel("materials/wood"));
    folder.paint("materials/wood/color.png");
    let old = Content::new(&library, &scene).unwrap();
    let new = Content::with(&library, folder.packs(), &scene).unwrap();
    // One part takes the place of the two that the original has, in one level.
    let (before, after) = (meshes(&old), meshes(&new));
    assert_eq!(after["barrel"], 1);
    assert!(before.iter().any(|(name, _)| name.starts_with("barrel.")));
    assert!(!after.keys().any(|name| name.starts_with("barrel.")));
    let report = new.remade();
    assert!(report.problems.is_empty(), "{report:?}");
    assert_eq!(report.meshes.keys().collect::<Vec<_>>(), ["barrel"]);
    let solid = |content: &Content| {
        let placed = content.place.as_ref().unwrap();
        Solid::new(&library, placed, &mut BTreeMap::new()).unwrap()
    };
    let (old, new) = (solid(&old), solid(&new));
    assert!(!old.corners.is_empty());
    assert_eq!((old.corners, old.owners, old.counts), (new.corners, new.owners, new.counts));
}

#[test]
#[ignore = "needs OPENWARBAND_GAME"]
fn what_cannot_be_used_leaves_the_original_and_says_why() {
    let library = support::library();
    let scene = village(&library);
    let original = meshes(&Content::new(&library, &scene).unwrap());
    let good = barrel("materials/wood");
    let cases: [(&str, &[u8], bool, &str); 3] = [
        ("cut", &good[..good.len() / 2], true, "meshes/barrel.glb"),
        ("no-material", &good, false, "`materials/wood`"),
        ("bad-picture", &good, true, "wood/color.png"),
    ];
    for (name, model, has_material, wanted) in cases {
        let folder = Folder::new(name);
        folder.write("meshes/barrel.glb", model);
        if has_material {
            folder.paint("materials/wood/color.png");
        }
        if name == "bad-picture" {
            // The start says how large it is, and then there is nothing.
            let file = folder.0.join("remaster/materials/wood/color.png");
            let bytes = fs::read(&file).unwrap();
            fs::write(file, &bytes[..40]).unwrap();
        }
        let content = Content::with(&library, folder.packs(), &scene).unwrap();
        assert_eq!(meshes(&content), original, "{name}");
        let problems = &content.remade().problems;
        assert_eq!(problems.len(), if name == "bad-picture" { 2 } else { 1 }, "{problems:?}");
        assert!(problems.iter().any(|[en, _]| en.contains(wanted)), "{problems:?}");
    }
}

#[test]
#[ignore = "needs OPENWARBAND_GAME and a graphics card"]
fn what_comes_into_a_scene_later_has_its_new_model_too() {
    let library = support::library();
    // No barrel stands in this tavern.
    let place = Place { scene: "scn_town_1_tavern".into(), ..Default::default() };
    let scene = day::visit(&library, place, [64, 64]).unwrap();
    let folder = Folder::new("later");
    folder.write("meshes/barrel.glb", &barrel("materials/wood"));
    folder.paint("materials/wood/color.png");
    let mut renderer = Renderer::new(&DeviceOptions::default()).unwrap();
    let content = Content::with(&library, folder.packs(), &scene).unwrap();
    let pace = Pace { per_frame: Duration::MAX };
    let mut stage = Stage::load(&mut renderer, content, &scene, pace, |_| Ok(())).unwrap();
    assert!(stage.content().remade().meshes.is_empty());

    let model = Model::Prop("spr_barrel".into());
    stage.bring_thing(&model).unwrap();
    assert!(stage.supply(&mut renderer, None).unwrap());
    let moment = |stage: &Stage| stage.content().moment(0.0, None, None).draws.len();
    let before = moment(&stage);
    stage.arrange([Moved { thing: 100_000, seen: Some((model, Affine3A::IDENTITY)) }]);
    // Its one part, where the original has two.
    assert_eq!(moment(&stage), before + 1);
    let report = stage.content().remade();
    assert!(report.meshes.contains_key("barrel") && report.problems.is_empty(), "{report:?}");
    assert!(report.megabytes > 0.0);
    stage.destroy(&mut renderer).unwrap();
}
