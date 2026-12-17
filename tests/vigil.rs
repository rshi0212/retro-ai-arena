//! Fork from an unmodified checkpoint, freeze all inputs, then let a cold
//! referee check both the main run and every branch, including rejected ones.
use arena_training::{
    pace::{Driver, Gauge, Policy, LOOKAHEAD, STEP},
    vigil::{choose, nudge, responded, ship_y, Controls, Mode, Signal, CHECKS, NUDGE},
};
use rae_nes::{ines::load_volatile, load, Error, Nes};
use serde_json::{json, Value};
use std::{env, fs, path::PathBuf, thread};

const FRESH: [i32; 32] = [
    195, 199, 207, 211, 215, 219, 227, 231, 235, 239, 247, 251, 255, 259, 263, 267, 271, 275, 283,
    291, 295, 299, 303, 311, 315, 319, 323, 327, 331, 343, 347, 351,
];
const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const FLIGHT: usize = 2400;

#[derive(Clone, Copy)]
enum Game<'a> {
    Race(&'a Gauge),
    Galaxy,
}

impl Game<'_> {
    fn cold(self, bytes: &[u8]) -> Nes {
        match self {
            Self::Race(_) => Nes::cold_nrom_bus(load_volatile(bytes).unwrap()).unwrap(),
            Self::Galaxy => Nes::cold(load(bytes).unwrap()),
        }
    }
    fn prefix(self, case: i32) -> Vec<u8> {
        match self {
            Self::Race(_) => {
                let mut k = vec![0; 180 + case as usize];
                k.extend([8; 4]);
                k
            }
            Self::Galaxy => {
                // This ROM starts in play. A toggles asteroid generation.
                let mut k = vec![0; 180];
                k[119] = 1;
                k[135..135 + case.unsigned_abs() as usize].fill(if case < 0 { 16 } else { 32 });
                k
            }
        }
    }
    fn controls(self, boost: bool) -> Controls {
        match self {
            Self::Race(_) => Controls::Race { boost },
            Self::Galaxy => Controls::Ship,
        }
    }
    fn signal(self, v: &[u8]) -> Signal {
        match self {
            Self::Race(g) => {
                let hud = g.read(v).unwrap();
                Signal {
                    present: hud.marker.is_some(),
                    health: hud.hp,
                }
            }
            Self::Galaxy => Signal::ship(v).unwrap(),
        }
    }
    // Sparse, lossless mask for the indicator colour and the full two-digit crop.
    fn evidence(self, v: &[u8]) -> Value {
        let (left, right, rows, ink) = match self {
            Self::Race(_) => (8, 16, 24..210, 17),
            Self::Galaxy => (16, 32, 0..240, 40),
        };
        let mut mask = vec![];
        for y in rows {
            let bits = v[y * 256 + left..y * 256 + right]
                .iter()
                .fold(0u16, |m, &c| (m << 1) | u16::from(c == ink));
            if bits != 0 {
                mask.push((y, bits));
            }
        }
        let crop = match self {
            Self::Race(_) => (9..17)
                .map(|y| photo(&v[y * 256 + 216..y * 256 + 232]))
                .collect::<String>(),
            Self::Galaxy => String::new(),
        };
        json!([mask, crop])
    }
}

fn photo(v: &[u8]) -> String {
    v.iter().map(|&c| ABC[c as usize] as char).collect()
}
fn step(n: &mut Nes, keys: &[u8]) -> Result<(), Error> {
    for &key in keys {
        n.frame_with_pads(key, 0)?;
    }
    Ok(())
}

struct Turn {
    boost: bool,
    target: u8,
    index: usize,
    keys: [u8; STEP],
    trials: Vec<(u8, usize)>,
    images: Vec<Vec<Value>>,
}

fn decide(
    game: Game,
    n: &Nes,
    policy: &str,
    speed: &mut Driver,
    target: &mut u8,
    screen: &[u8],
) -> Turn {
    let mut images: Vec<Vec<Value>> = vec![];
    let mut branch = None;
    let mut advance = |offset: usize, keys: &[u8]| {
        if offset == 0 {
            branch = Some(n.clone());
            images.push(vec![]);
        }
        let fork = branch.as_mut().unwrap();
        step(fork, keys)?;
        let v = fork.video();
        images.last_mut().unwrap().push(game.evidence(&v));
        let mut signal = game.signal(&v);
        if policy == "Nudge" && offset + keys.len() == LOOKAHEAD && signal.present {
            let before = ship_y(&v).unwrap();
            step(fork, &nudge(before))?;
            let response = fork.video();
            images.last_mut().unwrap().push(game.evidence(&response));
            signal.present = responded(before, ship_y(&response));
        }
        Ok::<Signal, Error>(signal)
    };
    let (boost, active) = match game {
        Game::Race(g) => {
            let hud = g.read(screen).unwrap();
            let pace = speed
                .choose(hud, |plan| advance(0, plan).map(|s| s.health))
                .unwrap();
            if policy == "Pace" {
                return Turn {
                    boost: pace.boost,
                    target: hud.hp.unwrap_or(0),
                    index: pace.index(),
                    keys: pace.buttons(),
                    trials: pace
                        .trials
                        .iter()
                        .map(|hp| (hp.unwrap_or(0), LOOKAHEAD))
                        .collect(),
                    images,
                };
            }
            if let Some(hp @ 1..=5) = hud.hp {
                *target = hp;
            }
            (pace.boost, hud.marker.is_some_and(|y| y > 39))
        }
        Game::Galaxy => (false, policy != "Idle"),
    };
    let controls = game.controls(boost);
    if !active {
        let keys = controls.plan(0).unwrap()[..STEP].try_into().unwrap();
        return Turn {
            boost,
            target: *target,
            index: 0,
            keys,
            trials: vec![],
            images,
        };
    }
    let mode = if policy == "Last" {
        Mode::Last
    } else {
        Mode::Vigil
    };
    let pick = choose(controls, mode, *target, advance).unwrap();
    Turn {
        boost,
        target: *target,
        index: pick.index,
        keys: pick.keys,
        trials: pick.trials,
        images,
    }
}

struct Run {
    turns: Vec<Turn>,
    photos: Vec<String>,
    end: Nes,
}

fn play(game: Game, bytes: &[u8], prefix: &[u8], policy: &str) -> Run {
    let mut n = game.cold(bytes);
    step(&mut n, prefix).unwrap();
    let mut turns = vec![];
    let mut photos = vec![];
    let mut missed = 0;
    let mut target = match game {
        Game::Race(_) => 5,
        Game::Galaxy => 1,
    };
    let mut speed = Driver::new(if policy == "Pace" {
        Policy::Pace
    } else {
        Policy::Meter
    });
    loop {
        let t = turns.len() * STEP;
        let screen = n.video();
        photos.push(photo(&screen));
        if game.signal(&screen).present {
            missed = 0;
        } else {
            missed += 1;
        }
        let done = match game {
            Game::Galaxy => t >= FLIGHT || missed > 0,
            Game::Race(_) => t >= 6144 || (t >= 384 && missed >= 2),
        };
        if done {
            break;
        }
        let turn = decide(game, &n, policy, &mut speed, &mut target, &screen);
        step(&mut n, &turn.keys).unwrap();
        turns.push(turn);
    }
    Run {
        turns,
        photos,
        end: n,
    }
}

// Only the referee accesses RAM. The score and rank fields are unused in Galaxy.
fn row(game: Game, n: &Nes) -> [u32; 6] {
    let m = n.ram();
    match game {
        Game::Galaxy => [m[0] as u32, u32::from(m[0] == 1), 0, 0, 0, 0],
        Game::Race(_) => [
            m[806] as u32,
            m[814] as u32,
            m[844] as u32,
            m[845] as u32,
            m[846] as u32,
            u32::from_le_bytes(m[847..851].try_into().unwrap()),
        ],
    }
}

fn audit(game: Game, n: &Nes, turn: &Turn, policy: &str) -> Value {
    let controls = game.controls(turn.boost);
    assert_eq!(turn.keys, controls.plan(turn.index).unwrap()[..STEP]);
    assert_eq!(turn.images.len(), turn.trials.len());
    let mut probes = vec![];
    for (index, &(estimate, spent)) in turn.trials.iter().enumerate() {
        let mut fork = n.clone();
        let keys = controls.plan(index).unwrap();
        let crops = &turn.images[index];
        let checks = if matches!(policy, "Vigil" | "Nudge") {
            &CHECKS[..]
        } else {
            &CHECKS[2..]
        };
        let mut prev = 0;
        for (k, crop) in crops.iter().take(checks.len()).enumerate() {
            let next = checks[k];
            step(&mut fork, &keys[prev..next]).unwrap();
            assert_eq!(&game.evidence(&fork.video()), crop);
            prev = next;
        }
        assert_eq!(prev, spent);
        let at_stop = row(game, &fork);
        // Complete even shortened probes to compare all outcomes at the same horizon.
        step(&mut fork, &keys[spent..]).unwrap();
        let at_end = row(game, &fork);
        if crops.len() == 4 {
            assert!(policy == "Nudge" && spent == LOOKAHEAD);
            let before = ship_y(&fork.video()).unwrap();
            step(&mut fork, &nudge(before)).unwrap();
            assert_eq!(game.evidence(&fork.video()), crops[3]);
        }
        probes.push(json!([estimate, spent, crops, &at_stop[..2], &at_end[..2]]));
    }
    json!([turn.boost, turn.target, turn.index, probes])
}

fn study(game: Game, bytes: &[u8], case: i32, policy: &str) -> Value {
    let prefix = game.prefix(case);
    let run = play(game, bytes, &prefix, policy);
    let mut replay = game.cold(bytes);
    step(&mut replay, &prefix).unwrap();
    let race = matches!(game, Game::Race(_));
    if !race {
        assert_eq!((replay.ram()[0], replay.ram()[19]), (1, 1));
    }
    let mut decisions = vec![];
    let mut changes = vec![];
    let mut inputs = vec![];
    let mut previous = [0; 6];
    let mut end = None;
    for (i, turn) in run.turns.iter().enumerate() {
        assert!(photo(&replay.video()) == run.photos[i]);
        decisions.push(audit(game, &replay, turn, policy));
        for &key in &turn.keys {
            replay.frame_with_pads(key, 0).unwrap();
            inputs.push(key);
            let t = inputs.len();
            if end.is_some() || (race && t < STEP) {
                continue;
            }
            let current = row(game, &replay);
            if !race && current[0] == 1 {
                assert_eq!(replay.ram()[19], 1);
            }
            if current != previous {
                changes.push((t, current));
                previous = current;
            }
            if current[0] != 1 {
                end = Some(t);
            }
        }
    }
    assert!(photo(&replay.video()) == *run.photos.last().unwrap() && replay == run.end);
    if race {
        assert!(matches!(previous[0], 6..=8));
        if previous[0] == 6 {
            assert!(previous[1] > 0);
            assert_eq!(&previous[2..5], &[1, 3, 1]);
        }
    } else {
        // An asteroid tile may overwrite the play state through mirrored
        // RAM. Stop scoring on that first invalid frame, even with a visible ship.
        assert!(matches!(previous[0], 1 | 2 | 64));
        assert!(end.is_some() || inputs.len() == FLIGHT);
    }
    let duration = end.unwrap_or(FLIGHT);
    let checks = run
        .turns
        .iter()
        .flat_map(|t| &t.images)
        .filter(|imgs| imgs.len() == 4)
        .count();
    let cost: usize = run
        .turns
        .iter()
        .flat_map(|turn| &turn.trials)
        .map(|p| p.1)
        .sum::<usize>()
        + checks * NUDGE;
    let title = if race { "race" } else { "galaxy" };
    eprintln!("{title} {case} {policy} t{duration} {previous:?} {cost}");
    json!({"game":title,"case":case,"policy":policy,"cost":cost,"duration":duration,
 "changes":changes,"inputs":inputs,"decisions":decisions,"pictures":run.photos})
}

fn main() {
    let folder = PathBuf::from(env::var("VIGIL_DIR").unwrap());
    let race = fs::read(folder.join("race.nes")).unwrap();
    let galaxy = fs::read(folder.join("galaxy.nes")).unwrap();
    let gauge = Gauge(std::array::from_fn(|i| {
        let start = 16 + 32768 + 4096 + (16 + i) * 16;
        race[start..start + 8].try_into().unwrap()
    }));
    let mut work = vec![];
    for case in [143, 183].into_iter().chain(FRESH) {
        for p in ["Pace", "Last", "Vigil"] {
            work.push((Game::Race(&gauge), &race, case, p));
        }
    }
    for case in -16..16 {
        for p in ["Idle", "Last", "Vigil", "Nudge"] {
            work.push((Game::Galaxy, &galaxy, case, p));
        }
    }
    for batch in work.chunks(4) {
        thread::scope(|s| {
            let jobs: Vec<_> = batch
                .iter()
                .map(|&(game, bytes, case, p)| s.spawn(move || study(game, bytes, case, p)))
                .collect();
            for job in jobs {
                println!("{}", job.join().unwrap());
            }
        });
    }
}
