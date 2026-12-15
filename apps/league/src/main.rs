//! Run a fixed public challenge across isolated trials. The policy gets no
//! access to the identifier, referee, rankings or other players' memories.
mod options;

use arena_agent::{Constant, Probe};
use arena_benchmark::{Board, Group, Metric};
use arena_model::Policy;
use arena_protocol::Observation;
use arena_referee::challenge;
use arena_replay::Trace;
use arena_results::Verdict;
use arena_runtime::clock::Clock;
use arena_runtime::runner::{capture_observed, verify};
use arena_rust_emulator::{display, Host};
use arena_training::{Lab, Plan, FRAMES};
use options::Options;
use serde_json::{json, Value};
use std::fs::File;
use std::io::Write;
use std::time::Instant;

type Episode = Vec<(u8, Vec<[usize; 2]>)>;

struct Research(Plan);
impl Policy for Research {
    fn decide(&mut self, view: &Observation) -> Result<u8, String> {
        Ok(self.0.action(view.boundary))
    }
}

fn policy(
    group: Group,
    name: &str,
    port: u16,
    plan: Plan,
    prior: &[Episode],
) -> Result<Box<dyn Policy + Send>, String> {
    let mut chat = match group {
        Group::Baseline => {
            return Ok(match name {
                "learner" => Box::new(Research(plan)),
                "probe" => Box::new(Probe::default()),
                "idle" => Box::new(Constant(0)),
                _ => return Err("unknown baseline".into()),
            })
        }
        Group::Local => arena_local_model::ollama(name, port, FRAMES as u32)?,
        Group::Cloud => arena_online_model::ollama(name, FRAMES as u32)?,
    };
    chat.remember(prior)?;
    Ok(Box::new(chat))
}

fn episode(trace: &Trace) -> Episode {
    let mut before = trace.initial();
    trace
        .frames()
        .iter()
        .map(|row| {
            let diff = before
                .ram
                .iter()
                .zip(row.after.ram.iter())
                .enumerate()
                .filter_map(|(i, (&a, &b))| (a != b).then_some([i, b as usize]))
                .collect();
            before = &row.after;
            (row.buttons, diff)
        })
        .collect()
}

fn trial(
    o: &Options,
    clock: &mut Clock,
    images: bool,
    start: Instant,
) -> Result<(Trace, Verdict, u64), String> {
    let mut pictures = Vec::new();
    let mut offset = None;
    let trace = capture_observed(
        Host::challenge(&o.host, o.id)?,
        FRAMES as u32,
        |view, png| {
            offset.get_or_insert_with(|| start.elapsed().as_micros() as u64);
            clock.act(view, png)
        },
        |host, _, _| {
            if !images {
                return Ok(None);
            }
            let png = display::encode(&host.video()?)?;
            pictures.push(png.clone());
            Ok(Some(png))
        },
    )?;
    let rerun = capture_observed(
        Host::challenge(&o.host, o.id)?,
        FRAMES as u32,
        |view, _| Ok(trace.frames()[view.boundary as usize].buttons),
        |host, _, row| {
            if images
                && display::encode(&host.video()?)? != pictures[row.after.boundary as usize - 1]
            {
                return Err(format!(
                    "video divergence at boundary {}",
                    row.after.boundary
                ));
            }
            Ok(None)
        },
    )?;
    let verified = trace
        .compare(&rerun)
        .map_err(|n| format!("replay diverged at boundary {n}"))?;
    let verdict = challenge(&verified, o.id);
    Ok((trace, verdict, offset.ok_or("empty episode")?))
}

fn compete(o: &Options, index: usize, board: &mut Board) -> Result<Value, String> {
    let (group, name) = &o.players[index];
    let mut lab = Lab::default();
    let mut prior = Vec::new();
    let mut attempts = Vec::new();
    let mut first_observation = None;
    let start = Instant::now();
    let is_learner = *group == Group::Baseline && name == "learner";
    for round in 1..=o.rounds {
        let plan = lab.plan();
        let mut player = policy(*group, name, o.port, plan, &prior)?;
        let mut clock = Clock::new(o.pace, move |view, png, last| {
            player.decide_applied(view, png, last)
        });
        let (trace, verdict, offset) =
            trial(o, &mut clock, o.vision && *group != Group::Baseline, start)?;
        let offset = offset - *first_observation.get_or_insert(offset);
        let metrics = clock.metrics();
        drop(clock);
        let finish = match verdict {
            Verdict::Cleared { boundary, .. } => Some(boundary),
            Verdict::Unfinished => None,
            _ => return Err("unranked challenge".into()),
        };
        if is_learner {
            lab.learn(
                trace.initial(),
                trace.frames().iter().map(|row| (row.buttons, &row.after)),
            )?;
        }
        let history = episode(&trace);
        let file_name = format!("entry-{}-round-{round}.rae", index + 1);
        if let Some(dir) = &o.out {
            let file = File::create_new(dir.join(&file_name)).map_err(|e| e.to_string())?;
            trace.write(file).map_err(|e| e.to_string())?;
        }
        board.record(*group, name, offset, verdict)?;
        let effects:Vec<_>=lab.effects().iter().map(|e|json!({
            "button":e.button,"offset":e.offset,"increment":e.increment,"samples":e.repetitions
        })).collect();
        let elapsed = trace.frames().last().unwrap().elapsed_us;
        let clear_us = finish.map(|f| trace.frames()[f as usize - 1].elapsed_us);
        attempts.push(json!({
            "round":round,"verified_frames":FRAMES,"finish":finish,"elapsed_us":elapsed,
            "clear_us":clear_us,"offset_us":offset,"requests":metrics.requests,"misses":metrics.misses,
            "plan":if is_learner{Some(format!("{plan:?}"))}else{None},
            "effects":effects,"history":history,
            "trace":o.out.as_ref().map(|_|file_name)
        }));
        if *group != Group::Baseline {
            prior.push(history);
        }
    }
    Ok(json!({"group":format!("{group:?}"),"name":name,"attempts":attempts}))
}

fn recheck(host: &str, id: u8, file: &str) -> Result<(), String> {
    let trace = Trace::read(std::io::BufReader::new(
        File::open(file).map_err(|e| e.to_string())?,
    ))
    .map_err(|e| e.to_string())?;
    if trace.frames().len() != FRAMES {
        return Err("challenge budget mismatch".into());
    }
    let checked = verify(Host::challenge(host.as_ref(), id)?, &trace)?;
    let finish = match challenge(&checked, id) {
        Verdict::Cleared { boundary, .. } => Some(boundary),
        Verdict::Unfinished => None,
        _ => return Err("unranked challenge".into()),
    };
    println!(
        "{}",
        json!({"verified_frames":FRAMES,"challenge":id,"finish":finish})
    );
    Ok(())
}

fn report_html(report: &Value) -> String {
    let safe = report.to_string().replace('<', "\\u003c");
    include_str!("report.html").replacen("__REPORT__", &safe, 1)
}

#[test]
fn a_model_name_cannot_close_the_payload() {
    let page = report_html(&json!({"name":"</script><script>alert(0)</script>"}));
    assert!(!page.contains("<script>alert(0)"));
}

fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if let [host, flag, id, check, file] = args.as_slice() {
        if flag == "--challenge" && check == "--verify" {
            return recheck(host, id.parse().map_err(|_| "invalid challenge id")?, file);
        }
    }
    let o = options::parse(args.into_iter())?;
    if let Some(dir) = &o.out {
        std::fs::create_dir(dir).map_err(|e| format!("choose a new output directory: {e}"))?;
    }
    let mut board = Board::default();
    let mut players = Vec::new();
    for index in 0..o.players.len() {
        players.push(compete(&o, index, &mut board)?);
    }
    let mut tables = Vec::new();
    for group in [Group::Baseline, Group::Local, Group::Cloud] {
        for metric in [Metric::FirstClear, Metric::Shortest] {
            let rows: Vec<_> = board
                .standings(group, metric)
                .iter()
                .map(|row| {
                    json!({
                        "name":row.name,"place":row.place,"value":row.value
                    })
                })
                .collect();
            if !rows.is_empty() {
                tables.push(json!({"group":format!("{group:?}"),"metric":match metric{
                    Metric::FirstClear=>"first_clear_us",Metric::Shortest=>"shortest_frames"
                },"rows":rows}));
            }
        }
    }
    let report = json!({"format":"arena-league/1","challenge":o.id,"fps":o.pace.fps(),
        "model_vision":o.vision,"rounds":o.rounds,"frames":FRAMES,"players":players,"tables":tables});
    if let Some(dir) = &o.out {
        let mut file = File::create_new(dir.join("report.json")).map_err(|e| e.to_string())?;
        writeln!(file, "{report}").map_err(|e| e.to_string())?;
        let mut page = File::create_new(dir.join("report.html")).map_err(|e| e.to_string())?;
        page.write_all(report_html(&report).as_bytes())
            .map_err(|e| e.to_string())?;
    }
    println!("{report}");
    Ok(())
}
