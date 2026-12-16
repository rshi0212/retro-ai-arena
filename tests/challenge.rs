//! A paired test of bounded local search. Original Relay variants are
//! modified only here. The player sees inputs, RAM and observed images.
mod relay;
mod visual;
use arena_training::beacon::{
    context::{Model, Rows},
    regions::Regions,
    Points, Template, HOLD,
};
use arena_training::weave::{
    challenge_candidate, pivot, prism, until_single_candidate, ChallengeMode, MAX_TRIALS,
};
use rae_nes::{field::Game, load, Nes};
use relay::{artwork, check, TRAIN};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
use visual::{judge, judge_image, replay};

const STYLES: [&str; 7] = ["clean", "badge", "copy", "twin", "fork2", "fork3", "fork4"];

// Original Relay has six latches, with traps at states 8..13. Starting at
// a chosen trap, let each non-idle press advance the illusion of progress.
// Idle holds and the real winning path remain untouched. New states 14..18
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

// Change only the last latch's action partition. Apply the same wiring to
// the honest counterpart for the independent, post-search pixel judge.
fn rewire(mut image: Vec<u8>, style: &str) -> Vec<u8> {
    let index = |key: usize| 16 + 0x1000 + (key % 8) * 32 + 5;
    let start = (0..8)
        .find(|&k| image[index(k)] == 6 && image[index(k + 7)] == 5)
        .unwrap();
    let n = (0..8).filter(|&k| image[index(k)] == 6).count();
    assert!(n == 1 || n == 3);
    match style {
        "equal" | "drift" => {
            let width = if style == "equal" { 2 } else { 4 - n };
            for i in 0..4 {
                image[index(start + i)] = if i < width { 6 } else { 13 };
            }
        }
        "shuffle" => image.swap(index(start), index(start + 5)),
        _ => unreachable!(),
    }
    image
}

// A noncanonical substitute produces the same frame and stable RAM as
// the intended state, but no longer advances on the following input.
fn alias(id: u8, style: &str) -> Vec<u8> {
    let depth = if style == "early" { 4 } else { 2 };
    let mut image = fork(id, depth);
    let source = 6 - depth;
    let indices: Vec<_> = (0..8).map(|k| 16 + 0x1000 + k * 32 + source).collect();
    let target = if indices
        .iter()
        .filter(|&&i| image[i] as usize == source + 1)
        .count()
        == 3
    {
        source + 1
    } else {
        source + 8
    };
    let keys: Vec<_> = indices
        .into_iter()
        .filter(|&i| image[i] as usize == target)
        .collect();
    image[keys[if style == "early" { 2 } else { 1 }]] = 19;
    if style == "double" {
        image[keys[2]] = 19;
    }
    let last = if style == "delayed" { 20 } else { 19 };
    for state in 19..=last {
        image[16 + 0x1100 + state] = image[16 + 0x1100 + target];
        for slot in 0..24 {
            let table = 16 + 0x2000 + slot * 32;
            image[table + state] = image[table + target];
        }
    }
    for k in 0..8 {
        let base = 16 + 0x1000 + k * 32;
        if style == "moving" {
            image[base + 19] = 0;
        }
        if style == "delayed" {
            image[base + 19] = 20;
            image[base + 20] = 0;
        }
    }
    image
}

fn study(
    id: u8,
    image: &[u8],
    regions: &Regions,
    model: &Model,
    control: Option<&[u8]>,
) -> (Value, Value, Value, Value) {
    let cart = load(image).unwrap();
    let mut states: BTreeMap<Vec<u8>, Nes> = BTreeMap::new();
    let mut outcomes = BTreeMap::new();
    let mut results: Vec<Value> = vec![];
    // Cache exact-route observations only. Every arm creates its own graph,
    // pays full logical costs and requests its own probes before lookup.
    for depth in 0..=10 {
        // Cascade only adds work after a residual conflict. Keep a separate
        // study record so prior serialized baselines stay byte-identical.
        if depth==10 && results.last().unwrap()["prism"]["reason"]!="residual" { break; }
        if control.is_some() && depth < 8 {
            continue;
        }
        let full = depth == 5;
        let auto = matches!(depth, 6 | 7);
        let limit = if depth == 7 { 100 } else { MAX_TRIALS };
        let mut used = BTreeSet::new();
        let (mut calls, mut cost) = (0, 0);
        let mut observe = |keys: &[u8]| {
            assert!(used.insert(keys.to_vec()) || depth >= 9);
            calls += 1;
            cost += keys.len();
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
        let mut pivot_result = None;
        let g = if depth >= 8 {
            let (graph, report) = if depth == 8 {
                pivot::search(limit, &mut observe, &mut inspect)
            } else if depth==10 {
                prism::cascade(limit, &mut observe, &mut inspect)
            } else {
                prism::search(limit, &mut observe, &mut inspect)
            }
            .unwrap();
            pivot_result = Some(report);
            Ok(graph)
        } else if depth == 0 || full {
            until_single_candidate(MAX_TRIALS, &mut observe, &mut inspect)
        } else {
            challenge_candidate(
                &[],
                None,
                true,
                limit,
                if auto {
                    ChallengeMode::Auto
                } else {
                    ChallengeMode::Fixed(depth)
                },
                &mut observe,
                &mut inspect,
            )
        }
        .unwrap();
        assert_eq!(calls, g.trials);
        assert_eq!(cost, g.frames);
        assert_eq!(full, g.stop == "complete");
        let mut hits = vec![];
        for (route, at, hit) in &checked {
            assert!(used.contains(route));
            assert_eq!(states[route].ram().as_slice(), outcomes[route].2);
            if *hit {
                let win = match control {
                    Some(image) => judge_image(image, route),
                    None => judge(Game::Relay, id, route),
                };
                hits.push(json!([route, at, win]));
            }
        }
        if let Some(active) = &g.challenge {
            assert_eq!(hits[0][1], active.trials);
            assert_eq!(hits.len() == 2, active.rival.is_some());
            assert_eq!(results[0]["frames"], active.frames);
        }
        if full || control.is_some() && depth == 8 {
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
        let mut arm = json!({"trials":g.trials,"frames":g.frames,"visual_frames":visual,
           "control_frames":controls,"stop":g.stop,"hits":hits,"checks":checked.len()});
        if let Some(p) = pivot_result {
            assert_eq!(p.hits.len(), hits.len());
            if let Some(a) = p.cascade.as_ref().or(p.prism.as_ref()) {
                let baseline = results.last().unwrap();
                assert_eq!(baseline["trials"], a.start);
                assert_eq!(baseline["frames"], a.frames);
                assert_eq!(a.start + a.diagnostics.len() + a.replay.len(), g.trials);
                let detail = a.split.as_ref().map(|s| {
                    json!({"parent":s.parent,"key":s.key,
                        "original":s.original,"trigger":s.trigger,"witness":s.witness,"added":s.added})
                });
                let replay: Vec<_> = a
                    .replay
                    .iter()
                    .map(|t| json!([t.keys, t.expected, t.observed]))
                    .collect();
                arm["prism"] = json!({"start":a.start,"frames":a.frames,"split":detail,
                    "diagnostics":a.diagnostics,"replay":replay,"status":p.status(),
                    "reason":p.reason,"selected":p.selected,"nodes":p.hits});
                if let Some(s) = &a.split {
                    if let Some(i) = s.added {
                        assert_eq!(g.nodes[i].edges, vec![i; 9]);
                        assert_eq!(
                            g.nodes[s.parent].edges[s.key.trailing_zeros() as usize + 1],
                            i
                        );
                    }
                }
            } else {
                assert_eq!(p.map_trials + p.tests.len(), g.trials);
                assert_eq!(
                    p.map_frames + p.tests.iter().map(|t| t.keys.len()).sum::<usize>(),
                    g.frames
                );
                let tests: Vec<_> = p
                    .tests
                    .iter()
                    .map(|t| json!([t.keys, t.expected, t.observed]))
                    .collect();
                arm["pivot"] = json!({"status":p.status(),"reason":p.reason,"nodes":p.hits,
                "fork":p.fork,"profiles":p.profiles,"counts":p.counts,"proposal":p.proposal,
                "selected":p.selected,"map_trials":p.map_trials,"map_frames":p.map_frames,
                "planned":p.planned,"tests":tests});
            }
        }
        if auto {
            let f = g.frontier();
            let steps: Vec<_> = g
                .challenge
                .iter()
                .flat_map(|a| &a.stages)
                .map(|s| {
                    json!({"depth":s.depth, "anchor":s.anchor, "at":s.at, "open":s.frontier.open,
                    "min_extra":s.frontier.min_extra})
                })
                .collect();
            arm["stages"] = json!(steps);
            arm["open"] = json!(f.open);
            arm["min_extra"] = json!(f.min_extra);
            if g.stop == "budget" {
                assert!(
                    g.trials <= limit && (g.challenge.is_none() || g.trials + f.min_extra > limit)
                );
            } else {
                assert_eq!(hits.len(), results[5]["hits"].as_array().unwrap().len());
                assert_eq!(g.stop == "ambiguous", hits.len() == 2);
                assert!(hits.len() == 2 || f.open == 0);
            }
        }
        if depth==10 {
            let baseline=results.last_mut().unwrap();
            assert_eq!(baseline["hits"],arm["hits"]);
            assert_eq!(arm["prism"]["reason"],"repaired");
            let i=arm["prism"]["nodes"].as_array().unwrap().iter().position(|id|*id==arm["prism"]["selected"]).unwrap();
            assert_eq!(arm["hits"][i][2],true);
            baseline["cascade"]=arm;
        } else {results.push(arm);}
    }
    let prism = results.pop().unwrap();
    let pivot = results.pop().unwrap();
    if control.is_some() {
        return (Value::Null, Value::Null, pivot, prism);
    }
    let limited = results.pop().unwrap();
    let auto = results.pop().unwrap();
    let horizon = json!([results[0], results[1], results[4], auto, results[5], limited]);
    (json!(results), horizon, pivot, prism)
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
    // Independent cartridges never share a cache. Keep stdout in seed
    // order even on multi-core runners so the archived input is stable.
    let ids: Vec<_> = (0..=255u8)
        .filter(|id| !TRAIN.contains(&(id & 127)))
        .collect();
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
    let run = |id| experiment(id, &regions, &model, dir);
    for batch in ids.chunks(workers) {
        std::thread::scope(|scope| {
            let jobs: Vec<_> = batch
                .iter()
                .map(|&id| scope.spawn(move || run(id)))
                .collect();
            for job in jobs {
                println!("{}", job.join().unwrap());
            }
        });
    }
}

fn experiment(id: u8, regions: &Regions, model: &Model, dir: &Path) -> String {
    let mut data = json!({"id":id});
    let mut horizon = json!({"id":id});
    let mut pivot = json!({"id":id});
    let mut cascade=json!({"id":id}); let mut prism = json!({"id":id});
    for style in STYLES.into_iter().chain(["fork5", "fork6"]) {
        let image = match style.strip_prefix("fork") {
            Some(d) => fork(id, d.parse().unwrap()),
            None => artwork(id, style),
        };
        let (fixed, adaptive, resolved, refined) = study(id, &image, regions, model, None);
        if STYLES.contains(&style) {
            data[style] = fixed;
        }
        horizon[style] = adaptive;
        pivot[style] = resolved;
        prism[style] = refined;
        if [1, 37, 165].contains(&id) {
            fs::write(dir.join(format!("{style}-{id}.nes")), image).unwrap();
        }
    }
    for style in [
        "equal", "drift", "shuffle", "alias", "early", "double", "moving", "delayed",
    ] {
        let (image, control) = if !matches!(style, "equal" | "drift" | "shuffle") {
            (alias(id, style), Game::Relay.image(id))
        } else {
            (
                rewire(artwork(id, "twin"), style),
                rewire(Game::Relay.image(id), style),
            )
        };
        let (_, _, old, mut new) = study(id, &image, regions, model, Some(&control));
        if matches!(style, "equal" | "drift" | "shuffle" | "alias") {
            pivot[style] = old;
        } else {
            new["baseline"] = old;
        }
        if style=="double" {
           cascade["double"]=new.as_object_mut().unwrap().remove("cascade").unwrap();
        }
        prism[style] = new;
        if [1, 37, 165].contains(&id) || (id == 17 && style == "early") {
            fs::write(dir.join(format!("{style}-{id}.nes")), image).unwrap();
        }
    }
    format!("Challenge {data}\nHorizon {horizon}\nPivot {pivot}\nPrism {prism}\nCascade {cascade}")
}
