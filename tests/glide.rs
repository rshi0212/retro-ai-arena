//! Freeze all input before the referee reads a single byte of RAM.
use arena_training::{
    drift::{Flappy, Policy},
    glide::{learn_climb, Model, Pilot, TRIALS},
};
use rae_nes::{load, Nes};
use serde_json::{json, Value};
use std::{env, fs, thread};

const DEV: [usize; 9] = [0, 1, 7, 12, 24, 48, 3, 19, 53];
const LIMIT: usize = 2400;
const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn boot(image: &[u8], delay: usize) -> Nes {
    let mut n = Nes::cold(load(image).unwrap());
    for i in 0..184 + delay {
        frame(&mut n, if i >= 180 + delay { 8 } else { 0 });
    }
    n
}

fn frame(n: &mut Nes, k: u8) {
    n.frame_with_pads(k, 0).unwrap();
}

fn probe(image: &[u8], delay: usize) -> Model {
    let mut n = boot(image, delay);
    let mut f = Flappy::default();
    let mut rows = vec![];
    for t in (0..=144).step_by(2) {
        rows.push(f.observe(&n.video(), Policy::Idle).unwrap().player.1);
        if t < 144 {
            frame(&mut n, u8::from(t == 60));
            frame(&mut n, 0);
        }
    }
    let model = Model::fit(&rows, 30).unwrap();
    let mut replay = boot(image, delay);
    for t in 0..144 {
        frame(&mut replay, u8::from(t == 60));
    }
    assert!(n == replay && replay.ram()[7] == 0);
    println!(
        "{}",
        json!({"kind":"probe","delay":delay,"rows":rows,"tap":60,"model":model.parameters()})
    );
    model
}

struct ResultRow {
    data: Value,
    duration: u16,
}

fn play(
    image: &[u8],
    delay: usize,
    name: &str,
    models: &[Model],
    climb: u8,
    show: bool,
) -> ResultRow {
    let mut n = boot(image, delay);
    let mut camera = Flappy::default();
    let mut pilot = Pilot::new(models, climb).unwrap();
    let mut taps = vec![];
    let mut observed = vec![];
    let mut predicted = vec![];
    let mut targets = vec![];
    let drift = name == "Drift";
    for t in (0..LIMIT).step_by(2) {
        let decision = camera.observe(
            &n.video(),
            if drift {
                Policy::Predictive
            } else {
                Policy::Idle
            },
        );
        let mut press = false;
        let mut forecast = None;
        if let Some(d) = &decision {
            if drift {
                press = d.key == 1;
            } else if let Some((key, y)) = pilot.step(d.player.1, d.target) {
                press = key;
                forecast = Some(y);
            }
        }
        observed.push(decision.as_ref().map(|d| d.player.1));
        targets.push(decision.as_ref().map(|d| d.target));
        predicted.push(forecast);
        if press {
            taps.push(t);
        }
        frame(&mut n, u8::from(press));
        frame(&mut n, 0);
    }

    let mut replay = boot(image, delay);
    let mut end = None;
    let mut scores = vec![];
    let mut pictures = vec![];
    let mut samples = vec![];
    let interval = if matches!(delay, 19 | 24) {
        12
    } else if delay < 64 {
        48
    } else {
        64
    };
    for t in 0..LIMIT {
        if show && end.is_none() && t % interval == 0 {
            samples.push(json!({"t":t,"target":targets[t/2]}));
            pictures.push(
                replay
                    .video()
                    .into_iter()
                    .map(|v| ABC[v as usize] as char)
                    .collect::<String>(),
            );
        }
        frame(&mut replay, u8::from(taps.binary_search(&t).is_ok()));
        if end.is_some() {
            continue;
        }
        let m = replay.ram();
        assert!(m[15] == 1 && m[7] <= 1 && m[0x211] < 10 && m[0x215] < 10);
        let score = usize::from(m[0x211]) * 10 + usize::from(m[0x215]);
        if score > scores.len() {
            scores.push(t + 1);
        }
        assert_eq!(score, scores.len());
        if m[7] == 1 {
            end = Some(t + 1);
        }
    }
    assert!(n == replay, "cold replay diverged");
    let duration = end.unwrap_or(LIMIT);
    observed.truncate(duration.div_ceil(2));
    predicted.truncate(observed.len() - 1);
    assert!(observed.iter().all(Option::is_some));
    let selected = (!drift).then(|| pilot.selected().unwrap().parameters());
    let data = json!({"kind":"flight","policy":name,"delay":delay,"climb":climb,"model":selected,
        "end":end,"scores":scores,"taps":taps,"observed":observed,"predicted":predicted,
        "samples":samples,"pictures":pictures});
    ResultRow {
        data,
        duration: duration as u16,
    }
}

// Bound concurrent emulators. Emit in input order even if threads finish out of order.
fn batch<T: Send>(delays: &[usize], f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let mut rows = vec![];
    for chunk in delays.chunks(4) {
        thread::scope(|s| {
            let f = &f;
            let tasks: Vec<_> = chunk.iter().map(|&d| s.spawn(move || f(d))).collect();
            for task in tasks {
                rows.push(task.join().unwrap());
            }
        });
    }
    rows
}

fn main() {
    let image = fs::read(env::var("GLIDE_ROM").unwrap()).unwrap();
    let models = [0, 1].map(|delay| probe(&image, delay));
    let mean = [models[0].mean(models[1])];
    // Use only the nine old starts to select the recovery rule.
    let trials = batch(&DEV, |delay| {
        TRIALS.map(|rule| play(&image, delay, "Trial", &models, rule, false))
    });
    let durations: Vec<_> = trials
        .iter()
        .map(|a| a.each_ref().map(|r| r.duration))
        .collect();
    let climb = learn_climb(&durations, LIMIT as u16).unwrap();
    for row in trials {
        for r in row {
            println!("{}", r.data);
        }
    }
    eprintln!("training survival {durations:?} selected {climb}");
    println!(
        "{}",
        json!({"kind":"selection","climb":climb,"dev":DEV,"rules":TRIALS,"limit":LIMIT})
    );
    let delays: Vec<_> = DEV.into_iter().chain(64..128).collect();
    for group in delays.chunks(4) {
        for runs in batch(group, |delay| {
            [
                play(&image, delay, "Drift", &models, 0, true),
                play(&image, delay, "Mean", &mean, climb, true),
                play(&image, delay, "Fitted", &models, 0, true),
                play(&image, delay, "Glide", &models, climb, true),
            ]
        }) {
            eprintln!(
                "delay {} {:?}",
                runs[0].data["delay"],
                runs.each_ref().map(|r| r.duration)
            );
            for r in runs {
                println!("{}", r.data);
            }
        }
    }
}
