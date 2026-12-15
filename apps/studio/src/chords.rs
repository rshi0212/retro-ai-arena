//! Chord study for step mode. Discover first, freeze the graph, then grade.
use crate::survey::{fingerprint, trial};
use arena_protocol::RAM_BYTES;
use arena_referee::{field_marker, field_profile};
use arena_rust_emulator::display;
use arena_training::{
    chords::{contrast, parts, schedule, sinks, MAX_HORIZON},
    survey::{Sense, Survey},
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::{Read, Write},
    path::Path,
};

const HELP:&str="HOST --chords-rom FILE [--rounds 1..8] [--horizon 1..8] [--boot 0..16] [--singles] [--prior FILE] [--save-prior NEW.json] [--export NEW.html]";

struct Rules<'a> {
    host: &'a Path,
    cart: &'a Path,
    rounds: usize,
    boot: usize,
    horizon: usize,
    singles: bool,
    prior: Vec<u8>,
    save: Option<&'a Path>,
    export: Option<&'a Path>,
}

fn parse(args: &[String]) -> Result<Rules<'_>, String> {
    let [host, _, file, tail @ ..] = args else {
        return Err(HELP.into());
    };
    let mut rules = Rules {
        host: Path::new(host),
        cart: Path::new(file),
        rounds: 6,
        boot: 0,
        horizon: 5,
        singles: false,
        prior: vec![],
        save: None,
        export: None,
    };
    let mut seen = BTreeSet::new();
    let mut iter = tail.iter();
    while let Some(flag) = iter.next() {
        if !seen.insert(flag.as_str()) {
            return Err(HELP.into());
        }
        let mut next = || {
            iter.next()
                .map(String::as_str)
                .filter(|s| !s.starts_with("--") && !s.trim().is_empty())
                .ok_or(HELP)
        };
        match flag.as_str() {
            "--singles" => rules.singles = true,
            "--rounds" => rules.rounds = next()?.parse().map_err(|_| HELP)?,
            "--boot" => rules.boot = next()?.parse().map_err(|_| HELP)?,
            "--horizon" => rules.horizon = next()?.parse().map_err(|_| HELP)?,
            "--prior" => {
                let mut bytes = Vec::new();
                File::open(next()?)
                    .and_then(|f| f.take(1025).read_to_end(&mut bytes))
                    .map_err(|e| e.to_string())?;
                if bytes.len() > 1024 {
                    return Err("oversized pair list".into());
                }
                rules.prior = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            }
            "--save-prior" => rules.save = Some(Path::new(next()?)),
            "--export" => rules.export = Some(Path::new(next()?)),
            _ => return Err(HELP.into()),
        }
    }
    if !(1..=8).contains(&rules.rounds)
        || !(1..=MAX_HORIZON).contains(&rules.horizon)
        || rules.boot > 16
        || rules.singles && (seen.contains("--prior") || rules.save.is_some())
        || rules.save.is_some() && rules.save == rules.export
        || rules.save.is_some_and(Path::exists)
        || rules.export.is_some_and(Path::exists)
    {
        return Err(HELP.into());
    }
    Ok(rules)
}

struct Node {
    route: Vec<u8>,
    proposal: Vec<u8>,
    sample: Vec<u8>,
    probe: usize,
    targets: Vec<usize>,
}

struct Study {
    nodes: Vec<Node>,
    masks: Vec<u8>,
    filter: Survey,
    effects: Vec<Value>,
    reusable: BTreeSet<u8>,
    trials: usize,
}

fn explore(r: &Rules) -> Result<Study, String> {
    let masks = schedule(&r.prior, r.singles)?;
    let first = r.boot.max(1);
    let idle = trial(r.host, r.cart, &vec![0; first + 7], first)?;
    let filter = Survey::new(Sense::Fused, RAM_BYTES, &idle.samples)?;
    let mut known = BTreeMap::from([(filter.key(&idle.samples[0])?, 0usize)]);
    let mut nodes = vec![Node {
        route: vec![0; r.boot],
        proposal: vec![0; r.boot],
        sample: idle.samples[0].clone(),
        probe: 0,
        targets: vec![],
    }];
    let mut effects = vec![];
    let mut reusable = BTreeSet::new();
    let mut trials = 0;
    for src in 0..r.rounds {
        if src >= nodes.len() {
            break;
        }
        let mut controls: BTreeMap<u8, Vec<Vec<u8>>> = BTreeMap::new();
        for &mask in &masks {
            let mut route = nodes[src].route.clone();
            let start = route.len() + 1;
            route.push(mask);
            route.resize(start + r.horizon, 0);
            let a = trial(r.host, r.cart, &route, start)?;
            let b = trial(r.host, r.cart, &route, start)?;
            if a.hash != b.hash || a.samples != b.samples {
                return Err("matched cold replay diverged".into());
            }
            trials += 1;
            let ram: Vec<_> = a.samples.iter().map(|s| s[..RAM_BYTES].to_vec()).collect();
            let end = a.samples.last().ok_or("missing final observation")?;
            let dest = *known.entry(filter.key(end)?).or_insert(nodes.len());
            let mut keep = r.horizon;
            if let Some((low, high)) = parts(mask) {
                let changes = contrast([&controls[&0], &controls[&low], &controls[&high], &ram])?;
                if !changes.is_empty() {
                    reusable.insert(mask);
                    keep = changes.iter().map(|x| x.lag).max().unwrap().max(1);
                    let rows: Vec<_> = changes
                        .iter()
                        .map(|e| json!({"offset":e.offset,"lag":e.lag,"values":e.values}))
                        .collect();
                    effects.push(json!({"from":src,"mask":mask,"parts":[low,high],
                        "to":dest,"probe":trials,"changes":rows}));
                }
            } else {
                controls.insert(mask, ram);
            }
            if dest == nodes.len() {
                let mut proposal = nodes[src].proposal.clone();
                proposal.push(mask);
                proposal.resize(proposal.len() + keep, 0);
                nodes.push(Node {
                    route,
                    proposal,
                    sample: end.clone(),
                    probe: trials,
                    targets: vec![],
                });
            }
            nodes[src].targets.push(dest);
        }
    }
    Ok(Study {
        nodes,
        masks,
        filter,
        effects,
        reusable,
        trials,
    })
}

fn image(sample: &[u8]) -> Result<String, String> {
    Ok(STANDARD.encode(display::encode(&sample[RAM_BYTES..])?))
}

// No observations here feed back into the action schedule. Only registered
// cartridges can receive a result from the visual judge.
fn review(r: &Rules, sha: &str, study: &Study) -> Result<Value, String> {
    let mut result = json!({"finish":null,"route":null,"probe":null,"measured":null,"node":null});
    if field_profile(sha).is_none() {
        return Ok(result);
    }
    for (id, node) in study.nodes.iter().enumerate().skip(1) {
        if field_marker(sha, &node.sample[RAM_BYTES..]) != Some(true) {
            continue;
        }
        for route in [&node.route, &node.proposal] {
            let a = trial(r.host, r.cart, route, 1)?;
            if study.filter.key(a.samples.last().ok_or("no end")?)?
                != study.filter.key(&node.sample)?
            {
                continue;
            }
            let Some(pos) = a
                .samples
                .iter()
                .position(|s| field_marker(sha, &s[RAM_BYTES..]) == Some(true))
            else {
                continue;
            };
            let length = pos + 1;
            if route == &node.route && result["measured"].is_null() {
                result["measured"] = json!(length);
                result["probe"] = json!(node.probe);
            }
            if result["finish"]
                .as_u64()
                .is_some_and(|v| v <= length as u64)
            {
                continue;
            }
            let keys = &route[..length];
            let one = trial(r.host, r.cart, keys, 1)?;
            let two = trial(r.host, r.cart, keys, 1)?;
            if one.hash != two.hash
                || one.samples != two.samples
                || one.samples != a.samples[..length]
            {
                return Err("compressed route does not replay".into());
            }
            result["node"] = json!(id);
            result["route"] = json!(keys);
            result["finish"] = json!(length);
            if r.export.is_some() {
                let film = one
                    .samples
                    .iter()
                    .map(|s| image(s))
                    .collect::<Result<Vec<_>, _>>()?;
                result["film"] = json!(film);
            }
        }
    }
    Ok(result)
}

fn write(path: &Path, content: &str) -> Result<(), String> {
    File::create_new(path)
        .and_then(|mut f| f.write_all(content.as_bytes()))
        .map_err(|e| e.to_string())
}

pub fn run(args: &[String]) -> Result<(), String> {
    let r = parse(args)?;
    let sha = fingerprint(r.cart)?;
    let study = explore(&r)?;
    let graph = study
        .nodes
        .iter()
        .map(|n| n.targets.clone())
        .collect::<Vec<_>>();
    let terminal = sinks(&graph, study.masks.len());
    let guess = match terminal.as_deref() {
        Some([only]) => Some(*only),
        _ => None,
    };
    let result = review(&r, &sha, &study)?;
    if fingerprint(r.cart)? != sha {
        return Err("cartridge changed during study".into());
    }
    let mut nodes = Vec::new();
    for n in &study.nodes {
        let mut item = json!({"route":n.route,"targets":n.targets,"probe":n.probe});
        if r.export.is_some() {
            item["png"] = json!(image(&n.sample)?);
        }
        nodes.push(item);
    }
    let mut data = json!({"format":"chords/1","profile":field_profile(&sha),"sha256":sha,
        "horizon":r.horizon,"boot":r.boot,"prior":r.prior,"masks":study.masks,
        "trials":study.trials,"replays":study.trials,"nodes":nodes,"effects":study.effects,
        "pairs":study.reusable,"sinks":terminal,"guess":guess,"result":result});
    if let Some(path) = r.save {
        write(path, &data["pairs"].to_string())?;
    }
    if let Some(path) = r.export {
        let html = include_str!("chords.html").replacen(
            "__CHORDS__",
            &data.to_string().replace('<', "\\u003c"),
            1,
        );
        write(path, &html)?;
    }
    data["result"].as_object_mut().unwrap().remove("film");
    for n in data["nodes"].as_array_mut().unwrap() {
        n.as_object_mut().unwrap().remove("png");
    }
    println!("{data}");
    Ok(())
}
