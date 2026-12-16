//! The player receives only masked controller probes and anonymous RAM.
//! Freeze the whole graph before looking up any registered scoring rule.
use crate::recall::{Memory, Probes};
use crate::survey::{fingerprint, trial};
use arena_protocol::RAM_BYTES;
use arena_referee::{field_marker, field_profile};
use arena_rust_emulator::display;
use arena_training::weave::{explore, valid_phrases, MAX_TRIALS};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    fs::File,
    io::{Read, Write},
    path::Path,
};

const HELP: &str = "HOST --weave-rom FILE [--engine cold|session|snapshot] [--probes N] [--singles | --prior FILE] [--save-prior NEW.json] [--memory DIR [--verify-memory]]";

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
    let mut directory = None;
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
            "--singles" | "--verify-memory" => (),
            "--memory" => directory = Some(Path::new(next()?)),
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
        || directory.is_none() && seen.contains("--verify-memory")
        || save.is_some_and(Path::exists)
        || !valid_phrases(&prior)
        || singles && seen.contains("--prior")
    {
        return Err(HELP.into());
    }
    let sha = fingerprint(cart)?;
    let memory = directory
        .map(|dir| {
            Memory::open(
                dir,
                host,
                &sha,
                singles,
                &prior,
                limit,
                seen.contains("--verify-memory"),
            )
        })
        .transpose()?;
    let mut probes = Probes::new(host, cart, engine, memory);
    let graph = explore(&prior, singles, limit, |route| probes.observe(route))?;
    probes.finish(graph.trials)?;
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
    let mut report = json!({"format":"weave/1","profile":field_profile(&sha),"sha256":sha,
        "singles":singles,"prior":prior,"phrases":phrases,"excluded":graph.excluded,
        "limit":limit,"trials":graph.trials,"replays":graph.trials,"frames":graph.frames,
        "stop":graph.stop,"nodes":nodes,"sinks":sinks,"reviews":reviews});
    if seen.contains("--engine") || directory.is_some() {
        probes.report(graph.frames, &mut report)?;
    }
    if let Some(path) = save {
        if phrases.is_empty() {
            return Err("no unambiguous phrases to save".into());
        }
        File::create_new(path)
            .and_then(|mut f| f.write_all(json!(phrases).to_string().as_bytes()))
            .map_err(|e| e.to_string())?;
    }
    println!("{report}");
    Ok(())
}
