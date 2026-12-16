//! Play both ports from video only, then cold-replay the locked inputs for scoring.
use arena_training::rally::{scout, Coach, Court, Policy};
use rae_nes::{load, Nes};
use serde_json::{json, Value};
use std::{env, fs, path::PathBuf};

const FRAMES: usize = 1500;
const WARMUP: usize = 304;
const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
#[derive(Clone, Copy)]
enum Game {
    Tennis,
    Pong,
}
impl Game {
    fn court(self) -> Court<'static> {
        match self {
            Self::Tennis => Court {
                strips: [(0, 7), (248, 255)],
                rows: (32, 224),
                rails: (36, 220),
                speed: 3,
                paddle_colors: &[18, 34, 50],
                ball_colors: &[0, 16, 48],
            },
            Self::Pong => Court {
                strips: [(10, 13), (242, 245)],
                rows: (16, 222),
                rails: (19, 218),
                speed: 4,
                paddle_colors: &[0, 16, 48],
                ball_colors: &[0, 16, 48],
            },
        }
    }
    fn boot(self, nes: &mut Nes) {
        for i in 0..WARMUP {
            let k = match i {
                166..=169 if matches!(self, Self::Pong) => 4,
                180..=183 => 8,
                _ => 0,
            };
            nes.frame_with_pads(k, 0).unwrap();
        }
    }
    // ROM-specific post-play judge. Never consulted during control.
    fn state(self, nes: &Nes) -> State {
        let m = nes.ram();
        match self {
            Self::Tennis => State {
                x: m[18],
                left: m[22] & 1 != 0,
                score: [m[23], m[24]],
            },
            Self::Pong => State {
                x: m[0x203],
                left: m[1] != 0,
                score: [m[4], m[5]],
            },
        }
    }
}
#[derive(Debug, Clone, Copy)]
struct State {
    x: u8,
    left: bool,
    score: [u8; 2],
}

fn changes(previous: &mut Vec<u8>, frame: Vec<u8>) -> Value {
    let mut segments = vec![];
    let mut i = 0;
    while i < frame.len() {
        if previous.get(i) == Some(&frame[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < frame.len() && previous.get(i) != Some(&frame[i]) {
            i += 1;
        }
        let pixels: String = frame[start..i]
            .iter()
            .map(|&v| ALPHABET[v as usize] as char)
            .collect();
        segments.push(json!([start, pixels]));
    }
    *previous = frame;
    Value::Array(segments)
}

fn play(
    game: Game,
    image: &[u8],
    policy: [Policy; 2],
    interval: usize,
    courts: [Court<'_>; 2],
    offset: u8,
) -> Value {
    let cold = || Nes::cold(load(image).unwrap());
    let mut live = cold();
    game.boot(&mut live);
    let mut coaches = [
        Coach::new(courts[0], policy[0]),
        Coach::new(courts[1], policy[1]),
    ];
    let mut inputs = vec![];
    let mut decisions = vec![];
    let mut checkpoints = vec![];
    let serve = if matches!(game, Game::Tennis) { 1 } else { 0 };
    for t in (0..FRAMES).step_by(interval) {
        let frame = video(&live, offset);
        let moves = [
            coaches[0].decide(&frame).unwrap()[0],
            coaches[1].decide(&frame).unwrap()[1],
        ];
        let view = courts[0].read(&frame).unwrap();
        checkpoints.push(frame);
        decisions.push(json!([
            t,
            view.ball,
            view.paddles,
            moves.map(|m| m.target),
            moves.map(|m| m.frames)
        ]));
        for i in 0..interval.min(FRAMES - t) {
            let pair = moves.map(|m| serve | m.button(i as u32));
            live.frame_with_pads(pair[0], pair[1]).unwrap();
            inputs.push(pair);
        }
    }
    let mut replay = cold();
    game.boot(&mut replay);
    let mut before = game.state(&replay);
    assert_eq!(before.score, [0, 0]);
    if matches!(game, Game::Pong) {
        assert_eq!(replay.ram()[24], 1, "Pong must use two-player mode");
    }
    let mut events = vec![];
    let mut returns = [0, 0];
    let mut pictures = vec![];
    let mut previous = vec![];
    let mut streak = 0;
    let mut longest = 0;
    for (t, &[p1, p2]) in inputs.iter().enumerate() {
        if t % interval == 0 {
            assert_eq!(checkpoints[t / interval], video(&replay, offset));
        }
        replay.frame_with_pads(p1, p2).unwrap();
        let after = game.state(&replay);
        if t < 360 && t % 4 == 3 {
            pictures.push(changes(&mut previous, video(&replay, offset)));
        }
        if after.score != before.score {
            let side = usize::from(after.score[0] != before.score[0]);
            assert_eq!(after.score[1 - side], before.score[1 - side] + 1);
            assert_eq!(after.score[side], before.score[side]);
            events.push(json!([t + 1, "miss", side, after.x]));
            streak = 0;
        } else if after.left != before.left {
            let side = usize::from(after.left);
            assert!(
                if side == 0 {
                    after.x < 24
                } else {
                    after.x > 230
                },
                "unexpected direction change: {before:?} {after:?}"
            );
            returns[side] += 1;
            streak += 1;
            longest = longest.max(streak);
            events.push(json!([t + 1, "return", side, after.x]));
        }
        before = after;
    }
    assert!(live == replay);
    eprintln!(
        "{policy:?} {interval} returns {returns:?} points {:?} longest {longest}",
        before.score
    );
    json!({"policy":policy.map(|p|format!("{p:?}")),"interval":interval,"score":before.score,"returns":returns,
           "longest":longest,"events":events,"inputs":inputs,"decisions":decisions,"pictures":pictures})
}

fn video(nes: &Nes, offset: u8) -> Vec<u8> {
    let mut v = nes.video();
    if offset != 0 {
        for c in &mut v {
            *c = (*c + offset) % 64;
        }
    }
    v
}

fn scout_runs(game: Game, name: &str, image: &[u8]) {
    let serve = u8::from(matches!(game, Game::Tennis));
    let mut reference = vec![];
    for offset in [0, 7] {
        let mut cost = 0;
        let mut samples = 0;
        let mut resets = 0;
        let mut pictures = vec![];
        let mut prev = vec![];
        let model = scout::learn(
            || {
                resets += 1;
                let mut n = Nes::cold(load(image).unwrap());
                game.boot(&mut n);
                n
            },
            |n, pair, capture| {
                cost += 1;
                n.frame_with_pads(pair[0], pair[1]).unwrap();
                Ok(if capture {
                    samples += 1;
                    let frame = video(n, offset);
                    if samples <= 25 {
                        pictures.push(changes(&mut prev, frame.clone()));
                    }
                    frame
                } else {
                    vec![]
                })
            },
            serve,
        )
        .unwrap();
        eprintln!("{name} {offset}: {model:?}");
        let learned = model.court();
        let manual = game.court();
        let params = json!({"strips":model.strips,"rows":model.rows,"rails":model.rails,"speed":model.speed,
            "paddles":model.paddle_colors,"ball":model.ball_colors,"track":model.track,"turns":model.turns,
            "cost":cost,"samples":samples,"resets":resets});
        println!(
            "{}",
            json!({"game":name,"offset":offset,"model":params,"pictures":pictures})
        );
        for (index, interval) in [4, 12, 24, 36].into_iter().enumerate() {
            for (mode, courts) in [
                ("auto", [learned, learned]),
                ("left", [learned, manual]),
                ("right", [manual, learned]),
            ] {
                let mut run = play(game, image, [Policy::Predict; 2], interval, courts, offset);
                if mode == "auto" {
                    if offset == 0 {
                        reference.push(run["inputs"].clone())
                    } else {
                        assert_eq!(reference[index], run["inputs"]);
                    }
                }
                run.as_object_mut().unwrap().remove("pictures");
                println!(
                    "{}",
                    json!({"game":name,"offset":offset,"mode":mode,"run":run})
                );
            }
        }
    }
}

fn main() {
    let dir = PathBuf::from(env::var("RALLY_DIR").unwrap());
    for (game, name) in [(Game::Tennis, "tennis"), (Game::Pong, "pong")] {
        let image = fs::read(dir.join(format!("{name}.nes"))).unwrap();
        eprintln!("{name}");
        if env::var_os("SCOUT_STUDY").is_some() {
            scout_runs(game, name, &image);
            continue;
        }
        for interval in [4, 12, 24, 36] {
            use Policy::*;
            for policy in [
                [Idle, Idle],
                [Follow, Follow],
                [Predict, Predict],
                [Predict, Follow],
                [Follow, Predict],
            ] {
                let run = play(game, &image, policy, interval, [game.court(); 2], 0);
                println!("{}", json!({"game":name,"run":run}));
            }
        }
    }
}
