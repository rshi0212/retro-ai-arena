//! Paired experiment. The learners receive pixel coordinates only. Commit
//! all plans before the referee enumerates the possible releases.
use arena_training::axis::{plan, Model};
use rae_nes::{ines::load_volatile, Nes};
use serde_json::{json, Value};
use std::{env, fs, path::Path};

const PROBES: [usize; 10] = [0, 1, 4, 8, 12, 16, 20, 24, 30, 36];
const DEADLINES: [usize; 5] = [12, 18, 24, 30, 36];
const CHECKS: [usize; 8] = [2, 5, 10, 13, 18, 21, 26, 33];
const TEST: [usize; 5] = [4, 6, 7, 9, 10];
const PILOT: [usize; 5] = [1, 2, 3, 5, 8];
const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

struct Lens {
    game: &'static str,
    keys: &'static [u8],
    warmup: usize,
    rect: [usize; 4],
    colors: &'static [u8],
    // games that move on x use a horizontal midpoint, others use y
    horizontal: bool,
}
impl Lens {
    fn read(&self, image: &[u8]) -> u8 {
        let [left, right, top, bottom] = self.rect;
        let (mut min, mut max) = (256, 0);
        for y in top..bottom {
            for x in left..right {
                if self.colors.contains(&image[y * 256 + x]) {
                    let pos = if self.horizontal { x } else { y };
                    min = min.min(pos);
                    max = max.max(pos);
                }
            }
        }
        assert!(
            min <= max && max - min < 36,
            "{} lost subject {min}..{max}",
            self.game
        );
        if self.game == "runner" {
            min as u8
        } else {
            ((min + max + 1) / 2) as u8
        }
    }
    fn boot(&self, rom: &[u8], delay: usize) -> Nes {
        let mut n = Nes::cold(load_volatile(rom).unwrap());
        for t in 0..184 + self.warmup + delay {
            let key = match t {
                166..=169 if self.game == "pong" => 4,
                180..=183 => 8,
                _ => 0,
            };
            n.frame_with_pads(key, 0).unwrap();
        }
        n
    }
    fn trace(&self, starts: &[Nes; 2], key: u8, hold: usize, show: bool) -> (Vec<u8>, Vec<String>) {
        // Separate cold boots, then fork both checkpoints for each duration.
        let [mut live, mut replay] = starts.clone();
        let mut pos = vec![self.read(&live.video())];
        let mut frames = vec![];
        for t in 1..=36 {
            let k = if t <= hold { key } else { 0 };
            live.frame_with_pads(k, 0).unwrap();
            replay.frame_with_pads(k, 0).unwrap();
            let video = live.video();
            pos.push(self.read(&video));
            if show && DEADLINES.contains(&t) && hold <= t {
                frames.push(video.into_iter().map(|v| ABC[v as usize] as char).collect());
            }
        }
        assert!(live == replay);
        (pos, frames)
    }
}

fn main() {
    let dir = env::var("AXIS_DIR").unwrap();
    let games = [
        Lens {
            game: "runner",
            keys: &[1],
            warmup: 104,
            rect: [14, 36, 12, 129],
            colors: &[48],
            horizontal: false,
        },
        Lens {
            game: "race",
            keys: &[64, 128],
            warmup: 120,
            rect: [40, 220, 200, 220],
            colors: &[49],
            horizontal: true,
        },
        Lens {
            game: "flappy",
            keys: &[1],
            warmup: 58,
            rect: [40, 100, 0, 208],
            colors: &[7],
            horizontal: false,
        },
        Lens {
            game: "falling",
            keys: &[64, 128],
            warmup: 60,
            rect: [0, 256, 48, 108],
            colors: &[8],
            horizontal: true,
        },
        Lens {
            game: "galaxy",
            keys: &[16, 32],
            warmup: 120,
            rect: [12, 32, 10, 230],
            colors: &[23, 40],
            horizontal: false,
        },
        Lens {
            game: "tennis",
            keys: &[16, 32],
            warmup: 120,
            rect: [0, 8, 32, 224],
            colors: &[18, 34, 50],
            horizontal: false,
        },
        Lens {
            game: "pong",
            keys: &[16, 32],
            warmup: 120,
            rect: [10, 14, 16, 222],
            colors: &[0, 16, 48],
            horizontal: false,
        },
    ];
    for lens in games {
        let rom = fs::read(Path::new(&dir).join(format!("{}.nes", lens.game))).unwrap();
        for &key in lens.keys {
            let boot = |d| std::array::from_fn(|_| lens.boot(&rom, d));
            let start = boot(0);
            let probes: Vec<_> = PROBES
                .iter()
                .map(|&h| (h, lens.trace(&start, key, h, false).0))
                .collect();
            let model = Model::fit(probes.clone()).unwrap();
            // Separate calibration set. No test trajectory exists yet.
            let checks = [1, 2].map(|delay| {
                let start = boot(delay);
                CHECKS.map(|h| (h, lens.trace(&start, key, h, false).0))
            });
            let mut forecasts = Vec::new();
            for t in DEADLINES {
                let mut f = model.forecast(t).unwrap();
                let original = f.errors;
                let first = f.selected().to_vec();
                let samples: Vec<_> = checks
                    .iter()
                    .flatten()
                    .filter(|(h, _)| *h < t)
                    .map(|(h, p)| (*h, i32::from(p[t]) - i32::from(p[0])))
                    .collect();
                f.calibrate(&samples).unwrap();
                let known: Vec<_> = PROBES.into_iter().filter(|&h| h < t).chain([t]).collect();
                let plans: Vec<Value> = (1..=5)
                    .map(|i| {
                        // Relative goals fixed from full-hold calibration, without
                        // inspecting the starting state or any test trajectories.
                        let goal = f.sustained[t] * i / 6;
                        let lookup = known
                            .iter()
                            .copied()
                            .min_by_key(|&h| f.release[h].abs_diff(goal))
                            .unwrap();
                        let holds = [
                            lookup,
                            plan(&f.sustained, goal).unwrap(),
                            plan(&f.release, goal).unwrap(),
                            plan(&first, goal).unwrap(),
                            plan(f.selected(), goal).unwrap(),
                        ];
                        json!([goal, holds])
                    })
                    .collect();
                forecasts.push(json!({"t":t,"sustained":f.sustained,"release":f.release,"loo":original,"errors":f.errors,"plans":plans}));
            }
            println!(
                "{}",
                json!({"game":lens.game,"key":key,"horizontal":lens.horizontal,"warmup":lens.warmup,"latency":model.latency(),"checks":checks,"probes":probes,"forecasts":forecasts})
            );
            for d in PILOT.into_iter().chain(TEST) {
                let start = boot(d);
                let mut paths = vec![];
                let mut screens = vec![];
                for h in 0..=36 {
                    let (pos, pictures) = lens.trace(&start, key, h, d == TEST[0]);
                    paths.push(pos);
                    screens.push(pictures);
                }
                println!("{}", json!({"delay":d,"paths":paths,"pictures":screens}));
            }
            eprintln!("{} {key} complete", lens.game);
        }
    }
}
