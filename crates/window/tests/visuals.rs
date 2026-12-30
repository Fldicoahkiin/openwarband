//! A visual pack whose files somebody changes while the game runs.
//!
//! Needs `OPENWARBAND_GAME` and a graphics card.

use openwarband_site::Visit;
use openwarband_stage::scene::{Place, View};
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
    let mut still = View { fov: 60.0, near: 0.1, far: 300.0, ..View::default() };
    still.look([0.0, -7.0, 1.7], [0.0, 1.0, -0.1]);
    let place = Place { scene: "scn_town_1_tavern".into(), ..Place::default() };
    let mut setup = Setup {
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
        visuals: Some(Wanted { folder: folder.clone(), preset: None }),
        size: [320, 180],
        listening: Default::default(),
        agent: None,
    };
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
