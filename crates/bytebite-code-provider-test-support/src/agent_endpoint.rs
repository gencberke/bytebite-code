//! The agent endpoint as a scripted peer uses it (GEN-300): a real
//! HTTP MCP call with the header the peer was given, from this process, as
//! a provider makes it. The scripted Codex peer, a binary of its own crate,
//! keeps a copy of this.
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

/// Call the endpoint's `capabilities` tool at `url` with the `Authorization`
/// header value the peer was given. Returns the HTTP status and the JSON
/// body, or the transport error.
pub fn capabilities(url: &str, authorization: &str) -> Value {
    call(url, authorization, "capabilities", json!({}))
}

/// Call the endpoint's tool `name` with `arguments`, as `capabilities` does
/// (GEN-69: a delegated child's `send_message` to its parent).
pub fn call(url: &str, authorization: &str, name: &str, arguments: Value) -> Value {
    let request = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":arguments}});
    match post(url, authorization, &request.to_string()) {
        Ok((status, body)) => json!({
            "status": status,
            "body": serde_json::from_str::<Value>(&body).unwrap_or(Value::String(body)),
        }),
        Err(error) => json!({"error": error.to_string()}),
    }
}

/// One request on its own connection. The body follows only once the server
/// asks for it (`Expect: 100-continue`): the endpoint refuses a credential
/// before reading a body and closes the connection, and an unread body would
/// turn that refusal into a reset.
fn post(url: &str, authorization: &str, body: &str) -> std::io::Result<(u16, String)> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| std::io::Error::other("not an http url"))?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let mut stream = TcpStream::connect(host)?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    write!(
        stream,
        "POST /{path} HTTP/1.1\r\nHost: {host}\r\nAuthorization: {authorization}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\nContent-Length: {}\r\nExpect: 100-continue\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    let mut received = Vec::new();
    let mut head = read_head(&mut stream, &mut received)?;
    if status(&head) == 100 {
        stream.write_all(body.as_bytes())?;
        head = read_head(&mut stream, &mut received)?;
    }
    stream.read_to_end(&mut received)?;
    Ok((
        status(&head),
        String::from_utf8_lossy(&received).into_owned(),
    ))
}

/// Read one response head; bytes after it stay in `received`.
fn read_head(stream: &mut TcpStream, received: &mut Vec<u8>) -> std::io::Result<String> {
    loop {
        if let Some(end) = received.windows(4).position(|window| window == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&received[..end]).into_owned();
            received.drain(..end + 4);
            return Ok(head);
        }
        let mut chunk = [0; 4096];
        let read = stream.read(&mut chunk)?;
        if read == 0 {
            return Err(std::io::Error::other(
                "the connection closed before a response",
            ));
        }
        received.extend_from_slice(&chunk[..read]);
    }
}

fn status(head: &str) -> u16 {
    head.split_whitespace()
        .nth(1)
        .and_then(|status| status.parse().ok())
        .unwrap_or(0)
}
