//! Beacon comparison. No reference verdict is visible to the callbacks.
mod field_data;
use arena_training::beacon::{Learner, Template, HOLD};
use arena_training::stride::Model;
use arena_training::weave::{until_candidate, MAX_TRIALS};
use field_data::{collect, Samples, TRAIN};
use rae_nes::{field::Game, load, Nes};
use serde_json::json;

fn watch(id: u8, route: &[u8]) -> Vec<Vec<u8>> {
    let mut game = Nes::cold(load(&Game::Weave.image(id)).unwrap());
    let mut frames = vec![];
    for &k in route.iter().chain(&[0; HOLD]) {
        game.frame(k).unwrap();
        frames.push(game.video());
    }
    frames
}

fn judge(id: u8, route: &[u8]) -> bool {
    // Test-only Weave oracle. Verify the entire icon on a separate cold run.
    let mut game = Nes::cold(load(&Game::Weave.image(id)).unwrap());
    for &k in route { game.frame(k).unwrap(); }
    let pixels = game.video();
    (0..8).all(|y| (0..8).all(|x| {
        let white = x == 0 || x == 7 || y == 0 || y == 7 || x == y || x + y == 7;
        pixels[(29 + y) * 256 + 200 + x] == if white { 48 } else { 42 }
    }))
}

#[derive(Default)]
struct Run {
    calls: Vec<Vec<u8>>,
    checks: Vec<(Vec<u8>, usize, usize)>,
    selected: Option<Vec<u8>>,
    frames: usize,
    visual: usize,
}

#[derive(PartialEq, Eq, Copy, Clone)]
enum Rule { Full, First, Visual, Occluded }

fn play(id: u8, samples: &Samples, model: Option<&Model>, goal: &Template, rule: Rule) -> Run {
    let mut data = samples.clone();
    let mut calls = vec![];
    let mut run = Run::default();
    let graph = until_candidate(&[], model.map(|m| (m, true)), MAX_TRIALS, |route| {
        calls.push(route.to_vec());
        data.remove(route).ok_or_else(|| "unseen or duplicate probe".into())
    }, |route, at| {
        if rule == Rule::Full { return Ok(false); }
        let support = if rule == Rule::First {
            0
        } else {
            let mut frames = watch(id, route);
            run.visual += frames.len();
            if rule == Rule::Occluded {
                let (offset, color) = goal.points()[0];
                frames.last_mut().unwrap()[offset] = color ^ 1;
            }
            goal.support(&frames.iter().map(Vec::as_slice).collect::<Vec<_>>())?
        };
        run.checks.push((route.to_vec(), at, support));
        if rule == Rule::First || support == goal.points().len() {
            run.selected = Some(route.to_vec());
            return Ok(true);
        }
        Ok(false)
    }).unwrap();
    assert_eq!(calls.len(), graph.trials);
    if run.selected.is_some() {
        assert_eq!(graph.stop, "candidate");
        assert!(graph.sinks().is_empty() && graph.phrases().is_empty());
    } else {
        assert_eq!(graph.stop, "complete");
        assert!(data.is_empty());
    }
    run.frames = graph.frames;
    run.calls = calls;
    run
}

fn main() {
    let mut learner = Learner::default();
    let mut model = Model::default();
    let mut eligible = vec![];
    let mut training = 0;
    let mut camera = 0;
    for id in TRAIN {
        let (graph, _) = collect(id);
        training += graph.trials;
        model.learn(&graph).unwrap();
        if let &[i] = graph.sinks().as_slice() {
            let frames = watch(id, &graph.nodes[i].route);
            if frames.len() <= HOLD + 1 { continue; }
            learner.add(&frames.iter().map(Vec::as_slice).collect::<Vec<_>>()).unwrap();
            eligible.push(id);
            camera += frames.len();
        }
    }
    let goal = learner.finish().unwrap();
    println!("Beacon fit {}", json!([eligible, training, camera]));
    let template = serde_json::to_string(&("beacon/1", goal.examples(), goal.points())).unwrap();
    for chunk in template.as_bytes().chunks(800) {
        println!("Beacon template {}", std::str::from_utf8(chunk).unwrap());
    }
    let weights = serde_json::to_vec(&("stride/1", model.rows())).unwrap();
    std::fs::write("target/beacon-stride.json", weights).unwrap();
    for id in 0u8..=255 {
        if TRAIN.contains(&id) { continue; }
        let (reference, samples) = collect(id);
        let fixed = play(id, &samples, None, &goal, Rule::Full);
        let first = play(id, &samples, None, &goal, Rule::First);
        let visual = play(id, &samples, None, &goal, Rule::Visual);
        let blocked = play(id, &samples, None, &goal, Rule::Occluded);
        let ranked = play(id, &samples, Some(&model), &goal, Rule::Full);
        let combined = play(id, &samples, Some(&model), &goal, Rule::Visual);
        assert_eq!(fixed.calls, blocked.calls);
        assert!(blocked.selected.is_none());
        assert!(fixed.calls.starts_with(&first.calls));
        assert!(fixed.calls.starts_with(&visual.calls));
        assert!(ranked.calls.starts_with(&combined.calls));
        assert_eq!(fixed.frames, ranked.frames);
        let winners: Vec<_> = reference.sinks().into_iter()
            .map(|i| &reference.nodes[i].route).filter(|route| judge(id, route)).collect();
        assert_eq!(winners.len(), 1);
        let verdict = |r: &Run| r.selected.as_ref().map(|x| judge(id, x));
        let evidence = |r: &Run| {
            let logs: Vec<_> = r.checks.iter().map(|(path, at, support)| {
                json!([path.len(), at, support, judge(id, path)])
            }).collect();
            json!([r.calls.len(), r.frames, r.visual, verdict(r), logs])
        };
        println!("Beacon case {}", json!([id, reference.sinks().len(), winners[0].len(),
            fixed.calls.len(), fixed.frames, evidence(&first), evidence(&visual),
            evidence(&combined), evidence(&blocked)]));
    }
}
