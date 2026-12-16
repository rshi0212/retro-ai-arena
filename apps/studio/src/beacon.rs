//! Research-only image checks. This module neither imports the referee
//! nor reads identities to select a goal. Hashes only guard local inputs.
mod context;
use crate::recall::Probes;
use crate::survey::{fingerprint, trial};
use arena_protocol::{legal, RAM_BYTES};
use arena_runtime::runner::capture;
use arena_rust_emulator::{display, Host};
use arena_training::beacon::fusion::{assess, Evidence};
use arena_training::beacon::regions::{Region, Regions};
use arena_training::beacon::{Learner, Points, Template, HOLD, MAX_EXAMPLES};
use arena_training::weave::{explore, pivot, ChallengeMode, Graph, MAX_STATES, MAX_TRIALS};
use base64::{engine::general_purpose::STANDARD, Engine};
pub use context::train as train_context;
use ring::digest::{digest, SHA256};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

const FORMAT: &str = "beacon/1";
const LIMIT: u64 = 1_048_576;

fn encode(goal: &Template) -> Vec<u8> {
    serde_json::to_vec(&(FORMAT, goal.examples(), goal.points())).expect("serializable pixels")
}

fn checksum(goal: &Template) -> String {
    digest(&SHA256, &encode(goal))
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn watch(host: &Path, cart: &Path, route: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    let mut input = route.to_vec();
    input.extend([0; HOLD]);
    let record = trial(host, cart, &input, 1)?;
    if record.samples.len() != input.len() {
        return Err("incomplete Beacon observation".into());
    }
    Ok(record.samples)
}

fn pixels(samples: &[Vec<u8>]) -> Vec<&[u8]> {
    samples.iter().map(|s| &s[RAM_BYTES..]).collect()
}

pub fn train(args: &[String]) -> Result<(), String> {
    const HELP: &str = "HOST --learn-goal NEW.json ROM1 ROM2 [ROM3 ...] (2..64 distinct inputs)";
    let [host, _, output, inputs @ ..] = args else {
        return Err(HELP.into());
    };
    let host = Path::new(host);
    let dest = Path::new(output);
    if !(2..=MAX_EXAMPLES).contains(&inputs.len()) || dest.exists() || output.starts_with("--") {
        return Err(HELP.into());
    }
    let mut seen = BTreeSet::new();
    let mut learner = Learner::default();
    let mut eligible = vec![];
    let (mut probes, mut visual_frames) = (0, 0);
    for (index, name) in inputs.iter().enumerate() {
        let cart = Path::new(name);
        let sha = fingerprint(cart)?;
        if !seen.insert(sha.clone()) {
            return Err("duplicate Beacon training cartridge".into());
        }
        let mut runner = Probes::new(host, cart, "snapshot", None);
        let graph = explore(&[], false, MAX_TRIALS, |route| runner.observe(route))?;
        runner.finish(graph.trials)?;
        probes += graph.trials;
        if let &[i] = graph.sinks().as_slice() {
            let route = &graph.nodes[i].route;
            if route.len() >= 2 {
                let samples = watch(host, cart, route)?;
                learner.add(&pixels(&samples))?;
                visual_frames += samples.len();
                eligible.push(index);
            }
        }
        if fingerprint(cart)? != sha {
            return Err("Beacon training cartridge changed".into());
        }
    }
    let goal = learner.finish()?;
    let bytes = encode(&goal);
    File::create_new(dest)
        .and_then(|mut f| {
            f.write_all(&bytes)?;
            f.sync_all()
        })
        .map_err(|e| e.to_string())?;
    let report = json!({"format":FORMAT,"inputs":inputs.len(),"eligible_indices":eligible,
        "points":goal.points().len(),"sha256":checksum(&goal),"trials":probes,
        "visual_frames":visual_frames});
    println!("{report}");
    Ok(())
}

enum Matcher {
    Exact,
    Regions(Regions),
    Fusion(Regions),
}

impl Matcher {
    fn version(&self) -> Option<&'static str> {
        match self {
            Self::Exact => None,
            Self::Regions(_) => Some("regions/1"),
            Self::Fusion(_) => Some("fusion/1"),
        }
    }
}

pub struct Gate {
    goal: Template,
    matcher: Matcher,
    context: Option<context::Archive>,
    finish_map: bool,
    checks: Vec<Check>,
}

struct Check {
    route: Vec<u8>,
    matched: bool,
    controls: usize,
    detail: Value,
}

fn boxes(found: &[Region]) -> Value {
    found
        .iter()
        .map(|r| json!({"bounds":r.bounds,"pixels":r.pixels}))
        .collect()
}

fn controls(host: &Path, cart: &Path, keys: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    let trace = capture(Host::rom(host, cart)?, keys.len() as u32, |v| {
        Ok(keys[v.boundary as usize])
    })?;
    Ok(trace
        .frames()
        .iter()
        .map(|f| f.after.ram.to_vec())
        .collect())
}

impl Gate {
    pub fn open(
        path: &Path,
        finish_map: bool,
        mode: &str,
        archive: Option<&Path>,
    ) -> Result<Self, String> {
        let mut bytes = vec![];
        File::open(path)
            .and_then(|f| f.take(LIMIT + 1).read_to_end(&mut bytes))
            .map_err(|e| e.to_string())?;
        if bytes.len() > LIMIT as usize {
            return Err("oversize Beacon file".into());
        }
        let (version, n, points): (String, usize, Points) =
            serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if version != FORMAT {
            return Err("unknown Beacon version".into());
        }
        let goal = Template::new(n, points)?;
        let matcher = match mode {
            "exact" => Matcher::Exact,
            "regions" => Matcher::Regions(Regions::new(&goal)?),
            "fusion" => Matcher::Fusion(Regions::new(&goal)?),
            _ => return Err("unknown goal mode".into()),
        };
        let context = match (archive, &matcher) {
            (None, _) => None,
            (Some(path), Matcher::Fusion(regions)) => {
                Some(context::Archive::load(path, &goal, regions)?)
            }
            _ => return Err("Context requires Fusion".into()),
        };
        Ok(Self {
            matcher,
            context,
            goal,
            finish_map,
            checks: vec![],
        })
    }

    pub fn identity(&self) -> String {
        let mut key = format!("{FORMAT}/{}", checksum(&self.goal));
        if let Some(version) = self.matcher.version() {
            key.push('/');
            key.push_str(version);
        }
        if let Some(c) = &self.context {
            key.push_str("/context/1/");
            key.push_str(&c.sha);
        }
        key
    }

    fn inspect(
        &self,
        host: &Path,
        cart: &Path,
        route: &[u8],
        samples: &[Vec<u8>],
    ) -> Result<Check, String> {
        let frames = pixels(samples);
        let mut detail = json!({});
        let mut count = 0;
        let points = self.goal.points().len();
        let (support, matched) = match &self.matcher {
            Matcher::Exact => {
                let score = self.goal.support(&frames)?;
                (score, score == points)
            }
            Matcher::Regions(regions) => {
                let found = regions.locate(&frames)?;
                let score = found.iter().map(|r| r.pixels).sum::<usize>();
                detail["regions"] = boxes(&found);
                (score, score == points)
            }
            Matcher::Fusion(regions) => {
                let ram: Vec<_> = samples.iter().map(|s| &s[..RAM_BYTES]).collect();
                let evidence = assess(regions, route, &frames, &ram, |keys| {
                    count += 1;
                    controls(host, cart, keys)
                })?;
                let mut matched = evidence.matched();
                if let Some(c) = &self.context {
                    detail["fusion_matched"] = matched.into();
                    detail["context"] = if matched {
                        let (accepted, record) = c.evaluate(regions, &frames)?;
                        matched = accepted;
                        record
                    } else {
                        Value::Null
                    };
                }
                let Evidence {
                    strict,
                    regions,
                    contrast,
                } = evidence;
                detail["regions"] = boxes(&regions);
                detail["strict"] = strict.into();
                detail["contrast"] = contrast
                    .map(|c| {
                        json!({
                            "prefix":c.prefix, "last":c.last, "joint":c.joint
                        })
                    })
                    .into();
                (regions.iter().map(|r| r.pixels).sum::<usize>(), matched)
            }
        };
        detail["support"] = support.into();
        detail["matched"] = matched.into();
        Ok(Check {
            route: route.to_vec(),
            matched,
            controls: count,
            detail,
        })
    }

    pub fn check(
        &mut self,
        host: &Path,
        cart: &Path,
        route: &[u8],
        at: usize,
    ) -> Result<bool, String> {
        let samples = watch(host, cart, route)?;
        let mut check = self.inspect(host, cart, route, &samples)?;
        check.detail["at"] = at.into();
        let stop = !self.finish_map && check.matched;
        self.checks.push(check);
        Ok(stop)
    }

    pub fn report(
        self,
        graph: &Graph,
        challenge: Option<ChallengeMode>,
        pivot: Option<&pivot::Evidence>,
    ) -> Result<(Value, Option<usize>), String> {
        let mut checks = vec![];
        let mut frames = 0;
        let mut supported = Vec::new();
        let (mut extra_visual, mut extra_controls) = (0, 0);
        let (mut control_processes, mut control_frames) = (0, 0);
        for check in self.checks {
            let i = graph
                .nodes
                .iter()
                .position(|n| n.route == check.route)
                .ok_or("missing Beacon node")?;
            let n = check.route.len() + HOLD;
            frames += n;
            control_processes += check.controls;
            control_frames += n * check.controls;
            if !supported.is_empty() {
                extra_visual += n;
                extra_controls += n * check.controls;
            }
            let mut row = check.detail;
            row["node"] = i.into();
            checks.push(row);
            if check.matched {
                supported.push(i);
            }
        }
        // Pivot may choose one of two hits only after closing the graph
        // and replaying the complete intervention plan.
        let selected = if let Some(p) = pivot {
            let complete = if p.reason == "repaired" {
                p.cascade
                    .as_ref()
                    .filter(|a| a.split.is_some())
                    .or(p.prism.as_ref())
                    .is_some_and(|a| {
                        a.split.as_ref().and_then(|s| s.added).is_some()
                            && a.replay.len() == p.planned
                            && p.planned > 0
                    })
            } else {
                p.tests.len() == p.planned
            };
            if supported != p.hits
                || self.finish_map
                || challenge.is_some()
                || p.selected.is_some() != (graph.stop == "candidate")
                || p.selected.is_some_and(|id| {
                    !supported.contains(&id) || graph.frontier().open != 0 || !complete
                })
            {
                return Err("inconsistent Pivot results".into());
            }
            p.selected
        } else {
            match (graph.stop, supported.as_slice()) {
                ("candidate", [i]) if !self.finish_map => Some(*i),
                ("candidate", _) => return Err("inconsistent Beacon stop".into()),
                _ => None,
            }
        };
        let mut info = json!({"format":FORMAT,"sha256":checksum(&self.goal),
            "examples":self.goal.examples(),"points":self.goal.points().len(),
            "finish_map":self.finish_map,"checks":checks,"candidate":selected,
            "visual_frames":frames,"visual_processes":checks.len()});
        if let Some(mode) = self.matcher.version() {
            info["mode"] = mode.into();
        }
        if let Some(p) = pivot {
            let tests: Vec<_> = p
                .tests
                .iter()
                .map(|t| {
                    json!({
                        "keys":t.keys, "expected":t.expected,"observed":t.observed
                    })
                })
                .collect();
            info["challenge"] = json!({"format":"pivot/1","mode":"pivot",
                "status":p.status(),"reason":p.reason,"nodes":supported,
                "fork":p.fork,"profiles":p.profiles,"counts":p.counts,"proposal":p.proposal,
                "map_trials":p.map_trials,"map_frames":p.map_frames,
                "extra_probes":graph.trials-p.map_trials,"extra_frames":graph.frames-p.map_frames,
                "planned":p.planned,"tests":tests});
            for (mode, field, audit) in [
                ("prism", "refinement", &p.prism),
                ("cascade", "second", &p.cascade),
            ] {
                let Some(a) = audit else { continue };
                let row = &mut info["challenge"];
                row["format"] = format!("{mode}/1").into();
                row["mode"] = mode.into();
                let split = a.split.as_ref().map(|s| {
                    json!({
                        "parent":s.parent,"key":s.key,"original":s.original,
                        "trigger":s.trigger,"witness":s.witness,"added":s.added
                    })
                });
                let replay: Vec<_> = a
                    .replay
                    .iter()
                    .map(|t| {
                        json!({
                            "keys":t.keys,"expected":t.expected,"observed":t.observed
                        })
                    })
                    .collect();
                row[field] = json!({"start":a.start,"frames":a.frames,
                    "split":split,"diagnostics":a.diagnostics,"replay":replay});
            }
        }
        if let Some(mode) = challenge {
            let depth = match mode {
                ChallengeMode::Fixed(n) => n,
                ChallengeMode::Auto => graph
                    .challenge
                    .as_ref()
                    .and_then(|a| a.stages.last())
                    .map_or(0, |s| s.depth),
            };
            let status = match graph.stop {
                "candidate" if mode == ChallengeMode::Auto => "unique",
                "candidate" => "local-only",
                "ambiguous" => "ambiguous",
                "complete" => "none",
                _ => "incomplete",
            };
            let mut row = json!({"format":"challenge/1","depth":depth,"status":status,
                "nodes":supported, "extra_probes":0, "extra_frames":0,
                "extra_visual_frames":extra_visual,"extra_control_frames":extra_controls});
            if let Some(active) = &graph.challenge {
                if supported.first() != Some(&active.first)
                    || supported.get(1) != active.rival.as_ref()
                    || active.rival.is_some() != (graph.stop == "ambiguous")
                {
                    return Err("inconsistent challenge results".into());
                }
                row["anchor"] = active.anchor.into();
                row["first_at"] = active.trials.into();
                row["extra_probes"] = (graph.trials - active.trials).into();
                row["extra_frames"] = (graph.frames - active.frames).into();
            }
            if mode == ChallengeMode::Auto {
                let f = graph.frontier();
                if selected.is_some() && f.open != 0 {
                    return Err("incomplete Horizon search".into());
                }
                row["format"] = "horizon/1".into();
                row["mode"] = "auto".into();
                row["open"] = f.open.into();
                // Only applies after a provisional hit, before a decision.
                if graph.stop == "budget" && graph.challenge.is_some() {
                    row["min_extra"] = f.min_extra.into();
                }
                row["stages"] = Value::Array(
                    graph
                        .challenge
                        .iter()
                        .flat_map(|a| &a.stages)
                        .map(|s| {
                            json!({"depth":s.depth,"anchor":s.anchor,"at":s.at,
                        "open":s.frontier.open,"min_extra":s.frontier.min_extra})
                        })
                        .collect(),
                );
            }
            info["challenge"] = row;
        }
        if matches!(self.matcher, Matcher::Fusion(_)) {
            info["control_processes"] = control_processes.into();
            info["control_frames"] = control_frames.into();
        }
        if let Some(c) = &self.context {
            info["context"] = c.summary();
            if self.finish_map {
                let state = match (graph.stop, supported.len()) {
                    ("complete", 0) => "none",
                    ("complete", 1) => "unique",
                    ("complete", _) => "ambiguous",
                    _ => "incomplete",
                };
                info["context"]["audit"] = json!({"status":state,"nodes":supported});
            }
        }
        Ok((info, selected))
    }
}

/// Evaluate an explicit route without asserting a sink, entering the search
/// journal, or invoking a scoring rule.
pub fn diagnose(args: &[String]) -> Result<(), String> {
    const HELP: &str = "HOST --check-goal ROM TEMPLATE.json '[mask,...]' [--context MODEL.json] (1..31 Weave inputs)";
    let [host, _, cart, template, input, tail @ ..] = args else {
        return Err(HELP.into());
    };
    let context = match tail {
        [] => None,
        [flag, file] if flag == "--context" => Some(Path::new(file)),
        _ => return Err(HELP.into()),
    };
    if input.len() > 1024 {
        return Err(HELP.into());
    }
    let route: Vec<u8> = serde_json::from_str(input).map_err(|_| HELP)?;
    if !(1..MAX_STATES).contains(&route.len())
        || route.iter().any(|&k| !legal(k) || k.count_ones() > 2)
    {
        return Err(HELP.into());
    }
    let (host, cart) = (Path::new(host), Path::new(cart));
    let sha = fingerprint(cart)?;
    let gate = Gate::open(Path::new(template), false, "fusion", context)?;
    let samples = watch(host, cart, &route)?;
    let check = gate.inspect(host, cart, &route, &samples)?;
    if sha != fingerprint(cart)? {
        return Err("diagnostic cartridge changed".into());
    }
    let mut images = vec![];
    for frame in pixels(&samples) {
        images.push(STANDARD.encode(display::encode(frame)?));
    }
    let mut report = json!({"format":"fusion-diagnostic/1", "sha256":sha,
        "template_sha256":checksum(&gate.goal),"points":gate.goal.points().len(),
        "route":route,"images":images,"check":check.detail,
        "visual_frames":samples.len(),"control_processes":check.controls,
        "control_frames":samples.len()*check.controls});
    if let Some(c) = &gate.context {
        report["context"] = c.summary();
    }
    println!("{report}");
    Ok(())
}
