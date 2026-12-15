//! Resume experiments even without a known win. Only the post-run judge
//! sees a cartridge fingerprint. No terminal condition is used while exploring.
use crate::survey::{fingerprint, trial};
use arena_model::{Candidate, Planner};
use arena_protocol::RAM_BYTES;
use arena_referee::{field_marker, field_profile};
use arena_rust_emulator::display;
use arena_storage::records::Archive;
use arena_training::{
    causal::{Learner, Order},
    survey::{Sense, ACTIONS},
};
use base64::{engine::general_purpose::STANDARD, Engine};
use ring::digest::{Context, SHA256};
use serde_json::{json, Value};
use std::{collections::BTreeSet, fs::File, io::Write, path::Path};

const HELP:&str="HOST --learn-rom FILE [--rounds 1..16] [--boot 0..16] [--sense fused|ram|video] [--policy adaptive|rare|fifo | --local MODEL | --node PORT MODEL | --cloud MODEL] [--vision] [--memory DIR] [--export NEW.html]";
const MAX: usize = 16;

struct Rules<'a> {
    host: &'a Path,
    cart: &'a Path,
    memory: Option<&'a Path>,
    export: Option<&'a Path>,
    boot: usize,
    rounds: usize,
    sense: Sense,
    order: Order,
    provider: &'static str,
    model: &'a str,
    port: u16,
    vision: bool,
}

fn parse(args: &[String]) -> Result<Rules<'_>, String> {
    let [exe, _, file, tail @ ..] = args else {
        return Err(HELP.into());
    };
    let mut r = Rules {
        host: Path::new(exe),
        cart: Path::new(file),
        memory: None,
        export: None,
        boot: 0,
        rounds: 8,
        sense: Sense::Fused,
        order: Order::Adaptive,
        provider: "builtin",
        model: "adaptive",
        port: 0,
        vision: false,
    };
    let mut seen = BTreeSet::new();
    let mut words = tail.iter();
    while let Some(flag) = words.next() {
        let name = flag.as_str();
        let family = match name {
            "--policy" | "--node" | "--local" | "--cloud" => "planner",
            _ => name,
        };
        if !seen.insert(family) {
            return Err(HELP.into());
        }
        let mut next = || {
            words
                .next()
                .map(String::as_str)
                .filter(|v| {
                    !v.trim().is_empty() && !v.starts_with("--") && !v.chars().any(char::is_control)
                })
                .ok_or(HELP)
        };
        match name {
            "--memory" => r.memory = Some(Path::new(next()?)),
            "--export" => r.export = Some(Path::new(next()?)),
            "--rounds" => r.rounds = next()?.parse().map_err(|_| HELP)?,
            "--boot" => r.boot = next()?.parse().map_err(|_| HELP)?,
            "--vision" => r.vision = true,
            "--sense" => {
                r.sense = match next()? {
                    "ram" => Sense::Ram,
                    "video" => Sense::Video,
                    "fused" => Sense::Fused,
                    _ => return Err(HELP.into()),
                };
            }
            "--policy" => {
                r.model = next()?;
                r.order = match r.model {
                    "adaptive" => Order::Adaptive,
                    "rare" => Order::Rare,
                    "fifo" => Order::Fifo,
                    _ => return Err(HELP.into()),
                };
            }
            "--node" | "--local" | "--cloud" => {
                r.provider = if name == "--cloud" { "cloud" } else { "local" };
                r.port = if name == "--node" {
                    next()?.parse().map_err(|_| HELP)?
                } else {
                    11434
                };
                r.model = next()?;
                r.order = Order::Fifo;
                if r.port == 0 || r.model.len() > 160 {
                    return Err(HELP.into());
                }
            }
            _ => return Err(HELP.into()),
        }
    }
    if !(1..=MAX).contains(&r.rounds)
        || r.boot > 16
        || r.export.is_some_and(Path::exists)
        || r.vision && r.provider == "builtin"
        || r.provider != "builtin" && r.sense != Sense::Fused
    {
        return Err(HELP.into());
    }
    Ok(r)
}

fn pick(
    r: &Rules,
    agent: &Learner,
    menu: &[usize],
    model: &mut Option<Box<dyn Planner>>,
    turn: usize,
) -> Result<usize, String> {
    let Some(planner) = model else {
        return Ok(menu[0]);
    };
    if menu.len() == 1 {
        return Ok(menu[0]);
    }
    let mut options = Vec::new();
    for &i in menu {
        let n = &agent.nodes()[i];
        options.push(Candidate {
            route: n.route.clone(),
            ram: agent.filter().stable_ram(&n.after)?,
            pixels: agent
                .filter()
                .differences(&agent.nodes()[0].after, &n.after)?
                .1,
            image: if r.vision {
                Some(display::encode(&n.after[RAM_BYTES..])?)
            } else {
                None
            },
        });
    }
    let choice = planner.choose(turn, &options)?;
    menu.get(choice).copied().ok_or("bad model choice".into())
}

struct Evidence {
    keys: Vec<u8>,
    pair: [Vec<u8>; 2],
}

// One cold run per key, followed by an independent cold replay for new data.
// A recovered round instead has to match the original observation digest.
fn expand(
    r: &Rules,
    agent: &mut Learner,
    id: usize,
    previous: Option<&Value>,
    attempts: &mut Vec<Evidence>,
) -> Result<(Value, Value), String> {
    let parent = &agent.nodes()[id];
    let estimate = agent.estimate(id);
    let mut hash = Context::new(&SHA256);
    let mut pairs = Vec::new();
    for mask in ACTIONS {
        let mut keys = parent.route.clone();
        keys.extend([mask, 0]);
        let first = keys.len() - 1;
        let a = trial(r.host, r.cart, &keys, first)?;
        if previous.is_none() {
            let b = trial(r.host, r.cart, &keys, first)?;
            if a.hash != b.hash || a.samples != b.samples {
                return Err("intervention replay mismatch".into());
            }
        }
        hash.update(&a.hash);
        let pair: [Vec<u8>; 2] = a.samples.try_into().map_err(|_| "expected two samples")?;
        attempts.push(Evidence {
            keys,
            pair: pair.clone(),
        });
        pairs.push(pair);
    }
    let record = json!({"id":id,"digest":STANDARD.encode(hash.finish().as_ref())});
    if previous.is_some_and(|old| *old != record) {
        return Err("recalled intervention mismatch".into());
    }
    let result = agent.observe(id, &pairs)?;
    let mut trials = vec![];
    for (i, key) in ACTIONS.iter().enumerate() {
        let effects: Vec<_> = result.changes[i]
            .iter()
            .map(|c| json!({"offset":c.offset,"kind":c.kind(),"values":c.values}))
            .collect();
        trials.push(json!({"key":key,"target":result.targets[i],"effects":effects,"pixels":result.pixels[i]}));
    }
    let summary = json!({"id":id,"estimate":estimate,"responsive":result.responsive,
        "trials":trials,"restored":previous.is_some()});
    Ok((record, summary))
}

fn png(sample: &[u8]) -> Result<String, String> {
    Ok(STANDARD.encode(display::encode(&sample[RAM_BYTES..])?))
}

// Once exploration is frozen, try each discovered route without measurement
// pauses. A shorter input is never accepted without two full independent runs.
fn assess(r: &Rules, sha: &str, agent: &Learner, probes: &[Evidence]) -> Result<Value, String> {
    let mut best: Option<Vec<u8>> = None;
    let mut first = None;
    let mut original = None;
    let mut tested = 0;
    let mut seen = BTreeSet::new();
    for (i, probe) in probes.iter().enumerate() {
        for (j, sample) in probe.pair.iter().enumerate() {
            if field_marker(sha, &sample[RAM_BYTES..]) == Some(true) {
                first.get_or_insert(i + 1);
                let len = probe.keys.len() - 1 + j;
                if best.as_ref().is_none_or(|b| len < b.len()) {
                    best = Some(probe.keys[..len].to_vec());
                    original = Some(len);
                }
            }
        }
    }
    if field_profile(sha).is_some() {
        for n in agent.nodes().iter().skip(1) {
            let mut keys = vec![0; r.boot];
            keys.extend(n.route[r.boot..].iter().step_by(2).copied());
            if !seen.insert(keys.clone()) {
                continue;
            }
            let compressed = trial(r.host, r.cart, &keys, 1)?;
            tested += 1;
            if let Some(index) = compressed
                .samples
                .iter()
                .position(|s| field_marker(sha, &s[RAM_BYTES..]) == Some(true))
            {
                if best.as_ref().is_none_or(|b| index + 1 < b.len()) {
                    best = Some(keys[..=index].to_vec());
                }
            }
        }
    }
    let mut result = json!({"first_probe":first,"measured_frames":original,
        "compression_trials":tested,"route":best,"finish":null});
    if let Some(keys) = best {
        let a = trial(r.host, r.cart, &keys, 1)?;
        let b = trial(r.host, r.cart, &keys, 1)?;
        if a.hash != b.hash
            || a.samples != b.samples
            || a.samples
                .iter()
                .position(|s| field_marker(sha, &s[RAM_BYTES..]) == Some(true))
                != Some(keys.len() - 1)
        {
            return Err("short route failed independent replay".into());
        }
        result["finish"] = json!(keys.len());
        if r.export.is_some() {
            let film: Vec<_> = a.samples.iter().map(|s| png(s)).collect::<Result<_, _>>()?;
            result["film"] = json!(film);
        }
    }
    Ok(result)
}

pub fn run(args: &[String]) -> Result<(), String> {
    let r = parse(args)?;
    let sha = fingerprint(r.cart)?;
    let mut planner: Option<Box<dyn Planner>> = match r.provider {
        "local" => Some(Box::new(arena_local_model::ollama(
            r.model, r.port, MAX as u32,
        )?)),
        "cloud" => Some(Box::new(arena_online_model::ollama(r.model, MAX as u32)?)),
        _ => None,
    };
    let namespace = format!("{}-{}-{}-{:?}", r.boot, r.port, r.vision, r.sense);
    let identity = ["learn-v1", &sha, r.provider, r.model, &namespace];
    let db = r
        .memory
        .map(|root| Archive::open(root, &identity))
        .transpose()
        .map_err(|e| e.to_string())?;
    let initial = r.boot.max(1);
    let idle = trial(r.host, r.cart, &vec![0; initial + 7], initial)?;
    let mut agent = Learner::new(r.sense, RAM_BYTES, &idle.samples, r.boot)?;
    let mut journal = json!({"identity":identity,"idle":STANDARD.encode(&idle.hash),"rows":[]});
    let mut previous = Vec::new();
    if let Some(archive) = &db {
        if let Some(bytes) = archive.recent().map_err(|e| e.to_string())?.pop() {
            let mut old: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            previous = old["rows"]
                .as_array_mut()
                .map(std::mem::take)
                .ok_or("invalid journal")?;
            if old["rounds"] != json!(previous.len()) {
                return Err("incomplete journal".into());
            }
            old.as_object_mut().unwrap().remove("rounds");
            if old != journal || previous.is_empty() || previous.len() > MAX {
                return Err("incompatible experiment".into());
            }
        }
    }
    let restored = previous.len();
    let mut probes = Vec::new();
    let mut turns = Vec::new();
    let mut calls = 0;
    for i in 0..MAX.min(restored + r.rounds) {
        let mut menu = agent.pending(r.order);
        if menu.is_empty() {
            break;
        }
        if planner.is_some() {
            menu.truncate(8);
        }
        let id = if let Some(row) = previous.get(i) {
            let n = row["id"].as_u64().ok_or("missing selection")? as usize;
            if !menu.contains(&n) || planner.is_none() && menu[0] != n {
                return Err("inconsistent recorded selection".into());
            }
            n
        } else {
            if menu.len() > 1 && planner.is_some() {
                calls += 1;
            }
            pick(&r, &agent, &menu, &mut planner, i + 1)?
        };
        let (record, mut summary) = expand(&r, &mut agent, id, previous.get(i), &mut probes)?;
        summary["menu"] = json!(menu);
        turns.push(summary);
        journal["rows"].as_array_mut().unwrap().push(record);
    }
    if turns.len() < restored {
        return Err("impossible journal suffix".into());
    }
    let mut verdict = assess(&r, &sha, &agent, &probes)?;
    let mut nodes = Vec::new();
    for n in agent.nodes() {
        let mut item = json!({"route":n.route,"expanded":n.expanded,"multiplicity":n.multiplicity});
        if r.export.is_some() {
            item["png"] = json!(png(&n.after)?);
        }
        nodes.push(item);
    }
    if fingerprint(r.cart)? != sha {
        return Err("cartridge changed during learning".into());
    }
    let fresh = turns.len() - restored;
    if let Some(archive) = db {
        if fresh > 0 {
            journal["rounds"] = json!(turns.len());
            archive
                .append(journal.to_string().as_bytes())
                .map_err(|e| e.to_string())?;
        }
    }
    let mut state = json!({"format":"learn/1","profile":field_profile(&sha),"sha256":sha,
        "provider":r.provider,"policy":r.model,"sense":format!("{:?}",r.sense),"boot":r.boot,
        "vision":r.vision,"restored":restored,"new_rounds":fresh,"requests":calls,
        "restored_probes":restored*9,"new_probes":fresh*9,"verification_probes":fresh*9,
        "states":nodes.len(),"excluded":agent.filter().excluded(),"counts":agent.counts(),
        "turns":turns,"nodes":nodes,"result":verdict});
    if let Some(path) = r.export {
        let html = include_str!("learn.html").replacen(
            "__LEARN__",
            &state.to_string().replace('<', "\\u003c"),
            1,
        );
        File::create_new(path)
            .and_then(|mut f| f.write_all(html.as_bytes()))
            .map_err(|e| e.to_string())?;
    }
    verdict.as_object_mut().unwrap().remove("film");
    state["result"] = verdict;
    for n in state["nodes"].as_array_mut().unwrap() {
        n.as_object_mut().unwrap().remove("png");
    }
    println!("{state}");
    Ok(())
}
