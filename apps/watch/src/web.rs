//! Two read-only HTTP routes. No model settings, keys, files or commands in the API.

use serde_json::Value;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub type Feed = Arc<Mutex<Value>>;
const DOCUMENT: &str = include_str!("index.html");

pub fn page(data: &Value) -> String {
    let safe = data.to_string().replace('<', "\\u003c");
    DOCUMENT.replacen("__RECORDING__", &safe, 1)
}

fn handle(mut stream: TcpStream, feed: &Feed, authority: &str) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    let mut reader = BufReader::new((&stream).take(8192));
    let mut request = String::new();
    reader.read_line(&mut request)?;
    let mut host = false;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            return Ok(());
        }
        if line == "\r\n" {
            break;
        }
        if let Some((key, value)) = line.split_once(':') {
            if key.eq_ignore_ascii_case("Host") {
                if host || value.trim() != authority {
                    return Ok(());
                }
                host = true;
            }
        }
    }
    let (status, mime, body) = match (host, request.trim_end()) {
        (true, "GET / HTTP/1.1") => ("200 OK", "text/html", page(&Value::Null)),
        (true, "GET /state HTTP/1.1") => (
            "200 OK",
            "application/json",
            feed.lock().unwrap().to_string(),
        ),
        _ => ("404 Not Found", "text/plain", "not found".to_owned()),
    };
    write!(stream,"HTTP/1.1 {status}\r\nContent-Type: {mime}; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; img-src data:; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'\r\n\r\n",body.len())?;
    stream.write_all(body.as_bytes())
}

pub fn serve(listener: TcpListener, feed: Feed) -> io::Result<()> {
    let authority = listener.local_addr()?.to_string();
    for stream in listener.incoming() {
        if let Ok(stream) = stream {
            let _ = handle(stream, &feed, &authority);
        }
    }
    Ok(())
}

#[test]
fn recording_cannot_close_its_script_element() {
    let page = page(&serde_json::json!({"model":"</script><script>alert(1)</script>"}));
    assert!(!page.contains("<script>alert"));
    assert!(page.contains("\\u003c/script>"));
}
