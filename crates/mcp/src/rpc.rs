//! The Model Context Protocol, as far as a server with tools needs it.
//!
//! Since 2026-07-28 every request says which version it speaks, and nothing is agreed on beforehand.
//! Clients of the versions before that begin with `initialize`. Both are served, by what each
//! request looks like: <https://modelcontextprotocol.io/specification/2026-07-28/basic/versioning>.

use crate::http::Head;
use serde_json::{Map, Value, json};

/// The version whose requests carry everything themselves.
pub const MODERN: &str = "2026-07-28";
/// Versions that begin with `initialize`, the newest first.
const LEGACY: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];

const VERSION: &str = "io.modelcontextprotocol/protocolVersion";
const CAPABILITIES: &str = "io.modelcontextprotocol/clientCapabilities";

const NOT_JSON: i64 = -32700;
const NO_REQUEST: i64 = -32600;
const NO_METHOD: i64 = -32601;
const BAD_PARAMS: i64 = -32602;
pub const INTERNAL: i64 = -32603;
const HEADERS_DIFFER: i64 = -32020;
const NO_SUCH_VERSION: i64 = -32022;

/// Something that a client can call.
#[derive(Clone, Debug)]
pub struct Tool {
    pub name: String,
    pub text: String,
    /// JSON Schema of the arguments.
    pub schema: Value,
    pub changes: bool,
}

/// What the server says about itself.
#[derive(Clone, Debug)]
pub struct About {
    pub name: String,
    pub version: String,
    /// For the model: how the tools go together.
    pub instructions: String,
    pub tools: Vec<Tool>,
}

/// What to do about a message.
#[derive(Debug, PartialEq)]
pub enum Next {
    /// An HTTP status and what goes with it.
    Answer(u16, Option<Value>),
    /// Run a tool, and then [`Asked::answer`].
    Call { asked: Asked, tool: String, arguments: Map<String, Value> },
    /// Nobody waits for this request any more.
    Cancel(Value),
}

/// A request that waits for its answer.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    pub id: Value,
    modern: bool,
}

impl Asked {
    pub fn answer(&self, about: &About, mut result: Value) -> Value {
        if self.modern {
            result["resultType"] = "complete".into();
            result["_meta"] = json!({ "io.modelcontextprotocol/serverInfo": about.info() });
        }
        json!({ "jsonrpc": "2.0", "id": self.id, "result": result })
    }
}

pub fn problem(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

impl About {
    fn info(&self) -> Value {
        json!({ "name": self.name, "version": self.version })
    }

    fn list(&self) -> Value {
        let tool = |tool: &Tool| {
            json!({
                "name": tool.name,
                "description": tool.text,
                "inputSchema": tool.schema,
                // Everything happens in the game, and nothing reaches the world outside.
                "annotations": { "readOnlyHint": !tool.changes, "openWorldHint": false },
            })
        };
        json!({ "tools": self.tools.iter().map(tool).collect::<Vec<_>>() })
    }

    /// Reads one message that came with these headers.
    pub fn read(&self, head: &Head, body: &[u8]) -> Next {
        let refuse = |status, id, code, message: &str| {
            Next::Answer(status, Some(problem(id, code, message)))
        };
        let Ok(message) = serde_json::from_slice::<Value>(body) else {
            return refuse(400, Value::Null, NOT_JSON, "this is not JSON");
        };
        let id = message.get("id").cloned();
        let named = id.as_ref().is_none_or(|id| id.is_string() || id.is_i64() || id.is_u64());
        let method = message.get("method").and_then(Value::as_str);
        let (Some(method), true, Some("2.0")) =
            (method, named, message.get("jsonrpc").and_then(Value::as_str))
        else {
            return refuse(400, Value::Null, NO_REQUEST, "this is no JSON-RPC request");
        };
        let none = Map::new();
        let params = match message.get("params") {
            None => &none,
            Some(Value::Object(params)) => params,
            Some(_) => {
                return refuse(
                    400,
                    id.unwrap_or_default(),
                    BAD_PARAMS,
                    "params has to be an object",
                );
            }
        };
        let Some(id) = id else {
            return match (method, params.get("requestId")) {
                ("notifications/cancelled", Some(id)) => Next::Cancel(id.clone()),
                _ => Next::Answer(202, None),
            };
        };
        let meta = params.get("_meta").and_then(Value::as_object);
        let version = meta.and_then(|meta| meta.get(VERSION));
        let modern = version.is_some();
        if let Some(version) = version {
            if let Err((code, text)) = self.check(head, method, params, version, meta) {
                let mut answer = problem(id, code, &text);
                if code == NO_SUCH_VERSION {
                    answer["error"]["data"] = json!({
                        "supported": std::iter::once(MODERN).chain(LEGACY).collect::<Vec<_>>(),
                        "requested": version,
                    });
                }
                return Next::Answer(400, Some(answer));
            }
        } else if method != "initialize"
            && let Some(version) = head.get("MCP-Protocol-Version")
            && !LEGACY.contains(&version)
        {
            let text = match version {
                MODERN => format!("params._meta has to have {VERSION}"),
                _ => format!("version {version} is not known here"),
            };
            return refuse(400, id, BAD_PARAMS, &text);
        }
        let asked = Asked { id: id.clone(), modern };
        let tools = json!({ "tools": {} });
        let result = match method {
            "initialize" if !modern => {
                let wanted = params.get("protocolVersion").and_then(Value::as_str);
                let version = LEGACY.into_iter().find(|v| Some(*v) == wanted).unwrap_or(LEGACY[0]);
                json!({
                    "protocolVersion": version,
                    "capabilities": tools,
                    "serverInfo": self.info(),
                    "instructions": self.instructions,
                })
            }
            "ping" if !modern => json!({}),
            "server/discover" if modern => json!({
                "supportedVersions": std::iter::once(MODERN).chain(LEGACY).collect::<Vec<_>>(),
                "capabilities": tools,
                "instructions": self.instructions,
                // The tools depend on what the player allows, and so on the token.
                "ttlMs": 60_000,
                "cacheScope": "private",
            }),
            "tools/list" => {
                let mut list = self.list();
                if modern {
                    list["ttlMs"] = 60_000.into();
                    list["cacheScope"] = "private".into();
                }
                list
            }
            "tools/call" => {
                let name = params.get("name").and_then(Value::as_str).unwrap_or_default();
                if !self.tools.iter().any(|tool| tool.name == name) {
                    return refuse(200, id, BAD_PARAMS, &format!("Unknown tool: {name}"));
                }
                let arguments = match params.get("arguments") {
                    None => Map::new(),
                    Some(Value::Object(arguments)) => arguments.clone(),
                    Some(_) => {
                        return refuse(200, id, BAD_PARAMS, "arguments has to be an object");
                    }
                };
                return Next::Call { asked, tool: name.to_owned(), arguments };
            }
            _ => {
                let status = if modern { 404 } else { 200 };
                return refuse(status, id, NO_METHOD, &format!("Method not found: {method}"));
            }
        };
        Next::Answer(200, Some(asked.answer(self, result)))
    }

    /// What a request of the new kind has to carry, in its body and once more in the headers.
    fn check(
        &self,
        head: &Head,
        method: &str,
        params: &Map<String, Value>,
        version: &Value,
        meta: Option<&Map<String, Value>>,
    ) -> Result<(), (i64, String)> {
        let differ = |name: &str| {
            Err((HEADERS_DIFFER, format!("the header {name} is missing or differs from the body")))
        };
        if head.get("MCP-Protocol-Version") != version.as_str() {
            return differ("MCP-Protocol-Version");
        }
        if version != MODERN {
            return Err((NO_SUCH_VERSION, "Unsupported protocol version".into()));
        }
        if !meta.is_some_and(|meta| meta.get(CAPABILITIES).is_some_and(Value::is_object)) {
            return Err((BAD_PARAMS, format!("params._meta has to have {CAPABILITIES}")));
        }
        if head.get("Mcp-Method") != Some(method) {
            return differ("Mcp-Method");
        }
        if method == "tools/call" {
            let name = params.get("name").and_then(Value::as_str);
            if name.is_none() || head.get("Mcp-Name").and_then(plain).as_deref() != name {
                return differ("Mcp-Name");
            }
        }
        Ok(())
    }
}

/// The value of a header that may have been packed as `=?base64?...?=`.
fn plain(value: &str) -> Option<String> {
    let packed = value.strip_prefix("=?base64?").and_then(|rest| rest.strip_suffix("?="));
    let Some(packed) = packed else { return Some(value.to_owned()) };
    String::from_utf8(base64::Engine::decode(&base64::prelude::BASE64_STANDARD, packed).ok()?).ok()
}

/// A name as the value of a header.
pub fn packed(name: &str) -> String {
    let safe = |text: &str| {
        text.trim() == text
            && text.bytes().all(|b| (0x20..0x7f).contains(&b))
            && !text.starts_with("=?base64?")
    };
    if safe(name) {
        return name.to_owned();
    }
    let packed = base64::Engine::encode(&base64::prelude::BASE64_STANDARD, name);
    format!("=?base64?{packed}?=")
}

/// The headers that go with a message to a server.
pub fn headers(message: &Value, agreed: Option<&str>) -> Vec<(&'static str, String)> {
    let mut out = vec![];
    let params = &message["params"];
    let modern = params["_meta"][VERSION].as_str();
    if let Some(version) = modern.or(agreed.filter(|_| message["method"] != "initialize")) {
        out.push(("MCP-Protocol-Version", version.to_owned()));
    }
    if modern.is_some() {
        out.push(("Mcp-Method", message["method"].as_str().unwrap_or_default().to_owned()));
        let name = params["name"].as_str().or(params["uri"].as_str());
        out.extend(name.map(|name| ("Mcp-Name", packed(name))));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_go_through_headers_and_come_back() {
        for name in ["look", "走到", " padded ", "=?base64?x?="] {
            assert_eq!(plain(&packed(name)).as_deref(), Some(name));
        }
        assert_eq!(plain("=?base64?%%?="), None);
    }
}
