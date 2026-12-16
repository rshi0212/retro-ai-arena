//! Cold observations for the paired visual experiments only.
use rae_nes::{field::Game, load, Nes};

// Cold replay on the unmodified counterpart, independent of palette, layout,
// template and matcher. Verify every pixel of the original completion icon.
pub fn judge(game: Game, id: u8, route: &[u8]) -> bool {
    judge_image(&game.image(id), route)
}

pub fn judge_image(image: &[u8], route: &[u8]) -> bool {
    let mut nes = Nes::cold(load(image).unwrap());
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

pub fn replay(image: &[u8], keys: &[u8], mut video: Option<&mut Vec<Vec<u8>>>) -> Vec<Vec<u8>> {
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

pub fn relay_spoof(id: u8) -> Vec<u8> {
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
    image
}
