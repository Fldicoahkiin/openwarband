//! An agent begins a campaign and rides over the map, which is seen in its pictures.
//!
//! Needs `OPENWARBAND_GAME`, a graphics card, and `cargo build -p openwarband-mcp`. `OPENWARBAND_MAPS` names the
//! modules, with commas between them, and is `Native` if it is left out. `OPENWARBAND_OUT` names a folder for the
//! pictures.

#[allow(dead_code)]
#[path = "support/campaign.rs"]
mod campaign;
#[allow(dead_code)]
mod support;

use campaign::{Takes, module, to_the_map};
use serde_json::{Value, json};
use support::{Game, named};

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
