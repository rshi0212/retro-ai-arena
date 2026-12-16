//! Matched timing probes. All shots start cold. Grade only the frozen route.
use crate::survey::{fingerprint, trial};
use arena_model::{Candidate, Planner};
use arena_protocol::RAM_BYTES;
use arena_referee::{field_marker, field_profile};
use arena_rust_emulator::display;
use arena_training::timing::{discover, preference, valid_prior, Menu};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::{Read, Write},
    path::Path,
};

const HELP:&str="HOST --timing-rom FILE [--rounds 1..5] [--reverse] [--second | --prior FILE [--screen-prior] | --node PORT MODEL | --local MODEL | --cloud MODEL] [--vision] [--balanced] [--save-prior NEW.json]";

struct Rules<'a> {
    host: &'a Path,
    cart: &'a Path,
    rounds: usize,
    reverse: bool,
    second: bool,
    screen: bool,
    vision: bool,
    balanced: bool,
    model: Option<(bool, u16, &'a str)>,
    prior: Vec<[u8; 2]>,
    save: Option<&'a Path>,
}

fn parse(args: &[String]) -> Result<Rules<'_>, String> {
    let [host, _, file, tail @ ..] = args else {
        return Err(HELP.into());
    };
    let mut rules = Rules {
        host: Path::new(host),
        cart: Path::new(file),
        rounds: 5,
        reverse: false,
        second: false,
        screen: false,
        vision: false,
        balanced: false,
        model: None,
        prior: vec![],
        save: None,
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
            "--reverse" => rules.reverse = true,
            "--second" => rules.second = true,
            "--screen-prior" => rules.screen = true,
            "--balanced" => rules.balanced = true,
            "--vision" => rules.vision = true,
            "--local" | "--cloud" | "--node" if rules.model.is_none() => {
                let port = if flag == "--node" {
                    next()?.parse().map_err(|_| HELP)?
                } else {
                    11434
                };
                rules.model = Some((flag == "--cloud", port, next()?));
            }
            "--rounds" => rules.rounds = next()?.parse().map_err(|_| HELP)?,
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
            _ => return Err(HELP.into()),
        }
    }
    if !(1..=5).contains(&rules.rounds)
        || !valid_prior(&rules.prior)
        || (rules.vision || rules.balanced) && rules.model.is_none()
        || rules.screen && !seen.contains("--prior")
        || rules.second && (rules.model.is_some() || seen.contains("--prior"))
        || seen.contains("--prior") && rules.model.is_some()
        || rules.save.is_some_and(Path::exists)
    {
        return Err(HELP.into());
    }
    Ok(rules)
}

fn candidates(m: &Menu, prefix: &[u8], vision: bool) -> Result<Vec<Candidate>, String> {
    let (ram, picture) = m.sample.split_at(RAM_BYTES);
    let (idle, baseline) = m.control.split_at(RAM_BYTES);
    let ram: Vec<_> = ram
        .iter()
        .zip(idle)
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (&byte, _))| [i, usize::from(byte)])
        .collect();
    let pixels = picture.iter().zip(baseline).filter(|(a, b)| a != b).count();
    let image = vision.then(|| display::encode(picture)).transpose()?;
    Ok(m.buttons
        .iter()
        .map(|&tap| Candidate {
            route: [prefix, m.prepared, &[tap]].concat(),
            ram: ram.clone(),
            pixels,
            image: image.clone(),
        })
        .collect())
}

fn review(r: &Rules, sha: &str, route: &[u8]) -> Result<Value, String> {
    if route.is_empty() {
        return Ok(json!({"finish":null,"replays":0,"png":null}));
    }
    let a = trial(r.host, r.cart, route, 1)?;
    let b = trial(r.host, r.cart, route, 1)?;
    if a.hash != b.hash || a.samples != b.samples {
        return Err("final timing replay diverged".into());
    }
    let finish = a
        .samples
        .iter()
        .position(|s| field_marker(sha, &s[RAM_BYTES..]) == Some(true))
        .map(|i| i + 1);
    let last = &a.samples[finish.unwrap_or(route.len()) - 1];
    Ok(
        json!({"finish":finish,"replays":2,"png":STANDARD.encode(display::encode(&last[RAM_BYTES..])?)}),
    )
}

pub fn run(args: &[String]) -> Result<(), String> {
    let r = parse(args)?;
    let sha = fingerprint(r.cart)?;
    let mut planners: Vec<Box<dyn Planner>> = vec![];
    if let Some((cloud, port, name)) = r.model {
        let budget = r.rounds as u32;
        for _ in 0..if r.balanced { 7 } else { 1 } {
            if cloud {
                planners.push(Box::new(arena_online_model::ollama(name, budget)?));
            } else {
                planners.push(Box::new(arena_local_model::ollama(name, port, budget)?));
            }
        }
    }
    let mut route = vec![];
    let mut beats = vec![];
    let mut evidence = BTreeMap::<u8, BTreeSet<u8>>::new();
    let mut trials = 0usize;
    let mut stop = "limit";
    let mut screened_at = None;
    for turn in 1..=r.rounds {
        let mut source = "order";
        let mut votes = vec![];
        let beat = discover(
            |tail| {
                let keys = [route.as_slice(), tail].concat();
                let start = route.len() + 1;
                let a = trial(r.host, r.cart, &keys, start)?;
                let b = trial(r.host, r.cart, &keys, start)?;
                if a.hash != b.hash || a.samples != b.samples {
                    return Err("timing probe diverged".into());
                }
                trials += 1;
                Ok(a.samples)
            },
            r.reverse,
            |menu| {
                if r.balanced {
                    let options = candidates(&menu, &route, r.vision)?;
                    let (pick, counts) = arena_model::rotated_vote(&options, |i, items| {
                        planners[i].choose_tap(turn, items)
                    })?;
                    votes = counts;
                    source = if pick.is_some() { "vote" } else { "tie" };
                    Ok(pick.unwrap_or(0))
                } else if let Some(p) = planners.first_mut() {
                    source = "model";
                    p.choose_tap(turn, &candidates(&menu, &route, r.vision)?)
                } else if r.second {
                    source = "second";
                    Ok(1)
                } else if screened_at.is_some() {
                    Ok(0)
                } else if let Some(pick) = preference(&r.prior, menu.key, menu.buttons) {
                    source = "prior";
                    Ok(pick)
                } else {
                    Ok(0)
                }
            },
        )?;
        let Some(b) = beat else {
            stop = "no-evidence";
            break;
        };
        // Once a prior fails to explain a key or first tap, do not reuse
        // other associations from it in this run. No extra probes or labels.
        if r.screen && screened_at.is_none() && (source != "prior" || b.attempts.len() > 1) {
            screened_at = Some(turn);
        }
        let inputs = b.inputs();
        let tap = *inputs.last().unwrap();
        route.extend(inputs);
        evidence.entry(b.key).or_default().insert(tap);
        beats.push(json!({"key":b.key,"hold":b.hold,"gap":b.gap,"tap":tap,
            "offset":b.offset,"traces":b.traces,"changes":b.changes,
            "menu":b.menu,"votes":votes,"choice":b.choice,"source":source,"attempts":b.attempts,
            "probe":trials,"frame":route.len()}));
    }
    let pairs: Vec<_> = evidence
        .into_iter()
        .filter(|(_, v)| v.len() == 1)
        .map(|(key, taps)| [key, *taps.first().unwrap()])
        .collect();
    let result = review(&r, &sha, &route)?;
    if fingerprint(r.cart)? != sha {
        return Err("cartridge changed during timing study".into());
    }
    let data = json!({"format":"timing/1","profile":field_profile(&sha),"sha256":sha,
        "reverse":r.reverse,"rounds":r.rounds,"model":r.model.map(|x| x.2),
        "vision":r.vision,"balanced":r.balanced,"second":r.second,"screen":r.screen,"screened_at":screened_at,
        "prior":r.prior,"pairs":pairs,"trials":trials,
        "replays":trials,"route":route,"beats":beats,"stop":stop,"result":result});
    if let Some(path) = r.save {
        File::create_new(path)
            .and_then(|mut f| f.write_all(data["pairs"].to_string().as_bytes()))
            .map_err(|e| e.to_string())?;
    }
    println!("{data}");
    Ok(())
}
