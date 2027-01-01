//! Packs whose files somebody changes while the game runs.
//!
//! Needs `OPENWARBAND_GAME` and a graphics card.

use openwarband_play::By;
use openwarband_site::Visit;
use openwarband_stage::{
    day,
    scene::{Place, View},
    stage::Content,
};
use openwarband_window::{
    session::{Session, Setup},
    visuals::Wanted,
};
use std::{fs, path::PathBuf};

const FILES: [&str; 4] =
    ["visuals.lua", "steps/evening.wgsl", "presets/clear.lua", "presets/hazy.lua"];

/// How bright the next pictures are, from 0 to 255.
fn brightness(session: &mut Session) -> f64 {
    // The files are looked at every now and then, and edges take some pictures to come to rest.
    (0..60).for_each(|_| session.draw(0.0).unwrap());
    let pixels = session.drawer.pixels().unwrap();
    pixels.iter().map(|byte| f64::from(*byte)).sum::<f64>() / pixels.len() as f64
}

/// The inside of a tavern, seen from its door.
fn tavern(game: PathBuf) -> Setup {
    let mut still = View { fov: 60.0, near: 0.1, far: 300.0, ..View::default() };
    still.look([0.0, -7.0, 1.7], [0.0, 1.0, -0.1]);
    let place = Place { scene: "scn_town_1_tavern".into(), ..Place::default() };
    Setup {
        plugins: vec![],
        only: vec![],
        language: Default::default(),
        settings: None,
        campaign: None,
        visit: Some(Visit { game, module: "Native".into(), place }),
        over: None,
        keep: None,
        by_hand: false,
        solid: false,
        still: Some(still),
        replay: None,
        record: None,
        device: Default::default(),
        visuals: None,
        remaster: vec![],
        size: [320, 180],
        listening: Default::default(),
        performance: None,
        agent: None,
    }
}

#[test]
#[ignore = "needs OPENWARBAND_GAME and a graphics card"]
fn a_pack_follows_its_files_and_a_broken_one_changes_nothing() {
    let example =
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/visuals/evening"));
    let folder = std::env::temp_dir().join(format!("openwarband-window-{}", std::process::id()));
    for file in FILES {
        fs::create_dir_all(folder.join(file).parent().unwrap()).unwrap();
        fs::copy(example.join(file), folder.join(file)).unwrap();
    }
    let game: PathBuf = std::env::var_os("OPENWARBAND_GAME").expect("OPENWARBAND_GAME").into();
    let mut setup = tavern(game);
    setup.visuals = Some(Wanted { folder: folder.clone(), preset: None });
    let (library, work) = setup.game().unwrap();
    let mut session = Session::new(setup, library.as_ref(), work).unwrap();
    let before = brightness(&mut session);
    assert_eq!(session.trouble, None);
    assert!(before > 10.0, "{before}");

    let shader = folder.join("steps/evening.wgsl");
    let good = fs::read_to_string(&shader).unwrap();
    let dark = good.replacen("return vec4f(", "return 0.25 * vec4f(", 2);
    assert_ne!(good, dark);
    fs::write(&shader, &dark).unwrap();
    let darker = brightness(&mut session);
    assert!(darker < before * 0.8, "{before} and then {darker}");

    fs::write(&shader, dark.replacen("light_at(", "lihgt_at(", 1)).unwrap();
    let broken = brightness(&mut session);
    let trouble = session.trouble.take().unwrap();
    assert!(trouble.contains("steps/evening.wgsl:"), "{trouble}");
    assert!((broken - darker).abs() < 0.5, "{darker} and then {broken}");

    fs::write(&shader, good).unwrap();
    let after = brightness(&mut session);
    assert!((after - before).abs() < 0.5 && session.trouble.is_none(), "{before} and then {after}");
    drop(session);
    fs::remove_dir_all(folder).unwrap();
}

#[test]
#[ignore = "needs OPENWARBAND_GAME and a graphics card"]
fn a_panel_can_show_and_change_what_makes_the_picture() {
    let game: PathBuf = std::env::var_os("OPENWARBAND_GAME").expect("OPENWARBAND_GAME").into();
    let set = |session: &Session, name: &str, value: f64| {
        session.play.plugins.world_mut().parameters.set(By::Player, name, value).unwrap();
    };
    // Without a pack, a part of the picture can be seen alone, and the times are there.
    let mut setup = tavern(game.clone());
    let (library, work) = setup.game().unwrap();
    let mut session = Session::new(setup, library.as_ref(), work).unwrap();
    let before = brightness(&mut session);
    set(&session, "picture.shows", 2.0);
    let normals = brightness(&mut session);
    assert!((normals - before).abs() > 5.0, "{before} and then {normals}");
    set(&session, "picture.shows", 0.0);
    let after = brightness(&mut session);
    assert!((after - before).abs() < 0.5 && session.trouble.is_none(), "{before} and then {after}");
    let told = session.play.plugins.world().visuals.clone();
    assert!(told.effects.is_empty() && told.passes.iter().any(|(name, _)| name == "scene"));
    drop(session);

    let example = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/visuals/evening");
    let mut setup = tavern(game);
    setup.visuals = Some(Wanted { folder: example.into(), preset: Some("hazy".into()) });
    let (library, work) = setup.game().unwrap();
    let mut session = Session::new(setup, library.as_ref(), work).unwrap();
    let hazy = brightness(&mut session);
    let told = session.play.plugins.world().visuals.clone();
    assert_eq!(told.presets.iter().map(|name| &*name.zh).collect::<Vec<_>>(), ["清晰", "朦胧"]);
    assert_eq!((&*told.effects[0].name, told.effects.len()), ("evening", 1));
    assert!(told.passes.iter().any(|(name, _)| name == "evening.warm"));
    let haze =
        |session: &Session| session.play.plugins.world().parameters.value("visuals.evening.haze");
    let first = haze(&session);
    set(&session, "visuals.preset", 0.0);
    let clear = brightness(&mut session);
    assert!(haze(&session) < first && clear != hazy, "{hazy} and then {clear}");
}

#[test]
#[ignore = "needs OPENWARBAND_GAME and a graphics card"]
fn a_plugin_with_nothing_but_textures_follows_its_files() {
    let plugins = std::env::temp_dir().join(format!("openwarband-remade-{}", std::process::id()));
    let folder = plugins.join("white/remaster");
    let paint = |shade: u8| {
        let mut bytes = vec![];
        let mut encoder = png::Encoder::new(&mut bytes, 4, 4);
        encoder.set_color(png::ColorType::Rgba);
        let pixels = [shade, shade, shade, 255].repeat(16);
        encoder.write_header().unwrap().write_image_data(&pixels).unwrap();
        fs::write(folder.join("materials/white/color.png"), bytes).unwrap();
    };
    let game: PathBuf = std::env::var_os("OPENWARBAND_GAME").expect("OPENWARBAND_GAME").into();
    fs::create_dir_all(folder.join("materials/white")).unwrap();
    fs::write(folder.join("replace.lua"), "return {}").unwrap();
    paint(255);
    let mut setup = tavern(game.clone());
    setup.plugins = vec![plugins.clone()];
    let (library, work) = setup.game().unwrap();
    let library = library.unwrap();
    let place = Place { scene: "scn_town_1_tavern".into(), ..Place::default() };
    let scene = day::visit(&library, place, [320, 180]).unwrap();
    let content = Content::new(&library, &scene).unwrap();
    let names = content.catalog.materials.iter().filter(|(name, _)| !name.is_empty());
    let lines: String = names.map(|(name, _)| format!("[\"{name}\"] = \"white\",\n")).collect();
    drop(content);

    let mut session = Session::new(setup, Some(&library), work).unwrap();
    // A file counts once it has come to rest, which takes a second or so.
    let wait = |session: &mut Session, until: &dyn Fn(f64) -> bool| {
        for _ in 0..40 {
            let now = brightness(session);
            if until(now) {
                return now;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        panic!("it is {} still", brightness(session));
    };
    let before = brightness(&mut session);
    fs::write(folder.join("replace.lua"), format!("return {{\n{lines}}}")).unwrap();
    let white = wait(&mut session, &|now| now > before * 1.2);
    paint(128);
    wait(&mut session, &|now| now < white * 0.9);
    fs::write(folder.join("materials/white/color.png"), "no picture").unwrap();
    let after = wait(&mut session, &|now| (now - before).abs() < 0.5);
    let trouble = session.trouble.take().unwrap();
    assert!(trouble.contains("white/color.png"), "{before} and then {after}: {trouble}");
    drop(session);
    fs::remove_dir_all(plugins).unwrap();
}
