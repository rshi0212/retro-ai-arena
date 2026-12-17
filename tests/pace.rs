//! EDGERACE. The policy gets screenshots and a checkpoint trial callback.
//! Only the cold referee reads game memory or attempted NROM writes.
use arena_training::pace::{Driver, Gauge, Policy, LOOKAHEAD, STEP};
use rae_nes::{ines::load_volatile, Error, Nes};
use serde_json::{json, Value};
use std::{env, fs, thread};

const PILOT: [usize; 8] = [0, 2, 6, 11, 17, 23, 31, 47];
// First 32 additional distinct on-screen rival columns after the pilot range.
const TEST: [usize; 32] = [
    51, 55, 59, 61, 63, 67, 71, 75, 87, 91, 95, 99, 107, 111, 115, 119, 123, 127, 131, 135, 139,
    143, 147, 151, 155, 159, 163, 171, 175, 179, 183, 187,
];
const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const LIMIT: usize = 128 * STEP;

fn cold(bytes: &[u8]) -> Nes {
    Nes::cold_nrom_bus(load_volatile(bytes).unwrap()).unwrap()
}

fn start(delay: usize) -> Vec<u8> {
    let mut keys = vec![0; 180 + delay];
    keys.extend([8; 4]);
    keys
}

fn picture(v: &[u8]) -> String {
    v.iter().map(|&p| ABC[p as usize] as char).collect()
}

// Repeat the five Axis failures with both bus policies and unchanged inputs.
fn regression(bytes: &[u8], delay: usize) -> Value {
    let mut keys = start(delay);
    keys.extend([0; 124]);
    keys.extend([64; 3]);
    keys.extend([0; 33]);
    let mut strict = Nes::cold(load_volatile(bytes).unwrap());
    let mut n = cold(bytes);
    let mut first = None;
    for (i, &key) in keys.iter().enumerate() {
        n.frame_with_pads(key, 0).unwrap();
        if first.is_none() {
            match strict.frame_with_pads(key, 0) {
                Ok(()) => {
                    assert!(n.nrom_writes().unwrap().is_empty());
                    assert_eq!(strict.ram(), n.ram());
                }
                Err(Error::Write(addr)) => {
                    let &(a, b) = n.nrom_writes().unwrap().first().unwrap();
                    assert_eq!(a, addr);
                    first = Some((i + 1, a, b));
                }
                other => panic!("unexpected strict result {other:?}"),
            }
        }
    }
    json!({"delay":delay,"first":first.unwrap(),"frames":keys.len()})
}

fn readout(n: &Nes) -> [u32; 6] {
    let m = n.ram();
    [
        m[806] as u32,
        m[844] as u32,
        m[845] as u32,
        m[846] as u32,
        m[814] as u32,
        u32::from_le_bytes(m[847..851].try_into().unwrap()),
    ]
}

fn replay(bytes: &[u8], delay: usize, inputs: &[u8], end: &Nes, photos: &[String]) -> Value {
    let mut n = cold(bytes);
    let mut finish = None;
    let mut writes = vec![];
    let mut changes = vec![];
    let mut previous = [0; 6];
    let prefix = start(delay);
    for (i, key) in prefix.iter().chain(inputs).enumerate() {
        n.frame_with_pads(*key, 0).unwrap();
        for &(address, value) in n.nrom_writes().unwrap() {
            writes.push((i + 1, address, value));
        }
        if i + 1 < prefix.len() {
            continue;
        }
        let t = i + 1 - prefix.len();
        if t % STEP == 0 {
            assert!(picture(&n.video()) == photos[t / STEP]);
        }
        if finish.is_some() || t < STEP {
            continue;
        }
        let row = readout(&n);
        if t == STEP {
            assert_eq!(&row[..5], &[1, 12, 0, 0, 5]);
        }
        if row != previous {
            changes.push((t, row));
            previous = row;
        }
        if row[0] != 1 {
            assert!(matches!(row[0], 6..=8));
            if row[0] == 6 {
                assert_eq!(&row[1..4], &[1, 3, 1]);
                assert!(row[4] > 0);
            }
            finish = Some(t);
        }
    }
    assert!(*end == n);
    let time = finish
        .unwrap_or_else(|| panic!("no decision at delay {delay} after {} frames", inputs.len()));
    json!({"time":time,"state":previous[0],"rank":previous[1],"laps":previous[2],"loop":previous[3],
        "hp":previous[4],"score":previous[5],"changes":changes,"writes":writes})
}

fn play(bytes: &[u8], gauge: &Gauge, delay: usize, policy: Policy) -> Value {
    let mut n = cold(bytes);
    for k in start(delay) {
        n.frame_with_pads(k, 0).unwrap();
    }
    let mut driver = Driver::new(policy);
    let mut inputs = vec![];
    let mut decisions = vec![];
    let mut photos = vec![];
    let mut missing = 0;
    let mut cost = 0;
    for t in (0..=LIMIT).step_by(STEP) {
        let screen = n.video();
        photos.push(picture(&screen));
        let hud = gauge.read(&screen).unwrap();
        if hud.marker.is_none() {
            missing += 1;
        } else {
            missing = 0;
        }
        if t == LIMIT || (t >= 384 && missing >= 2) {
            break;
        }
        let mut strips = Vec::new();
        let choice = driver
            .choose(hud, |plan| {
                let mut branch = n.clone();
                for &k in plan {
                    branch.frame_with_pads(k, 0)?;
                }
                let screen = branch.video();
                // Retain the actual two-digit crop, including obscured pixels.
                let strip: String = (9..17)
                    .map(|y| picture(&screen[256 * y + 216..256 * y + 232]))
                    .collect();
                strips.push(strip);
                Ok::<_, Error>(gauge.read(&screen).unwrap().hp)
            })
            .unwrap();
        let keys = choice.buttons();
        cost += choice.trials.len() * LOOKAHEAD;
        decisions.push(json!([
            hud.marker,
            hud.hp,
            choice.boost,
            choice.index(),
            choice.trials,
            strips
        ]));
        for k in keys {
            n.frame_with_pads(k, 0).unwrap();
        }
        inputs.extend(keys);
    }
    let judge = replay(bytes, delay, &inputs, &n, &photos);
    let group = if PILOT.contains(&delay) {
        "pilot"
    } else {
        "test"
    };
    json!({"policy":format!("{policy:?}"),"group":group,"delay":delay,"decisions":decisions,
        "inputs":inputs,"cost":cost,"judge":judge,"pictures":photos})
}

fn main() {
    let bytes = fs::read(env::var("PACE_ROM").unwrap()).unwrap();
    let gauge = Gauge(std::array::from_fn(|i| {
        let start = 16 + 32768 + 4096 + (16 + i) * 16;
        bytes[start..start + 8].try_into().unwrap()
    }));
    let audit = [11, 17, 23, 31, 47].map(|delay| regression(&bytes, delay));
    println!(
        "{}",
        json!({"audit":audit,"step":STEP,"lookahead":LOOKAHEAD,"limit":LIMIT})
    );
    let starts: Vec<_> = PILOT.into_iter().chain(TEST).collect();
    for chunk in starts.chunks(4) {
        thread::scope(|scope| {
            let jobs: Vec<_> = chunk
                .iter()
                .map(|delay| {
                    scope.spawn(|| {
                        [Policy::Cruise, Policy::Rush, Policy::Meter, Policy::Pace]
                            .map(|p| play(&bytes, &gauge, *delay, p))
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
