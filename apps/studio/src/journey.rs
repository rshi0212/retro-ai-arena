//! Long RAM-only exploration. Task metadata is confined to the runner,
//! post-run referee, and optional spectator. No model or network is required.
use arena_protocol::LIMIT;
use arena_referee::quest;
use arena_replay::Trace;
use arena_results::Verdict;
use arena_runtime::runner::{capture, capture_observed, verify};
use arena_rust_emulator::{display, Host};
use arena_storage::records::Archive;
use arena_training::{explorer::Explorer, vision::measure};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{fs::File, io::Write, path::Path};

const USAGE:&str="HOST --quest ID [--frames 16..3600] [--memory DIR] [--export NEW.html] OR HOST --explore-rom FILE [--frames 16..3600] [--save NEW.rae]";

fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    File::create_new(path)
        .and_then(|mut f| f.write_all(bytes))
        .map_err(|e| e.to_string())
}

fn encoded(trace: &Trace) -> Result<Vec<u8>, String> {
    let mut data = vec![];
    trace.write(&mut data).map_err(|e| e.to_string())?;
    Ok(data)
}

fn finish(v: Verdict) -> Option<u32> {
    match v {
        Verdict::Cleared { boundary, .. } => Some(boundary),
        _ => None,
    }
}

/// Verify RAM and collect public pictures from the independent replay.
/// The selection of inputs is over by the time this function runs.
fn assess(
    open: &impl Fn() -> Result<Host, String>,
    id: u8,
    trace: &Trace,
    images: &mut Vec<String>,
) -> Result<Value, String> {
    let mut frames = vec![];
    let mut last = "menu";
    let mut falls = 0;
    let mut returns = 0;
    let mut transitions = 0;
    let mut entered = false;
    let mut previous_stage = 0;
    let replay = capture_observed(
        open()?,
        trace.frames().len() as u32,
        |v, _| Ok(trace.frames()[v.boundary as usize].buttons),
        |host, _, row| {
            let video = host.video()?;
            let reading = measure(&video).0;
            let [Some(x), Some(y), Some(alive), Some(score), Some(stage)] = reading else {
                return Err("unreadable QUEST display".into());
            };
            let phase = match (stage, alive, x) {
                (0, _, _) => "menu",
                (_, 0, _) => "fall",
                (2, _, 208) => "clear",
                _ => "play",
            };
            let event = if last == "menu" && phase == "play" {
                entered = true;
                "start"
            } else if phase == "fall" && last != "fall" {
                falls += 1;
                "fall"
            } else if last == "fall" && phase == "play" {
                returns += 1;
                "return"
            } else if previous_stage > 0 && stage != previous_stage {
                transitions += 1;
                "stage"
            } else if phase == "clear" && last != "clear" {
                "clear"
            } else {
                ""
            };
            previous_stage = stage;
            last = phase;
            let png = STANDARD.encode(display::encode(&video)?);
            let index = images.iter().position(|p| p == &png).unwrap_or_else(|| {
                images.push(png);
                images.len() - 1
            });
            frames.push(json!({"image":index,"phase":phase,"event":event,"stage":stage,"score":score,"x":x,"y":y,"mask":row.buttons}));
            Ok(None)
        },
    )?;
    let checked = trace
        .compare(&replay)
        .map_err(|n| format!("replay mismatch {n}"))?;
    let goal = finish(quest(&checked, id));
    let seen = frames
        .iter()
        .position(|f| f["phase"] == "clear")
        .map(|i| i as u32 + 1);
    if goal != seen {
        return Err("display and judge disagree".into());
    }
    Ok(
        json!({"finish":goal,"frames":frames,"falls":falls,"returns":returns,"stages":transitions,"entered":entered}),
    )
}

pub fn run(args: &[String]) -> Result<(), String> {
    let [host, mode, target, tail @ ..] = args else {
        return Err(USAGE.into());
    };
    let public = mode == "--quest";
    let mut budget = None;
    let mut memory = None;
    let mut export = None;
    let mut save = None;
    for pair in tail.chunks(2) {
        let [flag, value] = pair else {
            return Err(USAGE.into());
        };
        let path = Path::new(value);
        match flag.as_str() {
            "--frames" if budget.is_none() => {
                budget = Some(value.parse::<u32>().map_err(|_| USAGE)?)
            }
            "--memory" if public && memory.is_none() => memory = Some(path),
            "--export" if public && export.is_none() => export = Some(path),
            "--save" if !public && save.is_none() => save = Some(path),
            _ => return Err(USAGE.into()),
        }
    }
    let limit = budget.unwrap_or(256);
    if !(16..=LIMIT).contains(&limit) || export.or(save).is_some_and(|p| p.exists()) {
        return Err(USAGE.into());
    }
    let mut agent = Explorer::default();
    if !public {
        let open = || Host::rom(host.as_ref(), target.as_ref());
        let trace = capture(open()?, limit, |v| agent.decide(v))?;
        verify(open()?, &trace)?;
        if let Some(path) = save {
            write_new(path, &encoded(&trace)?)?;
        }
        println!(
            "{}",
            json!({"format":"explore/1","frames":limit,"verified":true,"states":agent.states(),"ignored":agent.ignored(),"candidate":agent.proposal(),"finish":null})
        );
        return Ok(());
    }
    let id = target.parse::<u8>().map_err(|_| USAGE)?;
    let open = || Host::quest(host.as_ref(), id);
    let vault = memory
        .map(|path| Archive::open(path, &["quest-v1", &id.to_string(), "explorer-v1"]))
        .transpose()
        .map_err(|e| e.to_string())?;
    let mut images = Vec::new();
    let mut runs = Vec::new();
    let mut recalled = false;
    if let Some(db) = &vault {
        if let Some(bytes) = db.recent().map_err(|e| e.to_string())?.last() {
            let trace = Trace::read(bytes.as_slice()).map_err(|e| e.to_string())?;
            if trace.frames().len() > limit as usize {
                return Err("recalled route over budget".into());
            }
            let mut run = assess(&open, id, &trace, &mut images)?;
            if run["finish"] != trace.frames().len() {
                return Err("invalid recalled finish".into());
            }
            run["kind"] = json!("recall");
            runs.push(run);
            recalled = true;
        }
    }
    if !recalled {
        let trace = capture(open()?, limit, |v| agent.decide(v))?;
        let candidate = agent.proposal();
        let mut run = assess(&open, id, &trace, &mut images)?;
        run["kind"] = json!("explore");
        runs.push(run);
        if let Some(path) = candidate {
            let trace = capture(
                open()?,
                path.len() as u32,
                |v| Ok(path[v.boundary as usize]),
            )?;
            let mut run = assess(&open, id, &trace, &mut images)?;
            run["kind"] = json!("short");
            if run["finish"] == path.len() {
                if let Some(db) = vault {
                    db.append(&encoded(&trace)?).map_err(|e| e.to_string())?;
                }
            }
            runs.push(run);
        }
    }
    let mut report = json!({"format":"quest/1","id":id,"budget":limit,"states":agent.states(),"ignored":agent.ignored(),"recalled":recalled,"runs":runs,"images":images});
    if let Some(path) = export {
        let page = include_str!("journey.html").replacen(
            "__REPORT__",
            &report.to_string().replace('<', "\\u003c"),
            1,
        );
        write_new(path, page.as_bytes())?;
    }
    report.as_object_mut().unwrap().remove("images");
    for row in report["runs"].as_array_mut().unwrap() {
        row["actions"] = json!(row["frames"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["mask"].clone())
            .collect::<Vec<_>>());
        row.as_object_mut().unwrap().remove("frames");
    }
    println!("{report}");
    Ok(())
}
