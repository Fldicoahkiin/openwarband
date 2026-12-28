//! Just enough of HTTP/1.1 for one address on this machine: a request comes in, an answer goes out,
//! and the connection is closed.
//!
//! Everything about a request is checked before its body is read, and nothing that a client does or
//! leaves undone holds a thread for longer than a deadline.

use std::{
    io::{self, Read, Write},
    net::TcpStream,
    time::{Duration, Instant},
};

const LONGEST_HEAD: usize = 16 << 10;
pub const LONGEST_BODY: usize = 1 << 20;
/// For everything that a client has to send, and for it to take what it gets.
pub const DEADLINE: Duration = Duration::from_secs(10);

/// An answer without a body, and what is said beside it.
#[derive(Debug, PartialEq)]
pub struct Refusal(pub u16, pub &'static str);

#[derive(Debug, Default)]
pub struct Head {
    pub method: String,
    pub path: String,
    headers: Vec<(String, String)>,
    /// What has come after the head already.
    rest: Vec<u8>,
}

impl Head {
    /// The value of a header that is there once. Twice is as good as never: whoever sends two hosts
    /// wants them to be read differently.
    pub fn get(&self, name: &str) -> Option<&str> {
        let mut found = self.headers.iter().filter(|(key, _)| key.eq_ignore_ascii_case(name));
        let (_, value) = found.next()?;
        found.next().is_none().then_some(value.as_str())
    }

    pub fn has(&self, name: &str) -> bool {
        self.headers.iter().any(|(key, _)| key.eq_ignore_ascii_case(name))
    }

    fn parse(text: &[u8]) -> Option<Self> {
        let text = std::str::from_utf8(text).ok()?;
        let mut lines = text.split("\r\n");
        let mut first = lines.next()?.split(' ');
        let (method, path) = (first.next()?.to_owned(), first.next()?.to_owned());
        if !first.next()?.starts_with("HTTP/1.") || first.next().is_some() {
            return None;
        }
        let mut headers = vec![];
        for line in lines {
            let (name, value) = line.split_once(':')?;
            let token = |b: u8| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b);
            // A line that goes on in the next one starts with a space, and is refused here as well.
            if name.is_empty() || !name.bytes().all(token) {
                return None;
            }
            headers.push((name.to_owned(), value.trim().to_owned()));
        }
        Some(Self { method, path, headers, rest: vec![] })
    }
}

/// Reads with a deadline for all of it, not for each piece.
fn read(stream: &mut TcpStream, buffer: &mut [u8], until: Instant) -> Result<usize, Refusal> {
    let late = Refusal(408, "it took too long");
    let left = until.saturating_duration_since(Instant::now());
    if left.is_zero() || stream.set_read_timeout(Some(left)).is_err() {
        return Err(late);
    }
    match stream.read(buffer) {
        Ok(0) => Err(Refusal(400, "the request ends too early")),
        Ok(count) => Ok(count),
        Err(error) if error.kind() == io::ErrorKind::Interrupted => Ok(0),
        Err(_) => Err(late),
    }
}

/// The request line and the headers.
pub fn head(stream: &mut TcpStream, until: Instant) -> Result<Head, Refusal> {
    let mut text = Vec::with_capacity(1024);
    loop {
        let mut piece = [0; 2048];
        let count = read(stream, &mut piece, until)?;
        // The end may lie across two pieces.
        let from = text.len().saturating_sub(3);
        text.extend_from_slice(&piece[..count]);
        if let Some(at) = text[from..].windows(4).position(|w| w == b"\r\n\r\n") {
            let rest = text.split_off(from + at + 4);
            text.truncate(from + at);
            let head = Head::parse(&text).ok_or(Refusal(400, "this is not HTTP"))?;
            return Ok(Head { rest, ..head });
        }
        if text.len() > LONGEST_HEAD {
            return Err(Refusal(431, "the headers are too long"));
        }
    }
}

/// The body, whose length has to be known beforehand.
pub fn body(stream: &mut TcpStream, head: &mut Head, until: Instant) -> Result<Vec<u8>, Refusal> {
    if head.has("Transfer-Encoding") {
        return Err(Refusal(411, "say how long the body is"));
    }
    let length = head.get("Content-Length").ok_or(Refusal(411, "say how long the body is"))?;
    let digits = !length.is_empty() && length.bytes().all(|b| b.is_ascii_digit());
    let length = match length.parse::<usize>() {
        Ok(length) if digits && length <= LONGEST_BODY => length,
        _ if digits => return Err(Refusal(413, "the body is too long")),
        _ => return Err(Refusal(400, "the length is no number")),
    };
    if head.get("Expect").is_some_and(|value| value.eq_ignore_ascii_case("100-continue")) {
        // Failing to say so shows when the body does not come.
        let _ = stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
    }
    let mut body = std::mem::take(&mut head.rest);
    body.truncate(length);
    while body.len() < length {
        let mut piece = [0; 16 << 10];
        let want = piece.len().min(length - body.len());
        let count = read(stream, &mut piece[..want], until)?;
        body.extend_from_slice(&piece[..count]);
    }
    Ok(body)
}

pub fn answer(
    stream: &mut TcpStream,
    status: u16,
    extra: &[(&str, &str)],
    body: Option<&[u8]>,
) -> io::Result<()> {
    let reason = match status {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        411 => "Length Required",
        413 => "Content Too Large",
        415 => "Unsupported Media Type",
        431 => "Request Header Fields Too Large",
        _ => "Service Unavailable",
    };
    let mut head = format!("HTTP/1.1 {status} {reason}\r\nConnection: close\r\n");
    for (name, value) in extra {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    let body = body.unwrap_or_default();
    if !body.is_empty() {
        head.push_str("Content-Type: application/json\r\nCache-Control: no-store\r\n");
    }
    head.push_str(&format!("Content-Length: {}\r\n\r\n", body.len()));
    stream.set_write_timeout(Some(DEADLINE))?;
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

/// Lets the other side take the answer before the connection goes. Closing it with something unread
/// would throw the answer away on the way.
pub fn finish(mut stream: TcpStream) {
    let _ = stream.shutdown(std::net::Shutdown::Write);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
    let until = Instant::now() + Duration::from_secs(1);
    let mut rest = [0; 4096];
    while Instant::now() < until && stream.read(&mut rest).is_ok_and(|count| count > 0) {}
}

/// Whether the other side has closed the connection while it waits for an answer.
pub fn is_gone(stream: &TcpStream) -> bool {
    if stream.set_nonblocking(true).is_err() {
        return true;
    }
    let gone = match stream.peek(&mut [0]) {
        Ok(count) => count == 0,
        Err(error) => error.kind() != io::ErrorKind::WouldBlock,
    };
    gone || stream.set_nonblocking(false).is_err()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_head_is_read_and_a_header_that_comes_twice_counts_as_none() {
        let text = b"POST /mcp HTTP/1.1\r\nHost: a\r\nhost: b\r\nX-One:  1 ";
        let head = Head::parse(text).unwrap();
        assert_eq!((head.method.as_str(), head.path.as_str()), ("POST", "/mcp"));
        assert_eq!(
            (head.get("host"), head.has("HOST"), head.get("x-one")),
            (None, true, Some("1"))
        );
    }

    #[test]
    fn what_is_no_head_is_refused() {
        for text in [
            "",
            "POST /mcp",
            "POST /mcp HTTP/2",
            "POST  /mcp HTTP/1.1",
            "POST /mcp HTTP/1.1\r\nno colon",
            "POST /mcp HTTP/1.1\r\nHost : a",
            "POST /mcp HTTP/1.1\r\nA: 1\r\n folded",
        ] {
            assert!(Head::parse(text.as_bytes()).is_none(), "{text:?}");
        }
    }
}
