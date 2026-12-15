//! Two-button interventions. No cartridge identifier, prior RAM address
//! or terminal marker enters these functions.
use arena_protocol::legal;

pub const MAX_HORIZON: usize = 8;

pub fn is_pair(mask: u8) -> bool {
    legal(mask) && mask.count_ones() == 2
}

pub fn parts(mask: u8) -> Option<(u8, u8)> {
    if !is_pair(mask) {
        return None;
    }
    let low = mask & mask.wrapping_neg();
    Some((low, mask ^ low))
}

/// The transferable hint is an unordered, canonical set. It cannot encode
/// addresses, timings or an ordered plan. All other pairs remain eligible.
pub fn schedule(prior: &[u8], singles_only: bool) -> Result<Vec<u8>, String> {
    if prior.iter().any(|&key| !is_pair(key))
        || prior.windows(2).any(|w| w[0] >= w[1])
        || singles_only && !prior.is_empty()
    {
        return Err("expected sorted distinct legal pairs".into());
    }
    let mut keys = vec![0, 1, 2, 4, 8, 16, 32, 64, 128];
    if !singles_only {
        keys.extend_from_slice(prior);
        keys.extend((1u8..=255).filter(|k| is_pair(*k) && !prior.contains(k)));
    }
    Ok(keys)
}

#[derive(Debug, PartialEq, Eq)]
pub struct Interaction {
    pub offset: usize,
    /// Zero is the frame of the press. At least two consecutive frames of
    /// separation from all controls are required through the end of the trace.
    pub lag: usize,
    /// Per-frame values in the order wait, low, high, simultaneous pair.
    pub values: Vec<[u8; 4]>,
}

pub fn contrast(traces: [&[Vec<u8>]; 4]) -> Result<Vec<Interaction>, String> {
    let n = traces[0].len();
    let width = traces[0].first().map_or(0, Vec::len);
    if !(2..=MAX_HORIZON + 1).contains(&n)
        || width == 0
        || traces
            .iter()
            .any(|t| t.len() != n || t.iter().any(|row| row.len() != width))
    {
        return Err("invalid matched traces".into());
    }
    let mut found = vec![];
    for offset in 0..width {
        let read = |i: usize| traces.map(|trace| trace[i][offset]);
        let mut lag = n;
        while lag > 0 {
            let [idle, a, b, both] = read(lag - 1);
            if idle != a || idle != b || both == idle {
                break;
            }
            lag -= 1;
        }
        if n - lag >= 2 {
            found.push(Interaction {
                offset,
                lag,
                values: (0..n).map(read).collect(),
            });
        }
    }
    Ok(found)
}

/// Observational sinks only. Even a unique sink can be a loss or a pause.
/// Never infer from an incomplete or inconsistent graph.
pub fn sinks(edges: &[Vec<usize>], width: usize) -> Option<Vec<usize>> {
    if edges.is_empty()
        || width == 0
        || edges
            .iter()
            .any(|row| row.len() != width || row.iter().any(|&target| target >= edges.len()))
    {
        return None;
    }
    Some(
        (1..edges.len())
            .filter(|&i| edges[i].iter().all(|&t| t == i))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controls_exclude_button_echo_timer_and_single_button_changes() {
        let sample = |key| {
            (0..6u8)
                .map(|i| {
                    vec![
                        i,
                        if i == 0 { key } else { 0 },
                        key & 1,
                        u8::from(key == 3 && i >= 3),
                        u8::from(key == 3 && i == 5),
                    ]
                })
                .collect::<Vec<_>>()
        };
        let v = [0, 1, 2, 3].map(sample);
        let effects = contrast(v.each_ref().map(Vec::as_slice)).unwrap();
        assert_eq!(effects.len(), 1);
        assert_eq!((effects[0].offset, effects[0].lag), (3, 3));
        assert_eq!(effects[0].values[3], [0, 0, 0, 1]);
        assert!(contrast([&v[0], &v[1], &v[2], &v[3][..3]]).is_err());
    }

    #[test]
    fn priority_never_prunes_or_licenses_opposite_directions() {
        let keys = schedule(&[5, 129], false).unwrap();
        assert_eq!(keys.len(), 35);
        assert_eq!(&keys[9..11], &[5, 129]);
        assert_eq!(parts(129), Some((1, 128)));
        assert_eq!(schedule(&[], true).unwrap().len(), 9);
        for bad in [
            vec![48],
            vec![192],
            vec![0],
            vec![7],
            vec![6, 5],
            vec![3, 3],
        ] {
            assert!(schedule(&bad, false).is_err());
        }
    }

    #[test]
    fn simultaneous_terminal_candidates_do_not_resolve_ambiguity() {
        assert_eq!(
            sinks(&[vec![1, 2], vec![1, 1], vec![2, 2]], 2),
            Some(vec![1, 2])
        );
        assert!(sinks(&[vec![1, 0], vec![]], 2).is_none());
        assert!(sinks(&[vec![3, 0]], 2).is_none());
        assert_eq!(sinks(&[vec![0, 0]], 2), Some(vec![]));
    }
}
