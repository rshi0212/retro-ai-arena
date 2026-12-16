//! Fixed train/test split and an isolated bank of actual NES observations.
use arena_training::weave::{explore, Graph, MAX_TRIALS};
use rae_nes::{field::Game, load, Nes};
use std::collections::BTreeMap;

// Lowest 32 SHA-256 digests of the ASCII strings stride-v1/0 .. stride-v1/255.
pub const TRAIN: [u8; 32] = [
    6, 8, 11, 29, 39, 56, 67, 71, 78, 87, 91, 99, 106, 112, 116, 122, 129, 135, 152, 154, 160,
    172, 182, 183, 187, 202, 203, 207, 229, 234, 252, 255,
];

pub type Samples = BTreeMap<Vec<u8>, Vec<u8>>;

pub fn collect(id: u8) -> (Graph, Samples) {
    collect_game(Game::Weave, id)
}

pub fn collect_game(game: Game, id: u8) -> (Graph, Samples) {
    let cart = load(&game.image(id)).unwrap();
    let mut states = BTreeMap::new();
    let mut samples = BTreeMap::new();
    let graph = explore(&[], false, MAX_TRIALS, |route| {
        let (&key, prefix) = route.split_last().unwrap();
        let mut game = states.get(prefix).cloned().unwrap_or_else(|| {
            let mut game = Nes::cold(cart.clone());
            for &k in prefix { game.frame(k).unwrap(); }
            game
        });
        game.frame(key).unwrap();
        let ram = game.ram().to_vec();
        states.insert(route.to_vec(), game);
        assert!(samples.insert(route.to_vec(), ram.clone()).is_none());
        Ok(ram)
    }).unwrap();
    assert_eq!(graph.stop, "complete");
    (graph, samples)
}
