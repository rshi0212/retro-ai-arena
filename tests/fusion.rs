//! Extension to the Regions matrix. The only additional observations sent to
//! the matcher are the replayed RAM histories of two equal-duration controls.
use super::{artwork, decoy_image, judge, Game, Nes, Regions, Samples, HOLD};
use arena_training::beacon::fusion::{assess, Evidence};
use arena_training::weave::{until_candidate, Graph, MAX_TRIALS};
use rae_nes::load;
use serde_json::{json, Value};
use std::{collections::BTreeSet, fs, path::Path};

fn replay(image: &[u8], keys: &[u8], mut video: Option<&mut Vec<Vec<u8>>>) -> Vec<Vec<u8>> {
    let mut nes = Nes::cold(load(image).unwrap());
    let mut rows = vec![];
    for &key in keys {
        nes.frame(key).unwrap();
        rows.push(nes.ram().to_vec());
        if let Some(frames) = &mut video {
            frames.push(nes.video());
        }
    }
    rows
}

fn inspect(image: &[u8], route: &[u8], regions: &Regions, expected: &[u8]) -> Evidence {
    let mut video = vec![];
    let mut keys = route.to_vec();
    keys.extend([0; HOLD]);
    let ram = replay(image, &keys, Some(&mut video));
    assert_eq!(ram[route.len() - 1], expected);
    assess(
        regions,
        route,
        &video.iter().map(Vec::as_slice).collect::<Vec<_>>(),
        &ram.iter().map(Vec::as_slice).collect::<Vec<_>>(),
        |control| Ok(replay(image, control, None)),
    )
    .unwrap()
}

fn record(e: &Evidence, route: &[u8]) -> Value {
    let support: usize = e.regions.iter().map(|r| r.pixels).sum();
    let counts = e.contrast.as_ref().map(|c| [c.prefix, c.last, c.joint]);
    json!({"length":route.len(),"strict":e.strict,"support":support,
           "contrast":counts,"matched":e.matched()})
}

fn search(game: Game, id: u8, image: &[u8], samples: &Samples, regions: &Regions) -> Value {
    let mut used = BTreeSet::new();
    let mut logs = vec![];
    let graph = until_candidate(
        &[],
        None,
        MAX_TRIALS,
        |route| {
            assert!(used.insert(route.to_vec()));
            Ok(samples[route].clone())
        },
        |route, at| {
            let e = inspect(image, route, regions, &samples[route]);
            let mut row = record(&e, route);
            row["at"] = at.into();
            logs.push((route.to_vec(), row));
            Ok(e.matched())
        },
    )
    .unwrap();
    assert_eq!(used.len(), graph.trials);
    if graph.stop == "complete" {
        assert_eq!(used.len(), samples.len());
    } else {
        assert_eq!(graph.stop, "candidate");
        assert!(graph.sinks().is_empty() && graph.phrases().is_empty());
    }
    let checks: Vec<_> = logs
        .into_iter()
        .map(|(route, mut row)| {
            row["win"] = judge(game, id, &route).into();
            row
        })
        .collect();
    json!({"probes":graph.trials,"frames":graph.frames,"checks":checks})
}

// Only after the search, evaluate fixed, independently cold-checked losses.
// Never reveal these reference routes to the planner.
fn negative(game: Game, id: u8, image: &[u8], route: &[u8], regions: &Regions) -> Value {
    let ram = replay(&game.image(id), route, None);
    let found = inspect(image, route, regions, ram.last().unwrap());
    assert!(!judge(game, id, route));
    record(&found, route)
}

pub fn study(
    game: Game,
    id: u8,
    graph: &Graph,
    samples: &Samples,
    regions: &Regions,
    demos: &Path,
) {
    let image = artwork(game, id, "mixed");
    let mixed = search(game, id, &image, samples, regions);
    let damaged = search(game, id, &artwork(game, id, "damaged"), samples, regions);
    let mut row = json!({"game":format!("{game:?}"),"id":id,"mixed":mixed,"damaged":damaged});
    if game == Game::Weave && graph.sinks().len() == 2 {
        let mut ends: Vec<_> = graph
            .sinks()
            .into_iter()
            .map(|i| &graph.nodes[i].route)
            .collect();
        ends.sort_by_key(|r| r.len());
        assert_eq!(ends[0].len(), 1);
        let trap = ends[0][0];
        let mut late = ends[1].clone();
        assert!(judge(game, id, &late));
        *late.last_mut().unwrap() = trap;
        let decoy = decoy_image(id, true);
        row["short"] = negative(game, id, &decoy, &[0, trap], regions);
        row["late"] = negative(game, id, &decoy, &late, regions);
        if id == 128 {
            fs::write(demos.join("weave-loss.nes"), decoy).unwrap();
            fs::write(
                demos.join("weave-routes.json"),
                json!({"short":[0,trap],"late":late,"win":ends[1]}).to_string(),
            )
            .unwrap();
        }
    }
    println!("Fusion case {row}");
}

// A harder counterexample. In Relay, the second latch can fail only after
// unlocking the first one. Add the same two graphics to that absorbing loss.
// These inputs and the sprite table are specific to the pinned test generator.
pub fn relay_controls(regions: &Regions, demos: &Path) {
    for id in 0u8..128 {
        let first = id & 7;
        let second = id.rotate_left(1).wrapping_add(4) & 7;
        let route = [1 << first, 1 << second];
        let mut image = Game::Relay.image(id);
        for attr in 0..4 {
            let table = 16 + 0x2000 + attr * 32;
            // State 9 is the failed second latch. Reuse the success badge
            // and a single lit lamp from state 6, without touching gameplay.
            for slot in [8, 20] {
                let i = table + slot * 32;
                image[i + 9] = image[i + 6];
            }
        }
        let result = negative(Game::Relay, id, &image, &route, regions);
        if id == 37 {
            fs::write(demos.join("relay-loss.nes"), image).unwrap();
            fs::write(demos.join("relay-route.json"), json!(route).to_string()).unwrap();
        }
        println!("Fusion relay {}", json!([id, result]));
    }
}
