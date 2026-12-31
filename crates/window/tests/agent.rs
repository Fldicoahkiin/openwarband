//! An agent with the official SDK plays in scenes of the game: it starts `openwarband-mcp`, as a client
//! does, which finds the running program.
//!
//! Needs `OPENWARBAND_GAME`, a graphics card, and
//! `cargo build -p openwarband-mcp`. `OPENWARBAND_OUT` names a folder for the pictures.

mod support;

use openwarband_mcp::key::Key;
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::TcpStream,
};
use support::Game;

async fn picture(game: &Game, name: &str) -> String {
    game.seen(name, "picture", json!({ "width": 960 })).await
}

/// Saves what was done, does it again, and finds everything as it was.
async fn again(game: &Game, name: &str) {
    let (before, first) = (game.call("look", json!({})).await, picture(game, name).await);
    game.call("recording", json!({ "action": "save", "name": name })).await;
    game.call("press", json!({ "keys": ["s"], "seconds": 1 })).await;
    let played = game.call("recording", json!({ "action": "play", "name": name })).await;
    assert_eq!((&played["same"], &played["step"]), (&json!(true), &before["step"]));
    let after = game.call("look", json!({})).await;
    for part in ["character", "around", "things"] {
        assert_eq!(after[part], before[part]);
    }
    assert!(picture(game, &format!("{name}-again")).await == first, "another picture");
}

/// Red, green and blue in the middle of a picture, where the back of the character is.
fn middle(picture: &str) -> [u8; 3] {
    let bytes = base64::Engine::decode(&base64::prelude::BASE64_STANDARD, picture).unwrap();
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes)).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    // A little below the head.
    let (x, y) = (info.width as usize / 2, info.height as usize * 58 / 100);
    let at = (y * info.width as usize + x) * 4;
    [pixels[at], pixels[at + 1], pixels[at + 2]]
}

fn place(answer: &Value) -> [f64; 3] {
    [0, 1, 2].map(|i| answer["place"][i].as_f64().unwrap())
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs OPENWARBAND_GAME, a graphics card and openwarband-mcp"]
async fn it_goes_upstairs_in_the_tavern() {
    let game = Game::start("scn_town_1_tavern", "player", |_| ()).await;
    // Everything downstairs is at a height of 0.
    let up = json!({ "x": -1.795, "y": -4.127, "z": 5.341 });
    let went = game.call("go", up).await;
    let [x, y, z] = place(&went);
    assert!((x + 1.795).hypot(y + 4.127) < 0.6 && (z - 5.341).abs() < 0.05, "{went}");
    let [red, _, blue] = middle(&picture(&game, "tavern-blue").await);
    assert!(blue > red + 20, "red {red} and blue {blue}");
    let set = json!({ "set": { "blockman.coat": "red", "blockman.speed": 8 } });
    game.call("values", set).await;
    let [red, _, blue] = middle(&picture(&game, "tavern-red").await);
    assert!(red > blue + 20, "red {red} and blue {blue}");
    again(&game, "tavern").await;
    game.end().await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs OPENWARBAND_GAME, a graphics card and openwarband-mcp"]
async fn it_sees_and_changes_what_makes_the_picture() {
    let pack = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/visuals/evening");
    let options = ["--scene", "scn_town_1_tavern", "--agent", "test", "--visuals", pack];
    let game = Game::start_in(&support::named("OPENWARBAND_GAME"), &options, |_| ()).await;
    game.call("wait", json!({ "seconds": 1 })).await;
    let before = picture(&game, "tavern-evening").await;
    let look = json!({ "what": ["visuals"] });
    let told = game.call("look", look.clone()).await["visuals"].clone();
    assert_eq!(told["presets"].as_array().unwrap().len(), 2, "{told}");
    assert_eq!(
        (&told["effects"][0]["name"], &told["effects"][0]["on"]),
        (&json!("evening"), &json!(true))
    );
    let passes = told["passes"].as_array().unwrap();
    assert!(passes.iter().any(|pass| pass[0] == "evening.warm"), "{told}");
    let set = json!({ "set": { "engine.visuals.evening.on": false, "engine.picture.shows": 1 } });
    game.call("values", set).await;
    game.call("wait", json!({ "seconds": 1 })).await;
    let told = game.call("look", look).await["visuals"].clone();
    assert_eq!(told["effects"][0]["on"], json!(false), "{told}");
    assert!(picture(&game, "tavern-depth").await != before);
    game.end().await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs OPENWARBAND_GAME, a graphics card and openwarband-mcp"]
async fn it_enters_a_shed_in_the_village_and_stands_before_a_house() {
    let game = Game::start("scn_village_1", "player", |_| ()).await;
    // What a player does who does not see any shed from the start: go on a little and look again.
    let look = json!({ "what": ["things"], "name": "village_shed", "within": 60 });
    let mut seen = game.call("look", look.clone()).await;
    if seen["things"][0].is_null() {
        game.call("go", json!({ "x": 180, "y": 252 })).await;
        seen = game.call("look", look).await;
    }
    let shed = &seen["things"][0];
    let middle = place(shed);
    let went = game.call("go", json!({ "x": middle[0], "y": middle[1] })).await;
    let around = game.call("look", json!({ "what": ["character", "around"] })).await;
    assert_eq!(around["character"]["ground"], "spr_village_shed_a", "{went}");
    picture(&game, "village-shed").await;

    let look = json!({ "what": ["things"], "name": "village_house_f", "most": 1 });
    let seen = game.call("look", look.clone()).await;
    let house = &seen["things"][0];
    game.call("go", json!({ "thing": house["thing"] })).await;
    let seen = game.call("look", look).await;
    assert!(seen["things"][0]["metres"].as_f64().unwrap() < 2.0, "{seen}");
    assert!(seen["things"][0]["right"].as_f64().unwrap().abs() < 5.0, "{seen}");

    // Rude ones at the same time, which nobody notices.
    let key = Key::read(&game.key_file).unwrap();
    let address = key.url.strip_prefix("http://").unwrap().split('/').next().unwrap();
    let send = |token: &str, length: &str| {
        let head = format!(
            "POST /mcp HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {length}\r\n\r\n"
        );
        let mut stream = TcpStream::connect(address).unwrap();
        stream.write_all(head.as_bytes()).unwrap();
        stream
    };
    let status = |mut stream: TcpStream| {
        let mut text = String::new();
        stream.read_to_string(&mut text).unwrap();
        text.split(' ').nth(1).unwrap().to_owned()
    };
    assert_eq!(status(send("0000", "5")), "401");
    assert_eq!(status(send(&key.token, "999999999")), "413");
    let _half = [send(&key.token, "500"), send(&key.token, "500")];
    again(&game, "village").await;
    game.end().await;
}
