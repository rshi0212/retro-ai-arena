//! Independent matrix. Only the requested RAM sample crosses the planner
//! boundary. Every arm has to consume exactly the same set of inputs.
use arena_training::stride::Model;
use arena_training::weave::{adaptive, Graph, MAX_TRIALS};
use rae_nes::{field::Game, load, Nes};
use std::collections::{BTreeMap, BTreeSet};

mod field_data;
use field_data::{collect, Samples, TRAIN};

fn topology(g: &Graph) -> BTreeMap<Vec<u8>, BTreeMap<u8, Vec<u8>>> {
    g.nodes.iter().map(|n| {
        let edges = n.keys.iter().zip(&n.edges).map(|(&k, &t)| (k, g.nodes[t].route.clone())).collect();
        (n.route.clone(), edges)
    }).collect()
}

fn run(model: &Model, online: bool, samples: &Samples, reference: &Graph) -> Graph {
    let mut data = samples.clone();
    let graph = adaptive(model, online, MAX_TRIALS, |route| {
        data.remove(route).ok_or_else(|| "unseen or repeated route".into())
    }).unwrap();
    assert!(data.is_empty());
    assert_eq!(graph.stop, "complete");
    assert_eq!(graph.frames, reference.frames);
    assert_eq!(graph.excluded, reference.excluded);
    assert_eq!(graph.phrases(), reference.phrases());
    assert_eq!(topology(&graph), topology(reference));
    graph
}

// Independent cold judge. Only called once all four searches have stopped.
fn winner(id: u8, graph: &Graph) -> (Vec<u8>, usize) {
    let cart = load(&Game::Weave.image(id)).unwrap();
    let mut won = None;
    for i in graph.sinks() {
        let node = &graph.nodes[i];
        let mut game = Nes::cold(cart.clone());
        for &key in &node.route { game.frame(key).unwrap(); }
        if game.video()[29 * 256 + 200] == 48 {
            assert!(won.replace((node.route.clone(), node.first)).is_none());
        }
    }
    won.unwrap()
}

fn main() {
    let mut model = Model::default();
    let mut known = BTreeSet::new();
    let mut training = 0;
    for id in TRAIN {
        let (graph, _) = collect(id);
        training += graph.trials;
        model.learn(&graph).unwrap();
        for i in graph.sinks() {
            known.insert(graph.nodes[i].route.clone());
        }
    }
    let encoded = serde_json::to_vec(&("stride/1", model.rows())).unwrap();
    std::fs::write("target/stride-model.json", &encoded).unwrap();
    for chunk in encoded.chunks(900) {
        println!("Stride model {}", std::str::from_utf8(chunk).unwrap());
    }
    println!("Stride fit {} {} {}", model.visits(), model.rows().len(), training);
    for id in 0u8..=255 {
        if TRAIN.contains(&id) { continue; }
        let (base, samples) = collect(id);
        let scratch = run(&Model::default(), true, &samples, &base);
        let frozen = run(&model, false, &samples, &base);
        let live = run(&model, true, &samples, &base);
        let (route, first) = winner(id, &base);
        let check = |g: &Graph| {
            let (path, rank) = winner(id, g);
            assert_eq!(path, route);
            rank
        };
        println!("Stride case {id} {} {} {} {} {} {first} {} {} {}",
            usize::from(known.contains(&route)), base.sinks().len(), route.len(), base.trials,
            base.frames, check(&scratch), check(&frozen), check(&live));
        let milestones = [&base, &scratch, &frozen, &live].map(|g| {
            (1..=route.len()).map(|d| {
                g.nodes.iter().find(|node| node.route == route[..d]).unwrap().first
            }).collect::<Vec<_>>()
        });
        println!("Stride path {}", serde_json::to_string(&(id, &route, milestones)).unwrap());
    }
}
