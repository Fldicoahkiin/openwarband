//! Packs with models and textures in place of those of the game, in a village with barrels.

mod support;

use glam::{Affine3A, Vec2};
use openwarband::{
    day,
    map::{Chart, Making},
    resources::Pace,
    scene::{Person, Place, Scene},
    solid::Solid,
    stage::{Content, Stage},
    things::{Model, Moved},
};
use openwarband_assets::{Item, ItemKind, Library};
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
        self.paint_large(file, 4)
    }

    fn paint_large(&self, file: &str, side: u32) -> &Self {
        let mut bytes = vec![];
        let mut encoder = png::Encoder::new(&mut bytes, side, side);
        encoder.set_color(png::ColorType::Rgba);
        let pixels = vec![200; (side * side * 4) as usize];
        encoder.write_header().unwrap().write_image_data(&pixels).unwrap();
        self.write(file, &bytes)
    }

    fn packs(&self) -> Packs {
        Packs::new(vec![Arc::new(Pack::open(&self.0).unwrap())])
    }
}

/// A barrel of one triangle, with this material.
fn barrel(material: &str) -> Vec<u8> {
    model("barrel", material)
}

fn model(name: &str, material: &str) -> Vec<u8> {
    dense(name, material, 1)
}

/// The same triangle so many times.
fn dense(name: &str, material: &str, triangles: usize) -> Vec<u8> {
    let corners = [[0.4f32, -0.5, 0.0], [-0.4, -0.5, 0.0], [0.0, 0.4, 0.0]].repeat(triangles);
    let (count, size) = (corners.len(), corners.len() * 12);
    let binary: Vec<u8> = corners.as_flattened().iter().flat_map(|c| c.to_le_bytes()).collect();
    let mut json = format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"name":"{name}","mesh":0}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"material":0}}]}}],"materials":[{{"name":"{material}"}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":{count},"type":"VEC3","min":[-0.4,-0.5,0],"max":[0.4,0.4,0]}}],"bufferViews":[{{"buffer":0,"byteLength":{size}}}],"buffers":[{{"byteLength":{size}}}]}}"#
    );
    json.push_str(&" ".repeat(json.len().next_multiple_of(4) - json.len()));
    let word = |n: usize| (n as u32).to_le_bytes();
    let head = [word(2), word(28 + json.len() + size), word(json.len())].concat();
    [b"glTF", &head[..], b"JSON", json.as_bytes(), &word(size), b"BIN\0", &binary].concat()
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
    let mut stage = Stage::load(&mut renderer, content, &scene, pace, |_, _| Ok(())).unwrap();
    assert!(stage.content().remade().meshes.is_empty());

    let model = Model::Prop("spr_barrel".into());
    // It is read by a thread beside the picture, and asked for with each picture until then.
    for _ in 0..1000 {
        stage.bring_thing(&model).unwrap();
        if stage.content().remade().meshes.contains_key("barrel") {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(stage.supply(&mut renderer, None).unwrap());
    let moment = |stage: &Stage| stage.content().moment(0.0, None, None).draws.len();
    let before = moment(&stage);
    let seen = Some((model, Affine3A::IDENTITY));
    stage.arrange([Moved { thing: 100_000, seen, from: None, level: 0 }]);
    // Its one part, where the original has two.
    assert_eq!(moment(&stage), before + 1);
    let report = stage.content().remade();
    assert!(report.meshes.contains_key("barrel") && report.problems.is_empty(), "{report:?}");
    assert!(report.megabytes > 0.0);
    stage.destroy(&mut renderer).unwrap();
}

#[test]
#[ignore = "needs OPENWARBAND_GAME and a graphics card"]
fn textures_that_are_read_at_the_same_time_share_one_room() {
    let library = support::library();
    let place = Place { scene: "scn_town_1_tavern".into(), ..Default::default() };
    let scene = day::visit(&library, place, [64, 64]).unwrap();
    let there = Content::with(&library, Packs::default(), &scene).unwrap();
    let there: Vec<_> = there.catalog.meshes.iter().map(|own| own.name.to_lowercase()).collect();
    let new = library.props.iter().filter_map(|prop| Some((prop, prop.mesh.as_ref()?)));
    let new = new.filter(|(prop, mesh)| {
        !prop.invisible() && library.meshes(mesh).is_ok() && !there.contains(&mesh.to_lowercase())
    });
    let new: BTreeMap<_, _> = new.map(|(prop, mesh)| (mesh.to_lowercase(), prop)).collect();
    let new: Vec<_> = new.into_iter().take(8).collect();
    let folder = Folder::new("room");
    for (n, (mesh, _)) in new.iter().enumerate() {
        folder.write(&format!("meshes/{mesh}.glb"), &model(mesh, &format!("materials/wood{n}")));
        folder.paint_large(&format!("materials/wood{n}/color.png"), 512);
    }
    let mut packs = folder.packs();
    packs.room = 4 << 20;
    let mut renderer = Renderer::new(&DeviceOptions::default()).unwrap();
    let content = Content::with(&library, packs, &scene).unwrap();
    let pace = Pace { per_frame: Duration::MAX };
    let mut stage = Stage::load(&mut renderer, content, &scene, pace, |_, _| Ok(())).unwrap();
    for _ in 0..1000 {
        for (_, prop) in &new {
            stage.bring_thing(&Model::Prop(prop.name.clone())).unwrap();
        }
        if stage.content().remade().meshes.len() == new.len() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(stage.supply(&mut renderer, None).unwrap());
    let report = stage.content().remade();
    assert!(report.meshes.len() == 8 && report.problems.is_empty(), "{report:?}");
    // Each takes 1.4 MB as it is.
    assert!(report.smaller > 0 && report.megabytes < 4.2, "{report:?}");
    stage.destroy(&mut renderer).unwrap();
}

#[test]
#[ignore = "needs OPENWARBAND_GAME"]
fn people_wear_what_a_pack_has() {
    let library = support::library();
    let folder = Folder::new("worn");
    // A coat, a sword and boots, and a shield that somebody paints.
    let kinds = [ItemKind::Body, ItemKind::Melee, ItemKind::Foot];
    let items = kinds.map(|kind| {
        let one = |item: &&Item| {
            item.kind == kind
                && !item.mesh.ends_with(['l', 'L'])
                && library.meshes(&item.mesh).is_ok()
        };
        library.items.iter().find(one).unwrap()
    });
    for item in items {
        folder.write(&format!("meshes/{}.glb", item.mesh), &model(&item.mesh, "materials/wood"));
    }
    folder.paint("materials/wood/color.png");
    let shield = library
        .items
        .iter()
        .find(|item| {
            library.meshes(&item.mesh).is_ok_and(|own| own[0].mesh.material.starts_with("tableau_"))
        })
        .unwrap();
    let painted = &library.meshes(&shield.mesh).unwrap()[0].mesh.material;
    folder.write(&format!("meshes/{}.glb", shield.mesh), &model(&shield.mesh, painted));
    let dressed = items.iter().chain([&shield]).map(|item| item.id.clone()).collect();
    let person = Person { items: dressed, ..Default::default() };
    let scene = Scene { people: vec![person], ..Default::default() };
    let content = Content::with(&library, folder.packs(), &scene).unwrap();
    let report = content.remade();
    assert!(report.problems.is_empty(), "{report:?}");
    let mut wanted: Vec<_> =
        items.iter().chain([&shield]).map(|item| item.mesh.to_ascii_lowercase()).collect();
    wanted.sort();
    assert_eq!(report.meshes.keys().cloned().collect::<Vec<_>>(), wanted);
    // The material of the shield is that of the game, so that a coat of arms can be painted on it.
    assert!(content.catalog.materials.iter().any(|(name, _)| name == painted));
}

#[test]
#[ignore = "needs OPENWARBAND_GAME and a graphics card"]
fn icons_of_the_map_have_new_models() {
    let library = support::library();
    let folder = Folder::new("map");
    folder.write("meshes/player.glb", &model("player", "materials/wood"));
    // It has more corners in all of its frames than icons may have together.
    let large = dense("player_horseman", "materials/wood", 200_000);
    folder.write("meshes/player_horseman.glb", &large);
    folder.paint("materials/wood/color.png");
    let module = openwarband_module::Folder::new(support::game().join("Modules/Native"));
    let making = Making {
        reach: 8.0,
        sea: 0.0,
        foam: (0.0, Vec2::ZERO),
        river: (0.0, Vec2::ZERO),
        trees: 0.0,
        tree_size: 1.0,
        tree_kinds: [1; 4],
    };
    let mut renderer = Renderer::new(&DeviceOptions::default()).unwrap();
    let chart = Chart::load(&mut renderer, &library, &module, folder.packs(), making).unwrap();
    let report = chart.remade();
    let [[problem, _]] = &report.problems[..] else { panic!("{report:?}") };
    assert!(problem.starts_with("the icon player_horseman stands still"), "{problem}");
    assert_eq!(report.meshes.keys().collect::<Vec<_>>(), ["player", "player_horseman"]);
    chart.destroy(&mut renderer).unwrap();
}
