//! A calibrated visual reader for the public LAB/1 display. It knows the
//! artwork and HUD encoding, never RAM addresses, winning keys or goal rules.
use arena_protocol::{Observation, RAM_BYTES};

pub const FIELDS: [&str; 5] = ["x", "y", "lives", "score", "stage"];

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Reading(pub [Option<u8>; 5]);

/// The sprite has a distinct outline colour. Use only the playfield for the
/// outline, and locate the three HUD symbols by their shapes, not their order.
pub fn measure(pixels: &[u8]) -> Reading {
    if pixels.len() != 256 * 240 {
        return Reading::default();
    }
    let red = |x: usize, y: usize| pixels[256 * y + x] == 0x16;
    let mut values = [None; 5];
    let mut min_x = 256usize;
    let mut min_y = 240usize;
    let mut count = 0;
    for y in 64..176 {
        for x in 0..256 {
            if red(x, y) {
                count += 1;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
            }
        }
    }
    if count >= 8 && min_x >= 2 && min_y >= 6 {
        values[0] = Some((min_x - 2) as u8);
        values[1] = Some((min_y - 6) as u8);
    }
    const ICONS: [[u8; 8]; 3] = [
        [0x66, 0xff, 0xff, 0x7e, 0x3c, 0x18, 0, 0],
        [0x18, 0x3c, 0x7e, 0xff, 0x7e, 0x3c, 0x18, 0],
        [0xfe, 0xaa, 0xfe, 0xaa, 0xfe, 0x80, 0x80, 0x80],
    ];
    let mut ambiguous = [false; 3];
    for y in 0..=56 {
        for x in 0..=228 {
            if !red(x + 3, y) && !red(x + 1, y) {
                continue;
            }
            let glyph: [u8; 8] = std::array::from_fn(|r| {
                (0..8).fold(0, |n, c| (n << 1) | u8::from(red(x + c, y + r)))
            });
            let Some(i) = ICONS.iter().position(|g| *g == glyph) else {
                continue;
            };
            let width = (0..16).take_while(|c| red(x + 12 + *c, y + 2)).count();
            if !(2..6).all(|row| (0..16).all(|col| red(x + 12 + col, y + row) == (col < width))) {
                continue;
            }
            if values[2 + i].is_some() {
                ambiguous[i] = true;
            }
            values[2 + i] = Some(width as u8);
        }
    }
    for i in 0..3 {
        if ambiguous[i] {
            values[2 + i] = None;
        }
    }
    Reading(values)
}

/// Keep every candidate if several bytes match. Constant and partially
/// unreadable streams are deliberately left unlabelled.
pub fn align(views: &[Reading], ram: &[&Observation]) -> [Vec<usize>; 5] {
    std::array::from_fn(|k| {
        if views.len() < 4
            || views.len() != ram.len()
            || ram
                .iter()
                .enumerate()
                .any(|(i, r)| r.boundary as usize != i + 1)
        {
            return vec![];
        }
        let Some(series) = views.iter().map(|v| v.0[k]).collect::<Option<Vec<_>>>() else {
            return vec![];
        };
        if series.iter().all(|v| *v == series[0]) {
            return vec![];
        }
        (0..RAM_BYTES)
            .filter(|&i| ram.iter().zip(&series).all(|(r, v)| r.ram[i] == *v))
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn never_force_a_label_from_ambiguous_or_constant_data() {
        let mut rows = vec![];
        let mut readings = vec![];
        for i in 0..6u8 {
            let mut obs = Observation {
                boundary: u32::from(i) + 1,
                ram: Box::new([0; RAM_BYTES]),
            };
            obs.ram[342] = i;
            obs.ram[1920] = i;
            rows.push(obs);
            readings.push(Reading([Some(i), None, Some(0), None, None]));
        }
        let inputs: Vec<_> = rows.iter().collect();
        let matches = align(&readings, &inputs);
        assert_eq!(matches[0], [342, 1920]);
        assert!(matches[2].is_empty());
        readings[1].0[0] = None;
        assert!(align(&readings, &inputs)[0].is_empty());
        assert_eq!(measure(&[0; 100]), Reading::default());
    }
}
