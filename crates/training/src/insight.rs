//! Visual feedback and short-term memory for two fixed NES puzzle layouts.
//! No access to the emulator, hidden code, deck order or game score.
use std::collections::BTreeMap;

pub type Code = [u8; 4];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clue {
    pub exact: u8,
    pub misplaced: u8,
}

pub fn compare(guess: Code, mut secret: Code) -> Clue {
    let mut exact = 0;
    let mut misplaced = 0;
    for (i, &v) in guess.iter().enumerate() {
        if secret[i] == v {
            exact += 1;
            secret[i] = 255;
        }
    }
    for (i, &v) in guess.iter().enumerate() {
        if secret[i] != 255 {
            if let Some(j) = secret.iter().position(|&s| s == v) {
                secret[j] = 254;
                misplaced += 1;
            }
        }
    }
    Clue { exact, misplaced }
}

pub fn lights(video: &[u8], row: usize) -> Option<Clue> {
    if video.len() != 61440 || row >= 10 {
        return None;
    }
    let mut clue = Clue {
        exact: 0,
        misplaced: 0,
    };
    for i in 0..4 {
        let x = 107 + 128 * (row / 5) + 8 * (i % 2);
        let y = 33 + 32 * (row % 5) + 8 * (i / 2);
        match video[256 * y + x] {
            41 => clue.exact += 1,
            40 => clue.misplaced += 1,
            5 => (),
            _ => return None,
        }
    }
    Some(clue)
}

pub fn codes(repeats: bool) -> Vec<Code> {
    (0..4096usize)
        .map(|n| std::array::from_fn(|i| ((n >> (9 - 3 * i)) & 7) as u8))
        .filter(|c| repeats || (1..4).all(|i| !c[..i].contains(&c[i])))
        .collect()
}

/// Compare a lexicographic baseline with the minimum expected remaining set.
/// Use the same opening and break ties by lexicographic order in both cases.
pub fn choose(options: &[Code], first: bool, partition: bool) -> Option<Code> {
    if options.is_empty() {
        return None;
    }
    if first {
        return Some([0, 1, 2, 3]);
    }
    if !partition {
        return Some(options[0]);
    }
    options.iter().copied().min_by_key(|&guess| {
        let mut bins = [0usize; 25];
        for &candidate in options {
            let c = compare(guess, candidate);
            bins[5 * c.exact as usize + c.misplaced as usize] += 1;
        }
        bins.iter().map(|n| n * n).sum::<usize>()
    })
}

#[derive(Debug, Clone, Copy)]
pub struct Turn {
    pub guess: Code,
    pub clue: Clue,
    pub before: usize,
    pub after: usize,
}

/// The solver can submit a guess and see the panel only after submission.
pub fn solve(
    repeats: bool,
    partition: bool,
    mut submit: impl FnMut(Code) -> Vec<u8>,
) -> Result<Vec<Turn>, &'static str> {
    let mut options = codes(repeats);
    let mut turns = vec![];
    for row in 0..10 {
        let guess = choose(&options, row == 0, partition).ok_or("no candidates")?;
        let clue = lights(&submit(guess), row).ok_or("missing feedback")?;
        let before = options.len();
        options.retain(|&secret| compare(guess, secret) == clue);
        if options.is_empty() {
            return Err("contradictory feedback");
        }
        turns.push(Turn {
            guess,
            clue,
            before,
            after: options.len(),
        });
        if clue.exact == 4 {
            break;
        }
    }
    Ok(turns)
}

pub type Face = [u8; 256];

/// Column-major index on the 9 by 8 table. Move the arrow off the
/// selected card before capturing the emblem.
pub fn patch(video: &[u8], slot: usize) -> Option<Face> {
    if video.len() != 61440 || slot >= 72 {
        return None;
    }
    let x = 24 + 24 * (slot / 8);
    let y = 20 + 24 * (slot % 8);
    Some(std::array::from_fn(|i| {
        video[(y + i / 16) * 256 + x + i % 16]
    }))
}

#[derive(Default)]
pub struct Table(BTreeMap<usize, Option<Face>>);

impl Table {
    pub fn read(video: &[u8]) -> Option<Self> {
        let mut cells = BTreeMap::new();
        for i in 0..72 {
            let p = patch(video, i)?;
            if p.iter().filter(|&&v| v == 15).count() >= 150
                && p.iter().filter(|&&v| v == 48).count() >= 48
            {
                cells.insert(i, None);
            }
        }
        if !matches!(cells.len(), 10 | 20 | 36 | 52 | 72) {
            return None;
        }
        Some(Self(cells))
    }
    pub fn remaining(&self) -> usize {
        self.0.len()
    }

    /// Collect any known pair first. Otherwise propose two unseen cards.
    /// After immediate recall, only one unknown card may remain.
    pub fn propose(&self) -> Option<(usize, Option<usize>)> {
        for (&i, face) in &self.0 {
            if let Some(face) = face {
                if let Some(j) = self.other(i, face) {
                    return Some((i, Some(j)));
                }
            }
        }
        let mut unseen = self.0.iter().filter_map(|(&i, f)| f.is_none().then_some(i));
        Some((unseen.next()?, unseen.next()))
    }
    pub fn other(&self, i: usize, face: &Face) -> Option<usize> {
        self.0
            .iter()
            .find_map(|(&j, f)| (i != j && f.as_ref() == Some(face)).then_some(j))
    }
    pub fn record(&mut self, i: usize, a: Face, j: usize, b: Face) -> Result<bool, &'static str> {
        if i == j {
            return Err("same card twice");
        }
        for (slot, face) in [(i, &a), (j, &b)] {
            if self
                .0
                .get(&slot)
                .ok_or("missing card")?
                .as_ref()
                .is_some_and(|old| old != face)
            {
                return Err("changed emblem");
            }
        }
        if a == b {
            self.0.remove(&i);
            self.0.remove(&j);
        } else {
            self.0.insert(i, Some(a));
            self.0.insert(j, Some(b));
        }
        Ok(a == b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_symbols_are_consumed_once() {
        let a = [7, 7, 6, 3];
        let b = [6, 7, 4, 7];
        let c = Clue {
            exact: 1,
            misplaced: 2,
        };
        assert_eq!(compare(a, b), c);
        assert_eq!(compare(b, a), c);
        assert_eq!(
            compare([2; 4], [2, 0, 0, 0]),
            Clue {
                exact: 1,
                misplaced: 0
            }
        );
    }

    #[test]
    fn both_halves_of_the_feedback_panel() {
        let mut frame = vec![0; 61440];
        assert!(lights(&frame, 0).is_none());
        for x in [107, 235] {
            for y in [33, 161] {
                for (i, c) in [41, 40, 40, 5].into_iter().enumerate() {
                    frame[(y + i / 2 * 8) * 256 + x + i % 2 * 8] = c;
                }
            }
        }
        for row in [0, 4, 5, 9] {
            assert_eq!(
                lights(&frame, row),
                Some(Clue {
                    exact: 1,
                    misplaced: 2
                })
            );
        }
        assert!(lights(&frame, 10).is_none());
        assert!(lights(&[], 0).is_none());
    }

    #[test]
    fn partition_uses_only_surviving_candidates() {
        assert_eq!(codes(false).len(), 1680);
        assert_eq!(codes(true).len(), 4096);
        let options = [[0; 4], [1; 4], [1, 1, 2, 2]];
        assert_eq!(choose(&options, false, true), Some([1; 4]));
        assert_eq!(choose(&options, false, false), Some([0; 4]));
        assert_eq!(choose(&[], false, true), None);
    }

    #[test]
    fn impossible_panel_stops_before_another_guess() {
        // Three exact matches and one misplaced symbol cannot coexist.
        let mut frame = vec![0; 61440];
        for (i, c) in [41, 41, 41, 40].into_iter().enumerate() {
            frame[(33 + i / 2 * 8) * 256 + 107 + i % 2 * 8] = c;
        }
        let mut count = 0;
        let result = solve(true, true, |_| {
            count += 1;
            frame.clone()
        });
        assert_eq!(result.unwrap_err(), "contradictory feedback");
        assert_eq!(count, 1);
        assert_eq!(
            solve(false, false, |_| vec![]).unwrap_err(),
            "missing feedback"
        );
    }

    #[test]
    fn table_recalls_known_faces_and_rejects_stale_turns() {
        let mut table = Table((0..4).map(|i| (i, None)).collect());
        let (a, b) = ([1; 256], [2; 256]);
        assert_eq!(table.propose(), Some((0, Some(1))));
        assert_eq!(table.record(0, a, 1, b), Ok(false));
        assert_eq!(table.propose(), Some((2, Some(3))));
        assert_eq!(table.other(2, &a), Some(0));
        assert!(table.record(0, b, 2, b).is_err());
        assert_eq!(table.record(2, a, 0, a), Ok(true));
        assert!(table.record(2, a, 0, a).is_err());
        assert_eq!(table.propose(), Some((3, None)));
        assert_eq!(table.record(3, b, 1, b), Ok(true));
        assert_eq!(table.remaining(), 0);
        assert_eq!(table.propose(), None);
    }

    #[test]
    fn reject_partial_and_unrecognised_tables() {
        assert!(patch(&[], 0).is_none());
        let blank = vec![24; 61440];
        assert!(Table::read(&blank).is_none());
        assert!(patch(&blank, 72).is_none());
        assert!(Table::read(&vec![15; 61440]).is_none());
    }
}
