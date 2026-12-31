//! An agent begins a campaign and rides over the map, which is seen in its pictures.
//!
//! Needs `OPENWARBAND_GAME`, a graphics card, and `cargo build -p openwarband-mcp`. `OPENWARBAND_MAPS` names the
//! modules, with commas between them, and is `Native` if it is left out. `OPENWARBAND_OUT` names a folder for the
//! pictures.

#[allow(dead_code)]
mod support;

use serde_json::{Value, json};
use support::{Game, named};

async fn module(game: &Game, arguments: Value) -> Value {
    game.call("module", arguments).await
}

/// Which choice of a menu leads to the map: the first one while a campaign begins, and later the last one, which
/// leaves.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Takes {
    First,
    Last,
}

/// How often the player waits five seconds for a fight to be over.
const PATIENCE: u32 = 15;

/// Makes a character as the player would, if the window for that is open: whatever can be learnt, until no point
/// is left, and a name.
async fn make_character(game: &Game, told: &Value) {
    let mut screen = told["screen"].clone();
    while screen["name"] == "character" {
        let buttons = || screen["buttons"].as_array().into_iter().flatten();
        let can = |name: &str| {
            let mut can = buttons().filter(|button| button["press"] == name);
            can.find(|button| button["off"] != true).map(|button| button["line"].clone())
        };
        let learn = ["raise_attribute", "raise_skill"];
        let learn = learn.iter().find_map(|name| Some((*name, can(name)?)));
        let press = match learn {
            Some((name, line)) => json!({ "press": name, "line": line.as_u64().unwrap_or(1) }),
            None => json!({ "write": { "name": "Ada" }, "press": "done" }),
        };
        screen = game.call("module", press).await["screen"].clone();
    }
}

/// Takes one choice of each menu, goes on in each talk, and stays in each scene until it is over, up to the moment at
/// which the player is on the map with nothing over it.
async fn to_the_map(game: &Game, takes: Takes) {
    // How often he has waited in the present scene.
    let mut waited = 0;
    for _ in 0..200 {
        let told = module(game, json!({ "call": "get_player_agent_no", "values": [0] })).await;
        let choices = told["menu"]["choices"].as_array().map_or(1, Vec::len);
        if told["talk"].is_object() {
            module(game, json!({ "choose": 1 })).await;
        } else if told["stored"][0].as_i64().is_some_and(|agent| agent >= 0) {
            waited += 1;
            if waited == PATIENCE {
                // Nobody has attacked him, so somebody waits for him.
                let call = json!({ "call": "agent_get_troop_id", "values": [0, 1] });
                let troop = module(game, call).await["stored"][0].clone();
                let call = json!({ "call": "start_mission_conversation", "values": [troop] });
                module(game, call).await;
            } else if waited > PATIENCE {
                game.call("press", json!({ "keys": ["tab"] })).await;
            }
            game.call("wait", json!({ "seconds": 5 })).await;
        } else if told["menu"]["id"] == "menu_simple_encounter" {
            // Whoever stops him on his way lets him go.
            let met = json!({ "call": "store_encountered_party", "values": [0] });
            let met = module(game, met).await["stored"][0].clone();
            module(game, json!({ "call": "party_ignore_player", "values": [met, 48] })).await;
            module(game, json!({ "call": "change_screen_return" })).await;
        } else if told["screen"]["name"] == "character" {
            make_character(game, &told).await;
        } else if told["menu"].is_object() {
            waited = 0;
            module(game, json!({ "choose": if takes == Takes::First { 1 } else { choices } }))
                .await;
        } else {
            // Some characters choose a banner now.
            module(game, json!({ "call": "presentation_set_duration", "values": [0] })).await;
            game.call("wait", json!({ "steps": 3 })).await;
            return;
        }
        // Scenes are loaded, and left, between two steps.
        game.call("wait", json!({ "steps": 3 })).await;
    }
    let events = game.call("events", json!({ "after": 0 })).await;
    panic!("the menus come to no end: {events}");
}

fn place(told: &Value) -> [f64; 2] {
    [0, 1].map(|n| told["map"]["place"][n].as_f64().unwrap())
}

async fn picture(game: &Game, name: &str) -> String {
    // A step brings the view to the party.
    game.call("wait", json!({ "seconds": 0.5 })).await;
    game.seen(name, "picture", json!({ "width": 1280 })).await
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs OPENWARBAND_GAME, a graphics card and openwarband-mcp"]
async fn it_rides_from_town_to_town() {
    let modules = std::env::var("OPENWARBAND_MAPS").unwrap_or_else(|_| "Native".into());
    for name in modules.split(',') {
        let options = ["--campaign", "--module", name, "--agent", "test"];
        let game = Game::run(&named("OPENWARBAND_GAME"), None, &options, |_| ()).await;
        to_the_map(&game, Takes::First).await;
        let begun = module(&game, json!({ "near": 200 })).await;
        let first = picture(&game, &format!("{name}-begins")).await;
        let parties = begun["map"]["parties"].as_array().unwrap();
        let towns = parties.iter().filter_map(|party| party["party"].as_str());
        let town =
            towns.filter(|name| name.starts_with("p_town_")).nth(1).expect("there is a town");
        let mut went = Value::Null;
        for _ in 0..20 {
            to_the_map(&game, Takes::Last).await;
            went = module(&game, json!({ "go": town, "near": 30 })).await;
            if went["menu"]["id"] == "menu_town" {
                break;
            }
        }
        assert_eq!(went["menu"]["id"], "menu_town", "{went}");
        assert!(place(&went) != place(&begun), "{went}");
        picture(&game, &format!("{name}-town-menu")).await;
        to_the_map(&game, Takes::Last).await;
        let later = picture(&game, &format!("{name}-town")).await;
        assert!(first != later, "the picture has not changed");
        for hour in 1..=4 {
            module(&game, json!({ "hours": 5, "near": 5 })).await;
            to_the_map(&game, Takes::Last).await;
            picture(&game, &format!("{name}-later-{hour}")).await;
        }
        for (view, distance) in [("far", 175.0), ("near", 3.5)] {
            let set = json!({ "set": {
                "engine.map.nearest": distance, "engine.map.distance": distance,
            } });
            game.call("values", set).await;
            picture(&game, &format!("{name}-{view}")).await;
        }
        game.end().await;
    }
}
