//! Visual Chase experiment. RAM is restricted to the independent cold replay.
use arena_training::maze::{read, Policy, Scene};
use rae_nes::{load, Nes};
use serde_json::json;
use std::{collections::BTreeSet, env, fs};

const BUDGET: usize = 1400;
const LIMIT: usize = 260;
const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn advance(n: &mut Nes, key: u8, frames: usize) {
    for i in 0..frames {
        n.frame_with_pads(if i < 4 { key } else { 0 }, 0).unwrap();
    }
}

struct Node {
    state: Nes,
    remaining: BTreeSet<usize>,
    visits: [u16; 240],
    options: Vec<(u8, usize)>,
}

impl Node {
    fn new(
        state: Nes,
        scene: Scene,
        mut remaining: BTreeSet<usize>,
        mut visits: [u16; 240],
        policy: Policy,
    ) -> Self {
        remaining.remove(&scene.player);
        visits[scene.player] += 1;
        let mut options = scene.choices(&remaining, &visits, policy);
        options.reverse();
        Self {
            state,
            remaining,
            visits,
            options,
        }
    }
}

struct Stage {
    inputs: Vec<u8>,
    attempts: usize,
    cleared: bool,
    state: Nes,
}

// Online controllers never clone, restore or inspect future states.
fn live(mut n: Nes, mut scene: Scene, policy: Policy) -> Stage {
    let mut remaining = scene.gems.clone();
    let mut inputs = vec![];
    let mut visits = [0; 240];
    let mut cleared = false;
    loop {
        remaining.remove(&scene.player);
        if remaining.is_empty() {
            cleared = true;
            break;
        }
        if inputs.len() == LIMIT {
            break;
        }
        visits[scene.player] += 1;
        let Some(&(key, destination)) = scene.choices(&remaining, &visits, policy).first() else {
            break;
        };
        inputs.push(key);
        advance(&mut n, key, 12);
        let Some(next) = read(&n.video()) else { break };
        if next.player != destination {
            break;
        }
        scene = next;
    }
    Stage {
        attempts: inputs.len(),
        inputs,
        cleared,
        state: n,
    }
}

// The offline comparison can try a different branch from a saved state.
fn search(n: Nes, scene: Scene) -> Stage {
    let policy = Policy::Avoid;
    let remaining = scene.gems.clone();
    let mut stack = vec![Node::new(n, scene, remaining, [0; 240], policy)];
    let mut inputs = vec![];
    let mut attempts = 0;
    let mut best = None;
    loop {
        let node = stack.last_mut().unwrap();
        if node.remaining.is_empty() {
            return Stage {
                inputs,
                attempts,
                cleared: true,
                state: stack.pop().unwrap().state,
            };
        }
        if best
            .as_ref()
            .is_none_or(|(count, _, _)| node.remaining.len() < *count)
        {
            best = Some((node.remaining.len(), inputs.clone(), node.state.clone()));
        }
        if attempts >= BUDGET {
            break;
        }
        if inputs.len() >= LIMIT || node.options.is_empty() {
            if inputs.is_empty() {
                break;
            }
            stack.pop();
            inputs.pop();
            continue;
        }
        let (key, destination) = node.options.pop().unwrap();
        let mut next = node.state.clone();
        advance(&mut next, key, 12);
        attempts += 1;
        let seen = read(&next.video());
        if seen
            .as_ref()
            .is_none_or(|s| s.player != destination || s.clearance(s.player) < 11)
        {
            continue;
        }
        let child = Node::new(
            next,
            seen.unwrap(),
            node.remaining.clone(),
            node.visits,
            policy,
        );
        inputs.push(key);
        stack.push(child);
    }
    let (_, inputs, state) = best.unwrap();
    Stage {
        inputs,
        attempts,
        cleared: false,
        state,
    }
}

struct Route {
    wait: usize,
    inputs: Vec<u8>,
    attempts: usize,
    cleared: bool,
    gems: usize,
}
fn boot(image: &[u8], delay: usize) -> Nes {
    let mut n = Nes::cold(load(image).unwrap());
    advance(&mut n, 0, 180);
    advance(&mut n, 8, 124);
    advance(&mut n, 8, 124 + delay);
    n
}

fn play(image: &[u8], policy: Option<Policy>, delay: usize) {
    let mut n = boot(image, 0);
    let initial = read(&n.video()).unwrap();
    advance(&mut n, 0, delay);
    let mut routes = vec![];
    for level in 1..=5 {
        let mut wait = 0;
        if level > 1 {
            while read(&n.video()).is_none() && wait < 300 {
                advance(&mut n, 0, 6);
                wait += 6;
            }
            advance(&mut n, 0, 54);
            wait += 54;
        }
        let mut scene = read(&n.video()).expect("no board");
        // An enemy can cover a gem while we wait to start.
        if level == 1 {
            scene.gems.extend(&initial.gems);
        }
        let gems = scene.gems.len();
        let stage = match policy {
            Some(p) => live(n, scene, p),
            None => search(n, scene),
        };
        n = stage.state;
        routes.push(Route {
            wait,
            inputs: stage.inputs,
            attempts: stage.attempts,
            cleared: stage.cleared,
            gems,
        });
        advance(&mut n, 0, 156);
        if !stage.cleared {
            break;
        }
    }
    let label = policy
        .map(|p| format!("{p:?}"))
        .unwrap_or_else(|| "Search".into());
    judge(image, delay, &label, routes, n);
}

fn picture(n: &Nes) -> String {
    n.video()
        .into_iter()
        .map(|c| ALPHABET[c as usize] as char)
        .collect()
}

// The entire route is fixed before the judge first reads RAM.
fn judge(image: &[u8], delay: usize, policy: &str, routes: Vec<Route>, final_state: Nes) {
    let mut n = boot(image, delay);
    let mut t = 428 + delay;
    let mut levels = vec![];
    for (level, r) in routes.into_iter().enumerate() {
        advance(&mut n, 0, r.wait);
        t += r.wait;
        let start = t;
        let mut records = vec![];
        let mut pictures = vec![];
        let mut pickups = vec![];
        let mut last = 0;
        for i in 0..=r.inputs.len() {
            let m = n.ram();
            assert_eq!(&m[0x82..0x86], &[r.gems as u8, m[0x83], level as u8, 4]);
            assert_eq!(m[0x83], last);
            let s = read(&n.video()).unwrap();
            let pos = (m[0x63] as usize) * 16 + m[0x5b] as usize;
            let key = r.inputs.get(i).copied().unwrap_or(0);
            records.push(json!([t, key, s.player, s.enemies, last, pos]));
            if delay == 0 {
                pictures.push(picture(&n));
            }
            if key != 0 {
                for j in 0..12 {
                    n.frame_with_pads(if j < 4 { key } else { 0 }, 0).unwrap();
                    t += 1;
                    let now = n.ram()[0x83];
                    if now != last {
                        assert_eq!(now, last + 1);
                        pickups.push(t);
                        last = now;
                    }
                }
            }
        }
        advance(&mut n, 0, 156);
        t += 156;
        let m = n.ram();
        eprintln!(
            "after {policy} {delay} {} gems {} steps {} attempts {} clear {} judge {:?}",
            level + 1,
            r.gems,
            r.inputs.len(),
            r.attempts,
            r.cleared,
            &m[0x82..0x89]
        );
        assert_eq!(m[0x84] as usize, level + usize::from(r.cleared));
        assert_eq!(m[0x88], u8::from(r.cleared));
        if r.cleared {
            assert_eq!(last as usize, r.gems);
            assert_eq!(m[0x85], 4);
        }
        levels.push(
            json!({"level":level+1,"start":start,"pickups":pickups,"records":records,"pictures":pictures,
   "attempts":r.attempts,"gems":r.gems,"cleared":r.cleared,"lives":m[0x85],"next":m[0x84]}),
        );
    }
    assert!(n == final_state);
    let ending = if delay == 0 && n.ram()[0x84] == 5 {
        advance(&mut n, 0, 60);
        Some(picture(&n))
    } else {
        None
    };
    println!(
        "{}",
        json!({"policy":policy,"delay":delay,"frames":t,"levels":levels,"ending":ending})
    );
}
fn main() {
    let image = fs::read(env::var("CHASE_ROM").unwrap()).unwrap();
    if let Some(path) = env::var_os("MAZE_PAD") {
        let pad = fs::read(path).unwrap();
        let mut n = Nes::cold(load(&image).unwrap());
        let mut cleared = 0;
        let mut total = 0;
        for &key in &pad {
            assert!(matches!(key, 0 | 8 | 16 | 32 | 64 | 128));
            n.frame_with_pads(key, 0).unwrap();
            let ram = n.ram();
            if ram[0x84] > cleared {
                assert_eq!(ram[0x84], cleared + 1);
                assert_eq!(ram[0x85], 4);
                assert_eq!(ram[0x88], 1);
                assert_eq!(ram[0x82], ram[0x83]);
                total += usize::from(ram[0x83]);
                cleared += 1;
            }
        }
        assert_eq!((cleared, total), (5, 257));
        assert_eq!(&n.ram()[0x84..0x86], &[5, 4]);
        println!(
            "Verified {} frames, {cleared} levels, {total} gems, no life lost",
            pad.len()
        );
        return;
    }
    for delay in [0, 12, 24] {
        for p in [
            Some(Policy::Nearest),
            Some(Policy::Avoid),
            Some(Policy::Corridor),
            None,
        ] {
            play(&image, p, delay)
        }
    }
}
