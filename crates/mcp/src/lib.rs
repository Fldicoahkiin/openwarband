//! Lets a client of the Model Context Protocol on this machine call tools of the program.
//!
//! [`Gate::open`] listens on 127.0.0.1 and writes a [`key`] that only this user can read. Requests are
//! read and checked on threads of their own. The program takes one [`Call`] after the other when it
//! has time for it and answers it when it is done, so no client can hold it up.

pub mod client;
mod http;
pub mod key;
mod rpc;

pub use rpc::{About, MODERN, Tool, headers};

use anyhow::{Context, Result};
use http::{DEADLINE, Refusal};
use key::{Key, KeyFile};
use rpc::{Asked, INTERNAL, Next};
use serde_json::{Map, Value, json};
use std::{
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    path::Path,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{Receiver, RecvTimeoutError, SyncSender, TrySendError, sync_channel},
    },
    time::{Duration, Instant},
};

/// Where requests go.
const PATH: &str = "/mcp";
/// Connections at the same time. An agent needs one or two.
const MOST_CONNECTIONS: usize = 16;
/// Calls that wait for the one before them.
const MOST_WAITING: usize = 4;

/// What a tool gives back.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    pub data: Value,
    /// A picture, as the bytes of a PNG file.
    pub picture: Option<Vec<u8>>,
    /// The tool could not do it, and `data` says why.
    pub failed: bool,
}

impl Answer {
    fn result(&self) -> Value {
        let mut content = vec![json!({ "type": "text", "text": self.data.to_string() })];
        if let Some(picture) = &self.picture {
            let data = base64::Engine::encode(&base64::prelude::BASE64_STANDARD, picture);
            content.push(json!({ "type": "image", "data": data, "mimeType": "image/png" }));
        }
        json!({ "content": content, "structuredContent": self.data, "isError": self.failed })
    }
}

/// A tool that a client wants to have run.
#[derive(Debug)]
pub struct Call {
    pub tool: String,
    pub arguments: Map<String, Value>,
    reply: SyncSender<Answer>,
    gone: Arc<AtomicBool>,
}

impl Call {
    /// Whether nobody waits for the answer any more.
    pub fn is_gone(&self) -> bool {
        self.gone.load(Ordering::Relaxed)
    }

    pub fn answer(self, answer: Answer) {
        // The client may have left meanwhile, and then the answer is for nobody.
        let _ = self.reply.try_send(answer);
    }
}

struct Shared {
    about: About,
    key: Key,
    port: u16,
    calls: SyncSender<Call>,
    /// Calls that somebody waits for, by the id of the request.
    waiting: Mutex<Vec<(Value, Arc<AtomicBool>)>>,
    connections: AtomicUsize,
    closed: AtomicBool,
}

/// The way in for agents. It closes when this is dropped.
pub struct Gate {
    shared: Arc<Shared>,
    calls: Receiver<Call>,
    file: KeyFile,
}

impl Gate {
    /// `access` is what the player allows, for the client to read in the key file.
    pub fn open(about: About, access: &str, key_file: &Path) -> Result<Self> {
        // Only this machine can reach this address, whatever its firewall allows.
        let listener =
            TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).context("no port to listen on")?;
        let port = listener.local_addr()?.port();
        let key = Key::new(format!("http://127.0.0.1:{port}{PATH}"), access)?;
        let file = KeyFile::write(key_file, &key)?;
        let (sender, calls) = sync_channel(MOST_WAITING);
        let shared = Arc::new(Shared {
            about,
            key,
            port,
            calls: sender,
            waiting: Mutex::default(),
            connections: AtomicUsize::new(0),
            closed: AtomicBool::new(false),
        });
        let served = shared.clone();
        std::thread::Builder::new()
            .name("agents".into())
            .spawn(move || listen(&listener, &served))?;
        Ok(Self { shared, calls, file })
    }

    /// The file with the address and the token.
    pub fn key_file(&self) -> &Path {
        &self.file.path
    }

    /// The next call, if one comes within this time.
    pub fn next(&self, within: Duration) -> Option<Call> {
        let until = Instant::now() + within;
        loop {
            let call =
                self.calls.recv_timeout(until.saturating_duration_since(Instant::now())).ok()?;
            if !call.is_gone() {
                return Some(call);
            }
        }
    }
}

impl Drop for Gate {
    fn drop(&mut self) {
        self.shared.closed.store(true, Ordering::Relaxed);
        // The listening thread wakes up for this one, and ends.
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, self.shared.port));
        let _ = TcpStream::connect_timeout(&address, Duration::from_millis(200));
    }
}

fn listen(listener: &TcpListener, shared: &Arc<Shared>) {
    /// Takes the connection off the count when its thread ends, however it does.
    struct Counted(Arc<Shared>);
    impl Drop for Counted {
        fn drop(&mut self) {
            self.0.connections.fetch_sub(1, Ordering::Relaxed);
        }
    }
    for stream in listener.incoming() {
        if shared.closed.load(Ordering::Relaxed) {
            return;
        }
        let Ok(mut stream) = stream else {
            // Too many open files, for example. That passes.
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        if shared.connections.fetch_add(1, Ordering::Relaxed) >= MOST_CONNECTIONS {
            shared.connections.fetch_sub(1, Ordering::Relaxed);
            let _ = http::answer(&mut stream, 503, &[], None);
            continue;
        }
        let counted = Counted(shared.clone());
        let serve = move || serve(stream, &counted.0);
        // Without a thread for it, the client finds the connection closed.
        let _ = std::thread::Builder::new().name("agent".into()).spawn(serve);
    }
}

/// Whether a request may be read at all, by its head. Pages in a browser name themselves in `Origin`
/// and cannot help it, so none of them gets in, whatever name it has made this address look like.
fn check(shared: &Shared, peer: Option<SocketAddr>, head: &http::Head) -> Result<(), Refusal> {
    if !peer.is_some_and(|peer| peer.ip().is_loopback()) {
        return Err(Refusal(403, "only from this machine"));
    }
    let host = head.get("Host").and_then(|host| host.rsplit_once(':'));
    let here = |(name, port): (&str, &str)| {
        matches!(name, "127.0.0.1" | "localhost") && port.parse() == Ok(shared.port)
    };
    if !host.is_some_and(here) {
        return Err(Refusal(403, "this is not the host that was asked for"));
    }
    if head.has("Origin") {
        return Err(Refusal(403, "not from a page"));
    }
    if head.path != PATH {
        return Err(Refusal(404, "there is nothing here"));
    }
    let token = head.get("Authorization").and_then(|value| value.strip_prefix("Bearer "));
    if !token.is_some_and(|token| shared.key.is(token)) {
        return Err(Refusal(401, "the token is in the key file, and is new every time"));
    }
    if head.method != "POST" {
        return Err(Refusal(405, "only POST"));
    }
    let kind = head.get("Content-Type").and_then(|value| value.split(';').next());
    if !kind.is_some_and(|kind| kind.trim().eq_ignore_ascii_case("application/json")) {
        return Err(Refusal(415, "only application/json"));
    }
    Ok(())
}

fn serve(mut stream: TcpStream, shared: &Shared) {
    let until = Instant::now() + DEADLINE;
    let read = http::head(&mut stream, until).and_then(|mut head| {
        check(shared, stream.peer_addr().ok(), &head)?;
        let body = http::body(&mut stream, &mut head, until)?;
        Ok((head, body))
    });
    let (head, body) = match read {
        Ok(read) => read,
        Err(Refusal(status, why)) => {
            let extra: &[(&str, &str)] = match status {
                401 => &[("WWW-Authenticate", "Bearer")],
                405 => &[("Allow", "POST")],
                _ => &[],
            };
            let text = json!({ "error": why }).to_string();
            let _ = http::answer(&mut stream, status, extra, Some(text.as_bytes()));
            return http::finish(stream);
        }
    };
    let (status, answer) = match shared.about.read(&head, &body) {
        Next::Answer(status, answer) => (status, answer),
        Next::Cancel(id) => {
            shared.cancel(&id);
            (202, None)
        }
        Next::Call { asked, tool, arguments } => match shared.run(&stream, &asked, tool, arguments)
        {
            Some(answer) => (200, Some(answer)),
            // Whoever has asked does not want to know any more.
            None => return,
        },
    };
    let text = answer.map(|answer| answer.to_string());
    let _ = http::answer(&mut stream, status, &[], text.as_deref().map(str::as_bytes));
    http::finish(stream);
}

impl Shared {
    fn list(&self) -> MutexGuard<'_, Vec<(Value, Arc<AtomicBool>)>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Two clients may use the same ids. Then neither can stop the other.
    fn cancel(&self, id: &Value) {
        let list = self.list();
        let mut found = list.iter().filter(|(other, _)| other == id);
        if let (Some((_, gone)), None) = (found.next(), found.next()) {
            gone.store(true, Ordering::Relaxed);
        }
    }

    /// Hands a call to the program and waits for the answer. Nothing comes back for a client that has
    /// left.
    fn run(
        &self,
        stream: &TcpStream,
        asked: &Asked,
        tool: String,
        arguments: Map<String, Value>,
    ) -> Option<Value> {
        let gone = Arc::new(AtomicBool::new(false));
        let (reply, answer) = sync_channel(1);
        let call = Call { tool, arguments, reply, gone: gone.clone() };
        let closing = || rpc::problem(asked.id.clone(), INTERNAL, "the program is closing");
        match self.calls.try_send(call) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => {
                let data = json!({
                    "failed": "busy",
                    "why": format!("{MOST_WAITING} calls are waiting already"),
                    "try": "wait for their answers, and call one tool after the other",
                });
                let answer = Answer { data, failed: true, ..Answer::default() };
                return Some(asked.answer(&self.about, answer.result()));
            }
            Err(TrySendError::Disconnected(_)) => return Some(closing()),
        }
        self.list().push((asked.id.clone(), gone.clone()));
        let answer = loop {
            match answer.recv_timeout(Duration::from_millis(50)) {
                Ok(answer) => break Some(asked.answer(&self.about, answer.result())),
                Err(RecvTimeoutError::Disconnected) => break Some(closing()),
                Err(RecvTimeoutError::Timeout) if gone.load(Ordering::Relaxed) => break None,
                Err(RecvTimeoutError::Timeout) if http::is_gone(stream) => {
                    gone.store(true, Ordering::Relaxed);
                    break None;
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        };
        self.list().retain(|(_, other)| !Arc::ptr_eq(other, &gone));
        answer
    }
}
