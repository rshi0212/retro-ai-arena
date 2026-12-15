//! Experiments share an execution policy and a budget, never a graph.
//! Each new state gets a route built solely from actual controller inputs.
use crate::{
    standings,
    survey::{fingerprint, trial},
};
use arena_agent::Priority;
use arena_model::{Candidate, Planner};
use arena_protocol::RAM_BYTES;
use arena_referee::{field_marker, field_profile};
use arena_rust_emulator::{display, Host};
use arena_storage::records::Archive;
use arena_training::survey::{Sense, Survey, ACTIONS};
use base64::{engine::general_purpose::STANDARD, Engine};
use ring::digest::{digest, SHA256};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::Write,
    path::Path,
    time::Instant,
};

const HELP:&str="HOST --plan-rom FILE [--rounds 1..16] [--boot 0..32] [--reverse | --seed U32] [--memory DIR] [--node PORT MODEL]... [--local MODEL]... [--cloud MODEL]... [--vision] [--export NEW.html]";

struct Rules<'a> {
    host: &'a Path,
    cart: &'a Path,
    rounds: usize,
    boot: usize,
    reverse: bool,
    seed: Option<u32>,
    memory: Option<&'a Path>,
    vision: bool,
    export: Option<&'a Path>,
}

struct Entry<'a> {
    group: &'static str,
    model: &'a str,
    port: u16,
}

impl Entry<'_> {
    fn planner(&self, limit: u32) -> Result<Box<dyn Planner>, String> {
        Ok(match self.group {
            "Local" => Box::new(arena_local_model::ollama(self.model, self.port, limit)?),
            "Cloud" => Box::new(arena_online_model::ollama(self.model, limit)?),
            _ if self.model == "Second" => Box::new(Priority::Second),
            _ if self.model == "FIFO" => Box::new(Priority::Oldest),
            _ => Box::new(Priority::Newest),
        })
    }
    fn label(&self) -> String {
        if self.group == "Local" {
            format!("{} / {}", self.port, self.model)
        } else {
            self.model.to_owned()
        }
    }
}

fn parse(args: &[String]) -> Result<(Rules<'_>, Vec<Entry<'_>>), String> {
    let [exe, _, file, tail @ ..] = args else {
        return Err(HELP.into());
    };
    let mut r = Rules {
        host: Path::new(exe),
        cart: Path::new(file),
        rounds: 16,
        boot: 0,
        reverse: false,
        seed: None,
        memory: None,
        vision: false,
        export: None,
    };
    let mut seen = BTreeSet::new();
    let mut unique = BTreeSet::new();
    let mut players = Vec::new();
    let mut args = tail.iter();
    while let Some(flag) = args.next() {
        let name = flag.as_str();
        if !matches!(name, "--local" | "--node" | "--cloud") && !seen.insert(name) {
            return Err(HELP.into());
        }
        let mut next = || {
            args.next()
                .map(String::as_str)
                .filter(|s| !s.starts_with("--") && !s.trim().is_empty())
                .ok_or(HELP)
        };
        match name {
            "--boot" => r.boot = next()?.parse().map_err(|_| HELP)?,
            "--rounds" => r.rounds = next()?.parse().map_err(|_| HELP)?,
            "--export" => r.export = Some(Path::new(next()?)),
            "--vision" => r.vision = true,
            "--reverse" => r.reverse = true,
            "--seed" => r.seed = Some(next()?.parse().map_err(|_| HELP)?),
            "--memory" => r.memory = Some(Path::new(next()?)),
            "--local" | "--node" | "--cloud" => {
                let group = if name == "--cloud" { "Cloud" } else { "Local" };
                let port = if name == "--node" {
                    next()?.parse::<u16>().map_err(|_| HELP)?
                } else {
                    11434
                };
                let model = next()?;
                if players.len() >= 8
                    || port == 0
                    || model.len() > 160
                    || model.chars().any(char::is_control)
                    || !unique.insert((group, port, model))
                {
                    return Err(HELP.into());
                }
                players.push(Entry { group, model, port });
            }
            _ => return Err(HELP.into()),
        }
    }
    if !(1..=16).contains(&r.rounds)
        || r.boot > 32
        || r.reverse && r.seed.is_some()
        || r.export.is_some_and(Path::exists)
        || r.vision && players.is_empty()
    {
        return Err(HELP.into());
    }
    for model in ["FIFO", "Recent", "Second"] {
        players.push(Entry {
            group: "Baseline",
            model,
            port: 0,
        });
    }
    Ok((r, players))
}

// Permute display slots only. With the same seed, turn and length, all
// contestants get the same permutation independently of their graph contents.
fn shuffle(ids: &mut [usize], seed: u32, turn: usize) {
    let mut slots: Vec<_> = ids.iter().copied().enumerate().collect();
    slots.sort_by_cached_key(|&(slot, _)| {
        let key = format!("planning-v1/{seed}/{turn}/{slot}");
        digest(&SHA256, key.as_bytes()).as_ref().to_vec()
    });
    for (id, (_, node)) in ids.iter_mut().zip(slots) {
        *id = node;
    }
}

struct Attempt {
    keys: Vec<u8>,
    endpoint: Vec<u8>,
    elapsed: u64,
}

// Controller has no access to the judge. It only expands a chosen prefix.
fn explore(r: &Rules, entry: &Entry, report: &mut Value) -> Result<Vec<Attempt>, String> {
    let mut planner = entry.planner(r.rounds as u32)?;
    let started = Instant::now();
    let first = r.boot.max(1);
    let idle = trial(r.host, r.cart, &vec![0; first + 7], first)?;
    let filter = Survey::new(Sense::Fused, RAM_BYTES, &idle.samples)?;
    let start = &idle.samples[0];
    let mut known = BTreeMap::from([(filter.key(start)?, 0usize)]);
    let make = |route: Vec<u8>, sample: &[u8]| -> Result<Candidate, String> {
        Ok(Candidate {
            route,
            ram: filter.stable_ram(sample)?,
            pixels: filter.differences(start, sample)?.1,
            image: if r.vision || r.export.is_some() {
                Some(display::encode(&sample[RAM_BYTES..])?)
            } else {
                None
            },
        })
    };
    let mut nodes = vec![make(vec![0; r.boot], start)?];
    let mut open = vec![0usize];
    let mut probes = vec![];
    let mut calls = 0;
    let mut wait = 0u64;
    for turn in 1..=r.rounds {
        if open.is_empty() {
            break;
        }
        let mut ids = open[..open.len().min(8)].to_vec();
        if r.reverse {
            ids.reverse();
        } else if let Some(seed) = r.seed {
            shuffle(&mut ids, seed, turn);
        }
        let menu: Vec<_> = ids
            .iter()
            .map(|&i| {
                let mut c = nodes[i].clone();
                if !r.vision {
                    c.image = None;
                }
                c
            })
            .collect();
        let mut us = 0;
        let choice = if menu.len() == 1 {
            0
        } else {
            let t = Instant::now();
            let picked = planner.choose(turn, &menu);
            us = t.elapsed().as_micros() as u64;
            if entry.group != "Baseline" {
                calls += 1;
                wait += us;
            }
            report["requests"] = json!(calls);
            report["wait_us"] = json!(wait);
            let slot = picked?;
            if entry.group == "Baseline" && entry.model != "Second" {
                // The two age policies choose in discovery order.
                ids.iter().position(|&id| id == open[slot]).unwrap()
            } else {
                slot
            }
        };
        let &id = ids.get(choice).ok_or("invalid choice")?;
        open.retain(|&n| n != id);
        let mut targets = vec![];
        let before = nodes.len();
        for key in ACTIONS {
            let mut keys = nodes[id].route.clone();
            keys.push(key);
            let endpoint = Host::rom(r.host, r.cart)?.probe(&keys)?;
            let elapsed = started.elapsed().as_micros() as u64;
            let target = *known.entry(filter.key(&endpoint)?).or_insert(nodes.len());
            if target == nodes.len() {
                nodes.push(make(keys.clone(), &endpoint)?);
                open.push(target);
            }
            targets.push(target);
            probes.push(Attempt {
                keys,
                endpoint,
                elapsed,
            });
        }
        let row = json!({"turn":turn,"menu":ids,"choice":choice,"selected":id,"targets":targets,"new":nodes.len()-before,"us":us});
        report["turns"].as_array_mut().unwrap().push(row);
    }
    report["elapsed_us"] = json!(started.elapsed().as_micros() as u64);
    report["probes"] = json!(probes.len());
    report["frames"] = json!(probes.iter().map(|p| p.keys.len()).sum::<usize>());
    report["states"] = json!(nodes.len());
    report["nodes"] = Value::Array(
        nodes
            .iter()
            .map(|n| {
                let image = if r.export.is_some() {
                    n.image.as_ref().map(|p| STANDARD.encode(p))
                } else {
                    None
                };
                json!({"route":n.route,"pixels":n.pixels,"ram":n.ram.len(),"png":image})
            })
            .collect(),
    );
    Ok(probes)
}

fn review(
    r: &Rules,
    sha: &str,
    probes: &[Attempt],
    report: &mut Value,
) -> Result<Option<Value>, String> {
    let mut shortest: Option<&Attempt> = None;
    let mut first = None;
    for (i, p) in probes.iter().enumerate() {
        let replay = trial(r.host, r.cart, &p.keys, p.keys.len())?;
        if replay.samples[0] != p.endpoint {
            return Err(format!("cold replay mismatch at probe {}", i + 1));
        }
        if field_marker(sha, &p.endpoint[RAM_BYTES..]) == Some(true) {
            first.get_or_insert((i + 1, p.elapsed));
            if shortest.is_none_or(|old| p.keys.len() < old.keys.len()) {
                shortest = Some(p);
            }
        }
    }
    if let (Some(best), Some((probe, us))) = (shortest, first) {
        let a = trial(r.host, r.cart, &best.keys, 1)?;
        let b = trial(r.host, r.cart, &best.keys, 1)?;
        if a.hash != b.hash
            || a.samples != b.samples
            || a.samples.last() != Some(&best.endpoint)
            || a.samples
                .iter()
                .position(|s| field_marker(sha, &s[RAM_BYTES..]) == Some(true))
                != Some(best.keys.len() - 1)
        {
            return Err("winning replay differs or ended earlier".into());
        }
        report["finish"] = json!(best.keys.len());
        report["route"] = json!(best.keys);
        report["first_probe"] = json!(probe);
        report["clear_us"] = json!(us);
        report["events"] = json!(Host::rom(r.host, r.cart)?.timeline(&best.keys)?);
        if r.export.is_some() {
            let frames = a
                .samples
                .iter()
                .map(|s| display::encode(&s[RAM_BYTES..]).map(|b| STANDARD.encode(b)))
                .collect::<Result<Vec<_>, _>>()?;
            report["film"] = json!(frames);
        }
        return Ok(Some(json!({"keys":best.keys,"digest":a.hash})));
    }
    Ok(None)
}

pub fn run(args: &[String]) -> Result<(), String> {
    let (r, entries) = parse(args)?;
    let sha = fingerprint(r.cart)?;
    let mut players = vec![];
    let mut failed = false;
    for entry in entries {
        let mut p = json!({"name":entry.model,"label":entry.label(),"group":entry.group,"memory":0,
            "turns":[],"requests":0,"wait_us":0,"finish":null,"first_probe":null,"clear_us":null,"route":null});
        let result = compete(&r, &entry, &sha, &mut p);
        if fingerprint(r.cart)? != sha {
            return Err("cartridge changed during planning".into());
        }
        if let Err(error) = result {
            failed = true;
            for field in ["finish", "first_probe", "route", "clear_us"] {
                p[field] = Value::Null;
            }
            p["film"] = Value::Null;
            p["events"] = Value::Null;
            p["status"] = json!("failed");
            p["error"] = json!(error);
        } else {
            p["status"] = json!("verified");
        }
        players.push(p);
    }
    let mut state = json!({"format":"planning/1","sha256":sha,"profile":field_profile(&sha),"players":players,
                         "actions":ACTIONS,"seed":r.seed,"reverse":r.reverse,"vision":r.vision,"boot":r.boot,"budget":r.rounds,"tables":[]});
    if field_profile(&sha).is_some() {
        standings::update(&mut state);
    }
    if let Some(path) = r.export {
        let html = include_str!("planning.html").replacen(
            "__PLANS__",
            &state.to_string().replace('<', "\\u003c"),
            1,
        );
        File::create_new(path)
            .and_then(|mut f| f.write_all(html.as_bytes()))
            .map_err(|e| e.to_string())?;
    }
    for p in state["players"].as_array_mut().unwrap() {
        p.as_object_mut().unwrap().remove("nodes");
        p.as_object_mut().unwrap().remove("film");
    }
    println!("{state}");
    if failed {
        return Err("one or more planning entrants failed".into());
    }
    Ok(())
}

// Only a trusted operator's local archive may be used. No previous verdict,
// address, screenshot or winning bit is ever injected into a planning prompt.
fn compete(r: &Rules, entry: &Entry, sha: &str, p: &mut Value) -> Result<(), String> {
    let start = Instant::now();
    let rules = format!(
        "{}-{}-{}-{}-{}-{:?}",
        entry.port, r.rounds, r.boot, r.vision, r.reverse, r.seed
    );
    let labels = ["plan-v1", sha, entry.group, entry.model, &rules];
    let archive = r
        .memory
        .map(|root| Archive::open(root, &labels))
        .transpose()
        .map_err(|e| e.to_string())?;
    let saved = archive
        .as_ref()
        .map(Archive::recent)
        .transpose()
        .map_err(|e| e.to_string())?
        .and_then(|mut v| v.pop());
    let mut prior = None;
    let probes = if let Some(bytes) = saved {
        p["memory"] = json!(1);
        let record: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if record["identity"] != json!(labels) {
            return Err("route belongs to a different experiment".into());
        }
        let keys: Vec<u8> =
            serde_json::from_value(record["route"]["keys"].clone()).map_err(|e| e.to_string())?;
        if !(r.boot + 1..=r.boot + r.rounds).contains(&keys.len())
            || keys[..r.boot].iter().any(|&k| k != 0)
            || !keys.iter().all(|k| ACTIONS.contains(k))
        {
            return Err("invalid recalled controls".into());
        }
        let endpoint = Host::rom(r.host, r.cart)?.probe(&keys)?;
        let elapsed = start.elapsed().as_micros() as u64;
        prior = Some(record);
        p["probes"] = json!(1);
        p["frames"] = json!(keys.len());
        p["elapsed_us"] = json!(elapsed);
        vec![Attempt {
            keys,
            endpoint,
            elapsed,
        }]
    } else {
        explore(r, entry, p)?
    };
    let verified = review(r, sha, &probes, p)?;
    if fingerprint(r.cart)? != sha {
        return Err("cartridge changed during replay".into());
    }
    if let Some(archive) = archive {
        match (prior, verified) {
            (Some(old), Some(route)) if old == json!({"identity":labels,"route":route}) => {}
            (Some(_), _) => return Err("recalled route did not verify".into()),
            (None, Some(route)) => {
                let bytes = json!({"identity":labels,"route":route}).to_string();
                archive
                    .append(bytes.as_bytes())
                    .map_err(|e| e.to_string())?;
            }
            (None, None) => {}
        }
    }
    Ok(())
}

#[test]
fn slot_permutation_is_reproducible_and_independent_of_node_ids() {
    let mut a = [0, 1, 2, 3, 4, 5, 6, 7];
    let mut b = a.map(|id| id + 10);
    let mut c = a;
    shuffle(&mut a, 37, 3);
    shuffle(&mut b, 37, 3);
    shuffle(&mut c, 7, 3);
    assert_eq!(a.map(|id| id + 10), b);
    assert_ne!(a, c);
    a.sort();
    assert_eq!(a, [0, 1, 2, 3, 4, 5, 6, 7]);
}
