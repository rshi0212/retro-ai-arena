//! A paired test of bounded local search. Original Relay variants are
//! modified only here. The player sees inputs, RAM and observed images.
mod relay;
mod visual;
use arena_training::beacon::{
    context::{Model, Rows},
    regions::Regions,
    Points, Template, HOLD,
};
use arena_training::weave::{challenge_candidate, until_single_candidate, MAX_TRIALS};
use rae_nes::{field::Game, load, Nes};
use relay::{artwork, check, TRAIN};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
use visual::{judge, replay};

const STYLES: [&str; 7] = ["clean", "badge", "copy", "twin", "fork2", "fork3", "fork4"];

// Original Relay has six latches, with traps at states 8..13. Starting at
// a chosen trap, let each non-idle press advance the illusion of progress.
// Idle holds and the real winning path remain untouched. New states 14..16
// are unused in the generator and already self-loop for every key.
fn fork(id: u8, depth: usize) -> Vec<u8> {
    let mut image = Game::Relay.image(id);
    let mut state = 6 - depth + 8;
    for i in 0..depth {
        for slot in 0..24 {
            let table = 16 + 0x2000 + slot * 32;
            image[table + state] = image[table + 7 - depth + i];
        }
        if i + 1 < depth {
            let next = 14 + i;
            for key in 0..8 {
                image[16 + 0x1000 + key * 32 + state] = next as u8;
            }
            state = next;
        }
    }
    image
}

fn study(id: u8, image: &[u8], regions: &Regions, model: &Model) -> Value {
    let cart = load(image).unwrap();
    let mut states: BTreeMap<Vec<u8>, Nes> = BTreeMap::new();
    let mut outcomes = BTreeMap::new();
    let mut results: Vec<Value> = vec![];
    // Cache exact-route observations only. Every arm creates its own graph,
    // pays full logical costs and requests its own probes before lookup.
    for depth in 0..=5 {
        let full = depth == 5;
        let mut used = BTreeSet::new();
        let mut observe = |keys: &[u8]| {
            assert!(used.insert(keys.to_vec()));
            if let Some(state) = states.get(keys) {
                return Ok(state.ram().to_vec());
            }
            let (&last, prefix) = keys.split_last().unwrap();
            let mut nes = states.get(prefix).cloned().unwrap_or_else(|| {
                let mut nes = Nes::cold(cart.clone());
                for &k in prefix {
                    nes.frame(k).unwrap();
                }
                nes
            });
            nes.frame(last).unwrap();
            let sample = nes.ram().to_vec();
            states.insert(keys.to_vec(), nes);
            Ok(sample)
        };
        let mut checked = vec![];
        let (mut visual, mut controls) = (0, 0);
        let mut inspect = |keys: &[u8], at| {
            let (hit, n, _) = outcomes.entry(keys.to_vec()).or_insert_with(|| {
                let expected = replay(image, keys, None).pop().unwrap();
                let c = check(image, keys, regions, &expected);
                (
                    c.matched && model.predict(&c.scene.unwrap()).accepts(),
                    c.controls,
                    expected,
                )
            });
            visual += keys.len() + HOLD;
            controls += *n * (keys.len() + HOLD);
            checked.push((keys.to_vec(), at, *hit));
            Ok(*hit && !full)
        };
        let g = if depth == 0 || full {
            until_single_candidate(MAX_TRIALS, &mut observe, &mut inspect)
        } else {
            challenge_candidate(
                &[],
                None,
                true,
                MAX_TRIALS,
                depth,
                &mut observe,
                &mut inspect,
            )
        }
        .unwrap();
        assert_eq!(used.len(), g.trials);
        assert_eq!(used.iter().map(Vec::len).sum::<usize>(), g.frames);
        assert_eq!(full, g.stop == "complete");
        let mut hits = vec![];
        for (route, at, hit) in &checked {
            assert!(used.contains(route));
            assert_eq!(states[route].ram().as_slice(), outcomes[route].2);
            if *hit {
                hits.push(json!([route, at, judge(Game::Relay, id, route)]));
            }
        }
        if let Some(active) = g.challenge {
            assert_eq!(hits[0][1], active.trials);
            assert_eq!(hits.len() == 2, active.rival.is_some());
            assert_eq!(results[0]["frames"], active.frames);
        }
        if full {
            assert_eq!(hits.iter().filter(|r| r[2] == true).count(), 1);
            if hits.len() == 2 {
                let pictures: Vec<_> = hits
                    .iter()
                    .map(|hit| {
                        let mut route: Vec<u8> = serde_json::from_value(hit[0].clone()).unwrap();
                        route.extend([0; HOLD]);
                        let mut frames = vec![];
                        replay(image, &route, Some(&mut frames));
                        frames
                    })
                    .collect();
                assert_eq!(pictures[0], pictures[1], "different visual histories");
            }
        }
        results.push(
            json!({"trials":g.trials,"frames":g.frames,"visual_frames":visual,
           "control_frames":controls,"stop":g.stop,"hits":hits,"checks":checked.len()}),
        );
    }
    json!(results)
}

fn main() {
    let input = PathBuf::from(std::env::var("CONTEXT_DIR").unwrap());
    let (_, n, points): (String, usize, Points) =
        serde_json::from_slice(&fs::read(input.join("Beacon-goal.json")).unwrap()).unwrap();
    let regions = Regions::new(&Template::new(n, points).unwrap()).unwrap();
    let (version, _, examples, rows): (String, String, usize, Rows) =
        serde_json::from_slice(&fs::read(input.join("Context-model.json")).unwrap()).unwrap();
    assert_eq!(version, "context/1");
    let model = Model::from_rows(&regions, examples, rows).unwrap();
    let dir = Path::new("target/challenge-samples");
    fs::create_dir_all(dir).unwrap();
    for id in 0..=255u8 {
        if TRAIN.contains(&(id & 127)) {
            continue;
        }
        let mut data = json!({"id":id});
        for style in STYLES {
            let image = match style.strip_prefix("fork") {
                Some(d) => fork(id, d.parse().unwrap()),
                None => artwork(id, style),
            };
            data[style] = study(id, &image, &regions, &model);
            if [1, 37, 165].contains(&id) {
                fs::write(dir.join(format!("{style}-{id}.nes")), image).unwrap();
            }
        }
        println!("Challenge {data}");
    }
}
