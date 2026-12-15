use arena_agent::{Constant, Probe};
use arena_model::Policy;
use arena_ollama::Chat;
use arena_protocol::Observation;
use arena_referee::diagnostic;
use arena_results::Verdict;
use arena_runtime::runner::capture_observed;
use arena_rust_emulator::Host;
use arena_watch::{display, web};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::fs::File;
use std::io::Write;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const BUDGET: u32 = 16;
const USAGE:&str="arena-watch HOST [--probe | --idle | --right | --local MODEL | --cloud MODEL] [--vision] [--ollama-port PORT] [--port PORT | --export NEW.html] [--trace NEW.rae]";

struct Options {
    host: PathBuf,
    mode: String,
    model: String,
    vision: bool,
    port: u16,
    local_port: u16,
    export: Option<PathBuf>,
    trace: Option<PathBuf>,
}

fn options() -> Result<Options, String> {
    let mut args = std::env::args().skip(1);
    let host = args.next().filter(|v| !v.starts_with("--")).ok_or(USAGE)?;
    let mut opts = Options {
        host: host.into(),
        mode: "probe".into(),
        model: String::new(),
        vision: false,
        port: 8787,
        local_port: 11434,
        export: None,
        trace: None,
    };
    let mut mode_set = false;
    let mut seen = std::collections::BTreeSet::new();
    while let Some(arg) = args.next() {
        if !seen.insert(arg.clone()) {
            return Err(USAGE.into());
        }
        let mut value = || args.next().filter(|v| !v.starts_with("--")).ok_or(USAGE);
        match arg.as_str() {
            "--local" | "--cloud" | "--right" | "--probe" | "--idle" if !mode_set => {
                mode_set = true;
                opts.mode = arg[2..].to_owned();
                if matches!(opts.mode.as_str(), "local" | "cloud") {
                    opts.model = value()?;
                }
            }
            "--vision" => opts.vision = true,
            "--port" => opts.port = value()?.parse().map_err(|_| USAGE)?,
            "--ollama-port" => opts.local_port = value()?.parse().map_err(|_| USAGE)?,
            "--export" => opts.export = Some(value()?.into()),
            "--trace" => opts.trace = Some(value()?.into()),
            _ => return Err(USAGE.into()),
        }
    }
    if (opts.vision && opts.model.is_empty())
        || (seen.contains("--port") && opts.export.is_some())
        || (seen.contains("--ollama-port") && opts.mode != "local")
    {
        return Err(USAGE.into());
    }
    Ok(opts)
}

enum Player {
    Rules(Box<dyn Policy>),
    Ollama(Box<Chat>),
}

impl Player {
    fn new(o: &Options) -> Result<Self, String> {
        Ok(match o.mode.as_str() {
            "probe" => Self::Rules(Box::new(Probe::default())),
            "right" => Self::Rules(Box::new(Constant(128))),
            "idle" => Self::Rules(Box::new(Constant(0))),
            "local" => Self::Ollama(Box::new(arena_local_model::ollama(
                &o.model,
                o.local_port,
                BUDGET,
            )?)),
            "cloud" => Self::Ollama(Box::new(arena_online_model::ollama(&o.model, BUDGET)?)),
            _ => return Err(USAGE.into()),
        })
    }
    fn act(&mut self, view: &Observation, png: Option<&[u8]>) -> Result<u8, String> {
        match self {
            Self::Rules(p) => p.decide(view),
            Self::Ollama(c) => c.decide(view, png),
        }
    }
}

fn run(o: &Options, feed: &web::Feed, mut player: Player) -> Result<(), String> {
    let mut pictures = Vec::new();
    let trace = capture_observed(
        Host::demo(&o.host)?,
        BUDGET,
        |view, prev| player.act(view, prev),
        |host, before, row| {
            let png = display::encode(&host.video()?)?;
            let changed: Vec<_> = before
                .ram
                .iter()
                .zip(row.after.ram.iter())
                .enumerate()
                .filter_map(|(i, (&a, &b))| (a != b).then_some([i, a as usize, b as usize]))
                .collect();
            let entry = json!({"id":row.after.boundary,"buttons":row.buttons,"diff":changed,
                "us":row.elapsed_us,"png":STANDARD.encode(&png)});
            pictures.push(png.clone());
            feed.lock().unwrap()["frames"]
                .as_array_mut()
                .unwrap()
                .push(entry);
            Ok(if o.vision { Some(png) } else { None })
        },
    )?;
    feed.lock().unwrap()["status"] = json!("verifying");
    let rerun = capture_observed(
        Host::demo(&o.host)?,
        BUDGET,
        |view, _| Ok(trace.frames()[view.boundary as usize].buttons),
        |host, _, row| {
            let idx = (row.after.boundary - 1) as usize;
            if display::encode(&host.video()?)? != pictures[idx] {
                return Err(format!("video divergence at boundary {}", idx + 1));
            }
            Ok(None)
        },
    )?;
    let verified = trace
        .compare(&rerun)
        .map_err(|at| format!("RAM divergence at boundary {at}"))?;
    let completion = match diagnostic(&verified) {
        Verdict::Cleared { boundary, .. } => Some(boundary),
        Verdict::Unfinished => None,
        _ => return Err("unranked".into()),
    };
    if let Some(path) = &o.trace {
        let out = File::create_new(path).map_err(|e| e.to_string())?;
        trace.write(out).map_err(|e| e.to_string())?;
    }
    let mut state = feed.lock().unwrap();
    state["status"] = json!("verified");
    state["finish"] = json!(completion);
    println!("verified_frames={BUDGET} finish={}", state["finish"]);
    Ok(())
}

fn main() -> Result<(), String> {
    let o = options()?;
    if o.export.as_ref().is_some_and(|p| p.exists())
        || o.trace.as_ref().is_some_and(|p| p.exists())
        || (o.export.is_some() && o.export == o.trace)
    {
        return Err("choose new, distinct output paths".into());
    }
    let player = Player::new(&o)?;
    let state: Value = json!({"mode":o.mode,"model":o.model,"vision":o.vision,"status":"running",
        "budget":BUDGET,"frames":[],"finish":null});
    let feed = Arc::new(Mutex::new(state));
    if let Some(path) = &o.export {
        run(&o, &feed, player)?;
        let page = web::page(&feed.lock().unwrap());
        return File::create_new(path)
            .and_then(|mut file| file.write_all(page.as_bytes()))
            .map_err(|e| e.to_string());
    }
    let listener = TcpListener::bind(("127.0.0.1", o.port)).map_err(|e| e.to_string())?;
    let address = listener.local_addr().map_err(|e| e.to_string())?;
    println!("http://{address}/");
    std::io::stdout().flush().map_err(|e| e.to_string())?;
    let view = Arc::clone(&feed);
    let server = std::thread::spawn(move || web::serve(listener, view));
    run(&o, &feed, player)?;
    server
        .join()
        .map_err(|_| "viewer stopped")?
        .map_err(|e| e.to_string())
}
