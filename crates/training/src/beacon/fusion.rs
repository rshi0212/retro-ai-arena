//! Optional two-intervention check for a visual hypothesis. Both controls
//! start cold and keep the same number of frames as the observed route.
use super::regions::{Region, Regions};
use super::HOLD;
use crate::weave::MAX_STATES;
use arena_protocol::{legal, RAM_BYTES};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Contrast {
    /// Stable changes lost when all inputs before the last one are released.
    pub prefix: usize,
    /// Stable changes lost when only the last input is released.
    pub last: usize,
    /// Intersection by RAM offset, not the smaller of the two counts.
    pub joint: usize,
}

pub struct Evidence {
    pub strict: usize,
    pub regions: Vec<Region>,
    pub contrast: Option<Contrast>,
}

impl Evidence {
    pub fn matched(&self) -> bool {
        self.contrast.as_ref().is_some_and(|c| c.joint > 0)
    }
}

fn contrast(actual: &[&[u8]], prefix_off: &[Vec<u8>], last_off: &[Vec<u8>]) -> Contrast {
    let end = actual.len() - HOLD - 1;
    let mut counts = Contrast::default();
    for i in 0..RAM_BYTES {
        let value = actual[end][i];
        if actual[end - 1][i] == value || actual[end..].iter().any(|r| r[i] != value) {
            continue;
        }
        let differs = |control: &[Vec<u8>]| {
            let other = control[end][i];
            value != other && control[end..].iter().all(|r| r[i] == other)
        };
        let prefix = differs(prefix_off);
        let last = differs(last_off);
        counts.prefix += usize::from(prefix);
        counts.last += usize::from(last);
        counts.joint += usize::from(prefix && last);
    }
    counts
}

/// RAM and video start at the first input and include the two released
/// frames. The replay callback receives the complete control including holds.
/// It returns one raw RAM observation per frame, without scores or labels.
pub fn assess(
    template: &Regions,
    route: &[u8],
    video: &[&[u8]],
    ram: &[&[u8]],
    mut replay: impl FnMut(&[u8]) -> Result<Vec<Vec<u8>>, String>,
) -> Result<Evidence, String> {
    if !(1..MAX_STATES).contains(&route.len())
        || route.iter().any(|&key| !legal(key) || key.count_ones() > 2)
        || ram.len() != route.len() + HOLD
        || video.len() != ram.len()
        || ram.iter().any(|r| r.len() != RAM_BYTES)
    {
        return Err("invalid Fusion observation".into());
    }
    let mut regions = template.locate(video)?;
    let strict = regions.iter().map(|r| r.pixels).sum();
    // Keep at least one change that has never appeared before. Other shapes
    // may have appeared earlier, but must change at the final transition.
    if strict > 0 && strict < template.pixels {
        let recent = template.locate_changes(video, true)?;
        if recent.iter().map(|r| r.pixels).sum::<usize>() == template.pixels {
            regions = recent;
        }
    }
    let mut evidence = Evidence {
        strict,
        regions,
        contrast: None,
    };
    if evidence.regions.iter().map(|r| r.pixels).sum::<usize>() != template.pixels {
        return Ok(evidence);
    }
    let mut control = |mut keys: Vec<u8>| {
        let shared = keys.iter().zip(route).take_while(|(a, b)| a == b).count();
        keys.extend([0; HOLD]);
        let rows = replay(&keys)?;
        if rows.len() != ram.len() || rows.iter().any(|r| r.len() != RAM_BYTES) {
            return Err("invalid Fusion control".to_string());
        }
        let shared = if shared == route.len() {
            ram.len()
        } else {
            shared
        };
        if rows[..shared] != ram[..shared] {
            return Err("Fusion control diverged on shared inputs".into());
        }
        Ok(rows)
    };
    let end = route.len() - 1;
    let mut keys = route.to_vec();
    keys[..end].fill(0);
    let prefix_off = control(keys)?;
    let mut keys = route.to_vec();
    keys[end] = 0;
    let last_off = control(keys)?;
    evidence.contrast = Some(contrast(ram, &prefix_off, &last_off));
    Ok(evidence)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::beacon::{Template, PIXELS};

    fn scene() -> (Regions, Vec<Vec<u8>>, Vec<Vec<u8>>) {
        let points = (0..16).map(|i| (i + i / 8, 1 + (i % 2) as u8)).collect();
        let goal = Template::new(2, points).unwrap();
        let mut video = vec![vec![0; PIXELS]; 5];
        for frame in &mut video[2..] {
            for &(i, color) in goal.points() {
                frame[i] = color;
            }
        }
        let mut ram = vec![vec![0; RAM_BYTES]; 5];
        for row in &mut ram[2..] {
            row[41] = 5;
        }
        (Regions::new(&goal).unwrap(), video, ram)
    }

    fn refs(rows: &[Vec<u8>]) -> Vec<&[u8]> {
        rows.iter().map(Vec::as_slice).collect()
    }

    #[test]
    fn repeat_needs_a_new_anchor_and_two_equal_duration_controls() {
        let (goal, mut video, ram) = scene();
        video[0][..8].copy_from_slice(&[1, 2, 1, 2, 1, 2, 1, 2]);
        let route = [1, 0, 3];
        let mut seen = vec![];
        let result = assess(&goal, &route, &refs(&video), &refs(&ram), |keys| {
            seen.push(keys.to_vec());
            Ok(vec![vec![0; RAM_BYTES]; keys.len()])
        })
        .unwrap();
        assert_eq!(seen, [[0, 0, 3, 0, 0], [1, 0, 0, 0, 0]]);
        assert_eq!(result.strict, 8);
        assert_eq!(result.regions.len(), 2);
        assert!(result.matched());

        // Every color occurred before, or an entire region is missing.
        video[0] = video[2].clone();
        let inspect =
            |f: &[Vec<u8>]| assess(&goal, &route, &refs(f), &refs(&ram), |_| panic!()).unwrap();
        assert!(!inspect(&video).matched());
        video[0].fill(0);
        video[4][0] = 0;
        assert!(!inspect(&video).matched());
    }

    #[test]
    fn a_returning_pixel_cannot_displace_the_only_new_component() {
        let (goal, mut video, ram) = scene();
        video[0] = video[2].clone();
        video[0][28] = 3;
        for frame in &mut video[2..] {
            frame[20..29].copy_from_slice(&[1, 2, 1, 2, 1, 2, 1, 2, 3]);
        }
        let result = assess(&goal, &[1, 2, 3], &refs(&video), &refs(&ram), |_| panic!()).unwrap();
        assert_eq!(result.strict, 8);
        assert!(!result.matched());
    }

    #[test]
    fn unrelated_changes_cannot_be_combined_and_echoes_do_not_count() {
        let (_, _, mut ram) = scene();
        for (t, row) in ram.iter_mut().enumerate() {
            row[3] = t as u8; // clock
            row[4] = u8::from(t == 2); // input echo
            row[5] = 9; // constant
            row[42] = u8::from(t >= 2);
        }
        let mut a = ram.clone();
        let mut b = ram.clone();
        for row in &mut a[2..] {
            row[41] = 0;
        }
        for row in &mut b[2..] {
            row[42] = 0;
        }
        let counts = contrast(&refs(&ram), &a, &b);
        assert_eq!(
            counts,
            Contrast {
                prefix: 1,
                last: 1,
                joint: 0
            }
        );
        b[2][41] = 0; // temporary control difference
        assert_eq!(contrast(&refs(&ram), &a, &b), counts);
        for row in &mut b[2..] {
            row[41] = 1;
        }
        assert_eq!(contrast(&refs(&ram), &a, &b).joint, 1);
    }

    #[test]
    fn a_cold_replay_cannot_rewrite_the_unchanged_prefix() {
        let (goal, video, ram) = scene();
        let check = |route: &[u8], response: Result<Vec<Vec<u8>>, String>| {
            assess(&goal, route, &refs(&video), &refs(&ram), |_| {
                response.clone()
            })
        };
        let mut changed = ram.clone();
        changed[0][0] = 1;
        assert!(check(&[1, 2, 3], Ok(changed)).is_err());
        assert!(check(&[1, 2, 3], Ok(vec![])).is_err());
        assert!(check(&[1, 2, 3], Ok(vec![vec![0; 7]; 5])).is_err());
        assert!(check(&[1, 2, 3], Err("host unavailable".into())).is_err());
        assert!(check(&[0, 0, 3], Ok(vec![vec![0; RAM_BYTES]; 5])).is_err());
        assert!(!check(&[0, 0, 3], Ok(ram.clone())).unwrap().matched());
        assert!(check(&[48, 0, 1], Ok(ram.clone())).is_err());
        assert!(check(&[1, 2], Ok(ram.clone())).is_err());
    }
}
