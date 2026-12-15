//! Black-box research mode. Only the trusted runner sees the image path,
//! fingerprint or archive. The planner receives observations and button masks.
use arena_protocol::RAM_BYTES;
use arena_replay::Trace;
use arena_runtime::runner::capture_observed;
use arena_rust_emulator::{display, Host};
use arena_storage::records::Archive;
use arena_training::survey::{Sense, Survey, ACTIONS, MAX_PROBES};
use base64::{engine::general_purpose::STANDARD, Engine};
use ring::digest::{digest, Context, SHA256};
use serde_json::{json, Value};
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
};

const USAGE:&str="HOST --survey-rom FILE [--sense fused|ram|video] [--rounds 1..512] [--boot 1..120] [--hold 1..8] [--memory DIR] [--export NEW.html]";
const IDLE: usize = 8;
const VERSION: &str = "survey-v1";
const IMAGE_LIMIT: usize = 16 + 32 * 16384 + 32 * 8192;

pub(crate) fn fingerprint(path: &Path) -> Result<String, String> {
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|f| f.take(IMAGE_LIMIT as u64 + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if !(16..=IMAGE_LIMIT).contains(&bytes.len()) {
        return Err("unexpected iNES length".into());
    }
    Ok(digest(&SHA256, &bytes)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

pub(crate) struct Trial {
    trace: Trace,
    pub(crate) samples: Vec<Vec<u8>>,
    pub(crate) hash: Vec<u8>,
}

pub(crate) fn trial(
    host: &Path,
    cart: &Path,
    buttons: &[u8],
    first: usize,
) -> Result<Trial, String> {
    let mut samples = vec![];
    let trace = capture_observed(
        Host::rom(host, cart)?,
        buttons.len() as u32,
        |v, _| Ok(buttons[v.boundary as usize]),
        |machine, _, f| {
            if f.after.boundary as usize >= first {
                let mut sample = f.after.ram.to_vec();
                sample.extend(machine.video()?);
                samples.push(sample);
            }
            Ok(None)
        },
    )?;
    let mut hash = Context::new(&SHA256);
    hash.update(trace.initial().ram.as_slice());
    for frame in trace.frames() {
        hash.update(&[frame.buttons]);
        hash.update(frame.after.ram.as_slice());
    }
    for s in &samples {
        hash.update(&s[RAM_BYTES..]);
    }
    Ok(Trial {
        trace,
        samples,
        hash: hash.finish().as_ref().to_vec(),
    })
}

fn frames(route: &[u8], boot: usize, hold: usize) -> Vec<u8> {
    let mut v = vec![0; boot];
    for &key in route {
        v.extend(std::iter::repeat_n(key, hold));
    }
    v
}

fn bounded(value: &str, max: usize) -> Result<usize, String> {
    value
        .parse()
        .ok()
        .filter(|v| (1..=max).contains(v))
        .ok_or_else(|| USAGE.to_string())
}

fn preview(sample: &[u8]) -> Result<Value, String> {
    Ok(json!(
        STANDARD.encode(display::encode(&sample[RAM_BYTES..])?)
    ))
}

fn write_page(path: &Path, report: &Value) -> Result<(), String> {
    let html = include_str!("survey.html").replacen(
        "__DATA__",
        &report.to_string().replace('<', "\\u003c"),
        1,
    );
    File::create_new(path)
        .and_then(|mut f| f.write_all(html.as_bytes()))
        .map_err(|e| e.to_string())
}

pub fn run(args: &[String]) -> Result<(), String> {
    let [exe, _, file, tail @ ..] = args else {
        return Err(USAGE.into());
    };
    let (host, cart) = (Path::new(exe), Path::new(file));
    let (mut mode, mut boot, mut hold, mut rounds) = ("fused", 1, 1, 216);
    let (mut memory, mut export) = (None, None);
    let mut seen = std::collections::BTreeSet::new();
    for pair in tail.chunks(2) {
        let [k, v] = pair else {
            return Err(USAGE.into());
        };
        if !seen.insert(k) {
            return Err(USAGE.into());
        }
        match k.as_str() {
            "--sense" => mode = v,
            "--boot" => boot = bounded(v, 120)?,
            "--hold" => hold = bounded(v, 8)?,
            "--rounds" => rounds = bounded(v, MAX_PROBES)?,
            "--memory" => memory = Some(Path::new(v)),
            "--export" => export = Some(Path::new(v)),
            _ => return Err(USAGE.into()),
        }
    }
    let sense = match mode {
        "ram" => Sense::Ram,
        "video" => Sense::Video,
        "fused" => Sense::Fused,
        _ => return Err(USAGE.into()),
    };
    if export.is_some_and(Path::exists) {
        return Err("choose an unused file".into());
    }
    let sha = fingerprint(cart)?;
    let namespace = format!("{mode}-{boot}-{hold}");
    let db = memory
        .map(|dir| Archive::open(dir, &[VERSION, &sha, &namespace]))
        .transpose()
        .map_err(|e| e.to_string())?;
    let previous = match &db {
        Some(v) => v.recent().map_err(|e| e.to_string())?.pop(),
        None => None,
    };
    let baseline = trial(host, cart, &vec![0; boot + IDLE - 1], boot)?;
    let mut planner = Survey::new(sense, RAM_BYTES, &baseline.samples)?;
    let mut record = baseline.hash;
    let mut hashes = vec![digest(&SHA256, &baseline.samples[0])];
    let mut images = vec![];
    let mut deltas = vec![(0, 0)];
    if export.is_some() {
        images.push(preview(&baseline.samples[0])?);
    }
    let mut restored = 0;
    if let Some(old) = &previous {
        if old.len() < 64
            || old.len() % 32 != 0
            || !old.starts_with(&record)
            || old.len() > 32 * (MAX_PROBES + 1)
        {
            return Err("incompatible or malformed survey journal".into());
        }
        restored = old.len() / 32 - 1;
    }
    let mut new_frames = 0;
    let mut restored_frames = 0;
    for i in 0..(restored + rounds).min(MAX_PROBES) {
        let Some(route) = planner.next_route() else {
            break;
        };
        let keys = frames(&route, boot, hold);
        let probe = trial(host, cart, &keys, keys.len())?;
        if i < restored {
            let prev = previous.as_ref().unwrap();
            if prev[record.len()..record.len() + 32] != probe.hash[..] {
                return Err(format!("journal replay mismatch at probe {}", i + 1));
            }
            restored_frames += keys.len();
        } else {
            new_frames += keys.len();
        }
        record.extend_from_slice(&probe.hash);
        let end = &probe.samples[0];
        let index = planner.observe(&route, end)?;
        if index == hashes.len() {
            hashes.push(digest(&SHA256, end));
            deltas.push(planner.differences(&baseline.samples[0], end)?);
            if export.is_some() && images.len() < 64 {
                images.push(preview(end)?);
            }
        }
    }
    if planner.trials() < restored {
        return Err("unexpected journal suffix".into());
    }
    let sink = planner.hypothesis();
    let mut candidate = Value::Null;
    let mut direct = Value::Null;
    let mut path = vec![];
    if let Some(id) = sink {
        let route = &planner.nodes()[id].route;
        let keys = frames(route, boot, hold);
        let a = trial(host, cart, &keys, 1)?;
        let b = trial(host, cart, &keys, 1)?;
        a.trace
            .compare(&b.trace)
            .map_err(|n| format!("independent replay diverged at {n}"))?;
        if a.samples != b.samples {
            return Err("frame pixels differ on independent replay".into());
        }
        // Match every prefix to the endpoint observed in its own cold trial.
        for depth in 0..=route.len() {
            let node = planner
                .nodes()
                .iter()
                .position(|n| n.route == route[..depth])
                .ok_or("missing prefix")?;
            let at = boot + depth * hold - 1;
            if hashes[node].as_ref() != digest(&SHA256, &a.samples[at]).as_ref() {
                return Err("route prefix does not reproduce recorded observation".into());
            }
            path.push(node);
        }
        // Try removing the calibration prefix. Only use the new evidence if
        // all stable pixels and RAM match at every remaining frame.
        let trimmed = &keys[boot..];
        let fast = trial(host, cart, trimmed, 1)?;
        let mut matched = true;
        for (long, short) in a.samples[boot..].iter().zip(&fast.samples) {
            if planner.differences(long, short)? != (0, 0) {
                matched = false;
                break;
            }
        }
        if matched {
            let again = trial(host, cart, trimmed, 1)?;
            if fast.trace.compare(&again.trace).is_err() || fast.samples != again.samples {
                return Err("direct replay diverged".into());
            }
            direct = json!(trimmed);
        }
        candidate = json!(keys);
    }
    if fingerprint(cart)? != sha {
        return Err("cartridge changed during exploration".into());
    }
    if let Some(storage) = db {
        if planner.trials() > restored {
            storage.append(&record).map_err(|e| e.to_string())?;
        }
    }
    let changes = planner.excluded();
    let nodes: Vec<_> = planner
        .nodes()
        .iter()
        .map(|n| json!({"route":n.route,"next":n.edges}))
        .collect();
    let mut report = json!({
        "format":VERSION,"sha256":sha,"sense":mode,"boot":boot,"hold":hold,
        "actions":ACTIONS,"idle_ram":changes.0,"idle_pixels":changes.1,
        "probes":planner.trials(),"restored":restored,"new_frames":new_frames,
        "restored_frames":restored_frames,"calibration_frames":boot+IDLE-1,
        "states":nodes.len(),"complete":planner.exhaustive(),
        "candidate":candidate,"direct":direct,"deltas":deltas,"path":path,"replay_verified":sink.is_some(),
        "finish":null,"nodes":nodes
    });
    if let Some(file) = export {
        report["images"] = Value::Array(images);
        write_page(file, &report)?;
        report.as_object_mut().unwrap().remove("images");
    }
    println!("{report}");
    Ok(())
}
