//! Paired single-button searches. Only the test harness knows the generator
//! layout. No verdict, fixture identity or memory offset enters the model.
mod relay;
mod visual;
use arena_training::beacon::{
    context::{Learner, Model},
    regions::Regions,
    Points, Template, HOLD,
};
use arena_training::weave::{explore, until_single_candidate, Graph, MAX_TRIALS};
use rae_nes::{field::Game, load, Nes};
use relay::{artwork, check, TRAIN};
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs, path::Path};
use visual::{judge, relay_spoof, replay};

const STYLES: [&str; 4] = ["clean", "badge", "copy", "twin"];
type Samples = BTreeMap<Vec<u8>, Vec<u8>>;

fn bank(image: &[u8]) -> (Graph, Samples) {
    let cart = load(image).unwrap();
    let mut samples = Samples::new();
    let graph = explore(&[], true, MAX_TRIALS, |keys| {
        let mut nes = Nes::cold(cart.clone());
        for &key in keys {
            nes.frame(key).unwrap();
        }
        let ram = nes.ram().to_vec();
        assert!(samples.insert(keys.to_vec(), ram.clone()).is_none());
        Ok(ram)
    })
    .unwrap();
    assert_eq!(graph.stop, "complete");
    assert_eq!(graph.sinks().len(), 7);
    (graph, samples)
}

fn train(regions: &Regions, dir: &Path) -> Model {
    let mut learner = Learner::default();
    let mut seeds = vec![];
    let (mut trials, mut visuals, mut controls) = (0, 0, 0);
    for id in (0..=255).filter(|n| TRAIN.contains(&(n & 127))) {
        let image = Game::Relay.image(id);
        let (graph, samples) = bank(&image);
        trials += graph.trials;
        let mut history = vec![];
        for i in graph.sinks() {
            let route = &graph.nodes[i].route;
            if route.len() < 2 {
                continue;
            }
            let c = check(&image, route, regions, &samples[route]);
            visuals += route.len() + HOLD;
            controls += c.controls * (route.len() + HOLD);
            history.push((c.scene.unwrap(), c.matched));
        }
        assert!(learner.add(history).unwrap());
        fs::write(dir.join(format!("train-{id}.nes")), image).unwrap();
        seeds.push(id);
    }
    let model = learner.finish(regions).unwrap();
    println!(
        "Training {}",
        json!({"ids":seeds,"rows":model.rows(),"trials":trials,"visual_frames":visuals,"control_frames":controls})
    );
    model
}

fn search(
    id: u8,
    image: &[u8],
    regions: &Regions,
    samples: &Samples,
    model: Option<&Model>,
    finish: bool,
) -> Value {
    let mut log = vec![];
    let (mut visual, mut control) = (0, 0);
    let graph = until_single_candidate(
        MAX_TRIALS,
        |keys| Ok(samples[keys].clone()),
        |keys, at| {
            let c = check(image, keys, regions, &samples[keys]);
            visual += keys.len() + HOLD;
            control += c.controls * (keys.len() + HOLD);
            let decision = if c.matched {
                model.map(|m| m.predict(c.scene.as_ref().unwrap()))
            } else {
                None
            };
            let stop = c.matched && decision.as_ref().is_none_or(|d| d.accepts());
            log.push((keys.to_vec(), at, c.matched, decision.map(|d| d.status)));
            Ok(stop && !finish)
        },
    )
    .unwrap();
    assert!(matches!(graph.stop, "complete" | "candidate"));
    let checks: Vec<_> = log
        .into_iter()
        .map(|(route, at, hit, status)| {
            let win = judge(Game::Relay, id, &route);
            json!([route, at, hit, status, win])
        })
        .collect();
    json!({"checks":checks,"trials":graph.trials,"frames":graph.frames,
           "visual_frames":visual,"control_frames":control,"stop":graph.stop})
}

// Outside the costed searches, control for the short length of a second-lock
// failure. Match both duration and final screen to a clean winning route.
fn padded_loss(id: u8, graph: &Graph, regions: &Regions, model: &Model) -> Value {
    let routes: Vec<_> = graph
        .sinks()
        .into_iter()
        .map(|i| &graph.nodes[i].route)
        .collect();
    let short = routes.iter().find(|r| r.len() == 2).unwrap();
    let longest = routes.iter().map(|r| r.len()).max().unwrap();
    let mut keys = vec![0; longest - short.len()];
    keys.extend_from_slice(short);
    let original = Game::Relay.image(id);
    let image = artwork(id, "copy");
    let expected = replay(&original, &keys, None);
    let c = check(&image, &keys, regions, expected.last().unwrap());
    let decision = model.predict(&c.scene.unwrap());

    assert!(!judge(Game::Relay, id, &keys));
    let winner = routes
        .into_iter()
        .find(|r| judge(Game::Relay, id, r))
        .unwrap();
    assert_eq!(winner.len(), keys.len());
    let (mut a, mut b) = (vec![], vec![]);
    replay(&original, winner, Some(&mut a));
    replay(&image, &keys, Some(&mut b));
    assert_eq!(a.last(), b.last());
    assert_ne!(a[longest - 2], b[longest - 2]);
    json!([keys, c.matched, decision.status])
}

fn main() {
    let bytes = fs::read(std::env::var("BEACON_GOAL").unwrap()).unwrap();
    let (version, n, points): (String, usize, Points) = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(version, "beacon/1");
    let regions = Regions::new(&Template::new(n, points).unwrap()).unwrap();
    let dir = Path::new("target/context-samples");
    fs::create_dir_all(dir).unwrap();
    let model = train(&regions, dir);
    for id in 0..=255u8 {
        let original = Game::Relay.image(id);
        let (graph, samples) = bank(&original);
        if id < 128 {
            // The exact round-19 route, including IDs used in training.
            let route = [1 << (id & 7), 1 << ((id * 2).wrapping_add(4) & 7)];
            let ram = replay(&original, &route, None);
            let c = check(&relay_spoof(id), &route, &regions, ram.last().unwrap());
            let p = model.predict(&c.scene.unwrap());
            assert!(!judge(Game::Relay, id, &route));
            println!("Replay {}", json!([id, c.matched, p.status]));
        }
        if TRAIN.contains(&(id & 127)) {
            continue;
        }
        let mut data = json!({"id":id,"full":graph.trials});
        for style in STYLES {
            let image = artwork(id, style);
            let base = search(id, &image, &regions, &samples, None, false);
            let context = search(id, &image, &regions, &samples, Some(&model), false);
            let audit = search(id, &image, &regions, &samples, Some(&model), true);
            data[style] = json!([base, context, audit]);
            if [37, 165, 0, 128, 1, 129].contains(&id) {
                fs::write(dir.join(format!("{style}-{id}.nes")), image).unwrap();
            }
        }
        data["padded"] = padded_loss(id, &graph, &regions, &model);
        println!("Context {data}");
    }
}
