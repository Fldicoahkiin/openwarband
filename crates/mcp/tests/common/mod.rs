//! A small program with a gate for agents.

use openwarband_mcp::{About, Answer, Gate, Tool, key::Key};
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread::JoinHandle,
    time::Duration,
};

pub struct Program {
    pub key_file: PathBuf,
    pub key: Key,
    /// Calls of `slow` that have begun, and those of them that nobody waited for any more.
    pub begun: Arc<AtomicUsize>,
    pub left: Arc<AtomicUsize>,
    over: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

fn tool(name: &str, schema: Value, changes: bool) -> Tool {
    Tool { name: name.into(), text: format!("The tool {name}."), schema, changes }
}

impl Program {
    /// `name` keeps tests that run at the same time apart.
    pub fn start(name: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("openwarband-mcp-{}-{name}", std::process::id()));
        let key_file = folder.join("agent.json");
        let any = json!({ "type": "object" });
        let about = About {
            name: "test".into(),
            version: "1".into(),
            instructions: "Call echo.".into(),
            tools: vec![
                tool("echo", any.clone(), false),
                tool("slow", any.clone(), true),
                tool("picture", any, false),
            ],
        };
        let gate = Gate::open(about, "player", &key_file).unwrap();
        let key = Key::read(gate.key_file()).unwrap();
        let (over, left) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicUsize::new(0)));
        let begun = Arc::new(AtomicUsize::new(0));
        let (ending, begins, counted) = (over.clone(), begun.clone(), left.clone());
        let work = move || {
            while !ending.load(Ordering::Relaxed) {
                let Some(call) = gate.next(Duration::from_millis(20)) else { continue };
                match call.tool.as_str() {
                    "slow" => {
                        begins.fetch_add(1, Ordering::Relaxed);
                        while !call.is_gone() && !ending.load(Ordering::Relaxed) {
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        counted.fetch_add(1, Ordering::Relaxed);
                    }
                    "picture" => {
                        let picture = Some(vec![0x89, b'P', b'N', b'G']);
                        call.answer(Answer { data: json!({ "width": 1 }), picture, failed: false });
                    }
                    _ => {
                        let failed = call.arguments.contains_key("fail");
                        let data = Value::Object(call.arguments.clone());
                        call.answer(Answer { data, picture: None, failed });
                    }
                }
            }
        };
        let thread = Some(std::thread::spawn(work));
        Self { key_file, key, begun, left, over, thread }
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        self.over.store(true, Ordering::Relaxed);
        let ended = self.thread.take().map(JoinHandle::join);
        if !std::thread::panicking() {
            assert!(matches!(ended, Some(Ok(()))), "the program has panicked");
        }
    }
}
