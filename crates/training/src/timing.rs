//! A bounded experiment for a hold, a neutral interval and a separate tap.
//! Only anonymous, equal-length observations enter the decision functions.
use arena_protocol::RAM_BYTES;

const KEYS: [u8; 8] = [1, 2, 4, 8, 16, 32, 64, 128];
const MAX_HOLD: usize = 5;
const RELEASE: usize = 4;

#[derive(Debug)]
pub struct Beat {
    pub key: u8,
    pub hold: usize,
    pub gap: usize,
    pub offset: usize,
    pub traces: Vec<Vec<u8>>,
    pub menu: Vec<u8>,
    pub choice: usize,
    pub attempts: Vec<u8>,
    pub changes: Vec<usize>,
}

impl Beat {
    pub fn inputs(&self) -> Vec<u8> {
        let mut keys = vec![self.key; self.hold];
        keys.resize(self.hold + self.gap, 0);
        keys.push(*self.attempts.last().unwrap());
        keys
    }
}

/// Observed samples end before any proposed tap. Never expose its outcome.
pub struct Menu<'a> {
    pub key: u8,
    pub prepared: &'a [u8],
    pub buttons: &'a [u8],
    pub sample: &'a [u8],
    pub control: &'a [u8],
}

/// Old timings and locations are never reused. Only a unique association
/// matching the currently observed key may change the order of probes.
pub fn preference(prior: &[[u8; 2]], key: u8, buttons: &[u8]) -> Option<usize> {
    let mut pairs = prior.iter().filter(|p| p[0] == key);
    let tap = pairs.next()?[1];
    if pairs.next().is_some() {
        return None;
    }
    buttons.iter().position(|&b| b == tap)
}

pub fn valid_prior(pairs: &[[u8; 2]]) -> bool {
    pairs.len() <= 8
        && pairs.iter().enumerate().all(|(i, &[a, b])| {
            a.is_power_of_two()
                && b.is_power_of_two()
                && a != b
                && pairs[..i].iter().all(|p| p[0] != a)
        })
}

fn cue(idle: &[u8], singles: &[Vec<u8>]) -> Option<(u8, usize)> {
    let mut result = None;
    for at in 0..RAM_BYTES {
        let mut response = singles
            .iter()
            .enumerate()
            .filter(|(_, row)| row[at] != idle[at]);
        if let Some((index, _)) = response.next() {
            if response.next().is_none() && result.replace((KEYS[index], at)).is_some() {
                return None;
            }
        }
    }
    result
}

fn interval(row: &[u8], idle: &[u8], hold: usize) -> Option<usize> {
    let different: Vec<_> = row.iter().zip(idle).map(|(a, b)| a != b).collect();
    let active = different.iter().take_while(|&&b| b).count();
    if active <= hold || active == row.len() || different[active..].iter().any(|&b| b) {
        return None;
    }
    Some(active - hold)
}

/// The caller replays the same prefix before each probe. A return of None
/// means insufficient evidence to advance. It never certifies completion.
pub fn discover(
    mut observe: impl FnMut(&[u8]) -> Result<Vec<Vec<u8>>, String>,
    reverse: bool,
    select: impl FnOnce(Menu<'_>) -> Result<usize, String>,
) -> Result<Option<Beat>, String> {
    let mut probe = |keys: &[u8]| {
        let rows = observe(keys)?;
        if rows.len() != keys.len() || rows.iter().any(|r| r.len() < RAM_BYTES) {
            return Err("incomplete timing observations".to_string());
        }
        Ok(rows)
    };
    let idle = probe(&[0; MAX_HOLD + RELEASE + 2])?;
    let mut singles = vec![];
    for key in KEYS {
        singles.push(probe(&[key])?.remove(0));
    }
    let Some((key, offset)) = cue(&idle[0], &singles) else {
        return Ok(None);
    };
    let control: Vec<_> = idle.iter().map(|s| s[offset]).collect();
    let mut traces = vec![];
    let mut windows = vec![];
    for hold in 1..=MAX_HOLD {
        let mut keys = vec![key; hold];
        keys.resize(hold + RELEASE, 0);
        let mut samples = probe(&keys)?;
        let row: Vec<_> = samples.iter().map(|s| s[offset]).collect();
        if let Some(gap) = interval(&row, &control, hold) {
            keys.truncate(hold + gap);
            windows.push((hold, gap, keys, samples.remove(hold + gap - 1)));
        }
        traces.push(row);
    }
    if windows.len() != 1 {
        return Ok(None);
    }
    let (hold, gap, prepared, sample) = windows.remove(0);
    let mut menu: Vec<_> = KEYS.into_iter().filter(|&b| b != key).collect();
    if reverse {
        menu.reverse();
    }
    let choice = select(Menu {
        key,
        prepared: &prepared,
        buttons: &menu,
        sample: &sample,
        control: &idle[prepared.len() - 1],
    })?;
    if choice >= menu.len() {
        return Err("timing choice outside menu".into());
    }
    let mut order = menu.clone();
    order[..=choice].rotate_right(1);
    let mut attempts = vec![];
    let n = prepared.len();
    for tap in order {
        attempts.push(tap);
        let mut keys = prepared.clone();
        keys.extend([tap, 0, 0]);
        let samples = probe(&keys)?;
        // Two neutral frames reject transient button echoes. The effect must
        // begin at the tap and hold the same value through both observations.
        let changes: Vec<_> = (0..RAM_BYTES)
            .filter(|&at| {
                at != offset
                    && (n..n + 3)
                        .all(|i| samples[i][at] == samples[n][at] && samples[i][at] != idle[i][at])
            })
            .collect();
        if !changes.is_empty() {
            return Ok(Some(Beat {
                key,
                hold,
                gap,
                offset,
                traces,
                menu,
                choice,
                attempts,
                changes,
            }));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignore_echo_and_reject_ambiguous_keys() {
        let idle = vec![0; RAM_BYTES];
        let mut singles = vec![idle.clone(); 8];
        for (row, key) in singles.iter_mut().zip(KEYS) {
            row[17] = key;
        }
        assert_eq!(cue(&idle, &singles), None);
        singles[4][75] = 1;
        assert_eq!(cue(&idle, &singles), Some((16, 75)));
        singles[4][74] = 1;
        assert_eq!(cue(&idle, &singles), None);
    }

    #[test]
    fn reject_interrupted_or_truncated_windows() {
        assert_eq!(interval(&[1, 2, 3, 0, 0], &[0; 5], 2), Some(1));
        for row in [
            [1, 2, 0, 0, 0],
            [1, 2, 3, 4, 5],
            [1, 0, 1, 2, 0],
            [1, 2, 3, 0, 1],
        ] {
            assert_eq!(interval(&row, &[0; 5], 2), None);
        }
        assert!(discover(|_| Ok(vec![]), false, |_| unreachable!()).is_err());
    }

    #[test]
    fn transfer_is_conditional_and_excludes_invalid_buttons() {
        let pairs = [[4, 8], [16, 1]];
        assert!(valid_prior(&pairs));
        assert_eq!(preference(&pairs, 4, &[1, 2, 8]), Some(2));
        assert_eq!(preference(&pairs, 2, &[1, 4, 8]), None);
        for bad in [
            vec![[1, 1]],
            vec![[0, 2]],
            vec![[4, 3]],
            vec![[4, 8], [4, 2]],
        ] {
            assert!(!valid_prior(&bad));
        }
    }
}
