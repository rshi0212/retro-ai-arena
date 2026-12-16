//! Shared original Relay fixtures and cold observations for terminal studies.
use super::visual::{relay_spoof, replay};
use arena_training::beacon::{
    context::{scene, Scene},
    fusion::assess,
    regions::Regions,
    HOLD,
};
use rae_nes::field::Game;

// The low-half entries of the earlier 32-seed Stride split, and their
// high-bit partners. Hold out both branch distributions of every other code.
pub const TRAIN: [u8; 16] = [
    6, 8, 11, 29, 39, 56, 67, 71, 78, 87, 91, 99, 106, 112, 116, 122,
];

pub fn artwork(id: u8, style: &str) -> Vec<u8> {
    let mut image = Game::Relay.image(id);
    let loss = match style {
        "clean" => return image,
        "badge" => return relay_spoof(id),
        "copy" => 9,  // second latch, replace every sprite
        "twin" => 13, // sixth latch, identical visual history
        _ => unreachable!(),
    };
    for slot in 0..24 {
        let table = 16 + 0x2000 + slot * 32;
        image[table + loss] = image[table + 6];
    }
    image
}

pub struct Check {
    pub matched: bool,
    pub scene: Option<Scene>,
    pub controls: usize,
}

pub fn check(image: &[u8], keys: &[u8], regions: &Regions, expected: &[u8]) -> Check {
    let mut route = keys.to_vec();
    route.extend([0; HOLD]);
    let mut frames = vec![];
    let ram = replay(image, &route, Some(&mut frames));
    assert_eq!(ram[keys.len() - 1], expected);
    let frames: Vec<_> = frames.iter().map(Vec::as_slice).collect();
    let mut controls = 0;
    let evidence = assess(
        regions,
        keys,
        &frames,
        &ram.iter().map(Vec::as_slice).collect::<Vec<_>>(),
        |route| {
            controls += 1;
            Ok(replay(image, route, None))
        },
    )
    .unwrap();
    Check {
        matched: evidence.matched(),
        controls,
        scene: (keys.len() >= 2).then(|| scene(regions, &frames).unwrap()),
    }
}
