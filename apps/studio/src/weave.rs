//! The player receives only masked controller probes and anonymous RAM.
//! Freeze the whole graph before looking up any registered scoring rule.
use crate::survey::{fingerprint, trial};
use arena_protocol::RAM_BYTES;
use arena_referee::{field_marker, field_profile};
use arena_rust_emulator::{display, research::Research, Host};
use arena_training::weave::{explore, valid_phrases, MAX_TRIALS};
use base64::{engine::general_purpose::STANDARD, Engine};
use ring::digest::{Context, SHA256};
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    fs::File,
    io::{Read, Write},
    path::Path,
};

const HELP: &str = "HOST --weave-rom FILE [--engine cold|session|snapshot] [--probes N] [--singles | --prior FILE] [--save-prior NEW.json]";

fn review(host: &Path, cart: &Path, sha: &str, route: &[u8]) -> Result<Value, String> {
    let a = trial(host, cart, route, 1)?;
    let b = trial(host, cart, route, 1)?;
    if a.hash != b.hash || a.samples != b.samples {
        return Err("mixed-input review diverged".into());
    }
    let mut images = vec![];
    let mut finish = None;
    for (i, row) in a.samples.iter().enumerate() {
        let pixels = &row[RAM_BYTES..];
        if field_marker(sha, pixels) == Some(true) && finish.is_none() {
            finish = Some(i + 1);
        }
        images.push(STANDARD.encode(display::encode(pixels)?));
    }
    Ok(json!({"route":route,"finish":finish,"images":images,"replays":2}))
}

pub fn run(args: &[String]) -> Result<(), String> {
    let [host, _, file, tail @ ..] = args else {
        return Err(HELP.into());
    };
    let (host, cart) = (Path::new(host), Path::new(file));
    let mut limit = MAX_TRIALS;
    let mut engine = "cold";
    let mut seen = BTreeSet::new();
    let mut prior: Vec<Vec<u8>> = vec![];
    let mut save = None;
    let mut flags = tail.iter();
    while let Some(flag) = flags.next() {
        if !seen.insert(flag.as_str()) {
            return Err(HELP.into());
        }
        let mut next = || {
            flags
                .next()
                .filter(|s| !s.is_empty() && !s.starts_with("--"))
                .ok_or(HELP)
        };
        match flag.as_str() {
            "--singles" => (),
            "--engine" => engine = next()?.as_str(),
            "--probes" => limit = next()?.parse().map_err(|_| HELP)?,
            "--save-prior" => save = Some(Path::new(next()?)),
            "--prior" => {
                let mut bytes = vec![];
                File::open(next()?)
                    .and_then(|f| f.take(1025).read_to_end(&mut bytes))
                    .map_err(|e| e.to_string())?;
                if bytes.len() > 1024 {
                    return Err(HELP.into());
                }
                prior = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            }
            _ => return Err(HELP.into()),
        }
    }
    let singles = seen.contains("--singles");
    if !matches!(engine, "cold" | "session" | "snapshot")
        || save.is_some_and(Path::exists)
        || !valid_phrases(&prior)
        || singles && seen.contains("--prior")
    {
        return Err(HELP.into());
    }
    let sha = fingerprint(cart)?;
    let mut research = match engine {
        "cold" => None,
        _ => Some(Research::open(host, cart, engine == "snapshot")?),
    };
    let mut trace = Context::new(&SHA256);
    let mut reuse = vec![];
    let graph = explore(&prior, singles, limit, |route| {
        let (ram, used) = match &mut research {
            Some(conn) => conn.probe(route)?,
            None => (Host::rom(host, cart)?.probe_ram(route)?, 0),
        };
        // Include every mask and the full RAM, even counters and echoes
        // filtered out by the learner. Frame this sequence unambiguously.
        trace.update(&[route.len() as u8]);
        trace.update(route);
        trace.update(&ram);
        reuse.push(used);
        Ok(ram)
    })?;
    if let Some(conn) = research {
        conn.finish()?;
    }
    if reuse.len() != graph.trials {
        return Err("unaccounted probes".into());
    }
    let phrases = graph.phrases();
    let sinks = graph.sinks();
    let nodes: Vec<_> = graph
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| {
            json!({"route":n.route,"first":n.first,"keys":n.keys,
                "edges":n.edges,"rollback":graph.rollback(i)})
        })
        .collect();
    let mut reviews = vec![];
    for &id in &sinks {
        let mut row = review(host, cart, &sha, &graph.nodes[id].route)?;
        row["node"] = id.into();
        reviews.push(row);
    }
    if fingerprint(cart)? != sha {
        return Err("cartridge changed during mixed-input exploration".into());
    }
    if let Some(path) = save {
        if phrases.is_empty() {
            return Err("no unambiguous phrases to save".into());
        }
        File::create_new(path)
            .and_then(|mut f| f.write_all(json!(phrases).to_string().as_bytes()))
            .map_err(|e| e.to_string())?;
    }
    let mut report = json!({"format":"weave/1","profile":field_profile(&sha),"sha256":sha,
        "singles":singles,"prior":prior,"phrases":phrases,"excluded":graph.excluded,
        "limit":limit,"trials":graph.trials,"replays":graph.trials,"frames":graph.frames,
        "stop":graph.stop,"nodes":nodes,"sinks":sinks,"reviews":reviews});
    if seen.contains("--engine") {
        let hash: String = trace
            .finish()
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let reused: usize = reuse.iter().sum();
        let executed = graph.frames - reused;
        let processes = if engine == "cold" { graph.trials } else { 1 };
        report["execution"] = json!({
            "engine":engine, "probe_sha256":hash, "probe_processes":processes,
            "prefix_hits":reuse.iter().filter(|&&n| n > 0).count(),
            "reused":reused, "advanced":executed, "checked":executed,
            "prefix_lengths":reuse
        });
    }
    println!("{report}");
    Ok(())
}
