//! Local-only management of a fixed roster. The browser cannot supply model
//! names, keys, URLs, paths, button masks or a larger match budget.
use crate::{
    competition::{self, Feed},
    options::Options,
};
use serde_json::{json, Value};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::time::Duration;

pub fn page(data: &Value) -> String {
    include_str!("studio.html").replacen("__MATCH__", &data.to_string().replace('<', "\\u003c"), 1)
}

fn handle(mut stream: TcpStream, o: &Arc<Options>, feed: &Feed, authority: &str) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
    let mut reader = BufReader::new((&stream).take(8192));
    let mut request = String::new();
    reader.read_line(&mut request)?;
    let mut headers = std::collections::BTreeMap::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            return Ok(());
        }
        if line == "\r\n" {
            break;
        }
        let Some((k, v)) = line.split_once(':') else {
            return Ok(());
        };
        if headers
            .insert(k.to_ascii_lowercase(), v.trim().to_string())
            .is_some()
        {
            return Ok(());
        }
    }
    let header = |k: &str| headers.get(k).map(String::as_str).unwrap_or("");
    let deny = ("403 Forbidden", "text/plain", "denied".to_owned());
    let (status, mime, body) = match request.trim_end() {
        _ if header("host") != authority => deny,
        "GET / HTTP/1.1" => ("200 OK", "text/html", page(&Value::Null)),
        "GET /state HTTP/1.1" => {
            let snapshot = feed.lock().unwrap().clone();
            ("200 OK", "application/json", snapshot.to_string())
        }
        "POST /start HTTP/1.1"
            if header("origin") == format!("http://{authority}")
                && header("content-length") == "0"
                && !headers.contains_key("transfer-encoding") =>
        {
            let mut state = feed.lock().unwrap();
            let current = state["match"].as_u64().unwrap() as usize;
            if state["status"] == "running"
                || current >= o.matches
                || header("x-studio-match") != (current + 1).to_string()
            {
                (
                    "409 Conflict",
                    "text/plain",
                    "busy, stale or exhausted".to_owned(),
                )
            } else {
                *state = competition::initial(o);
                state["match"] = json!(current + 1);
                state["status"] = json!("running");
                drop(state);
                let options = Arc::clone(o);
                let shared = Arc::clone(feed);
                std::thread::spawn(move || {
                    let _ = competition::run(&options, &shared);
                });
                ("202 Accepted", "text/plain", "started".to_owned())
            }
        }
        _ => deny,
    };
    write!(stream,"HTTP/1.1 {status}\r\nContent-Type: {mime}; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; img-src data:; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'\r\n\r\n",body.len())?;
    stream.write_all(body.as_bytes())
}

pub fn serve(o: Arc<Options>, feed: Feed) -> io::Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", o.port))?;
    let address = listener.local_addr()?.to_string();
    println!("http://{address}/");
    io::stdout().flush()?;
    for stream in listener.incoming().flatten() {
        let _ = handle(stream, &o, &feed, &address);
    }
    Ok(())
}

#[test]
fn escaped_model_labels() {
    assert!(!page(&json!({"name":"</script><script>bad()"})).contains("<script>bad()"));
}
