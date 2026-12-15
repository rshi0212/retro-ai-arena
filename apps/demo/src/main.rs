//! Offline wiring for three deterministic policies and a separate adjudication pass.

use arena_agent::{Constant, Probe};
use arena_model::Policy;
use arena_referee::diagnostic;
use arena_replay::Trace;
use arena_results::Verdict;
use arena_runtime::runner::{capture, verify};
use arena_rust_emulator::Host;
use arena_scoring::Best;
use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::path::Path;

const BUDGET: u32 = 16;

fn run(host: &Path, out: Option<&Path>, name: &str, mut policy: impl Policy) -> Result<(), String> {
    let trace = capture(Host::demo(host)?, BUDGET, |view| policy.decide(view))?;
    let checked = verify(Host::demo(host)?, &trace)?;
    let verdict = diagnostic(&checked);
    let mut best = Best::default();
    best.record(0, verdict)?;
    if let Some(dir) = out {
        let path = dir.join(format!("{name}.rae"));
        let file = File::create_new(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        trace
            .write(BufWriter::new(file))
            .map_err(|e| e.to_string())?;
    }
    let masks = trace
        .frames()
        .iter()
        .map(|r| format!("{:02x}", r.buttons))
        .collect::<Vec<_>>()
        .join(" ");
    match (best.speedrun_frames, best.first_clear_us) {
        (Some(frames), Some(us)) => println!("{name} cleared frame={frames} observed_us={us}"),
        _ => println!("{name} unfinished"),
    }
    println!("  verified={BUDGET} inputs={masks}");
    Ok(())
}

fn recheck(host: &Path, path: &Path) -> Result<(), String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let trace = Trace::read(BufReader::new(file)).map_err(|e| e.to_string())?;
    if trace.frames().len() != BUDGET as usize {
        return Err("diagnostic budget mismatch".into());
    }
    let checked = verify(Host::demo(host)?, &trace)?;
    // Imported wall-clock values have no trusted provenance.
    match diagnostic(&checked) {
        Verdict::Cleared { boundary, .. } => println!("verified cleared frame={boundary}"),
        Verdict::Unfinished => println!("verified unfinished"),
        _ => return Err("unranked verdict".into()),
    }
    Ok(())
}

fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let (host, out) = match args.as_slice() {
        [host] => (Path::new(host), None),
        [host, flag, path] if flag == "--verify" => {
            return recheck(Path::new(host), Path::new(path));
        }
        [host, flag, path] if flag == "--save" => {
            let dir = Path::new(path);
            std::fs::create_dir(dir).map_err(|e| format!("new output directory: {e}"))?;
            (Path::new(host), Some(dir))
        }
        _ => return Err("usage: arena-demo <rae-host> [--save NEW_DIR | --verify FILE]".into()),
    };
    run(host, out, "probe", Probe::default())?;
    run(host, out, "reference", Constant(128))?;
    run(host, out, "idle", Constant(0))
}
