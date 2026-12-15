//! Offline matrix for the pinned research ROM generator. Linking both Rust
//! workspaces here keeps test-only knowledge out of the real player process.
use arena_environment::Environment;
use arena_protocol::Observation;
use arena_referee::challenge;
use arena_results::Verdict;
use arena_runtime::runner::{capture, verify};
use arena_training::{Lab, Plan, FRAMES};
use arena_training::tracker::Tracker;
use arena_training::vision::{align, measure};
use arena_training::impulse::{probe, Study, TRIALS};
use rae_nes::{challenge_image, echo_image, lab_image, load, Nes};

struct Console(Nes, u32);

impl Environment for Console {
    fn observe(&mut self) -> Result<Observation, String> {
        Ok(Observation {
            boundary: self.1,
            ram: Box::new(*self.0.ram()),
        })
    }

    fn advance(&mut self, buttons: u8) -> Result<Observation, String> {
        self.0.frame(buttons).map_err(|e| format!("{e:?}"))?;
        self.1 += 1;
        self.observe()
    }

    fn seal(self) -> Result<(), String> {
        assert_eq!(self.1, FRAMES as u32);
        Ok(())
    }
}

/// Drive the same visual baseline that Studio uses, without a preselected key.
/// The oracle below checks the resulting bindings only after the episode ends.
fn check_lab(id: u8, learned_key: u8) {
    let cart = load(&lab_image(id)).unwrap();
    let cold = || Console(Nes::cold(cart.clone()), 0);
    let mut tracker = Tracker::default();
    let mut host = cold();
    let mut readings = Vec::new();
    let mut ram = Vec::new();
    let mut pixels: Option<Vec<u8>> = None;
    let mut last = 0;
    for _ in 0..FRAMES {
        last = tracker.act(pixels.as_deref(), last);
        ram.push(host.advance(last).unwrap());
        let image = host.0.video();
        readings.push(measure(&image));
        pixels = Some(image);
    }
    let views: Vec<_> = ram.iter().collect();
    for (field, candidates) in align(&readings, &views).iter().enumerate() {
        let base = 0x40 + 6 * usize::from(id % 10);
        let expected = base + (usize::from(id) + field) % 5;
        assert_eq!(candidates.as_slice(), &[expected], "LAB {id}, field {field}");
    }
    tracker.reset_position();
    let key = tracker.act(None, 0);
    assert_eq!(key, learned_key, "LAB {id}");
    let trace = capture(cold(), FRAMES as u32, |_| Ok(key)).unwrap();
    let verified = verify(cold(), &trace).unwrap();
    assert!(matches!(
        challenge(&verified, id),
        Verdict::Cleared { boundary: 6, .. }
    ));
}

fn check_echo(id: u8, key: u8, offset: usize) {
    let cart = load(&echo_image(id)).unwrap();
    let cold = || Console(Nes::cold(cart.clone()), 0);
    let mut study = Study::default();
    for trial in 0..TRIALS {
        let t = capture(cold(), FRAMES as u32, |v| {
            Ok(probe(trial, v.boundary as usize))
        }).unwrap();
        study.add(t.initial(), t.frames().iter().map(|f| (f.buttons, &f.after))).unwrap();
    }
    let model = study.fit().unwrap();
    let selected = model.unique_action().expect("one stable input");
    let route = capture(cold(), FRAMES as u32, |_| Ok(selected)).unwrap();
    let checked = verify(cold(), &route).unwrap();
    // No oracle input until both fitting and the final route have finished.
    let lag = 1 + usize::from(id % 3);
    assert_eq!(selected, key, "ECHO {id}");
    assert!(model.predict(key, lag).any(|w| w == (offset, 1)), "ECHO {id}");
    assert!(model.weights.iter().all(|w| w.lag == lag && w.offset > 0x35));
    assert!(matches!(challenge(&checked, id),
        Verdict::Cleared {boundary, ..} if boundary as usize == 6 + lag));
}

fn check_quest(id: u8) -> (u32, usize) {
    use arena_training::explorer::Explorer;
    let cart = load(&rae_nes::quest_image(id)).unwrap();
    let cold = || Long(Console(Nes::cold(cart.clone()), 0));
    let mut agent = Explorer::default();
    let trial = capture(cold(), 256, |v| agent.decide(v)).unwrap();
    let path = agent.proposal().unwrap_or_else(|| panic!("missing proposal for {id}"));
    let t = capture(cold(), path.len() as u32, |v| Ok(path[v.boundary as usize])).unwrap();
    let checked = verify(cold(), &t).unwrap();
    assert_eq!(path.len(), 11);
    assert!(matches!(arena_referee::quest(&checked, id), Verdict::Cleared { boundary: 11, .. }));
    let first = verify(cold(), &trial).unwrap();
    let Verdict::Cleared { boundary, .. } = arena_referee::quest(&first, id) else { panic!("not reached") };
    (boundary, agent.states())
}

struct Long(Console);

impl Environment for Long {
    fn observe(&mut self) -> Result<Observation, String> { self.0.observe() }
    fn advance(&mut self, buttons: u8) -> Result<Observation, String> { self.0.advance(buttons) }
    fn seal(self) -> Result<(), String> { Ok(()) }
}

fn main() {
    let mut first = vec![];
    let mut discovered = std::collections::BTreeSet::new();
    let mut completions = [0u32; 3];
    for id in 0..=255 {
        let cart = load(&challenge_image(id)).unwrap();
        let cold = || Console(Nes::cold(cart.clone()), 0);
        let mut learner = Lab::default();
        for (i, count) in completions.iter_mut().enumerate() {
            let plan = learner.plan();
            let trace =
                capture(cold(), FRAMES as u32, |v| Ok(plan.action(v.boundary))).unwrap();
            let checked = verify(cold(), &trace).unwrap();
            let verdict = challenge(&checked, id);
            if let Verdict::Cleared { boundary, .. } = verdict {
                *count += 1;
                assert_eq!(boundary, 6);
                assert_eq!(i, 2);
            } else {
                assert_eq!(verdict, Verdict::Unfinished);
            }
            learner
                .learn(
                    trace.initial(),
                    trace.frames().iter().map(|f| (f.buttons, &f.after)),
                )
                .unwrap();
        }
        let [effect] = learner.effects() else {
            panic!("ambiguous challenge {id}");
        };
        assert_eq!(learner.plan(), Plan::Repeat(effect.button));
        discovered.insert((effect.offset, effect.button));
        check_lab(id, effect.button);
        check_echo(id, effect.button, effect.offset);
        first.push(check_quest(id).0);
    }
    assert_eq!(completions, [0, 0, 256]);
    assert_eq!(discovered.len(), 256);
    println!("LAB matrix passed: 256 visual trials, 1280 matched fields, 256 warm clears on frame 6");
    first.sort_unstable();
    println!("QUEST passed: 256 routes of 11 frames, first clears min {} middle {}..{} max {}", first[0],first[127],first[128],first[255]);
    println!("ECHO passed: 256 fitted keys, offsets and delays, 256 independently replayed routes");
    println!("Matrix passed: 256 variants, clears by round {completions:?}, all clears on frame 6");
}
