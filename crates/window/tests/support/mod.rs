//! The program with an agent of the official SDK in it, which starts `openwarband-mcp` as a client does.

use openwarband_mcp::key::Key;
use rmcp::{
    RoleClient,
    model::{CallToolRequestParams, CallToolResult, ProtocolVersion},
    service::{ClientLifecycleMode, ClientServiceExt, RunningService},
    transport::TokioChildProcess,
};
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    process::{Child, Stdio},
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};
use tokio::process::Command;

pub fn named(name: &str) -> PathBuf {
    std::env::var_os(name).unwrap_or_else(|| panic!("{name} names a folder")).into()
}

pub struct Game {
    program: Child,
    agent: RunningService<RoleClient, ()>,
    pub key_file: PathBuf,
}

impl Game {
    /// `before` can put something into the folder of the key, which is empty.
    pub async fn start(scene: &str, access: &str, before: impl FnOnce(&Path)) -> Self {
        Self::start_in(&named("OPENWARBAND_GAME"), &["--scene", scene, "--agent", access], before)
            .await
    }

    /// The same with another folder of the game.
    pub async fn start_in(game: &Path, options: &[&str], before: impl FnOnce(&Path)) -> Self {
        let plugin = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/plugins/blockman");
        Self::run(game, Some(&plugin), options, before).await
    }

    /// The same without a plugin, or with another one.
    pub async fn run(
        game: &Path,
        plugin: Option<&Path>,
        options: &[&str],
        before: impl FnOnce(&Path),
    ) -> Self {
        // One for each game, since tests of one program run side by side.
        static GAMES: AtomicU32 = AtomicU32::new(0);
        let number = GAMES.fetch_add(1, Ordering::Relaxed);
        let folder = format!("openwarband-plays-{}-{number}", std::process::id());
        let folder = std::env::temp_dir().join(folder);
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        before(&folder);
        let key_file = folder.join("agent.json");
        let program = env!("CARGO_BIN_EXE_openwarband-window");
        let mut command = std::process::Command::new(program);
        command.args(plugin).args(["--headless", "60"]).args(options);
        command.arg("--game").arg(game).arg("--agent-key").arg(&key_file);
        let program = command.stdout(Stdio::null()).spawn().unwrap();
        let until = Instant::now() + Duration::from_secs(120);
        while Key::read(&key_file).is_err() {
            assert!(Instant::now() < until, "nobody is let in");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let forwarder = Path::new(env!("CARGO_BIN_EXE_openwarband-window"))
            .with_file_name(format!("openwarband-mcp{}", std::env::consts::EXE_SUFFIX));
        assert!(forwarder.is_file(), "cargo build -p openwarband-mcp first");
        let mut command = Command::new(forwarder);
        command.arg("--key").arg(&key_file);
        let versions = vec![ProtocolVersion::V_2026_07_28];
        let life = ClientLifecycleMode::Discover { preferred_versions: versions };
        let transport = TokioChildProcess::new(command).unwrap();
        let agent = ().serve_with_lifecycle(transport, life).await.unwrap();
        Self { program, agent, key_file }
    }

    pub async fn result(&self, tool: &'static str, arguments: Value) -> CallToolResult {
        let arguments = arguments.as_object().unwrap().clone();
        let call = CallToolRequestParams::new(tool).with_arguments(arguments);
        let answer = self.agent.call_tool(call);
        tokio::time::timeout(Duration::from_secs(120), answer).await.unwrap().unwrap()
    }

    pub async fn call(&self, tool: &'static str, arguments: Value) -> Value {
        println!("{tool} {arguments}");
        let result = self.result(tool, arguments).await;
        let told = result.structured_content.unwrap();
        println!("    {told}");
        assert_ne!(result.is_error, Some(true), "{tool}: {told}");
        told
    }

    /// The bytes of a picture that a tool gives, kept under this name.
    pub async fn seen(&self, name: &str, tool: &'static str, arguments: Value) -> String {
        println!("{tool} {arguments}");
        let result = self.result(tool, arguments).await;
        println!("    {}", result.structured_content.as_ref().unwrap());
        let picture = result.content[1].as_image().unwrap().data.clone();
        if let Some(out) = std::env::var_os("OPENWARBAND_OUT") {
            let bytes = base64::Engine::decode(&base64::prelude::BASE64_STANDARD, &picture);
            std::fs::write(Path::new(&out).join(format!("{name}.png")), bytes.unwrap()).unwrap();
        }
        picture
    }

    pub async fn end(mut self) {
        self.agent.cancel().await.unwrap();
        self.program.kill().unwrap();
        self.program.wait().unwrap();
    }
}
