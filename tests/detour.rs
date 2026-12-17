//! Closed-loop Galaxy Patrol trials, optimal Tower of Hanoi play, and
//! simultaneous positioning and fire in Space Shooter.
use arena_training::{
    detour::{route, safe, Policy, Search},
    pace::STEP,
    vigil::{nudge, ship_y},
};
use rae_nes::{load, Error, Nes};
use serde_json::{json, Value};
use std::{env, fs, path::PathBuf, thread};

const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const LIMIT: usize = 2400;

fn photo(n: &Nes) -> String {
    n.video()
        .into_iter()
        .map(|p| ABC[p as usize] as char)
        .collect()
}
fn step(n: &mut Nes, keys: &[u8]) -> Result<(), Error> {
    for &k in keys {
        n.frame_with_pads(k, 0)?;
    }
    Ok(())
}

fn start(rom: &[u8], case: i32) -> Nes {
    let mut n = Nes::cold(load(rom).unwrap());
    let mut keys = [0; 180];
    keys[119] = 1;
    keys[135..135 + case.unsigned_abs() as usize].fill(if case < 0 { 16 } else { 32 });
    step(&mut n, &keys).unwrap();
    n
}

fn probe(root: &Nes, i: usize) -> Result<Vec<Option<u8>>, Error> {
    let mut f = root.clone();
    step(&mut f, &route(i).unwrap())?;
    let mut samples = vec![];
    for k in 0..3 {
        if k != 0 {
            step(&mut f, &[0; 12])?;
        }
        let visible = ship_y(&f.video());
        samples.push(visible);
        let Some(y) = visible else { break };
        if k == 2 {
            step(&mut f, &nudge(y))?;
            samples.push(ship_y(&f.video()));
        }
    }
    Ok(samples)
}

struct Event {
    depth: usize,
    first: usize,
    selected: Option<usize>,
    trials: Vec<Vec<Option<u8>>>,
}

fn flight(rom: &[u8], case: i32, policy: Policy) -> Value {
    let mut n = start(rom, case);
    let mut search = Search::new(policy);
    let mut log = vec![];
    let mut path = vec![];
    let mut checkpoints = vec![];
    while path.len() * STEP < LIMIT && ship_y(&n.video()).is_some() {
        let depth = path.len();
        let first = search.first();
        let mut trials = vec![];
        let selected = search
            .advance(|i| {
                let sample = probe(&n, i)?;
                let ok = safe(&sample);
                trials.push(sample);
                Ok::<_, Error>(ok)
            })
            .unwrap();
        if let Some(i) = selected {
            path.push(log.len());
            checkpoints.push(n.clone());
            step(&mut n, &route(i).unwrap()).unwrap();
        } else {
            path.pop().unwrap();
            n = checkpoints.pop().unwrap();
        }
        log.push(Event {
            depth,
            first,
            selected,
            trials,
        });
    }
    let inputs: Vec<_> = path
        .iter()
        .flat_map(|&j| route(log[j].selected.unwrap()).unwrap())
        .collect();

    // Freeze the entire history before replaying the tree and reading RAM.
    let mut replay = start(rom, case);
    let mut stack = vec![];
    let mut active = vec![];
    let mut events = vec![];
    let mut cost = 0;
    for (j, e) in log.iter().enumerate() {
        assert_eq!(e.depth, stack.len());
        for (k, trial) in e.trials.iter().enumerate() {
            assert_eq!(&probe(&replay, e.first + k).unwrap(), trial);
            cost += [0, 48, 60, 72, 76][trial.len()];
        }
        events.push(json!([e.depth, e.first, e.selected, e.trials]));
        if let Some(i) = e.selected {
            active.push(j);
            stack.push(replay.clone());
            step(&mut replay, &route(i).unwrap()).unwrap();
        } else {
            cost += STEP;
            active.pop().unwrap();
            replay = stack.pop().unwrap();
        }
    }
    assert!(active == path && replay == n);

    let mut judge = start(rom, case);
    assert_eq!((judge.ram()[0], judge.ram()[19]), (1, 1));
    let mut pictures = vec![photo(&judge)];
    let mut end = None;
    for (i, &k) in inputs.iter().enumerate() {
        judge.frame_with_pads(k, 0).unwrap();
        if (i + 1) % STEP == 0 {
            pictures.push(photo(&judge));
        }
        if end.is_none() {
            let m = judge.ram();
            if m[0] == 1 {
                assert_eq!(m[19], 1);
            } else {
                assert!(
                    matches!(m[0], 2 | 64),
                    "unexpected status {} at {case} {i}",
                    m[0]
                );
                end = Some((i + 1, m[0]));
            }
        }
    }
    assert!(judge == n);
    assert!(end.is_some() || inputs.len() == LIMIT);
    let (duration, state) = end.unwrap_or((LIMIT, 1));
    eprintln!(
        "flight {case} {policy:?} {duration} {state} {cost} {}",
        log.len() - path.len()
    );
    json!({"game":"galaxy","case":case,"policy":format!("{policy:?}"),"inputs":inputs,"path":path,
    "events":events,"pictures":pictures,"duration":duration,"state":state,"cost":cost})
}

fn hanoi(rom: &[u8]) {
    use arena_training::detour::{board, solve, transfer};
    use rae_nes::ines::load_volatile;
    let cold = || Nes::cold(load_volatile(rom).unwrap());
    let mut live = cold();
    step(&mut live, &[0; 180]).unwrap();
    let mut records = vec![];
    for level in 1..=8 {
        let mut keys = vec![8; 5];
        keys.extend([0; 32]);
        step(&mut live, &keys).unwrap();
        let pos = board(&live.video()).unwrap();
        assert_eq!(pos, vec![0; level]);
        let actions = solve(&pos).unwrap();
        let mut pics = vec![photo(&live)];
        let mut times = vec![keys.len()];
        let mut cursor = 0;
        for &action in &actions {
            let pads = transfer(cursor, action);
            step(&mut live, &pads).unwrap();
            keys.extend(pads);
            cursor = action.to;
            times.push(keys.len());
            pics.push(photo(&live));
        }
        keys.extend([0; 22]);
        step(&mut live, &[0; 22]).unwrap();
        pics.push(photo(&live));
        times.push(keys.len());
        records.push((keys, actions, times, pics));
    }

    // Check the complete campaign from reset, including the transitions between levels.
    let mut replay = cold();
    step(&mut replay, &[0; 180]).unwrap();
    for (idx, (keys, actions, times, pics)) in records.into_iter().enumerate() {
        let level = idx + 1;
        assert_eq!(actions.len(), (1 << level) - 1);
        let mut towers = [vec![], vec![], vec![]];
        towers[0] = (1..=level as u8).rev().collect();
        let mut a = vec![];
        let mut prev = 0;
        for (i, &t) in times.iter().enumerate() {
            step(&mut replay, &keys[prev..t]).unwrap();
            prev = t;
            assert!(photo(&replay) == pics[i]);
            if i > 0 && i <= actions.len() {
                let m = actions[i - 1];
                assert_eq!(towers[m.from as usize].pop(), Some(m.disk));
                let dest = &mut towers[m.to as usize];
                assert!(dest.last().is_none_or(|&disk| disk > m.disk));
                dest.push(m.disk);
                a.push([m.disk, m.from, m.to]);
            }
            let mem = &replay.ram()[820..856];
            let count = i.min(actions.len());
            assert_eq!(
                &mem[1..6],
                &[
                    level as u8,
                    3,
                    level as u8,
                    count as u8,
                    actions.len() as u8
                ]
            );
            for (peg, col) in towers.iter().enumerate() {
                assert_eq!(mem[30 + peg] as usize, col.len());
                assert_eq!(&mem[6 + 8 * peg..6 + 8 * peg + col.len()], col);
            }
            assert_eq!(mem[34], 0);
            assert_eq!(
                mem[0],
                if count < actions.len() {
                    1
                } else if level < 8 {
                    2
                } else {
                    4
                }
            );
        }
        assert_eq!(towers[2].len(), level);
        eprintln!("tower {level} {} {}", actions.len(), keys.len());
        println!(
            "{}",
            json!({"game":"hanoi","case":level,"policy":"BFS","inputs":keys,
        "moves":a,"pictures":pics,"times":times,"state":replay.ram()[820],"lives":replay.ram()[822]})
        );
    }
    assert!(live == replay);
}

fn shooting(rom: &[u8]) {
    use arena_training::detour::{sight, Aim};
    let cold = || Nes::cold(load(rom).unwrap());
    for (i, x) in [32, 48, 64, 80, 104, 120, 136, 152].into_iter().enumerate() {
        for (j, y) in [24, 40, 88, 104].into_iter().enumerate() {
            let goal = [x, y];
            for policy in [Aim::Serial, Aim::Diagonal, Aim::Combo] {
                let mut live = cold();
                step(&mut live, &[0; 180]).unwrap();
                let mut pics = vec![];
                let mut keys = vec![];
                let mut marks = vec![];
                loop {
                    let (pos, shot) = sight(&live.video()).unwrap();
                    pics.push(photo(&live));
                    marks.push((pos, shot));
                    if shot.is_some() {
                        break;
                    }
                    assert!(keys.len() < 140);
                    let k = policy.pad(pos, goal);
                    keys.push(k);
                    live.frame_with_pads(k, 0).unwrap();
                }
                let mut replay = cold();
                step(&mut replay, &[0; 180]).unwrap();
                for (t, &k) in keys.iter().enumerate() {
                    assert!(photo(&replay) == pics[t]);
                    let m = replay.ram();
                    assert_eq!([m[515], m[512]], marks[t].0);
                    assert_eq!(m[571], 0);
                    replay.frame_with_pads(k, 0).unwrap();
                }
                let m = replay.ram();
                assert!(photo(&replay) == *pics.last().unwrap() && replay == live);
                assert_eq!([m[515], m[512]], goal);
                assert_eq!(m[571], x);
                assert!(m[568] < y);
                eprintln!("shot {x} {y} {policy:?} {} {}", keys.len(), m[568]);
                println!(
                    "{}",
                    json!({"game":"shooter","case":i*4+j+1,"policy":format!("{policy:?}"),
                "goal":goal,"inputs":keys,"marks":marks,"pictures":pics,"missile":[m[571],m[568]]})
                );
            }
        }
    }
}

fn main() {
    let folder = PathBuf::from(env::var("DETOUR_DIR").unwrap());
    let rom = fs::read(folder.join("galaxy.nes")).unwrap();
    let mut work = vec![];
    for case in (-16..16).chain(-32..-16).chain(16..32) {
        for policy in [Policy::Nudge, Policy::Retry, Policy::Detour] {
            work.push((case, policy));
        }
    }
    for batch in work.chunks(4) {
        thread::scope(|s| {
            let jobs: Vec<_> = batch
                .iter()
                .map(|&(case, policy)| {
                    let bytes = &rom;
                    s.spawn(move || flight(bytes, case, policy))
                })
                .collect();
            for job in jobs {
                println!("{}", job.join().unwrap());
            }
        });
    }
    hanoi(&fs::read(folder.join("hanoi.nes")).unwrap());
    shooting(&fs::read(folder.join("shooter.nes")).unwrap());
}
