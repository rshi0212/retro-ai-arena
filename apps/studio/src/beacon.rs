//! Research-only image checks. This module neither imports the referee
//! nor reads identities to select a goal. Hashes only guard local inputs.
use crate::recall::Probes;
use crate::survey::{fingerprint, trial};
use arena_protocol::RAM_BYTES;
use arena_training::beacon::regions::{Region, Regions};
use arena_training::beacon::{Learner, Points, Template, HOLD, MAX_EXAMPLES};
use arena_training::weave::{explore, Graph, MAX_TRIALS};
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

pub struct Gate {
    goal: Template,
    regions: Option<Regions>,
    finish_map: bool,
    checks: Vec<Check>,
}

struct Check {
    route: Vec<u8>,
    at: usize,
    support: usize,
    found: Vec<Region>,
}

impl Gate {
    pub fn open(path: &Path, finish_map: bool, regions: bool) -> Result<Self, String> {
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
        Ok(Self {
            regions: regions.then(|| Regions::new(&goal)).transpose()?,
            goal,
            finish_map,
            checks: vec![],
        })
    }

    pub fn identity(&self) -> String {
        let suffix = if self.regions.is_some() {
            "/regions/1"
        } else {
            ""
        };
        format!("{FORMAT}/{}{suffix}", checksum(&self.goal))
    }

    pub fn check(
        &mut self,
        host: &Path,
        cart: &Path,
        route: &[u8],
        at: usize,
    ) -> Result<bool, String> {
        let samples = watch(host, cart, route)?;
        let frames = pixels(&samples);
        let (support, found) = if let Some(regions) = &self.regions {
            let found = regions.locate(&frames)?;
            (found.iter().map(|r| r.pixels).sum(), found)
        } else {
            (self.goal.support(&frames)?, vec![])
        };
        self.checks.push(Check {
            route: route.to_vec(),
            at,
            support,
            found,
        });
        Ok(!self.finish_map && support == self.goal.points().len())
    }

    pub fn report(&self, graph: &Graph) -> Result<(Value, Option<usize>), String> {
        let mut checks = vec![];
        let mut frames = 0;
        let mut selected = None;
        for check in &self.checks {
            let i = graph
                .nodes
                .iter()
                .position(|n| n.route == check.route)
                .ok_or("missing Beacon node")?;
            let matched = check.support == self.goal.points().len();
            frames += check.route.len() + HOLD;
            let mut row = json!({"node":i,"at":check.at,"support":check.support,"matched":matched});
            if self.regions.is_some() {
                row["regions"] = check
                    .found
                    .iter()
                    .map(|r| json!({"bounds":r.bounds, "pixels":r.pixels}))
                    .collect();
            }
            checks.push(row);
            if matched && !self.finish_map {
                selected = Some(i);
            }
        }
        if selected.is_some() != (graph.stop == "candidate") {
            return Err("inconsistent Beacon stop".into());
        }
        let mut info = json!({"format":FORMAT,"sha256":checksum(&self.goal),
            "examples":self.goal.examples(),"points":self.goal.points().len(),
            "finish_map":self.finish_map,"checks":checks,"candidate":selected,
            "visual_frames":frames,"visual_processes":checks.len()});
        if self.regions.is_some() {
            info["mode"] = "regions/1".into();
        }
        Ok((info, selected))
    }
}
