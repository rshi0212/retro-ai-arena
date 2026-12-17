//! Runner v1. Use only pad input, never patch the game or its save.
//! Freeze all actions before the first referee read.
use arena_training::{
    axis::Model,
    leap::{head, runner, Contact, Curves},
};
use rae_nes::{ines::load_volatile, Nes};
use serde_json::{json, Value};
use std::{env, fs, thread};

const LIMIT: usize = 1920;
const PILOTS: [u16; 2] = [0x5a6f, 0x1111];
const SPARSE: [usize; 8] = [0, 4, 8, 12, 16, 20, 23, 48];
const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn cold(image: &[u8]) -> Nes {
    Nes::cold(load_volatile(image).unwrap())
}

fn picture(v: &[u8]) -> String {
    v.iter().map(|&p| ABC[p as usize] as char).collect()
}

fn press(keys: &mut Vec<u8>, key: u8) {
    keys.extend([key, key, 0, 0]);
}

fn menu(seed: u16) -> Vec<u8> {
    let mut keys = vec![0; 180];
    press(&mut keys, 32);
    press(&mut keys, 1);
    keys.extend([0; 108]);
    for shift in [12, 8, 4, 0] {
        press(&mut keys, 128);
        let digit = (seed >> shift) & 15;
        for _ in 0..digit.min(16 - digit) {
            press(&mut keys, if digit > 8 { 32 } else { 16 });
        }
    }
    press(&mut keys, 128);
    press(&mut keys, 1);
    keys.extend([0; 158]);
    keys.extend([8; 4]);
    keys.extend([0; 103]);
    keys
}

fn start(image: &[u8], keys: &[u8]) -> (Nes, Vec<u8>) {
    let mut n = cold(image);
    let (&last, prefix) = keys.split_last().unwrap();
    for &key in prefix {
        n.frame_with_pads(key, 0).unwrap();
    }
    let view = n.frame_with_scanlines(last, 0).unwrap();
    (n, view)
}

fn learn(image: &[u8]) -> [Curves; 3] {
    let keys = menu(PILOTS[0]);
    let (root, view) = start(image, &keys);
    let mut traces = vec![];
    for h in (0..=23).chain([48]) {
        let mut n = root.clone();
        let mut ys = vec![head(&view).unwrap()];
        let mut photos = vec![picture(&view)];
        for t in 0..48 {
            let v = n.frame_with_scanlines(u8::from(t < h), 0).unwrap();
            ys.push(head(&v).unwrap());
            photos.push(picture(&v));
        }
        let mut replay = cold(image);
        for key in keys.iter().copied().chain((0..48).map(|t| u8::from(t < h))) {
            replay.frame_with_pads(key, 0).unwrap();
        }
        assert!(replay == n);
        println!("{}", json!({"hold":h,"photos":photos}));
        traces.push((h, ys));
    }
    let model = Model::fit(traces.clone()).unwrap();
    println!(
        "{}",
        json!({"probes":traces,"latency":model.latency(),"limit":LIMIT})
    );
    let sparse = Model::fit(
        traces
            .into_iter()
            .filter(|(h, _)| SPARSE.contains(h))
            .collect(),
    )
    .unwrap();
    [
        Curves::learn(&sparse, 23, 46, false).unwrap(),
        Curves::learn(&sparse, 23, 46, true).unwrap(),
        Curves::learn(&model, 23, 46, true).unwrap(),
    ]
}

fn judge(image: &[u8], prefix: &[u8], inputs: &[u8], end: &Nes) -> (usize, Vec<usize>, Vec<u8>) {
    let mut replay = cold(image);
    for &key in prefix {
        replay.frame_with_pads(key, 0).unwrap();
    }
    assert_eq!((replay.ram()[62], replay.ram()[39]), (2, 32));
    let mut death = 0;
    let mut scores = vec![];
    let mut cells = vec![];
    for t in 0..=inputs.len() {
        if t != 0 {
            replay.frame_with_pads(inputs[t - 1], 0).unwrap();
        }
        if death != 0 {
            continue;
        }
        let m = replay.ram();
        assert!(matches!(m[62], 2 | 3));
        if m[62] == 3 {
            death = t;
        }
        if t % 8 == 0 || death != 0 {
            let score = m[93..97].iter().fold(0, |s, &b| s * 100 + b as usize);
            scores.push(score);
            // Right column of the collision cache, sampled on column entry.
            cells.push(if m[50] != 0 {
                31
            } else if m[51] != 0 {
                15
            } else if m[53] >= 8 {
                3
            } else {
                0
            });
        }
    }
    assert!(*end == replay);
    assert!(death != 0 || inputs.len() == LIMIT);
    (death, scores, cells)
}

fn play(image: &[u8], seed: u16, policy: &str, curves: &[Curves; 3]) -> Value {
    let prefix = menu(seed);
    let (mut n, mut v) = start(image, &prefix);
    let mut inputs = vec![];
    let mut decisions = vec![];
    let mut samples = vec![];
    let mut pictures = vec![];
    let (mut next, mut start, mut stop, mut ready) = (0, 0, 0, 0usize);
    for t in (0..=LIMIT).step_by(8) {
        let Some(contacts) = runner(&v) else { break };
        let found = t < LIMIT && t >= next && !contacts.is_empty();
        if found {
            // No new obstacle spawns within the following five columns.
            next = t + 48;
            let heights: Vec<_> = contacts.iter().map(|c| c.height).collect();
            let (wait, hold, spare) = match policy {
                "Idle" | "Hold" => (0, 0, 0),
                // Hardest contact at each offset observed on the two pilot courses.
                "Fixed" => {
                    let worst = [
                        Contact {
                            first: 24,
                            last: 47,
                            height: 31,
                        },
                        Contact {
                            first: 40,
                            last: 55,
                            height: 3,
                        },
                    ];
                    let p = curves[2].plan(&worst, 0, 2).unwrap();
                    (p.wait, p.hold, p.spare)
                }
                "Stop" | "Sparse" | "Measured" | "Leap" => {
                    let plan = curves[match policy {
                        "Stop" => 0,
                        "Sparse" | "Measured" => 1,
                        _ => 2,
                    }]
                    .plan_with(&contacts, ready.saturating_sub(t), 2, |h| {
                        policy != "Measured" || SPARSE.contains(&h)
                    })
                    .unwrap_or_else(|| {
                        panic!("no jump on {seed:04X} {policy} {t} {ready} {heights:?}")
                    });
                    (plan.wait, plan.hold, plan.spare)
                }
                _ => unreachable!(),
            };
            start = t + wait;
            stop = start + hold;
            ready = stop + hold + 1;
            decisions.push(json!([t, heights, wait, hold, spare]));
        }
        if found || t % 64 == 0 || PILOTS.contains(&seed) || seed == 0x6517 {
            samples.push(t);
            pictures.push(picture(&v));
        }
        if t == LIMIT {
            break;
        }
        for i in t..t + 8 {
            let key = u8::from(policy == "Hold" || (start..stop).contains(&i));
            inputs.push(key);
            if i % 8 == 7 {
                v = n.frame_with_scanlines(key, 0).unwrap();
            } else {
                n.frame_with_pads(key, 0).unwrap();
            }
        }
    }
    let (death, scores, cells) = judge(image, &prefix, &inputs, &n);
    let duration = if death > 0 { death } else { LIMIT };
    let held = inputs[..duration].iter().filter(|&&k| k == 1).count();
    json!({"seed":format!("{seed:04X}"),"policy":policy,"menu":prefix,"decisions":decisions,
        "inputs":inputs,"duration":duration,"held":held,"death":death,"score":scores.last().unwrap(),
        "scores":scores,"cells":cells,"samples":samples,"pictures":pictures})
}

fn main() {
    let image = fs::read(env::var("LEAP_ROM").unwrap()).unwrap();
    let curves = learn(&image);
    let seeds: Vec<_> = PILOTS
        .into_iter()
        .chain((33..=64).map(|i| 0x9e37u16.wrapping_mul(i)))
        .collect();
    for chunk in seeds.chunks(4) {
        thread::scope(|scope| {
            let jobs: Vec<_> = chunk
                .iter()
                .map(|seed| {
                    scope.spawn(|| {
                        [
                            "Idle", "Hold", "Stop", "Sparse", "Fixed", "Measured", "Leap",
                        ]
                        .map(|p| play(&image, *seed, p, &curves))
                    })
                })
                .collect();
            for job in jobs {
                for row in job.join().unwrap() {
                    println!("{row}");
                }
            }
        });
    }
}
