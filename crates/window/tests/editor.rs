//! An agent with the official SDK changes scenes of the game, with nothing but its tools.
//!
//! Needs `OPENWARBAND_GAME`, the heights of the grounds in `OPENWARBAND_REFERENCE/ground`, a graphics card, and
//! `cargo build -p openwarband-mcp`. `OPENWARBAND_OUT` names a folder for the pictures.

mod support;

use serde_json::{Value, json};
use support::{Game, named};

fn list(value: &Value) -> &Vec<Value> {
    value.as_array().unwrap_or_else(|| panic!("{value} is no list"))
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs OPENWARBAND_GAME, OPENWARBAND_REFERENCE and a graphics card"]
async fn it_puts_tents_around_a_place_and_leaves_a_way_open() {
    let game = Game::start("scn_village_1", "editor", |_| ()).await;
    let sheet = json!({ "of": "module", "name": "tent", "picture": true });
    game.seen("editor-tents", "find", sheet).await;
    let plan = json!({ "at": [128, 236, 6], "above": 90, "numbers": true });
    game.seen("editor-plan-before", "view", plan.clone()).await;
    let camp = "step a camp\nring spr_arabian_tent_b at 128 236 radius 19 count 7 open 160 246 7 tilted\nring spr_barrel at 128 236 radius 4 count 6 vary turn 180 vary shift 0.4";
    let tried = game.call("edit", json!({ "do": "try", "script": camp })).await;
    assert_eq!((&tried["new_faults_in_all"], &tried["done"]), (&json!(0), &json!([])));
    let done = game.call("edit", json!({ "script": camp })).await;
    assert_eq!(done["steps"], tried["steps"]);
    let both = json!({ "at": [128, 236, 6], "from": [150, 266, 24], "before": true, "width": 960 });
    game.seen("editor-camp", "view", both).await;
    game.seen("editor-plan", "view", plan).await;
    // Somebody walks in by the way that is open.
    game.call("go", json!({ "x": 128, "y": 236 })).await;
    let undone = game.call("edit", json!({ "do": "undo" })).await;
    assert_eq!((&undone["title"], &undone["done"]), (&json!("a camp"), &json!([])));
    let changes = game.call("edit", json!({ "do": "changes" })).await;
    assert_eq!(changes["commands_in_all"], 0);
    game.call("edit", json!({ "do": "redo" })).await;
    let saved = game.call("edit", json!({ "do": "save" })).await;
    // Nothing but the folder of the program is written into.
    let file = std::path::Path::new(saved["file"].as_str().unwrap());
    assert!(file.is_file() && file.starts_with(game.key_file.parent().unwrap()), "{saved}");
    let near = json!({ "near": [128, 236, 0], "within": 6, "name": "barrel" });
    assert_eq!(list(&game.call("find", near).await["things"]).len(), 6);
    game.end().await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs OPENWARBAND_GAME, OPENWARBAND_REFERENCE and a graphics card"]
async fn it_puts_a_fence_on_both_sides_of_a_road() {
    let game = Game::start("scn_village_1", "editor", |_| ()).await;
    let look = json!({ "of": "module", "name": "fence", "least": 1, "most": 8, "picture": true });
    let found = game.call("find", look.clone()).await;
    assert!(list(&found["things"]).iter().any(|thing| thing["name"] == "spr_crude_fence_small"));
    game.seen("editor-fences", "find", look).await;
    let road = "158 240 156.7 228.5 153 216 151 203.5 150.5 192";
    let fence = format!(
        "step a fence along the road\nrow spr_crude_fence_small along {road} beside 2.2 beside -2.2"
    );
    let done = game.call("edit", json!({ "script": fence })).await;
    assert_eq!(done["new_faults_in_all"], 0);
    assert!(done["steps"][0]["commands"].as_u64().unwrap() > 25);
    let both = json!({ "at": [153, 216, 8], "from": [166, 244, 20], "before": true, "width": 960 });
    game.seen("editor-fence", "view", both).await;
    let plan = json!({ "at": [154, 216, 8], "above": 60 });
    game.seen("editor-fence-plan", "view", plan).await;
    // The road can still be walked, between the two.
    for [x, y] in [[157, 231], [153, 216], [150, 190]] {
        let went = game.call("go", json!({ "x": x, "y": y, "near": 0.8 })).await;
        let place = list(&went["place"]);
        assert!((place[0].as_f64().unwrap() - f64::from(x)).abs() < 1.5, "{went}");
    }
    game.end().await;
}

/// Five things that somebody has done wrong in a scene that had nothing wrong before.
const SPOILED: &str = "\
step what somebody has done
place spr_barrel at 100 100 ground+2.5
place spr_barrel at 104 100 ground-3
place spr_cart at 110 100 ground
place spr_cart at 110 100 ground
place spr_village_shed_a at 120 110 ground
place spr_barrel at 120 110 ground turned 20
place entry:60 at 6 100 ground";

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs OPENWARBAND_GAME, OPENWARBAND_REFERENCE and a graphics card"]
async fn it_finds_and_mends_what_somebody_has_done_wrong() {
    use openwarband_edit::{Draft, Names, Site};
    const SCENE: &str = "scn_quick_battle_3";
    let library = openwarband_assets::Library::open(&named("OPENWARBAND_GAME"), "Native").unwrap();
    let grounds = named("OPENWARBAND_REFERENCE").join("ground");
    let site = Site {
        names: Names::new(&library),
        grid: library.scene(SCENE).unwrap().grid(),
        heights: openwarband_stage::ground::Heights::read(&grounds, SCENE).unwrap(),
    };
    let bytes = std::fs::read(library.scene_path(SCENE).unwrap()).unwrap();
    let mut draft = Draft::open(&bytes, site).unwrap();
    draft.run_script(SPOILED).unwrap();
    let game = Game::start(SCENE, "editor", |folder| {
        let folder = folder.join("edits/scenes/Native");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(format!("{SCENE}.sco")), draft.bytes().unwrap()).unwrap();
    })
    .await;
    let view = json!({ "at": [110, 103, 36.5], "from": [104, 84, 43], "numbers": true });
    game.seen("editor-spoiled", "view", view.clone()).await;
    let found = game.call("edit", json!({ "do": "check" })).await;
    let mut kinds: Vec<&str> =
        list(&found["faults"]).iter().map(|fault| fault["fault"].as_str().unwrap()).collect();
    kinds.sort_unstable();
    assert_eq!(kinds, ["floating", "outside", "stuck", "sunken", "twice"]);
    // One after the other, by what each answer says.
    for _ in 0..8 {
        let left = game.call("edit", json!({ "do": "check" })).await;
        let Some(fault) = list(&left["faults"]).first() else { break };
        let mend = fault["mend"].as_str().unwrap_or_else(|| panic!("{fault} has no way out"));
        let script = format!("step mend {}\n{mend}", fault["fault"].as_str().unwrap());
        game.call("edit", json!({ "script": script })).await;
    }
    let left = game.call("edit", json!({ "do": "check" })).await;
    assert_eq!((&left["faults_in_all"], list(&left["done"]).len()), (&json!(0), 5));
    game.seen("editor-mended", "view", view).await;
    game.end().await;
}

/// The game with nothing of its own but the folder for modules.
fn game_beside(name: &str) -> std::path::PathBuf {
    #[cfg(unix)]
    use std::os::unix::fs::symlink as symlink_dir;
    #[cfg(windows)]
    use std::os::windows::fs::symlink_dir;
    let folder =
        std::env::temp_dir().join(format!("openwarband-game-{}-{name}", std::process::id()));
    std::fs::create_dir_all(folder.join("Modules")).unwrap();
    let game = named("OPENWARBAND_GAME");
    for part in ["CommonRes", "Data", "Textures", "TexturesHD", "Modules/Native"] {
        if game.join(part).is_dir() {
            symlink_dir(game.join(part), folder.join(part)).unwrap();
        }
    }
    folder
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs OPENWARBAND_GAME, OPENWARBAND_REFERENCE and a graphics card"]
async fn it_writes_into_a_module_of_ones_own_and_keeps_what_was_there() {
    const SCENE: &str = "scn_quick_battle_3";
    let folder = game_beside("own");
    let options = |module: &'static str| ["--scene", SCENE, "--agent", "editor", "--edit", module];
    // The modules of the game stay as they are.
    let refused = std::process::Command::new(env!("CARGO_BIN_EXE_openwarband-window"))
        .args(["--headless", "1", "--game"])
        .arg(&folder)
        .arg("--agent-key")
        .arg(folder.join("agent.json"))
        .args(options("Native"))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&refused.stderr);
    assert!(!refused.status.success() && said.contains("openwarband-edit copy Native"), "{said}");

    openwarband_edit::Copy::of(&folder, "Native", false).unwrap().make("Mine", |_| ()).unwrap();
    let scene = |module: &str| folder.join("Modules").join(module).join("SceneObj");
    let file = scene("Mine").join(format!("{SCENE}.sco"));
    let before = std::fs::read(&file).unwrap();
    let game = Game::start_in(&folder, &options("Mine"), |_| ()).await;
    let script = "raise at 345 200 radius 10 soft 0.5 by 3\nplace spr_barrel at 345 200 ground";
    game.call("edit", json!({ "script": script })).await;
    let near = json!({ "near": [345, 200, 0], "within": 2, "name": "barrel" });
    let barrel = game.call("find", near.clone()).await["things"][0]["place"].clone();
    let saved = game.call("edit", json!({ "do": "save" })).await;
    let kept = std::path::PathBuf::from(saved["original"].as_str().unwrap());
    assert_eq!(std::path::Path::new(saved["file"].as_str().unwrap()), file);
    assert_eq!(std::fs::read(&kept).unwrap(), before);
    // The next time it is there already, and stays.
    game.call("edit", json!({ "script": "place spr_barrel at 348 200 ground" })).await;
    assert_eq!(game.call("edit", json!({ "do": "save" })).await["original"], Value::Null);
    assert_eq!(std::fs::read(&kept).unwrap(), before);
    game.end().await;

    // Another day: everything is where it was, the raised ground as well.
    let game = Game::start_in(&folder, &options("Mine"), |_| ()).await;
    assert_eq!(game.call("edit", json!({ "do": "changes" })).await["commands_in_all"], 0);
    assert_eq!(game.call("find", near).await["things"][0]["place"], barrel);
    assert_eq!(game.call("edit", json!({ "do": "check" })).await["faults_in_all"], 0);
    let on_top = json!({ "x": 345, "y": 198, "near": 0.5 });
    let foot = game.call("go", on_top).await["place"][2].as_f64().unwrap();
    assert!((foot - barrel[2].as_f64().unwrap()).abs() < 0.6, "{foot} beside {barrel}");
    game.end().await;
    let original = std::fs::read(
        named("OPENWARBAND_GAME").join(format!("Modules/Native/SceneObj/{SCENE}.sco")),
    );
    assert_eq!(original.unwrap(), before);
    std::fs::remove_dir_all(folder.join("Modules/Mine")).unwrap();
}
