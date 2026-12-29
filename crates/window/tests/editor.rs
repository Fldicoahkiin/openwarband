//! An agent with the official SDK changes scenes of the game, with nothing but its tools.
//!
//! Needs `WSE3_GAME`, the heights of the grounds in `WSE3_REFERENCE/ground`, a graphics card, and
//! `cargo build -p wse3-mcp`. `WSE3_OUT` names a folder for the pictures.

mod support;

use serde_json::{Value, json};
use support::Game;

fn named(name: &str) -> std::path::PathBuf {
    std::env::var_os(name).unwrap_or_else(|| panic!("{name} names a folder")).into()
}

fn list(value: &Value) -> &Vec<Value> {
    value.as_array().unwrap_or_else(|| panic!("{value} is no list"))
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs WSE3_GAME, WSE3_REFERENCE and a graphics card"]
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
#[ignore = "needs WSE3_GAME, WSE3_REFERENCE and a graphics card"]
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
#[ignore = "needs WSE3_GAME, WSE3_REFERENCE and a graphics card"]
async fn it_finds_and_mends_what_somebody_has_done_wrong() {
    use wse3_edit::{Draft, Names, Site};
    const SCENE: &str = "scn_quick_battle_3";
    let library = wse3_assets::Library::open(&named("WSE3_GAME"), "Native").unwrap();
    let grounds = named("WSE3_REFERENCE").join("ground");
    let site = Site {
        names: Names::new(&library),
        grid: library.scene(SCENE).unwrap().grid(),
        heights: wse3_stage::ground::Heights::read(&grounds, SCENE).unwrap(),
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
    let view = json!({ "at": [110, 104, 0], "above": 50, "numbers": true });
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
