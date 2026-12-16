//! Probe with anonymous RAM and optionally check candidate images.
//! Freeze the search before looking up any registered scoring rule.
use crate::beacon::Gate;
use crate::recall::{Memory, Probes};
use crate::stride;
use crate::survey::{fingerprint, trial};
use arena_protocol::RAM_BYTES;
use arena_referee::{field_marker, field_profile};
use arena_rust_emulator::display;
use arena_training::weave::{
    adaptive, challenge_candidate, explore, pivot, prism, until_candidate, until_single_candidate,
    valid_phrases, ChallengeMode, MAX_STATES, MAX_TRIALS,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    fs::File,
    io::{Read, Write},
    path::Path,
};

const HELP: &str = "HOST --weave-rom FILE [--engine cold|session|snapshot] [--probes N] [--singles | --prior FILE] [--save-prior NEW.json] [--policy collect|online|frozen [--load-policy FILE] [--save-policy NEW.json]] [--goal FILE [--goal-mode exact|regions|fusion] [--context MODEL.json] [--finish-map | --challenge auto|pivot|prism|cascade|DEPTH]] [--memory DIR [--verify-memory]]";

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
    let mut goal = None;
    let mut goal_mode = "exact";
    let mut context = None;
    let mut challenge = None;
    let mut intervention = None;
    let mut directory = None;
    let mut save = None;
    let mut policy = None;
    let mut input = None;
    let mut output = None;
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
            "--singles" | "--verify-memory" | "--finish-map" => (),
            "--goal" => goal = Some(Path::new(next()?)),
            "--goal-mode" => goal_mode = next()?.as_str(),
            "--context" => context = Some(Path::new(next()?)),
            "--challenge" => match next()?.as_str() {
                "auto" => challenge = Some(ChallengeMode::Auto),
                mode @ ("pivot" | "prism" | "cascade") => intervention = Some(mode),
                n => challenge = Some(ChallengeMode::Fixed(n.parse().map_err(|_| HELP)?)),
            },
            "--policy" => policy = Some(next()?.as_str()),
            "--load-policy" => input = Some(Path::new(next()?)),
            "--save-policy" => output = Some(Path::new(next()?)),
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
        || !matches!(goal_mode, "exact" | "regions" | "fusion")
        || goal.is_none() && (seen.contains("--finish-map") || seen.contains("--goal-mode"))
        || context.is_some() && goal_mode != "fusion"
        || seen.contains("--challenge") && (goal.is_none() || seen.contains("--finish-map"))
        || intervention.is_some() && !singles
        || matches!(challenge, Some(ChallengeMode::Fixed(d)) if !(1..MAX_STATES).contains(&d))
        || goal.is_some()
            && ((singles && goal_mode != "fusion") || output.is_some() || save.is_some())
        || directory.is_none() && seen.contains("--verify-memory")
        || !matches!(policy, None | Some("collect" | "online" | "frozen"))
        || policy.is_none() && (input.is_some() || output.is_some())
        || policy.is_some() && (singles || seen.contains("--prior"))
        || policy == Some("collect") && output.is_none()
        || policy == Some("frozen") && (input.is_none() || output.is_some())
        || output.is_some_and(Path::exists)
        || output.is_some() && save.is_some()
        || save.is_some_and(Path::exists)
        || !valid_phrases(&prior)
        || singles && seen.contains("--prior")
    {
        return Err(HELP.into());
    }
    let sha = fingerprint(cart)?;
    let mut model = stride::load(input)?;
    let digest = stride::fingerprint(&model);
    let mut version = match policy {
        None => "weave/1".to_string(),
        Some(mode) => format!("weave/1/stride/1/{mode}/{digest}"),
    };
    let mut gate = goal
        .map(|path| Gate::open(path, seen.contains("--finish-map"), goal_mode, context))
        .transpose()?;
    if let Some(g) = &gate {
        version.push('/');
        version.push_str(&g.identity());
    }
    match challenge {
        Some(ChallengeMode::Fixed(d)) => version.push_str(&format!("/challenge/1/{d}")),
        Some(ChallengeMode::Auto) => version.push_str("/horizon/1"),
        None => (),
    }
    if let Some(mode) = intervention {
        version.push_str(&format!("/{mode}/1"));
    }
    let memory = directory
        .map(|dir| {
            Memory::open(
                dir,
                &version,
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
    let observe = |route: &[u8]| probes.observe(route);
    let mut evidence = None;
    let graph = match (&mut gate, policy, challenge) {
        (Some(g), None, None) if intervention.is_some() => {
            let check = |route: &[u8], at| g.check(host, cart, route, at);
            let (map, report) = if intervention == Some("cascade") {
                prism::cascade(limit, observe, check)
            } else if intervention == Some("prism") {
                prism::search(limit, observe, check)
            } else {
                pivot::search(limit, observe, check)
            }?;
            evidence = Some(report);
            map
        }
        (Some(g), mode, Some(d)) => challenge_candidate(
            &prior,
            mode.map(|m| (&model, m == "online")),
            singles,
            limit,
            d,
            observe,
            |route, at| g.check(host, cart, route, at),
        )?,
        (Some(g), None, None) if singles => {
            until_single_candidate(limit, observe, |route, at| g.check(host, cart, route, at))?
        }
        (Some(g), mode, None) => until_candidate(
            &prior,
            mode.map(|m| (&model, m == "online")),
            limit,
            observe,
            |route, at| g.check(host, cart, route, at),
        )?,
        (None, None | Some("collect"), _) => explore(&prior, singles, limit, observe)?,
        (None, Some(mode), _) => adaptive(&model, mode == "online", limit, observe)?,
    };
    probes.finish(graph.trials)?;
    let before = model.visits();
    if output.is_some() {
        model.learn(&graph)?;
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
    let mut goal_report = None;
    let mut review_ids = if intervention.is_some() {
        vec![]
    } else {
        sinks.clone()
    };
    if let Some(g) = gate {
        let (info, selected) = g.report(&graph, challenge, evidence.as_ref())?;
        if let Some(id) = selected {
            review_ids.push(id);
        }
        goal_report = Some(info);
    }
    for id in review_ids {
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
    if let Some(mut info) = goal_report {
        info["verdict"] = match graph.stop {
            "candidate" if field_profile(&sha).is_none() => "unscored",
            "candidate" if reviews[0]["finish"].is_null() => "rejected",
            "candidate" => "verified",
            _ => "not-submitted",
        }
        .into();
        report["goal"] = info;
    }
    if seen.contains("--engine") || directory.is_some() || goal.is_some() {
        probes.report(graph.frames, &mut report)?;
    }
    if let Some(mode) = policy {
        report["policy"] = json!({"format":"stride/1","mode":mode,
            "initial_menus":before,"initial_sha256":digest});
        if let Some(path) = output {
            stride::save(path, &model)?;
            report["policy"]["saved_menus"] = model.visits().into();
            report["policy"]["saved_sha256"] = stride::fingerprint(&model).into();
        }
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
