mod beacon;
mod chords;
mod competition;
mod journey;
mod learn;
mod options;
mod planning;
mod recall;
mod standings;
mod stride;
mod study;
mod survey;
mod timing;
mod weave;
mod web;

use std::fs::File;
use std::io::Write;
use std::sync::{Arc, Mutex};

fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.get(1).is_some_and(|s| s == "--learn-context") {
        return beacon::train_context(&args);
    }
    if args.get(1).is_some_and(|s| s == "--check-goal") {
        return beacon::diagnose(&args);
    }
    if args.get(1).is_some_and(|s| s == "--learn-goal") {
        return beacon::train(&args);
    }
    if args.get(1).is_some_and(|s| s == "--weave-rom") {
        return weave::run(&args);
    }
    if args.get(1).is_some_and(|s| s == "--timing-rom") {
        return timing::run(&args);
    }
    if args.get(1).is_some_and(|s| s == "--chords-rom") {
        return chords::run(&args);
    }
    if args.get(1).is_some_and(|s| s == "--learn-rom") {
        return learn::run(&args);
    }
    if args.get(1).is_some_and(|s| s == "--plan-rom") {
        return planning::run(&args);
    }
    if args.get(1).is_some_and(|s| s == "--survey-rom") {
        return survey::run(&args);
    }
    if args
        .get(1)
        .is_some_and(|s| matches!(s.as_str(), "--quest" | "--explore-rom"))
    {
        return journey::run(&args);
    }
    if let [host, flag, file, tail @ ..] = args.as_slice() {
        if flag == "--inspect-rom" {
            let skip = match tail {
                [] => 0,
                [key, n] if key == "--skip" => n.parse::<u32>().map_err(|_| "bad frame count")?,
                _ => return Err("expected --inspect-rom FILE [--skip FRAMES]".into()),
            };
            let open = || arena_rust_emulator::Host::rom(host.as_ref(), file.as_ref());
            let model = study::inspect(open, skip)?;
            let mut report = study::describe(&model);
            report["skip"] = skip.into();
            println!("{report}");
            return Ok(());
        }
    }
    let o = options::parse(args.into_iter())?;
    let feed = Arc::new(Mutex::new(competition::initial(&o)));
    if let Some(path) = &o.export {
        if path.exists() {
            return Err("choose a new output file".into());
        }
        {
            let mut state = feed.lock().unwrap();
            state["match"] = 1.into();
            state["status"] = "running".into();
        }
        let result = competition::run(&o, &feed);
        let state = feed.lock().unwrap();
        let html = web::page(&state);
        File::create_new(path)
            .and_then(|mut f| f.write_all(html.as_bytes()))
            .map_err(|e| e.to_string())?;
        for p in state["players"].as_array().unwrap() {
            println!(
                "{} {} status={} finish={} memory={}",
                p["group"], p["name"], p["status"], p["finish"], p["memory"]
            );
        }
        return result;
    }
    web::serve(Arc::new(o), feed).map_err(|e| e.to_string())
}
