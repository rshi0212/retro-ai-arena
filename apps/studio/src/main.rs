mod competition;
mod options;
mod study;
mod standings;
mod web;

use std::fs::File;
use std::io::Write;
use std::sync::{Arc, Mutex};

fn main() -> Result<(), String> {
    let o = options::parse(std::env::args().skip(1))?;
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
