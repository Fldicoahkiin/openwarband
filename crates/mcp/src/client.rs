//! The other end, for the program that forwards standard input and output.

use crate::{key::Key, rpc};
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    time::Duration,
};

/// A picture of the largest size takes some ten megabytes.
const LONGEST: u64 = 64 << 20;

/// A message on its way to the engine.
pub struct Sent(TcpStream);

/// Sends a message. `agreed` is the version that `initialize` has come to, for clients that use it.
pub fn send(key: &Key, message: &Value, agreed: Option<&str>) -> Result<Sent> {
    let rest = key.url.strip_prefix("http://").context("the key file has another address")?;
    let (host, path) = rest.split_once('/').context("the key file has another address")?;
    let address: SocketAddr = host.parse().context("the key file has another address")?;
    // A key file that somebody else wrote must not send the token away.
    ensure!(address.ip().is_loopback(), "the key file leads to another machine");
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(2))?;
    let body = message.to_string();
    let mut head = format!(
        "POST /{path} HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\nContent-Length: {}\r\n",
        key.token,
        body.len()
    );
    for (name, value) in rpc::headers(message, agreed) {
        ensure!(!value.contains(['\r', '\n']), "{name} has a line break");
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    stream.write_all(head.as_bytes())?;
    stream.write_all(b"\r\n")?;
    stream.write_all(body.as_bytes())?;
    Ok(Sent(stream))
}

impl Sent {
    /// A second hold on the connection. Shutting it down tells the engine that nobody waits.
    pub fn line(&self) -> Result<TcpStream> {
        Ok(self.0.try_clone()?)
    }

    /// Waits for the answer: the status, and the message if there is one.
    pub fn answer(self) -> Result<(u16, Option<Value>)> {
        let mut text = vec![];
        self.0.take(LONGEST).read_to_end(&mut text)?;
        let at = text.windows(4).position(|w| w == b"\r\n\r\n").context("the engine has left")?;
        let head = std::str::from_utf8(&text[..at])?;
        let status = head.split(' ').nth(1).and_then(|status| status.parse().ok());
        let status = status.context("the engine does not speak HTTP")?;
        let body = &text[at + 4..];
        let message = if body.is_empty() { None } else { Some(serde_json::from_slice(body)?) };
        Ok((status, message))
    }
}
