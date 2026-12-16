//! A separate offline pass distills terminal histories. Neither the model
//! nor its training command has access to the independent review rule.
use super::{checksum, pixels, watch, Gate, Matcher, Regions, Template, LIMIT};
use crate::recall::Probes;
use crate::survey::fingerprint;
use arena_training::beacon::context::{scene, Learner, Model, Rows};
use arena_training::beacon::MAX_EXAMPLES;
use arena_training::weave::{explore, MAX_TRIALS};
use ring::digest::{digest, SHA256};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

const FORMAT: &str = "context/1";

pub(super) struct Archive {
    model: Model,
    pub sha: String,
}

fn encode(goal: &Template, model: &Model) -> Vec<u8> {
    serde_json::to_vec(&(FORMAT, checksum(goal), model.examples(), model.rows()))
        .expect("serializable Context counts")
}

fn sha(bytes: &[u8]) -> String {
    digest(&SHA256, bytes)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

impl Archive {
    pub fn load(path: &Path, goal: &Template, regions: &Regions) -> Result<Self, String> {
        let mut bytes = vec![];
        File::open(path)
            .and_then(|f| f.take(LIMIT + 1).read_to_end(&mut bytes))
            .map_err(|e| e.to_string())?;
        if bytes.len() > LIMIT as usize {
            return Err("oversize Context file".into());
        }
        let (version, template, examples, rows): (String, String, usize, Rows) =
            serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if version != FORMAT || template != checksum(goal) {
            return Err("Context version or template mismatch".into());
        }
        let model = Model::from_rows(regions, examples, rows)?;
        Ok(Self {
            sha: sha(&encode(goal, &model)),
            model,
        })
    }

    pub fn summary(&self) -> Value {
        json!({"format":FORMAT,"sha256":self.sha,"examples":self.model.examples()})
    }

    pub fn evaluate(&self, regions: &Regions, frames: &[&[u8]]) -> Result<(bool, Value), String> {
        let pair = scene(regions, frames)?;
        let d = self.model.predict(&pair);
        Ok((
            d.accepts(),
            json!({"scene":pair,"before":d.before,"after":d.after,"pair":d.pair,"status":d.status}),
        ))
    }
}

pub fn train(args: &[String]) -> Result<(), String> {
    const HELP: &str =
        "HOST --learn-context TEMPLATE.json NEW.json ROM1 ROM2 ... (2..64 distinct inputs)";
    let [host, _, goal, output, inputs @ ..] = args else {
        return Err(HELP.into());
    };
    let (host, output) = (Path::new(host), Path::new(output));
    if !(2..=MAX_EXAMPLES).contains(&inputs.len()) || output.exists() {
        return Err(HELP.into());
    }
    let gate = Gate::open(Path::new(goal), true, "fusion", None)?;
    let Matcher::Fusion(regions) = &gate.matcher else {
        return Err(HELP.into());
    };
    let mut learner = Learner::default();
    let mut seen = BTreeSet::new();
    let mut eligible = vec![];
    let (mut trials, mut visual_frames, mut control_frames) = (0, 0, 0);
    for (index, name) in inputs.iter().enumerate() {
        let cart = Path::new(name);
        let id = fingerprint(cart)?;
        if !seen.insert(id.clone()) {
            return Err("duplicate Context training cartridge".into());
        }
        let mut runner = Probes::new(host, cart, "snapshot", None);
        let graph = explore(&[], true, MAX_TRIALS, |route| runner.observe(route))?;
        runner.finish(graph.trials)?;
        trials += graph.trials;
        let mut history = vec![];
        for i in graph.sinks() {
            let route = &graph.nodes[i].route;
            if route.len() < 2 {
                continue;
            }
            let samples = watch(host, cart, route)?;
            let check = gate.inspect(host, cart, route, &samples)?;
            visual_frames += samples.len();
            control_frames += samples.len() * check.controls;
            history.push((scene(regions, &pixels(&samples))?, check.matched));
        }
        if fingerprint(cart)? != id {
            return Err("Context training cartridge changed".into());
        }
        if learner.add(history)? {
            eligible.push(index);
        }
    }
    let model = learner.finish(regions)?;
    let bytes = encode(&gate.goal, &model);
    if bytes.len() > LIMIT as usize {
        return Err("oversize Context model".into());
    }
    File::create_new(output)
        .and_then(|mut f| {
            f.write_all(&bytes)?;
            f.sync_all()
        })
        .map_err(|e| e.to_string())?;
    let report = json!({"format":FORMAT,"inputs":inputs.len(),"eligible_indices":eligible,"sha256":sha(&bytes),
        "trials":trials,"visual_frames":visual_frames,"control_frames":control_frames});
    println!("{report}");
    Ok(())
}
