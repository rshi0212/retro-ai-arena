//! Test-only visual transfer. Search reads anonymous RAM and rendered frames.
//! Only this harness knows how to build the fixtures or verify their endings.
mod field_data;
mod fusion;
use arena_training::beacon::{regions::Regions, Points, Template, HOLD};
use arena_training::weave::{until_candidate, MAX_TRIALS};
use field_data::{collect, collect_game, Samples, TRAIN};
use rae_nes::{field::Game, load, Nes};
use serde_json::{json, Value};
use std::{collections::BTreeSet, fs, path::Path};

const STYLES: [&str; 6] = ["original", "shift", "palette", "layout", "mixed", "damaged"];

// Only change artwork in freshly generated RAE fixtures. Sprite tables are
// laid out by attribute then state in the pinned field.rs. Keep logic intact.
fn artwork(game: Game, id: u8, style: &str) -> Vec<u8> {
    let mut image = game.image(id);
    let (prg, chr) = image[16..].split_at_mut(16384);
    if matches!(style, "palette" | "mixed" | "damaged") {
        let colors = [[17, 39], [40, 35], [22, 49], [33, 24]];
        prg[0x216..0x218].copy_from_slice(&colors[usize::from(id % 4)]);
    }
    if style == "damaged" {
        // Remove one corner of the completion tile in both CHR bitplanes.
        chr[0x1060] &= 0x7f;
        chr[0x1068] &= 0x7f;
    }
    for state in 0..32 {
        for slot in 0..6 {
            let y = 0x2000 + slot * 128 + state;
            let x = y + 96;
            if prg[y] == 255 {
                continue;
            }
            if style == "shift" {
                prg[x] -= 12 + id % 24;
                prg[y] += 5 + id % 11;
            } else if matches!(style, "layout" | "mixed" | "damaged") {
                // Swap the outer lamps and put the badge on the opposite
                // side of the header. The two displacements are independent.
                if slot < 3 {
                    prg[x] = 188 - 64 * slot as u8;
                } else if slot == 5 {
                    prg[x] = 20 + id % 48;
                    prg[y] = 23 + id % 13;
                }
            }
        }
    }
    image
}

fn watch(image: &[u8], route: &[u8], ram: &[u8]) -> Vec<Vec<u8>> {
    let mut nes = Nes::cold(load(image).unwrap());
    let mut frames = vec![];
    for &key in route.iter().chain(&[0; HOLD]) {
        nes.frame(key).unwrap();
        frames.push(nes.video());
        if frames.len() == route.len() {
            assert_eq!(nes.ram().as_slice(), ram);
        }
    }
    frames
}

// Cold replay on the unmodified counterpart, independent of palette, layout,
// template and matcher. Verify every pixel of the original completion icon.
fn judge(game: Game, id: u8, route: &[u8]) -> bool {
    let mut nes = Nes::cold(load(&game.image(id)).unwrap());
    for &key in route {
        nes.frame(key).unwrap();
    }
    let pixels = nes.video();
    (0..8).all(|y| {
        (0..8).all(|x| {
            let white = x == 0 || x == 7 || y == 0 || y == 7 || x == y || x + y == 7;
            pixels[(29 + y) * 256 + 200 + x] == if white { 48 } else { 42 }
        })
    })
}

fn support(regions: &Regions, frames: &[&[u8]]) -> usize {
    regions
        .locate(frames)
        .unwrap()
        .iter()
        .map(|r| r.pixels)
        .sum()
}

fn run(
    game: Game,
    id: u8,
    image: &[u8],
    samples: &Samples,
    goal: &Template,
    regions: Option<&Regions>,
) -> Value {
    let mut used = BTreeSet::new();
    let mut checks = vec![];
    let graph = until_candidate(
        &[],
        None,
        MAX_TRIALS,
        |route| {
            assert!(used.insert(route.to_vec()));
            Ok(samples[route].clone())
        },
        |route, at| {
            let video = watch(image, route, &samples[route]);
            let frames: Vec<_> = video.iter().map(Vec::as_slice).collect();
            let score = match regions {
                None => goal.support(&frames)?,
                Some(r) => support(r, &frames),
            };
            checks.push((route.to_vec(), at, score));
            Ok(score == goal.points().len())
        },
    )
    .unwrap();
    assert_eq!(graph.trials, used.len());
    if graph.stop == "candidate" {
        assert!(graph.sinks().is_empty() && graph.phrases().is_empty());
    } else {
        assert_eq!(graph.stop, "complete");
        assert_eq!(used.len(), samples.len());
    }
    let log: Vec<_> = checks
        .iter()
        .map(|(route, at, score)| (route.len(), *at, *score, judge(game, id, route)))
        .collect();
    json!([graph.trials, graph.frames, log])
}

// Isolate visual ambiguity from search. Use a neutral lead-in so the
// one-input loss has a preceding frame, then display both learned shapes
// on that same losing state. A shape match is never a proof of success.
fn decoy(id: u8, failed: &[u8], regions: &Regions) -> [usize; 2] {
    assert_eq!(failed.len(), 1);
    let route = [0, failed[0]];
    assert!(!judge(Game::Weave, id, &route));
    let mut nes = Nes::cold(load(&Game::Weave.image(id)).unwrap());
    for key in route {
        nes.frame(key).unwrap();
    }
    let expected = *nes.ram();
    [false, true].map(|both| {
        let image = decoy_image(id, both);
        let video = watch(&image, &route, &expected);
        support(
            regions,
            &video.iter().map(Vec::as_slice).collect::<Vec<_>>(),
        )
    })
}

fn decoy_image(id: u8, both: bool) -> Vec<u8> {
    let mut image = artwork(Game::Weave, id, "mixed");
    // Move the loss badge away from existing text, into the header.
    // Keep its own palette so this tests color classes, not RGB values.
    for attr in [0, 3] {
        let i = 16 + 0x2000 + attr * 32;
        image[i + 12 * 32 + 4] = image[i + 20 * 32 + 3];
    }
    if both {
        // Copy one lit lamp into the losing state's OAM table.
        for attr in 0..4 {
            let i = 16 + 0x2000 + (8 + attr) * 32;
            image[i + 4] = image[i + 3];
        }
    }
    image
}

fn main() {
    let path = std::env::var("BEACON_GOAL").expect("provide the original Weave template");
    let (format, count, points): (String, usize, Points) =
        serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(format, "beacon/1");
    let goal = Template::new(count, points).unwrap();
    let regions = Regions::new(&goal).unwrap();
    let demos = Path::new("target/region-samples");
    fs::create_dir_all(demos).unwrap();
    for game in [Game::Weave, Game::Tempo, Game::Pulse] {
        for id in 0u8..=255 {
            let (graph, samples) = match game {
                Game::Weave if TRAIN.contains(&id) => continue,
                Game::Weave => collect(id),
                _ => collect_game(game, id),
            };
            let mut results = vec![];
            for style in STYLES {
                let image = artwork(game, id, style);
                if id == 37 || (game == Game::Weave && id == 128) {
                    fs::write(demos.join(format!("{game:?}-{id}-{style}.nes")), &image).unwrap();
                }
                let exact = run(game, id, &image, &samples, &goal, None);
                let moved = run(game, id, &image, &samples, &goal, Some(&regions));
                results.push((style, exact, moved));
            }
            fusion::study(game, id, &graph, &samples, &regions, demos);
            let mut wins = 0;
            let mut challenge = None;
            for sink in graph.sinks() {
                let route = &graph.nodes[sink].route;
                if judge(game, id, route) {
                    wins += 1;
                } else {
                    assert_eq!(game, Game::Weave);
                    challenge = Some(decoy(id, route, &regions));
                }
            }
            assert_eq!(wins, 1);
            println!(
                "Regions case {}",
                json!([
                    format!("{game:?}"),
                    id,
                    graph.trials,
                    graph.frames,
                    results,
                    challenge
                ])
            );
        }
    }
    fusion::relay_controls(&regions, demos);
}
