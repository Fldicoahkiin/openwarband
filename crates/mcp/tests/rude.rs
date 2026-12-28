//! Clients that are not allowed in, and clients that do not behave. The program goes on after each.

mod common;

use common::Program;
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::{Shutdown, TcpStream, UdpSocket},
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant},
};

/// Whatever takes longer than this does not happen at all, however busy the machine is.
const LONG: Duration = Duration::from_secs(120);

fn address(program: &Program) -> &str {
    program.key.url.strip_prefix("http://").unwrap().split('/').next().unwrap()
}

/// Sends these bytes and gives the status of the answer, or nothing if there is none.
fn send(program: &Program, bytes: &[u8]) -> Option<u16> {
    let mut stream = TcpStream::connect(address(program)).unwrap();
    stream.set_read_timeout(Some(LONG)).unwrap();
    // The engine may have answered and closed before all of it has gone.
    let _ = stream.write_all(bytes);
    let mut text = vec![];
    let _ = stream.read_to_end(&mut text);
    let text = String::from_utf8_lossy(&text).into_owned();
    text.split(' ').nth(1).and_then(|status| status.parse().ok())
}

/// A request with every header that is needed, after `change` has had a go at them.
fn request(
    program: &Program,
    change: impl FnOnce(&mut Vec<(String, String)>),
    body: &str,
) -> Vec<u8> {
    let mut headers: Vec<(String, String)> = [
        ("Host", address(program).to_owned()),
        ("Authorization", format!("Bearer {}", program.key.token)),
        ("Content-Type", "application/json".to_owned()),
        ("Accept", "application/json, text/event-stream".to_owned()),
        ("Content-Length", body.len().to_string()),
    ]
    .map(|(name, value)| (name.to_owned(), value))
    .into();
    change(&mut headers);
    let mut text = "POST /mcp HTTP/1.1\r\n".to_owned();
    for (name, value) in headers {
        text.push_str(&format!("{name}: {value}\r\n"));
    }
    text.push_str("\r\n");
    text.push_str(body);
    text.into_bytes()
}

const LIST: &str = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;

fn works(program: &Program) {
    assert_eq!(send(program, &request(program, |_| {}, LIST)), Some(200));
}

/// Sets a header, or takes it away.
fn with<'a>(name: &'a str, value: Option<&'a str>) -> impl FnOnce(&mut Vec<(String, String)>) + 'a {
    move |headers| {
        headers.retain(|(other, _)| other != name);
        headers.extend(value.map(|value| (name.to_owned(), value.to_owned())));
    }
}

#[test]
fn only_somebody_with_the_token_on_this_machine_gets_in() {
    let program = Program::start("token");
    works(&program);
    let wrong = format!("Bearer {}", "0".repeat(64));
    assert_eq!(status(&program, "Authorization", Some(&wrong)), Some(401));
    assert_eq!(status(&program, "Authorization", Some("Bearer ")), Some(401));
    assert_eq!(status(&program, "Authorization", None), Some(401));

    // What a page in a browser would send after it has made its own name lead to this address.
    let port = address(&program).rsplit_once(':').unwrap().1;
    for host in [format!("evil.example:{port}"), "127.0.0.1".into(), "127.0.0.1:1".into()] {
        assert_eq!(status(&program, "Host", Some(&host)), Some(403), "{host}");
    }
    assert_eq!(status(&program, "Host", None), Some(403));
    for origin in ["http://evil.example", "null", program.key.url.as_str()] {
        assert_eq!(status(&program, "Origin", Some(origin)), Some(403), "{origin}");
    }
    // A page may send this kind without asking first.
    assert_eq!(status(&program, "Content-Type", Some("text/plain")), Some(415));
    works(&program);
}

/// The status of the answer to a good request with this one header changed.
fn status(program: &Program, name: &str, value: Option<&str>) -> Option<u16> {
    send(program, &request(program, with(name, value), LIST))
}

#[test]
fn only_this_user_can_read_the_key_file() {
    let program = Program::start("rights");
    #[cfg(unix)]
    {
        let rights = std::fs::metadata(&program.key_file).unwrap().permissions();
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&rights) & 0o777, 0o600);
    }
    #[cfg(windows)]
    {
        let run = |command: &str, argument: Option<&std::path::Path>| {
            let answer = std::process::Command::new(command).args(argument).output().unwrap();
            String::from_utf8_lossy(&answer.stdout).to_lowercase()
        };
        // One line for each entry, such as `MACHINE\user:(F)`.
        let rights = run("icacls", Some(&program.key_file));
        let entries: Vec<&str> = rights.lines().filter(|line| line.contains(":(")).collect();
        assert_eq!(entries.len(), 1, "{rights}");
        assert!(entries[0].contains(run("whoami", None).trim()), "{rights}");
    }
}

/// The address of this machine for others. Nothing is sent.
fn other_address() -> Option<std::net::IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
}

#[test]
fn nobody_reaches_it_by_the_address_that_other_machines_use() {
    let program = Program::start("others");
    let Some(ip) = other_address() else {
        eprintln!("this machine has no other address");
        return;
    };
    let port: u16 = address(&program).rsplit_once(':').unwrap().1.parse().unwrap();
    let tried = TcpStream::connect_timeout(&(ip, port).into(), Duration::from_secs(2));
    // A tunnel of a proxy takes every connection, with nobody behind it.
    let Ok(mut stream) = tried else { return };
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let _ = stream.write_all(&request(&program, |_| {}, LIST));
    let mut text = vec![];
    let _ = stream.read_to_end(&mut text);
    assert!(text.is_empty(), "{ip} answers: {}", String::from_utf8_lossy(&text));
}

#[test]
fn what_is_too_long_or_makes_no_sense_is_refused() {
    let program = Program::start("sizes");
    let status = |bytes: &[u8]| send(&program, bytes);
    let length = |value| request(&program, with("Content-Length", value), LIST);
    assert_eq!(status(&length(Some("99999999999"))), Some(413));
    assert_eq!(status(&length(Some("99999999999999999999999999999"))), Some(413));
    assert_eq!(status(&length(Some("-1"))), Some(400));
    assert_eq!(status(&length(None)), Some(411));
    assert_eq!(status(&request(&program, with("X", Some(&"a".repeat(1 << 20))), LIST)), Some(431));
    assert_eq!(
        status(&request(&program, with("Transfer-Encoding", Some("chunked")), LIST)),
        Some(411)
    );
    assert_eq!(status(&vec![b'a'; 4 << 20]), Some(431));
    assert_eq!(status(b"\0\xff\r\n\r\n"), Some(400));
    for body in ["", "{", "[]", "1", r#"{"jsonrpc":"2.0","id":{},"method":"ping"}"#] {
        assert_eq!(status(&request(&program, |_| {}, body)), Some(400), "{body}");
    }
    // Deeper than any reader of JSON should follow.
    let deep = format!("{}{}", "[".repeat(200_000), "]".repeat(200_000));
    assert_eq!(status(&request(&program, |_| {}, &deep)), Some(400));
    works(&program);
}

#[test]
fn somebody_who_stops_in_the_middle_holds_nobody_up() {
    let program = Program::start("middle");
    // Half a head, half a body, and nothing at all. They stay open while others work.
    let whole = request(&program, |_| {}, LIST);
    let half: Vec<TcpStream> = [40, whole.len() - 5, 0]
        .into_iter()
        .map(|count| {
            let mut stream = TcpStream::connect(address(&program)).unwrap();
            stream.write_all(&whole[..count]).unwrap();
            stream
        })
        .collect();
    works(&program);
    // It has not waited until they were given up.
    for stream in &half {
        stream.set_nonblocking(true).unwrap();
        let answer = stream.peek(&mut [0]).map_err(|error| error.kind());
        assert_eq!(answer, Err(std::io::ErrorKind::WouldBlock));
        stream.set_nonblocking(false).unwrap();
    }
    // Sooner or later the engine gives up on them.
    for mut stream in half {
        stream.set_read_timeout(Some(LONG)).unwrap();
        let mut text = String::new();
        stream.read_to_string(&mut text).unwrap();
        assert!(text.starts_with("HTTP/1.1 408"), "{text}");
    }
}

#[test]
fn a_crowd_is_turned_away_and_the_place_is_free_again_afterwards() {
    let program = Program::start("crowd");
    let crowd: Vec<TcpStream> =
        (0..64).map(|_| TcpStream::connect(address(&program)).unwrap()).collect();
    drop(crowd);
    let until = Instant::now() + LONG;
    while send(&program, &request(&program, |_| {}, LIST)) != Some(200) {
        assert!(Instant::now() < until, "nobody gets in any more");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_call_stops_when_its_connection_goes_or_it_is_cancelled() {
    let program = Program::start("gone");
    let reach = |count: &AtomicUsize, wanted: usize| {
        let until = Instant::now() + LONG;
        while count.load(Ordering::Relaxed) < wanted {
            assert!(Instant::now() < until, "call {wanted} does not get there");
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let slow = |id: usize| {
        let params = json!({ "name": "slow", "arguments": {} });
        let body = json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": params });
        let mut stream = TcpStream::connect(address(&program)).unwrap();
        stream.write_all(&request(&program, |_| {}, &body.to_string())).unwrap();
        reach(&program.begun, id);
        stream
    };
    let left = |count: usize| reach(&program.left, count);
    slow(1).shutdown(Shutdown::Both).unwrap();
    left(1);
    let waiting = slow(2);
    let body = json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": 2 } });
    assert_eq!(send(&program, &request(&program, |_| {}, &body.to_string())), Some(202));
    left(2);
    drop(waiting);
    works(&program);
}

/// Sends a request of the present version. `change` may spoil it.
fn modern(
    program: &Program,
    method: &str,
    params: Value,
    change: impl FnOnce(&mut Vec<(String, String)>, &mut Value),
) -> (u16, Value) {
    let mut params = params;
    params["_meta"] = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientCapabilities": {},
    });
    let mut body = json!({ "jsonrpc": "2.0", "id": "a", "method": method, "params": params });
    let mut extra = vec![
        ("MCP-Protocol-Version".to_owned(), "2026-07-28".to_owned()),
        ("Mcp-Method".to_owned(), method.to_owned()),
    ];
    extra.extend(params["name"].as_str().map(|name| ("Mcp-Name".to_owned(), name.to_owned())));
    change(&mut extra, &mut body);
    let bytes = request(program, |headers| headers.extend(extra), &body.to_string());
    let mut stream = TcpStream::connect(address(program)).unwrap();
    stream.write_all(&bytes).unwrap();
    let mut text = String::new();
    stream.read_to_string(&mut text).unwrap();
    let (head, body) = text.split_once("\r\n\r\n").unwrap();
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    (status, serde_json::from_str(body).unwrap())
}

#[test]
fn the_present_version_of_the_protocol_is_kept_to_the_letter() {
    let program = Program::start("letter");
    let (status, answer) = modern(&program, "server/discover", json!({}), |_, _| {});
    let result = &answer["result"];
    assert_eq!((status, &result["resultType"]), (200, &json!("complete")));
    assert_eq!(result["supportedVersions"][0], "2026-07-28");
    assert_eq!(result["cacheScope"], "private");
    let (_, answer) = modern(&program, "tools/list", json!({}), |_, _| {});
    assert!(answer["result"]["ttlMs"].is_u64(), "{answer}");

    let echo = || json!({ "name": "echo", "arguments": { "a": 1 } });
    let (status, answer) = modern(&program, "tools/call", echo(), |_, _| {});
    assert_eq!((status, &answer["result"]["structuredContent"]), (200, &json!({ "a": 1 })));
    let code = |method: &str, params, change: fn(&mut Vec<(String, String)>, &mut Value)| {
        let (status, answer) = modern(&program, method, params, change);
        (status, answer["error"]["code"].as_i64().unwrap())
    };
    // Each header is missing once, or says something else than the body.
    assert_eq!(code("tools/call", echo(), |h, _| _ = h.remove(0)), (400, -32020));
    assert_eq!(code("tools/call", echo(), |h, _| _ = h.remove(1)), (400, -32020));
    assert_eq!(code("tools/call", echo(), |h, _| _ = h.remove(2)), (400, -32020));
    assert_eq!(code("tools/call", echo(), |h, _| h[2].1 = "slow".into()), (400, -32020));
    assert_eq!(code("tools/list", json!({}), |h, _| h[1].1 = "ping".into()), (400, -32020));
    let old = |h: &mut Vec<(String, String)>, body: &mut Value| {
        h[0].1 = "1900-01-01".into();
        body["params"]["_meta"]["io.modelcontextprotocol/protocolVersion"] = "1900-01-01".into();
    };
    assert_eq!(code("tools/list", json!({}), old), (400, -32022));
    let bare = |_: &mut Vec<(String, String)>, body: &mut Value| {
        let meta = body["params"]["_meta"].as_object_mut().unwrap();
        meta.remove("io.modelcontextprotocol/clientCapabilities");
    };
    assert_eq!(code("tools/list", json!({}), bare), (400, -32602));
    assert_eq!(code("prompts/list", json!({}), |_, _| {}), (404, -32601));
    // Unknown tools are a mistake in the request, and no answer of a tool.
    assert_eq!(code("tools/call", json!({ "name": "nothing" }), |_, _| {}), (200, -32602));

    let get = String::from_utf8(request(&program, |_| {}, "")).unwrap();
    for method in ["GET", "DELETE"] {
        assert_eq!(send(&program, get.replacen("POST", method, 1).as_bytes()), Some(405));
    }
}
