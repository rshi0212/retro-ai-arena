//! Run the visual policies first, then judge the frozen input streams.
use arena_training::drift::{Falling, Flappy, Policy};
use rae_nes::{load, Nes};
use serde_json::json;
use std::{env, fs, path::PathBuf, thread};

const WINDOW: usize = 2400;
const DELAYS: [usize; 9] = [0, 1, 7, 12, 24, 48, 3, 19, 53];
const COLORS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn play(image: &[u8], mode: &str, down: usize, delay: usize, policy: Policy) {
    let flight = mode == "flight";
    let stride = if flight { 2 } else { 4 };
    let mut keys = vec![0; 180 + delay];
    for _ in 0..down {
        keys.extend([32, 32, 32, 32, 0, 0, 0, 0]);
    }
    keys.extend([8; 4]);
    let origin = keys.len();
    let mut n = Nes::cold(load(image).unwrap());
    for &k in &keys {
        n.frame_with_pads(k, 0).unwrap();
    }
    let mut flappy = Flappy::default();
    let mut falling = Falling::default();
    let mut observations = vec![];
    for _ in (0..WINDOW).step_by(stride) {
        let video = n.video();
        let d = if flight {
            flappy.observe(&video, policy)
        } else {
            falling.observe(&video, policy)
        };
        let key = d.as_ref().map_or(0, |d| d.key);
        for i in 0..stride {
            let k = if flight && i > 0 { 0 } else { key };
            keys.push(k);
            n.frame_with_pads(k, 0).unwrap();
        }
        observations.push(d);
    }

    let mut replay = Nes::cold(load(image).unwrap());
    let mut score = 0;
    let mut lives = if flight { 1 } else { 3 };
    let mut events = vec![];
    let mut samples = vec![];
    let mut pictures = vec![];
    let mut end = None;
    let interval = if delay == 0 || (flight && delay == 24) {
        12
    } else {
        48
    };
    for (i, &key) in keys.iter().enumerate() {
        // A sample is the frame seen *before* deciding the next input.
        if i >= origin && end.is_none() && (i - origin) % interval == 0 {
            let t = i - origin;
            let d = &observations[t / stride];
            samples.push(json!({"t":t,"score":score,"lives":lives,
                "player":d.as_ref().map(|v|v.player),"target":d.as_ref().map(|v|v.target),
                "coin":d.as_ref().and_then(|v|v.coin),"obstacles":d.as_ref().map(|v|&v.obstacles)}));
            pictures.push(
                replay
                    .video()
                    .into_iter()
                    .map(|c| COLORS[c as usize] as char)
                    .collect::<String>(),
            );
        }
        replay.frame_with_pads(key, 0).unwrap();
        if i + 1 < origin || end.is_some() {
            continue;
        }
        let t = i + 1 - origin;
        let m = replay.ram();
        let (points, remaining, dead) = if flight {
            assert_eq!(m[15], 1);
            assert!(m[7] <= 1 && m[0x211] < 10 && m[0x215] < 10);
            (
                u16::from(m[0x211]) * 10 + u16::from(m[0x215]),
                1 - m[7],
                m[7] == 1,
            )
        } else {
            assert_eq!(usize::from(m[11]), down);
            assert!(matches!(m[0], 1 | 3));
            (u16::from_be_bytes([m[27], m[28]]), m[25], m[0] == 3)
        };
        assert!(points == score || points == score + 1);
        if (points, remaining) != (score, lives) {
            events.push([t, usize::from(points), usize::from(remaining)]);
            score = points;
            lives = remaining;
        }
        if dead {
            end = Some(t);
        }
    }
    assert!(n == replay, "cold replay diverged");
    let mut inputs: Vec<[usize; 2]> = vec![];
    for key in keys {
        if let Some(last) = inputs.last_mut().filter(|l| l[0] == key as usize) {
            last[1] += 1;
        } else {
            inputs.push([key as usize, 1]);
        }
    }
    let result = json!({"mode":mode,"delay":delay,"policy":format!("{policy:?}"),"origin":origin,
        "score":score,"lives":lives,"end":end,"window":WINDOW,"inputs":inputs,"events":events,
        "samples":samples,"pictures":pictures});
    eprintln!("{mode} {delay} {policy:?} {score} {lives} {end:?}");
    println!("{result}");
}

fn main() {
    let root = PathBuf::from(env::var("DRIFT_DIR").unwrap());
    thread::scope(|s| {
        for (down, mode) in ["day", "sunset", "night", "flight"].into_iter().enumerate() {
            let game = if mode == "flight" {
                "flappy"
            } else {
                "falling"
            };
            let data = fs::read(root.join(format!("{game}.nes"))).unwrap();
            s.spawn(move || {
                for delay in DELAYS {
                    for policy in [Policy::Idle, Policy::Reactive, Policy::Predictive] {
                        play(&data, mode, down % 3, delay, policy);
                    }
                }
            });
        }
    });
}
