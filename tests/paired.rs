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
    let mut branch_totals = [0usize; 3];
    let mut rare = 0;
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
        check_duet(id);
        check_tempo(id);
        for (n, value) in branch_totals.iter_mut().zip(check_weave(id)) {
            *n += value;
        }
        assert!(check_relay(id, true), "adaptive Relay {id}");
        let fixed = check_relay(id, false);
        assert_eq!(fixed, id < 128, "fixed Relay {id}");
        rare += usize::from(fixed);
    }
    println!("Rewind verified: 256 variants, probes {}, logical frames {}, reused frames {}", branch_totals[0], branch_totals[1], branch_totals[2]);
    println!("Weave matrix passed: 256 maps, 128 ambiguous pairs, 256 cold winning replays");
    println!("Tempo matrix passed: 256 variants, 768 hold/gap/tap sequences and cold replays");
    println!("Duet matrix passed: 256 variants, 768 delayed transitions matched using only RAM");
    println!("Relay matrix passed: 256 paired RAM discoveries, adaptive 256/256, fixed rare {rare}/256");
    assert_eq!(completions, [0, 0, 256]);
    assert_eq!(discovered.len(), 256);
    println!("LAB matrix passed: 256 visual trials, 1280 matched fields, 256 warm clears on frame 6");
    first.sort_unstable();
    println!("QUEST passed: 256 routes of 11 frames, first clears min {} middle {}..{} max {}", first[0],first[127],first[128],first[255]);
    println!("ECHO passed: 256 fitted keys, offsets and delays, 256 independently replayed routes");
    println!("Matrix passed: 256 variants, clears by round {completions:?}, all clears on frame 6");
}

// Test only. Give the policy RAM plus a blank image. Re-execute prefixes on
// cold consoles and clone only inside this harness to fan out the eight keys.
fn check_relay(id: u8, adaptive: bool) -> bool {
    use arena_training::causal::{Learner, Order};
    use arena_training::survey::{Sense, ACTIONS};
    use rae_nes::field::Game;
    let cart = load(&Game::Relay.image(id)).unwrap();
    let cold = || Nes::cold(cart.clone());
    let sample = |game: &mut Nes, key| {
        game.frame(key).unwrap();
        let mut bytes = game.ram().to_vec();
        bytes.push(0);
        bytes
    };
    let mut idle = cold();
    let baseline: Vec<_> = (0..8).map(|_| sample(&mut idle, 0)).collect();
    let mut graph = Learner::new(Sense::Ram, 2048, &baseline, 0).unwrap();
    let order = if adaptive { Order::Adaptive } else { Order::Rare };
    let mut offsets = std::collections::BTreeSet::new();
    for _ in 0..8 {
        let source = graph.pending(order)[0];
        let mut origin = cold();
        for &key in &graph.nodes()[source].route {
            origin.frame(key).unwrap();
        }
        let mut pairs = Vec::new();
        for key in ACTIONS {
            let mut game = origin.clone();
            pairs.push([sample(&mut game, key), sample(&mut game, 0)]);
        }
        let evidence = graph.observe(source, &pairs).unwrap();
        for effect in evidence.changes.iter().flatten() {
            offsets.insert((effect.offset, effect.kind()));
        }
    }
    // Only now reveal expected offsets and look for a completed route.
    let expected = std::collections::BTreeSet::from([
        (0x20 + usize::from(id >> 3), "transient"),
        (0x60 + usize::from(id & 31), "persistent"),
    ]);
    assert_eq!(offsets, expected);
    for node in graph.nodes() {
        if node.route.len() != 12 {
            continue;
        }
        let mut game = cold();
        for &key in node.route.iter().step_by(2) {
            game.frame(key).unwrap();
        }
        let pixels = game.video();
        if (0..8).all(|y| (0..8).all(|x| {
            let white = x == 0 || x == 7 || y == 0 || y == 7 || x == y || x + y == 7;
            pixels[(29 + y) * 256 + 200 + x] == if white { 48 } else { 42 }
        })) {
            return true;
        }
    }
    false
}

// Isolated RAM-only test of contrast(), independent of Studio's graph policy.
// Follow the sole delayed effect in each stage, separately from any immediate
// trap. Test-only expectations become visible after the blind measurements.
fn check_duet(id: u8) {
    use arena_training::chords::{contrast, parts, schedule};
    use rae_nes::field::Game;
    let cart = load(&Game::Duet.image(id)).unwrap();
    let mut source = Nes::cold(cart.clone());
    let mut route = vec![];
    let mut evidence = vec![];
    for _ in 0..3 {
        let mut controls = std::collections::BTreeMap::<u8, Vec<Vec<u8>>>::new();
        let mut found = vec![];
        for key in schedule(&[], false).unwrap() {
            let mut game = source.clone();
            let trace: Vec<Vec<u8>> = (0..6).map(|t| {
                game.frame(if t == 0 { key } else { 0 }).unwrap();
                game.ram().to_vec()
            }).collect();
            if let Some((a, b)) = parts(key) {
                let rows = contrast([&controls[&0], &controls[&a], &controls[&b], &trace]).unwrap();
                for row in rows {
                    if row.lag > 0 {
                        found.push((key, row.offset, row.lag));
                    }
                }
            } else {
                controls.insert(key, trace);
            }
        }
        assert_eq!(found.len(), 1, "Duet {id}");
        let (key, offset, lag) = found[0];
        evidence.push((offset, lag));
        source.frame(key).unwrap();
        route.push(key);
        for _ in 0..lag {
            source.frame(0).unwrap();
            route.push(0);
        }
    }
    for (step, (offset, lag)) in evidence.into_iter().enumerate() {
        assert_eq!(offset, 0x60 + usize::from(id % 91));
        assert_eq!(lag, 2 + (usize::from(id >> 5) + step) % 3);
    }
    assert_eq!(route.len(), 12);
    let mut cold = Nes::cold(cart);
    for key in route {
        cold.frame(key).unwrap();
    }
    assert!(source == cold);
    let image = cold.video();
    assert!((0..8).all(|y| (0..8).all(|x| {
        let white = x == 0 || x == 7 || y == 0 || y == 7 || x == y || x + y == 7;
        image[(29+y)*256+200+x] == if white { 48 } else { 42 }
    })));
}

// Run the production search with RAM only. In-process clones save time in
// this matrix. The separate Studio trials use fresh host processes instead.
fn check_tempo(id: u8) {
    use arena_training::timing::discover;
    use rae_nes::field::Game;
    let cart = load(&Game::Tempo.image(id)).unwrap();
    let mut start = Nes::cold(cart.clone());
    let mut route = vec![];
    let mut found = vec![];
    for _ in 0..4 {
        let result = discover(
            |keys| {
                let mut branch = start.clone();
                Ok(keys.iter().map(|&key| {
                    branch.frame(key).unwrap();
                    branch.ram().to_vec()
                }).collect())
            },
            id % 2 == 0,
            |_| Ok(0),
        ).unwrap();
        let Some(beat) = result else { break };
        for key in beat.inputs() {
            start.frame(key).unwrap();
            route.push(key);
        }
        found.push(beat);
    }
    assert_eq!(found.len(), 3, "Tempo {id}");
    for (i, beat) in found.iter().enumerate() {
        assert_eq!(beat.hold, 2 + (usize::from(id >> 5) + i) % 3);
        assert_eq!(beat.gap, 1 + (usize::from(id >> 4) + 2 * i) % 3);
        assert_eq!(beat.offset, 0x40 + usize::from(id & 31));
        assert_eq!(beat.changes, [0x60 + usize::from(id % 91)]);
    }
    assert_eq!(route.len(), 18);
    let mut cold = Nes::cold(cart);
    for key in route {
        cold.frame(key).unwrap();
    }
    assert!(cold == start);
    assert_eq!(cold.video()[29 * 256 + 200], 48);
}

// Exercise the production RAM-only search for every generator parameter.
// Compare the host's bounded FIFO prefix cache against an independent
// in-process tree storing every exact route including all terminal frames.
fn check_weave(id: u8) -> [usize; 3] {
    use std::fmt::Write;
    use arena_training::weave::{explore, MAX_TRIALS};
    use rae_nes::field::Game;
    let cart = load(&Game::Weave.image(id)).unwrap();
    let mut script = String::from("SAVE\n");
    let mut expected = vec![];
    let mut states = std::collections::BTreeMap::new();
    states.insert(Vec::<u8>::new(), Nes::cold(cart.clone()));
    let graph = explore(&[], false, MAX_TRIALS, |route| {
        let (last, prefix) = route.split_last().unwrap();
        let mut game = states.get(prefix).cloned().unwrap_or_else(|| {
            let mut c = Nes::cold(cart.clone());
            for &k in prefix { c.frame(k).unwrap(); }
            c
        });
        game.frame(*last).unwrap();
        let ram = game.ram().to_vec();
        states.insert(route.to_vec(), game);
        let keys: String = route.iter().map(|b| format!("{b:02x}")).collect();
        writeln!(script, "PROBE 0 {} 0 1 {keys}", expected.len()).unwrap();
        expected.push((route.len(), ram.clone()));
        Ok(ram)
    }).unwrap();
    assert_eq!(graph.stop, "complete");
    let n = 9 + usize::from(id & 8 != 0) + usize::from(id & 16 != 0);
    let trap = usize::from(id >= 128);
    assert_eq!(graph.nodes.len(), 1 + n + trap, "Weave {id}");
    assert_eq!(graph.sinks().len(), 1 + trap);
    assert_eq!(graph.trials, 2 + 35 * graph.nodes.len());
    assert_eq!(graph.phrases().len(), if trap == 0 { 3 } else { 0 });
    let mut winners = 0;
    for index in graph.sinks() {
        let mut cold = Nes::cold(cart.clone());
        let route = &graph.nodes[index].route;
        for &k in route { cold.frame(k).unwrap(); }
        if cold.video()[29 * 256 + 200] == 48 {
            winners += 1;
            assert_eq!(route.len(), n);
        } else {
            assert_eq!(route.len(), 1);
        }
    }
    assert_eq!(winners, 1);
    assert_eq!(expected.len(), graph.trials);

    script.push_str("SEAL\n");
    drop(states);
    let mut bytes = vec![];
    let cold = rae_host::Console(Nes::cold(cart));
    rae_host::serve_mode(cold, script.as_bytes(), &mut bytes, true).unwrap();
    let mut rows = std::str::from_utf8(&bytes).unwrap().lines();
    assert_eq!(rows.next(), Some("RAE/1 RESEARCH RAM 2048"));
    assert_eq!(rows.next(), Some("SAVED 0 0"));
    let mut reused = 0;
    for (index, (len, ram)) in expected.into_iter().enumerate() {
        let line = rows.next().unwrap();
        let rest = line.strip_prefix(&format!("SAMPLE 0 {index} 0 ")).unwrap();
        let (skip, data) = rest.split_once(' ').unwrap();
        let skip: usize = skip.parse().unwrap();
        assert!(skip < len);
        reused += skip;
        let payload = data.strip_prefix(&format!("{len} ")).unwrap();
        let reference: String = ram.iter().map(|b| format!("{b:02x}")).collect();
        assert!(payload == reference, "Weave {id}, trial {index}");
    }
    assert_eq!(rows.next(), Some("RESEARCH 0 0"));
    assert_eq!(rows.next(), None);
    assert!(reused > 0);
    [graph.trials, graph.frames, reused]
}
