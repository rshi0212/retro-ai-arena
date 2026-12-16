//! RAE/1 diagnostic stdio client. Only launch a trusted local rae-host binary.

pub mod display;
pub mod research;

use arena_environment::Environment;
use arena_protocol::{legal, Observation, LIMIT, RAM_BYTES};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{sync_channel, Receiver};
use std::time::Duration;

const HELLO: &str = "RAE/1 STEP RAM 2048";
const MAX_LINE: u64 = 61504;

pub struct Host {
    child: Child,
    input: ChildStdin,
    replies: Receiver<String>,
    boundary: u32,
}

impl Host {
    pub fn demo(path: &Path) -> Result<Self, String> {
        Self::start(path, None, None)
    }

    pub fn challenge(path: &Path, id: u8) -> Result<Self, String> {
        Self::start(path, Some(("CHALLENGE", id)), None)
    }

    pub fn lab(path: &Path, id: u8) -> Result<Self, String> {
        Self::start(path, Some(("LAB", id)), None)
    }

    pub fn quest(path: &Path, id: u8) -> Result<Self, String> {
        Self::start(path, Some(("QUEST", id)), None)
    }

    pub fn echo(path: &Path, id: u8) -> Result<Self, String> {
        Self::start(path, Some(("ECHO", id)), None)
    }

    pub fn rom(path: &Path, file: &Path) -> Result<Self, String> {
        Self::start(path, None, Some(file))
    }

    fn start(
        path: &Path,
        profile: Option<(&str, u8)>,
        file: Option<&Path>,
    ) -> Result<Self, String> {
        Self::connect(path, profile, file, false)
    }

    fn connect(
        path: &Path,
        profile: Option<(&str, u8)>,
        file: Option<&Path>,
        research: bool,
    ) -> Result<Self, String> {
        let mut command = Command::new(path);
        if research {
            command.arg("--research");
        }
        if let Some((name, id)) = profile {
            command
                .arg(format!("--{}", name.to_ascii_lowercase()))
                .arg(id.to_string());
        } else if let Some(rom) = file {
            command.arg("--rom").arg(rom);
        } else {
            command.arg("--demo");
        }
        let mut child = command
            .env_remove("OLLAMA_API_KEY")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("start {}: {e}", path.display()))?;
        let input = child.stdin.take().expect("piped stdin");
        let mut reader = BufReader::new(child.stdout.take().expect("piped stdout"));
        let (send, replies) = sync_channel(1);
        std::thread::spawn(move || loop {
            let mut line = String::new();
            if reader.by_ref().take(MAX_LINE).read_line(&mut line).is_err() || !line.ends_with('\n')
            {
                break;
            }
            line.pop();
            if send.send(line).is_err() {
                break;
            }
        });
        let host = Self {
            child,
            input,
            replies,
            boundary: 0,
        };
        if let Some((name, id)) = profile {
            host.expect(&format!("{name}/1 {id}"))?;
        }
        if research {
            host.expect("RAE/1 RESEARCH RAM 2048")?;
        } else {
            host.expect(HELLO)?;
        }
        Ok(host)
    }

    /// One normal session command, equivalent to stepping each mask once.
    pub fn route(&mut self, keys: &[u8]) -> Result<(), String> {
        if keys.is_empty()
            || keys.len() > 48
            || self.boundary + keys.len() as u32 > LIMIT
            || !keys.iter().copied().all(legal)
        {
            return Err("invalid route".into());
        }
        let hex: String = keys.iter().map(|b| format!("{b:02x}")).collect();
        let n = self.boundary;
        let end = n + keys.len() as u32;
        self.send(&format!("ROUTE {n} {n} {hex}"))?;
        self.expect(&format!("ROUTED {n} {end}"))?;
        self.boundary = end;
        Ok(())
    }

    /// RAM-only probe. SEAL re-executes the full route inside the host.
    pub fn probe_ram(mut self, keys: &[u8]) -> Result<Vec<u8>, String> {
        self.route(keys)?;
        let ram = self.observe()?.ram.to_vec();
        self.seal()?;
        Ok(ram)
    }

    /// Capture the terminal observation and require a complete host replay.
    pub fn probe(mut self, keys: &[u8]) -> Result<Vec<u8>, String> {
        self.route(keys)?;
        let mut sample = self.observe()?.ram.to_vec();
        sample.extend(self.video()?);
        self.seal()?;
        Ok(sample)
    }

    /// Re-run one route for post-match diagnostics. Columns are changed RAM
    /// bytes, changed pixels and nonzero PCM samples. Never a scoring signal.
    pub fn timeline(mut self, keys: &[u8]) -> Result<Vec<[usize; 3]>, String> {
        self.route(keys)?;
        self.send("EVENTS")?;
        let rows = parse_events(&self.line()?, self.boundary)?;
        self.seal()?;
        Ok(rows)
    }

    /// Snapshot of the current boundary. No controller state or time advances.
    pub fn video(&mut self) -> Result<Vec<u8>, String> {
        if self.boundary == 0 {
            return Err("no completed frame".into());
        }
        self.send("VIDEO")?;
        let line = self.line()?;
        let raw = line
            .strip_prefix(&format!("VIDEO {} 256 240 ", self.boundary))
            .ok_or("unexpected video boundary or dimensions")?;
        if raw.len() != 256 * 240 {
            return Err("wrong video length".into());
        }
        raw.bytes()
            .map(|c| match c {
                b'A'..=b'Z' => Ok(c - b'A'),
                b'a'..=b'z' => Ok(c - b'a' + 26),
                b'0'..=b'9' => Ok(c - b'0' + 52),
                b'+' => Ok(62),
                b'/' => Ok(63),
                _ => Err("bad palette index".into()),
            })
            .collect()
    }

    /// Signed 48 kHz mono from the same boundary as VIDEO and OBS.
    pub fn audio(&mut self) -> Result<Vec<i16>, String> {
        if self.boundary == 0 {
            return Err("no completed frame".into());
        }
        self.send("AUDIO")?;
        parse_audio(&self.line()?, self.boundary)
    }

    fn send(&mut self, command: &str) -> Result<(), String> {
        writeln!(self.input, "{command}")
            .and_then(|_| self.input.flush())
            .map_err(|e| e.to_string())
    }

    fn line(&self) -> Result<String, String> {
        self.replies
            .recv_timeout(Duration::from_secs(10))
            .map_err(|e| format!("host reply unavailable: {e}"))
    }

    fn expect(&self, expected: &str) -> Result<(), String> {
        let actual = self.line()?;
        if actual != expected {
            return Err(format!("expected {expected}, received {actual}"));
        }
        Ok(())
    }
}

fn parse_audio(line: &str, boundary: u32) -> Result<Vec<i16>, String> {
    let body = line
        .strip_prefix(&format!("AUDIO {boundary} 48000 "))
        .ok_or("bad audio boundary or rate")?;
    let (n, hex) = body.split_once(' ').ok_or("missing PCM")?;
    let count = n.parse::<usize>().map_err(|_| "invalid PCM count")?;
    if !(1..=1024).contains(&count)
        || hex.len() != count * 4
        || !hex.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err("invalid PCM payload".into());
    }
    (0..count)
        .map(|i| {
            u16::from_str_radix(&hex[4 * i..4 * i + 4], 16)
                .map(|v| v as i16)
                .map_err(|_| "invalid PCM".to_owned())
        })
        .collect()
}

#[test]
fn validates_signed_audio() {
    assert_eq!(
        parse_audio("AUDIO 1 48000 3 8000ffff7fff", 1),
        Ok(vec![-32768, -1, 32767])
    );
    for bad in [
        "AUDIO 1 48000 100000 0000",
        "AUDIO 1 48000 1 +abc",
        "AUDIO 1 22050 1 ffff",
        "AUDIO 2 48000 1 0000",
    ] {
        assert!(parse_audio(bad, 1).is_err());
    }
}

fn parse_ram(line: &str, boundary: u32) -> Result<Observation, String> {
    let hex = line
        .strip_prefix(&format!("RAM {boundary} "))
        .ok_or("unexpected RAM boundary")?;
    if hex.len() != 2 * RAM_BYTES || !hex.is_ascii() {
        return Err("invalid RAM length or encoding".into());
    }
    let mut ram = Box::new([0; RAM_BYTES]);
    for (i, byte) in ram.iter_mut().enumerate() {
        let pair = &hex[2 * i..2 * i + 2];
        if !pair.as_bytes().iter().all(u8::is_ascii_hexdigit) {
            return Err("invalid RAM byte".into());
        }
        *byte = u8::from_str_radix(pair, 16).map_err(|e| e.to_string())?;
    }
    Ok(Observation { boundary, ram })
}

impl Environment for Host {
    fn observe(&mut self) -> Result<Observation, String> {
        self.send("OBS")?;
        parse_ram(&self.line()?, self.boundary)
    }

    fn advance(&mut self, buttons: u8) -> Result<Observation, String> {
        if !legal(buttons) || self.boundary >= LIMIT {
            return Err("illegal action or exhausted budget".into());
        }
        let n = self.boundary;
        self.send(&format!("STEP {n} {n} {buttons} 1 1"))?;
        self.expect(&format!("OK {n} {}", n + 1))?;
        self.boundary += 1;
        self.observe()
    }

    fn seal(mut self) -> Result<(), String> {
        self.send("SEAL")?;
        self.expect(&format!("VERIFIED {}", self.boundary))
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn rejects_wrong_epoch_length_and_invalid_bytes() {
    let bytes = "7f".repeat(RAM_BYTES);
    let line = format!("RAM 5 {bytes}");
    assert_eq!(parse_ram(&line, 5).unwrap().ram[7], 0x7f);
    assert!(parse_ram(&line, 4).is_err());
    assert!(parse_ram("RAM 5 00", 5).is_err());
    assert!(parse_ram(&line.replacen("7f", "+1", 1), 5).is_err());
}

fn parse_events(line: &str, n: u32) -> Result<Vec<[usize; 3]>, String> {
    let body = line
        .strip_prefix(&format!("EVENTS {n} "))
        .ok_or("unexpected event boundary")?;
    let mut rows = Vec::new();
    for row in body.split(' ') {
        let mut values = row.split(',');
        let mut read = |limit| {
            values
                .next()
                .filter(|v| v.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|v| v.parse::<usize>().ok())
                .filter(|&n| n <= limit)
                .ok_or("invalid event count")
        };
        rows.push([read(RAM_BYTES)?, read(256 * 240)?, read(1024)?]);
        if values.next().is_some() {
            return Err("unexpected event column".into());
        }
    }
    if rows.len() != n as usize || !(1..=64).contains(&n) {
        return Err("unexpected event length".into());
    }
    Ok(rows)
}

#[test]
fn timeline_validates_lengths_and_physical_limits() {
    assert_eq!(parse_events("EVENTS 1 2,3,4", 1).unwrap(), [[2, 3, 4]]);
    for bad in [
        "EVENTS 2 2,3,4",
        "EVENTS 1 0,0,0 0,0,0",
        "EVENTS 1 0,0,0,0",
        "EVENTS 1 0,0",
        "EVENTS 1 2049,0,0",
        "EVENTS 1 0,61441,0",
        "EVENTS 1 0,0,1025",
        "EVENTS 1 0,0,+1",
    ] {
        assert!(parse_events(bad, 1).is_err());
    }
}
