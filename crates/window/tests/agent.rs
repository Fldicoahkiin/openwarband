//! An agent with the official SDK plays in scenes of the game: it starts `wse3-mcp`, as a client
//! does, which finds the running program.
//!
//! Needs `WSE3_GAME`, the heights of the grounds in `WSE3_REFERENCE/ground`, a graphics card, and
//! `cargo build -p wse3-mcp`. `WSE3_OUT` names a folder for the pictures.

use rmcp::{
    RoleClient,
    model::{CallToolRequestParams, CallToolResult, ProtocolVersion},
    service::{ClientLifecycleMode, ClientServiceExt, RunningService},
    transport::TokioChildProcess,
};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::TcpStream,
    path::{Path, PathBuf},
    process::{Child, Stdio},
    time::{Duration, Instant},
};
use tokio::process::Command;
use wse3_mcp::key::Key;

fn named(name: &str) -> PathBuf {
    std::env::var_os(name).unwrap_or_else(|| panic!("{name} names a folder")).into()
}

struct Game {
    program: Child,
    agent: RunningService<RoleClient, ()>,
    key_file: PathBuf,
}

impl Game {
    async fn start(scene: &str, access: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("wse3-plays-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let key_file = folder.join("agent.json");
        let program = env!("CARGO_BIN_EXE_wse3-window");
        let plugin = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/plugins/blockman");
        let mut command = std::process::Command::new(program);
        command.arg(plugin).args(["--scene", scene, "--headless", "60", "--agent", access]);
        command.arg("--grounds").arg(named("WSE3_REFERENCE").join("ground"));
        command.arg("--game").arg(named("WSE3_GAME")).arg("--agent-key").arg(&key_file);
        let program = command.stdout(Stdio::null()).spawn().unwrap();
        let until = Instant::now() + Duration::from_secs(120);
        while Key::read(&key_file).is_err() {
            assert!(Instant::now() < until, "nobody is let in");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let forwarder = Path::new(env!("CARGO_BIN_EXE_wse3-window"))
            .with_file_name(format!("wse3-mcp{}", std::env::consts::EXE_SUFFIX));
        assert!(forwarder.is_file(), "cargo build -p wse3-mcp first");
        let mut command = Command::new(forwarder);
        command.arg("--key").arg(&key_file);
        let versions = vec![ProtocolVersion::V_2026_07_28];
        let life = ClientLifecycleMode::Discover { preferred_versions: versions };
        let transport = TokioChildProcess::new(command).unwrap();
        let agent = ().serve_with_lifecycle(transport, life).await.unwrap();
        Self { program, agent, key_file }
    }

    async fn result(&self, tool: &'static str, arguments: Value) -> CallToolResult {
        let arguments = arguments.as_object().unwrap().clone();
        let call = CallToolRequestParams::new(tool).with_arguments(arguments);
        let answer = self.agent.call_tool(call);
        tokio::time::timeout(Duration::from_secs(120), answer).await.unwrap().unwrap()
    }

    async fn call(&self, tool: &'static str, arguments: Value) -> Value {
        println!("{tool} {arguments}");
        let result = self.result(tool, arguments).await;
        let told = result.structured_content.unwrap();
        println!("    {told}");
        assert_ne!(result.is_error, Some(true), "{tool}: {told}");
        told
    }

    /// The bytes of a picture, kept under this name.
    async fn picture(&self, name: &str) -> String {
        let result = self.result("picture", json!({ "width": 960 })).await;
        let picture = result.content[1].as_image().unwrap().data.clone();
        if let Some(out) = std::env::var_os("WSE3_OUT") {
            let bytes = base64::Engine::decode(&base64::prelude::BASE64_STANDARD, &picture);
            std::fs::write(Path::new(&out).join(format!("{name}.png")), bytes.unwrap()).unwrap();
        }
        picture
    }

    /// Saves what was done, does it again, and finds everything as it was.
    async fn again(&self, name: &str) {
        let (before, picture) = (self.call("look", json!({})).await, self.picture(name).await);
        self.call("recording", json!({ "action": "save", "name": name })).await;
        self.call("press", json!({ "keys": ["s"], "seconds": 1 })).await;
        let played = self.call("recording", json!({ "action": "play", "name": name })).await;
        assert_eq!((&played["same"], &played["step"]), (&json!(true), &before["step"]));
        let after = self.call("look", json!({})).await;
        for part in ["character", "around", "things"] {
            assert_eq!(after[part], before[part]);
        }
        assert!(self.picture(&format!("{name}-again")).await == picture, "another picture");
    }

    async fn end(mut self) {
        self.agent.cancel().await.unwrap();
        self.program.kill().unwrap();
        self.program.wait().unwrap();
    }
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
#[ignore = "needs WSE3_GAME, WSE3_REFERENCE, a graphics card and wse3-mcp"]
async fn it_goes_upstairs_in_the_tavern() {
    let game = Game::start("scn_town_1_tavern", "player").await;
    // Everything downstairs is at a height of 0.
    let up = json!({ "x": -1.795, "y": -4.127, "z": 5.341 });
    let went = game.call("go", up).await;
    let [x, y, z] = place(&went);
    assert!((x + 1.795).hypot(y + 4.127) < 0.6 && (z - 5.341).abs() < 0.05, "{went}");
    let [red, _, blue] = middle(&game.picture("tavern-blue").await);
    assert!(blue > red + 20, "red {red} and blue {blue}");
    let set = json!({ "set": { "blockman.coat": "red", "blockman.speed": 8 } });
    game.call("values", set).await;
    let [red, _, blue] = middle(&game.picture("tavern-red").await);
    assert!(red > blue + 20, "red {red} and blue {blue}");
    game.again("tavern").await;
    game.end().await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs WSE3_GAME, WSE3_REFERENCE, a graphics card and wse3-mcp"]
async fn it_enters_a_shed_in_the_village_and_stands_before_a_house() {
    let game = Game::start("scn_village_1", "player").await;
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
    game.picture("village-shed").await;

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
    game.again("village").await;
    game.end().await;
}
