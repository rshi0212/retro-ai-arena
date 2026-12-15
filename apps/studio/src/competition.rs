//! Independent cold instances. Only verified inputs and observations can be reused.
use crate::options::{Options, Player};
use arena_agent::{Constant, Probe};
use arena_model::Policy;
use arena_protocol::Observation;
use arena_referee::challenge;
use arena_replay::Trace;
use arena_results::Verdict;
use arena_runtime::{clock::Clock, runner::capture_observed};
use arena_rust_emulator::{display, Host};
use arena_storage::records::Archive;
use arena_training::{
    vision::{align, measure, Reading, FIELDS},
    FRAMES,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc, Mutex,
};

pub type Feed = Arc<Mutex<Value>>;
type Episode = Vec<(u8, Vec<[usize; 2]>)>;

pub fn initial(o: &Options) -> Value {
    let players: Vec<_> = o
        .players
        .iter()
        .map(|p| {
            json!({"name":p.name,"group":p.group,"status":"queued",
        "frames":[],"memory":0,"finish":null,"bindings":{}})
        })
        .collect();
    json!({"format":"studio/1","challenge":o.id,"status":"ready","fps":o.pace.fps(),"vision":o.vision,
        "jobs":o.jobs,"players":players,"match":0,"limit":o.matches,"persistent":o.memory.is_some()})
}

fn delta(before: &Observation, after: &Observation) -> Vec<[usize; 2]> {
    before
        .ram
        .iter()
        .zip(after.ram.iter())
        .enumerate()
        .filter_map(|(i, (&a, &b))| (a != b).then_some([i, usize::from(b)]))
        .collect()
}

#[derive(Default)]
struct Tracker {
    x: Option<u8>,
    learned: Option<u8>,
    next: u8,
}
impl Tracker {
    fn learn(&mut self, reading: &Reading, action: u8) {
        if let (Some(a), Some(b)) = (self.x, reading.0[0]) {
            if b > a && action.count_ones() == 1 {
                self.learned = Some(action);
            }
        }
        self.x = reading.0[0];
    }
    fn act(&mut self, pixels: Option<&[u8]>, last: u8) -> u8 {
        if let Some(pixels) = pixels {
            self.learn(&measure(pixels), last);
        }
        if let Some(key) = self.learned {
            return key;
        }
        if self.x.is_none() {
            return 0;
        }
        let key = 1 << self.next;
        self.next = (self.next + 1) % 8;
        key
    }
}

fn history(
    o: &Options,
    entry: &Player,
) -> Result<(Option<Archive>, Vec<Episode>, Tracker), String> {
    let mut episodes = Vec::new();
    let mut tracker = Tracker::default();
    let Some(root) = &o.memory else {
        return Ok((None, episodes, tracker));
    };
    let endpoint = if entry.group == "Local" {
        o.local.to_string()
    } else {
        "default".into()
    };
    let vault = Archive::open(
        root,
        &[
            &o.id.to_string(),
            entry.group,
            &entry.name,
            &endpoint,
            &format!("{:?}", o.pace),
            if o.vision { "vision" } else { "ram" },
        ],
    )
    .map_err(|_| "archive unavailable")?;
    for bytes in vault.recent().map_err(|_| "archive read failed")? {
        let trace = Trace::read(bytes.as_slice()).map_err(|_| "invalid archive")?;
        if trace.frames().len() != FRAMES {
            return Err("wrong archive length".into());
        }
        let mut episode = vec![];
        tracker.x = None;
        let copy = capture_observed(
            Host::lab(&o.host, o.id)?,
            FRAMES as u32,
            |view, _| Ok(trace.frames()[view.boundary as usize].buttons),
            |host, before, row| {
                episode.push((row.buttons, delta(before, &row.after)));
                if entry.group == "Baseline" && entry.name == "tracker" {
                    tracker.learn(&measure(&host.video()?), row.buttons);
                }
                Ok(None)
            },
        )?;
        trace
            .compare(&copy)
            .map_err(|_| "archive replay diverged")?;
        episodes.push(episode);
    }
    tracker.x = None;
    Ok((Some(vault), episodes, tracker))
}

fn player(o: &Options, p: &Player, prior: &[Episode]) -> Result<Box<dyn Policy + Send>, String> {
    let mut chat = match p.group {
        "Baseline" => {
            return Ok(if p.name == "probe" {
                Box::new(Probe::default())
            } else {
                Box::new(Constant(0))
            })
        }
        "Local" => arena_local_model::ollama(&p.name, o.local, FRAMES as u32)?,
        "Cloud" => arena_online_model::ollama(&p.name, FRAMES as u32)?,
        _ => return Err("unknown group".into()),
    };
    chat.remember(prior)?;
    Ok(Box::new(chat))
}

fn run_player(o: &Options, index: usize, feed: &Feed) -> Result<(), String> {
    let entry = &o.players[index];
    feed.lock().unwrap()["players"][index]["status"] = json!("loading");
    let (archive, prior, mut tracker) = history(o, entry)?;
    let visual = entry.group == "Baseline" && entry.name == "tracker";
    let pictures = o.vision && entry.group != "Baseline";
    let mut policy = player(o, entry, &prior)?;
    let mut clock = Clock::new(o.pace, move |view, frame, last| {
        if visual {
            Ok(tracker.act(frame, last))
        } else {
            policy.decide_applied(view, frame, last)
        }
    });
    {
        let mut state = feed.lock().unwrap();
        let row = &mut state["players"][index];
        row["status"] = json!("playing");
        row["memory"] = json!(prior.len());
    }
    let mut video = Vec::new();
    let mut pcm = Vec::new();
    let mut readings = Vec::new();
    let trace = capture_observed(
        Host::lab(&o.host, o.id)?,
        FRAMES as u32,
        |view, frame| clock.act(view, frame),
        |host, before, row| {
            let pixels = host.video()?;
            let sound = host.audio()?;
            let reading = measure(&pixels);
            let png = display::encode(&pixels)?;
            let samples: Vec<u8> = sound.iter().flat_map(|s| s.to_le_bytes()).collect();
            let frame = json!({"n":row.after.boundary,"buttons":row.buttons,"us":row.elapsed_us,
                "values":reading.0,"diff":delta(before,&row.after),
                "png":STANDARD.encode(&png),"pcm":STANDARD.encode(&samples)});
            feed.lock().unwrap()["players"][index]["frames"]
                .as_array_mut()
                .unwrap()
                .push(frame);
            readings.push(reading);
            pcm.push(sound);
            video.push(pixels);
            Ok(if visual {
                Some(video.last().unwrap().clone())
            } else if pictures {
                Some(png)
            } else {
                None
            })
        },
    )?;
    feed.lock().unwrap()["players"][index]["status"] = json!("verifying");
    let replay = capture_observed(
        Host::lab(&o.host, o.id)?,
        FRAMES as u32,
        |view, _| Ok(trace.frames()[view.boundary as usize].buttons),
        |host, _, row| {
            let i = row.after.boundary as usize - 1;
            if host.video()? != video[i] || host.audio()? != pcm[i] {
                return Err(format!("audiovisual divergence at {}", i + 1));
            }
            Ok(None)
        },
    )?;
    let verified = trace
        .compare(&replay)
        .map_err(|n| format!("RAM divergence at {n}"))?;
    let finish = match challenge(&verified, o.id) {
        Verdict::Cleared { boundary, .. } => Some(boundary),
        Verdict::Unfinished => None,
        _ => return Err("unranked verdict".into()),
    };
    let views: Vec<_> = trace.frames().iter().map(|r| &r.after).collect();
    let mut bindings = json!({});
    for (name, matched) in FIELDS.into_iter().zip(align(&readings, &views)) {
        bindings[name] = json!(matched);
    }
    if let Some(db) = archive {
        let mut bytes = vec![];
        trace.write(&mut bytes).map_err(|_| "cannot encode trace")?;
        db.append(&bytes).map_err(|_| "cannot commit trace")?;
    }
    let mut state = feed.lock().unwrap();
    let result = &mut state["players"][index];
    result["bindings"] = bindings;
    result["status"] = json!("verified");
    result["finish"] = json!(finish);
    result["misses"] = json!(clock.metrics().misses);
    result["requests"] = json!(clock.metrics().requests);
    Ok(())
}

/// Each worker claims a slot once. Player order in the report is independent
/// of completion order. A failed provider does not erase verified peer results.
pub fn run(o: &Options, feed: &Feed) -> Result<(), String> {
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..o.jobs.min(o.players.len()) {
            scope.spawn(|| loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                if index >= o.players.len() {
                    break;
                }
                if let Err(err) = run_player(o, index, feed) {
                    eprintln!("entry {}: {err}", index + 1);
                    feed.lock().unwrap()["players"][index]["status"] = json!("failed");
                }
            });
        }
    });
    let mut state = feed.lock().unwrap();
    let failed = state["players"]
        .as_array()
        .unwrap()
        .iter()
        .any(|row| row["status"] != "verified");
    state["status"] = json!(if failed { "partial" } else { "verified" });
    if failed {
        Err("one or more trials failed".into())
    } else {
        Ok(())
    }
}
