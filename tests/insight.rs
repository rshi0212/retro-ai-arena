use arena_training::insight::{choose, codes, compare, patch, solve, Clue, Code, Table, Turn};
use rae_nes::{load, Nes};
use serde_json::json;
use std::{env, fs, path::PathBuf};

struct Player {
    n: Nes,
    keys: Vec<[u8; 2]>,
}
impl Player {
    fn new(image: &[u8]) -> Self {
        Self {
            n: Nes::cold(load(image).unwrap()),
            keys: vec![],
        }
    }
    fn press(&mut self, key: u8, frames: usize) {
        self.pads([key, 0], frames)
    }
    fn pads(&mut self, pair: [u8; 2], frames: usize) {
        for i in 0..frames {
            let k = if i < 2 { pair } else { [0, 0] };
            self.n.frame_with_pads(k[0], k[1]).unwrap();
            self.keys.push(k);
        }
    }
    fn time(&self) -> usize {
        self.keys.len()
    }
    fn to(&mut self, cursor: &mut usize, slot: usize) {
        let (x, y) = (*cursor / 8, *cursor % 8);
        let (a, b) = (slot / 8, slot % 8);
        for _ in 0..x.abs_diff(a) {
            self.press(if a > x { 128 } else { 64 }, 5);
        }
        for _ in 0..y.abs_diff(b) {
            self.press(if b > y { 32 } else { 16 }, 5);
        }
        *cursor = slot;
    }
    fn flip(&mut self, cursor: &mut usize, slot: usize) -> [u8; 256] {
        self.to(cursor, slot);
        self.press(1, 14);
        self.to(cursor, if slot >= 64 { slot - 8 } else { slot + 8 });
        self.press(0, 8);
        patch(&self.n.video(), slot).unwrap()
    }
}
const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
fn picture(n: &Nes) -> String {
    n.video()
        .into_iter()
        .map(|c| ALPHABET[c as usize] as char)
        .collect()
}

// The controller's pad stream is immutable before the judge starts.
struct Replay<'a> {
    n: Nes,
    keys: &'a [[u8; 2]],
    time: usize,
}
impl<'a> Replay<'a> {
    fn new(image: &[u8], keys: &'a [[u8; 2]]) -> Self {
        Self {
            n: Nes::cold(load(image).unwrap()),
            keys,
            time: 0,
        }
    }
    fn until(&mut self, t: usize) {
        for &k in &self.keys[self.time..t] {
            self.n.frame_with_pads(k[0], k[1]).unwrap();
        }
        self.time = t;
    }
    fn finish(mut self, p: &Player) -> Vec<([u8; 2], usize)> {
        self.until(self.keys.len());
        assert!(self.n == p.n);
        let mut runs: Vec<([u8; 2], usize)> = vec![];
        for &k in self.keys {
            if let Some((last, duration)) = runs.last_mut() {
                if *last == k {
                    *duration += 1;
                    continue;
                }
            }
            runs.push((k, 1));
        }
        runs
    }
}

fn cards(image: &[u8], difficulty: usize, immediate: bool) {
    let mut p = Player::new(image);
    p.press(0, 180);
    p.press(32, 10);
    p.press(8, 124);
    for _ in 0..difficulty {
        p.press(32, 8);
    }
    p.press(8, 124);
    p.press(1, 60);
    let mut table = Table::read(&p.n.video()).unwrap();
    let size = table.remaining();
    let start = p.time();
    let mut cursor = 35;
    let mut turns = vec![];
    while table.remaining() > 0 {
        let (i, planned) = table.propose().unwrap();
        let a = p.flip(&mut cursor, i);
        let first = p.time();
        let j = if immediate {
            table.other(i, &a).or(planned)
        } else {
            planned
        }
        .unwrap();
        let b = p.flip(&mut cursor, j);
        let hit = table.record(i, a, j, b).unwrap();
        turns.push((first, p.time(), i, j, planned, hit));
        p.press(0, 98);
        assert!(turns.len() <= size);
    }
    let mut judge = Replay::new(image, &p.keys);
    judge.until(start);
    let mut score = 20 * (difficulty + 1);
    let mut left = size;
    let mut records = vec![];
    let mut screens = vec![];
    let initial = judge.n.ram();
    assert_eq!(initial[0x3f] as usize, difficulty);
    assert_eq!(initial[0x3a] as usize, score);
    assert_eq!(
        initial[0x301..0x349]
            .iter()
            .filter(|&&v| v & 128 != 0)
            .count(),
        size
    );
    for &(first, second, i, j, planned, hit) in &turns {
        judge.until(first);
        let a = judge.n.ram()[0x301 + i];
        assert_eq!(judge.n.ram()[0x58] as usize, i);
        screens.push(picture(&judge.n));
        judge.until(second);
        let m = judge.n.ram();
        assert_eq!([m[0x58] as usize, m[0x57] as usize], [i, j]);
        let b = m[0x301 + j];
        assert_eq!((a & 63) == (b & 63), hit);
        assert_eq!(m[0x45], if hit { 3 } else { 2 });
        if hit {
            left -= 2;
        } else {
            score -= 1;
        }
        assert_eq!(m[0x3a] as usize, score);
        screens.push(picture(&judge.n));
        judge.until(second + 98);
        assert_eq!(
            judge.n.ram()[0x301..0x349]
                .iter()
                .filter(|&&v| v & 128 != 0)
                .count(),
            left
        );
        records.push(json!({"first":first,"second":second,"slots":[i,j],"planned":planned,"pair":hit,"score":score,"left":left}));
    }
    assert_eq!(judge.n.ram()[0x45], 5, "CLEARED");
    assert_eq!(left, 0);
    screens.push(picture(&judge.n));
    let inputs = judge.finish(&p);
    eprintln!("cards {size} {immediate} {} {score}", turns.len());
    println!(
        "{}",
        json!({"game":"cards","size":size,"immediate":immediate,"turns":records,"inputs":inputs,"frames":p.time(),"pictures":screens})
    );
}

// Independent scoring by symbol multiplicity, including repeated symbols.
fn oracle(a: Code, b: Code) -> Clue {
    let exact = a.iter().zip(b).filter(|(x, y)| **x == *y).count() as u8;
    let total = (0..8)
        .map(|v| {
            let count = |c: Code| c.iter().filter(|&&x| x == v).count() as u8;
            count(a).min(count(b))
        })
        .sum::<u8>();
    Clue {
        exact,
        misplaced: total - exact,
    }
}

fn code(image: &[u8], hard: bool, delay: usize, partition: bool, challenge: Option<Code>) {
    let mut p = Player::new(image);
    if let Some(answer) = challenge {
        // Simulate an opponent entering the puzzle on the second controller.
        p.press(0, 180);
        p.press(4, 8);
        p.press(8, 124);
        for symbol in answer {
            let key = [16, 128, 32, 64][symbol as usize % 4] | if symbol < 4 { 1 } else { 2 };
            p.pads([0, key], 8);
        }
        p.press(0, 124);
    } else {
        p.press(0, 180 + delay);
        p.press(8, 116);
        p.press(if hard { 4 } else { 0 }, 8);
        p.press(8, 124);
    }
    let mut times = vec![];
    let turns = solve(hard, partition, |guess| {
        if !times.is_empty() {
            p.press(0, 56);
        }
        for (i, &k) in guess.iter().enumerate() {
            if i > 0 {
                p.press(128, 6);
            }
            for _ in 0..(k + 1).min(8 - k) {
                p.press(if k < 4 { 16 } else { 32 }, 6);
            }
        }
        p.press(1, 224);
        times.push(p.time());
        p.n.video()
    })
    .unwrap();
    let mut judge = Replay::new(image, &p.keys);
    let mut records = vec![];
    let mut screens = vec![];
    for (
        t,
        Turn {
            guess,
            clue: c,
            before,
            after,
        },
    ) in times.into_iter().zip(turns.iter().copied())
    {
        judge.until(t - 224);
        let m = judge.n.ram();
        assert_eq!(&m[4..8], guess);
        let secret = m[8..12].try_into().unwrap();
        if let Some(target) = challenge {
            assert_eq!(target, secret);
        }
        assert_eq!(oracle(guess, secret), c);
        judge.until(t);
        let m = judge.n.ram();
        assert_eq!(
            m[0x42d],
            if c.exact == 4 {
                3
            } else if records.len() == 9 {
                4
            } else {
                1
            }
        );
        assert_eq!(
            m[16..20].iter().filter(|&&v| v == 2).count(),
            c.exact as usize
        );
        assert_eq!(
            m[16..20].iter().filter(|&&v| v == 1).count(),
            c.misplaced as usize
        );
        screens.push(picture(&judge.n));
        records.push(json!({"time":t,"guess":guess,"exact":c.exact,"misplaced":c.misplaced,"before":before,"after":after}));
    }
    let win = judge.n.ram()[0x42d] == 3;
    let inputs = judge.finish(&p);
    eprintln!("code {hard} {delay} {partition} {} {win}", turns.len());
    println!(
        "{}",
        json!({"game":"code","challenge":challenge,"hard":hard,"delay":delay,"partition":partition,"win":win,"turns":records,"inputs":inputs,"frames":p.time(),"pictures":screens})
    );
}

// Enumerate rule-model paths once per prefix, independent of ROM results.
fn tree(
    options: Vec<Code>,
    depth: usize,
    partition: bool,
    hist: &mut [usize; 11],
    missed: &mut Vec<Code>,
) {
    let guess = choose(&options, depth == 0, partition).unwrap();
    let mut bins: [Vec<Code>; 25] = std::array::from_fn(|_| vec![]);
    for secret in options {
        let clue = oracle(guess, secret);
        assert_eq!(compare(guess, secret), clue);
        if clue.exact == 4 {
            hist[depth] += 1;
        } else if depth == 9 {
            hist[10] += 1;
            missed.push(secret);
        } else {
            bins[(5 * clue.exact + clue.misplaced) as usize].push(secret);
        }
    }
    for group in bins {
        if !group.is_empty() {
            tree(group, depth + 1, partition, hist, missed);
        }
    }
}

fn main() {
    let dir = PathBuf::from(env::var("INSIGHT_DIR").unwrap());
    let c = fs::read(dir.join("code.nes")).unwrap();
    let r = fs::read(dir.join("cards.nes")).unwrap();
    let mut challenges = vec![];
    for hard in [false, true] {
        for partition in [false, true] {
            let mut hist = [0; 11];
            let mut missed = vec![];
            tree(codes(hard), 0, partition, &mut hist, &mut missed);
            if hard && !partition {
                challenges = missed;
            }
            eprintln!("model {hard} {partition} {hist:?}");
            println!(
                "{}",
                json!({"game":"model","hard":hard,"partition":partition,"hist":hist})
            );
        }
    }
    for answer in challenges {
        eprintln!("challenge {answer:?}");
        for partition in [false, true] {
            code(&c, true, 0, partition, Some(answer));
        }
    }
    for d in 0..5 {
        for immediate in [false, true] {
            cards(&r, d, immediate);
        }
    }
    for hard in [false, true] {
        for delay in [0, 1, 7, 12, 24, 48] {
            for partition in [false, true] {
                code(&c, hard, delay, partition, None);
            }
        }
    }
}
