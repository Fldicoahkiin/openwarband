//! `openwarband-mcp`: what an agent starts as an MCP server. It passes every line on to the running engine
//! and prints the answers, and knows nothing about the tools itself.

use anyhow::Result;
use openwarband_mcp::{client, key};
use openwarband_version::VERSION;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io::{BufRead, Write},
    net::{Shutdown, TcpStream},
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

const HELP: &str = "openwarband-mcp [--key FILE]

Start this as an MCP server with standard input and output. It passes everything on to a running
openwarband-window that was started with --agent. FILE is the key file that openwarband-window names; without it,
the usual one of this user.";

/// What the threads of the requests share.
#[derive(Default)]
struct Shared {
    /// Connections of the requests that wait, by id.
    waiting: Mutex<HashMap<String, TcpStream>>,
    /// The version that the client and the engine have agreed on, for clients that do.
    agreed: Mutex<Option<String>>,
}

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One message in one line. Nothing else may ever go to standard output.
fn print(message: &Value) {
    let mut out = std::io::stdout().lock();
    // Nobody reads any more once this fails, and then the input ends as well.
    let _ = writeln!(out, "{message}").and_then(|()| out.flush());
}

fn pass_on(shared: &Shared, place: &std::path::Path, message: &Value) -> Result<Option<Value>> {
    // Read every time: an engine that was started again has a new key.
    let key = key::Key::read(place)?;
    let agreed = lock(&shared.agreed).clone();
    let sent = client::send(&key, message, agreed.as_deref())?;
    let id = message.get("id").map(Value::to_string);
    if let Some(id) = &id {
        lock(&shared.waiting).insert(id.clone(), sent.line()?);
    }
    let answer = sent.answer();
    // Whoever has cancelled the request has taken it out already, and wants no answer.
    let wanted = id.is_none_or(|id| lock(&shared.waiting).remove(&id).is_some());
    let (_, answer) = if wanted { answer? } else { return Ok(None) };
    if message["method"] == "initialize"
        && let Some(version) = answer.as_ref().and_then(|a| a["result"]["protocolVersion"].as_str())
    {
        *lock(&shared.agreed) = Some(version.to_owned());
    }
    Ok(answer)
}

fn main() -> Result<()> {
    let mut place = std::env::var_os("OPENWARBAND_AGENT_KEY").map(PathBuf::from);
    let mut arguments = std::env::args_os().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.to_str() {
            Some("--key") => place = arguments.next().map(PathBuf::from),
            Some("--version") => {
                println!("openwarband-mcp {VERSION}");
                return Ok(());
            }
            _ => {
                eprintln!("{HELP}");
                std::process::exit(if argument == "--help" { 0 } else { 2 });
            }
        }
    }
    let place = Arc::new(place.map_or_else(key::usual_place, Ok)?);
    let shared = Arc::new(Shared::default());
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            print(&json!({
                "jsonrpc": "2.0",
                "id": null,
                "error": { "code": -32700, "message": "this is not JSON" },
            }));
            continue;
        };
        if message["method"] == "notifications/cancelled" {
            let id = message["params"]["requestId"].to_string();
            if let Some(line) = lock(&shared.waiting).remove(&id) {
                // The engine sees that nobody waits any more, and stops.
                let _ = line.shutdown(Shutdown::Both);
            }
            continue;
        }
        let (shared, place) = (shared.clone(), place.clone());
        std::thread::spawn(move || {
            let id = message.get("id").cloned();
            match (pass_on(&shared, &place, &message), id) {
                (Ok(Some(answer)), Some(_)) => print(&answer),
                (Err(error), Some(id)) => print(&json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": {
                        "code": -32603,
                        "message": format!(
                            "OpenWarband is not open for agents. The player starts it with `openwarband-window --agent`. ({error:#})"
                        ),
                    },
                })),
                _ => {}
            }
        });
    }
    Ok(())
}
