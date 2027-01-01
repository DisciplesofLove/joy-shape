//! The MCP server over local HTTP, for agents that connect by address
//! instead of starting a program.
//!
//! - It listens on 127.0.0.1 only: nothing off this computer can reach it.
//! - Every request must carry the token: `Authorization: Bearer <token>`.
//! - A request whose Host is not this address, or that comes from a web page
//!   on another site (its Origin), is refused, so a web page cannot use the
//!   server through the browser (DNS rebinding).
//! - One request at a time, JSON-RPC in a POST to `/mcp`, the answer as
//!   JSON; a notification gets 202 and no body. There are no event streams
//!   (the server never calls the agent back), so GET gets 405.
//!
//! The shape of the exchange follows the MCP "Streamable HTTP" transport
//! (modelcontextprotocol.io, specification 2025-06-18) for plain JSON answers.

use crate::mcp::{answer, Server};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::time::Duration;

/// The most a request body may be (the maker takes words and paths, not files).
const MAX_BODY: usize = 8 << 20;

/// A fresh token: 128 bits from the operating system's randomness (the
/// standard library seeds its hash keys from it), as hex.
pub fn new_token() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut out = String::new();
    for i in 0..2u64 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(i);
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
        h.write_u32(std::process::id());
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

/// Serves until the program is stopped. `port` 0 picks a free one; the
/// address is printed to stderr.
pub fn serve_http(root: &Path, port: u16, token: &str) -> std::io::Result<()> {
    if token.len() < 16 {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "the token must be at least 16 characters"));
    }
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    let mut s = Server::new(root)?;
    eprintln!("joy-shape MCP server: workspace {}", s.shown_root());
    eprintln!("listening on http://{}/mcp (this computer only; send Authorization: Bearer <token>)", listener.local_addr()?);
    run(&listener, &mut s, token, None)
}

/// Answers connections on `listener`; `count` stops after that many (for tests).
pub fn run(listener: &TcpListener, s: &mut Server, token: &str, count: Option<usize>) -> std::io::Result<()> {
    let port = listener.local_addr()?.port();
    let mut served = 0;
    for conn in listener.incoming() {
        let Ok(mut stream) = conn else { continue };
        // Only this computer, even if the listener were bound wider by mistake.
        if !stream.peer_addr().map(|a| a.ip().is_loopback()).unwrap_or(false) {
            continue;
        }
        let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
        let (status, body) = match read_request(&mut stream) {
            Ok(req) => respond(s, &req, token, port),
            Err(e) => (400, err_json(&e)),
        };
        let _ = write_response(&mut stream, status, &body);
        served += 1;
        if count.is_some_and(|c| served >= c) {
            break;
        }
    }
    Ok(())
}

struct Request {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

fn read_request(stream: &mut TcpStream) -> Result<Request, String> {
    let mut r = BufReader::new(stream);
    let mut line = String::new();
    r.read_line(&mut line).map_err(|e| e.to_string())?;
    let mut parts = line.split_whitespace();
    let (method, path) = (parts.next().unwrap_or("").to_string(), parts.next().unwrap_or("").to_string());
    if method.is_empty() {
        return Err("empty request".into());
    }
    let mut headers = vec![];
    loop {
        let mut h = String::new();
        if r.read_line(&mut h).map_err(|e| e.to_string())? == 0 {
            break;
        }
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        if headers.len() > 100 {
            return Err("too many headers".into());
        }
        if let Some((k, v)) = h.split_once(':') {
            headers.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    let req = Request { method, path, headers, body: vec![] };
    if req.header("transfer-encoding").is_some() {
        return Err("send the body with a Content-Length, not chunked".into());
    }
    let len: usize = req.header("content-length").map(|v| v.parse().map_err(|_| "bad Content-Length".to_string())).transpose()?.unwrap_or(0);
    if len > MAX_BODY {
        return Err(format!("the body is over {} MB", MAX_BODY >> 20));
    }
    let mut body = vec![0; len];
    r.read_exact(&mut body).map_err(|e| e.to_string())?;
    Ok(Request { body, ..req })
}

/// Same length and same bytes, taking the same time either way.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn err_json(msg: &str) -> Vec<u8> {
    serde_json::json!({ "error": msg }).to_string().into_bytes()
}

fn respond(s: &mut Server, req: &Request, token: &str, port: u16) -> (u16, Vec<u8>) {
    // Host must name this address (a page on another site can point a name at 127.0.0.1).
    let host_ok = req.header("host").is_some_and(|h| [format!("127.0.0.1:{port}"), format!("localhost:{port}"), format!("[::1]:{port}")].iter().any(|ok| h.eq_ignore_ascii_case(ok)));
    if !host_ok {
        return (403, err_json("Host must be this computer's address"));
    }
    if let Some(origin) = req.header("origin") {
        let local = ["http://127.0.0.1", "http://localhost", "http://[::1]"].iter().any(|o| origin == *o || origin.starts_with(&format!("{o}:")));
        if !local {
            return (403, err_json("requests from web pages on other sites are refused"));
        }
    }
    let given = req.header("authorization").and_then(|v| v.strip_prefix("Bearer ")).unwrap_or("");
    if !same(given.trim(), token) {
        return (401, err_json("send the token: Authorization: Bearer <token>"));
    }
    if req.path.split('?').next() != Some("/mcp") {
        return (404, err_json("the server is at /mcp"));
    }
    match req.method.as_str() {
        "POST" => {}
        "GET" | "DELETE" => return (405, err_json("this server answers POST only; it sends no event streams")),
        _ => return (405, err_json("POST only")),
    }
    let text = String::from_utf8_lossy(&req.body);
    match answer(s, &text) {
        Some(reply) => (200, reply.to_string().into_bytes()),
        None => (202, vec![]),
    }
}

fn write_response(stream: &mut TcpStream, status: u16, body: &[u8]) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        _ => "Method Not Allowed",
    };
    let mut head = format!("HTTP/1.1 {status} {reason}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n", body.len());
    if !body.is_empty() {
        head.push_str("Content-Type: application/json\r\n");
    }
    if status == 401 {
        head.push_str("WWW-Authenticate: Bearer\r\n");
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn send(port: u16, raw: String) -> (u16, String) {
        let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
        c.write_all(raw.as_bytes()).unwrap();
        let mut got = String::new();
        c.read_to_string(&mut got).unwrap();
        let status = got[9..12].parse().unwrap();
        let body = got.split_once("\r\n\r\n").map(|x| x.1.to_string()).unwrap_or_default();
        (status, body)
    }

    fn post(host: &str, token: &str, extra: &str, body: &str) -> String {
        format!("POST /mcp HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\n{extra}Content-Length: {}\r\n\r\n{body}", body.len())
    }

    #[test]
    fn local_http_needs_the_token_and_this_address() {
        let dir = tempfile::tempdir().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let token = new_token();
        assert_eq!(token.len(), 32);
        assert_ne!(token, new_token());
        let t = token.clone();
        let root = dir.path().to_path_buf();
        let server = std::thread::spawn(move || {
            let mut s = Server::new(&root).unwrap();
            run(&listener, &mut s, &t, Some(8)).unwrap();
        });
        let host = format!("127.0.0.1:{port}");
        let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#;
        // No token, a wrong token.
        assert_eq!(send(port, post(&host, "", "", init)).0, 401);
        assert_eq!(send(port, post(&host, "0123456789abcdef0123456789abcdef", "", init)).0, 401);
        // A name pointed at this computer by someone else's page; a page on another site.
        assert_eq!(send(port, post(&format!("evil.example:{port}"), &token, "", init)).0, 403);
        assert_eq!(send(port, post(&host, &token, "Origin: https://evil.example\r\n", init)).0, 403);
        // The real thing.
        let (st, body) = send(port, post(&host, &token, "Origin: http://localhost:3000\r\n", init));
        assert_eq!(st, 200, "{body}");
        assert!(body.contains("joy-shape"), "{body}");
        // A notification: accepted, no answer.
        assert_eq!(send(port, post(&host, &token, "", r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)).0, 202);
        // Make a thing over HTTP.
        let (st, body) = send(port, post(&host, &token, "", r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"make","arguments":{"name":"shelf","words":"a shelf"}}}"#));
        assert_eq!(st, 200);
        assert!(body.contains("\"isError\":false") && body.contains("shelf"), "{body}");
        // No event streams.
        assert_eq!(send(port, format!("GET /mcp HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {token}\r\n\r\n")).0, 405);
        server.join().unwrap();
        assert!(dir.path().join("things").join("shelf.json").exists());
    }

    #[test]
    fn a_short_token_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        assert!(serve_http(dir.path(), 0, "short").is_err());
    }
}
