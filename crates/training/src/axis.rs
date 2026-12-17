//! Learn one button's motion from sparse video traces. Each experiment
//! starts at the same checkpoint, holds for h frames, then releases.
//! Positions are single-axis pixel coordinates, including the initial frame.

#[derive(Debug, PartialEq, Eq)]
pub struct Model {
    traces: Vec<(usize, Vec<u8>)>,
    latency: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Forecast {
    /// Displacements indexed by hold time, zero through the deadline.
    pub sustained: Vec<i32>,
    pub release: Vec<i32>,
    /// Leave-one-out absolute errors, or squared errors after calibration.
    pub errors: [u32; 2],
}

impl Model {
    /// Requires no-input and full-hold controls, at least one interior
    /// release, strictly increasing durations and causal, equal-length traces.
    pub fn fit(traces: Vec<(usize, Vec<u8>)>) -> Option<Self> {
        let (limit, held) = traces.last()?;
        if traces.len() < 3
            || traces[0].0 != 0
            || *limit > 255
            || held.len() != limit + 1
            || traces.windows(2).any(|pair| pair[0].0 >= pair[1].0)
            || traces
                .iter()
                .any(|(h, p)| p.len() != held.len() || p[..=*h] != held[..=*h])
        {
            return None;
        }
        let latency = held.iter().zip(&traces[0].1).position(|(a, b)| a != b)? - 1;
        Some(Self { traces, latency })
    }

    /// Count of frames before the first visible difference from no input.
    pub fn latency(&self) -> usize {
        self.latency
    }

    /// Compare a latency-adjusted stop model to interpolation between
    /// observed releases. Choose independently at each deadline, using only
    /// interior training probes, each omitted from its own prediction.
    pub fn forecast(&self, deadline: usize) -> Option<Forecast> {
        let idle = &self.traces[0].1;
        if deadline == 0 || deadline >= idle.len() {
            return None;
        }
        let held = &self.traces.last()?.1;
        let origin = i32::from(held[0]);
        let sustained: Vec<_> = (0..=deadline)
            .map(|h| {
                let end = (h + self.latency).min(deadline);
                i32::from(idle[deadline]) - origin + i32::from(held[end]) - i32::from(idle[end])
            })
            .collect();
        // All holds longer than the deadline have the same visible prefix.
        let mut knots: Vec<_> = self
            .traces
            .iter()
            .take_while(|(h, _)| *h < deadline)
            .map(|(h, p)| (*h, i32::from(p[deadline]) - origin))
            .collect();
        knots.push((deadline, i32::from(held[deadline]) - origin));
        let mut errors = [0; 2];
        for triple in knots.windows(3) {
            let (h, actual) = triple[1];
            errors[0] += sustained[h].abs_diff(actual);
            errors[1] += interpolate(triple[0], triple[2], h).abs_diff(actual);
        }
        let mut release = vec![knots[0].1];
        for pair in knots.windows(2) {
            for h in pair[0].0 + 1..=pair[1].0 {
                release.push(interpolate(pair[0], pair[1], h));
            }
        }
        Some(Forecast {
            sustained,
            release,
            errors,
        })
    }
}

// Round to nearest pixel, with half pixels away from zero.
fn interpolate((a, x): (usize, i32), (b, y): (usize, i32), h: usize) -> i32 {
    let sum = (b - h) as i32 * x + (h - a) as i32 * y;
    let n = (b - a) as i32;
    sum.signum() * ((sum.abs() + n / 2) / n)
}

impl Forecast {
    /// Re-score the two frozen curves on extra (hold, observed displacement)
    /// pairs from other starting states. Use squared error to penalize large
    /// misses. Reject out-of-range durations and overflow.
    pub fn calibrate(&mut self, samples: &[(usize, i32)]) -> Option<()> {
        if samples.is_empty() {
            return None;
        }
        let mut errors = [0_u32; 2];
        for &(h, delta) in samples {
            for (i, curve) in [&self.sustained, &self.release].iter().enumerate() {
                errors[i] = errors[i].checked_add(curve.get(h)?.abs_diff(delta).checked_pow(2)?)?;
            }
        }
        self.errors = errors;
        Some(())
    }

    /// The simpler stop model breaks ties, including deadlines with no
    /// interior validation data.
    pub fn selected(&self) -> &[i32] {
        if self.errors[1] < self.errors[0] {
            &self.release
        } else {
            &self.sustained
        }
    }
}

/// Invert a displacement curve without assuming monotonic motion.
/// Equal errors prefer fewer pressed frames.
pub fn plan(curve: &[i32], target: i32) -> Option<usize> {
    (0..curve.len()).min_by_key(|&i| curve[i].abs_diff(target))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delay_and_passive_motion_are_preserved() {
        let m = Model::fit(vec![
            (0, vec![50, 51, 52, 53, 54]),
            (1, vec![50, 51, 49, 50, 51]),
            (4, vec![50, 51, 49, 47, 45]),
        ])
        .unwrap();
        assert_eq!(m.latency(), 1);
        let f = m.forecast(4).unwrap();
        assert_eq!(f.sustained, [4, 1, -2, -5, -5]);
        assert_eq!(f.errors, [0, 1]);
        assert_eq!(f.selected(), f.sustained);
        assert_eq!(m.forecast(1).unwrap().errors, [0, 0]);
        assert!(m.forecast(0).is_none() && m.forecast(5).is_none());
    }

    #[test]
    fn withheld_releases_select_a_returning_jump() {
        let m = Model::fit(vec![
            (0, vec![20; 7]),
            (1, vec![20, 16, 20, 20, 20, 20, 20]),
            (2, vec![20, 16, 12, 16, 20, 20, 20]),
            (4, vec![20, 16, 12, 8, 4, 8, 12]),
            (6, vec![20, 16, 12, 8, 4, 3, 2]),
        ])
        .unwrap();
        let f = m.forecast(6).unwrap();
        assert_eq!(f.errors, [20, 4]);
        assert_eq!(f.selected(), [0, 0, 0, -4, -8, -13, -18]);
        assert_eq!(plan(f.selected(), -4), Some(3));
        assert_eq!(plan(&[0, 3, 7, 4, 3], 4), Some(3));
        assert_eq!(plan(&[0, 3, 7, 4, 3], 3), Some(1));
        assert_eq!(plan(&[], 0), None);
    }

    #[test]
    fn calibration_changes_the_choice_without_refitting_or_partial_updates() {
        let mut f = Forecast {
            sustained: vec![0, 5, 10],
            release: vec![0, 2, 10],
            errors: [0, 1],
        };
        assert_eq!(f.selected(), [0, 5, 10]);
        f.calibrate(&[(1, 2), (2, 9)]).unwrap();
        assert_eq!(f.errors, [10, 1]);
        assert_eq!(f.selected(), [0, 2, 10]);
        assert!(f.calibrate(&[]).is_none());
        assert!(f.calibrate(&[(0, 0), (3, 1)]).is_none());
        assert_eq!(f.errors, [10, 1]);
    }

    #[test]
    fn rejects_mismatched_prefixes_and_missing_controls() {
        for probes in [
            vec![],
            vec![(0, vec![1; 3]), (2, vec![1, 2, 3])],
            vec![(0, vec![1; 3]), (1, vec![1, 3, 3]), (2, vec![1, 2, 3])],
            vec![(0, vec![1; 3]), (1, vec![1; 3]), (2, vec![1; 3])],
            vec![(0, vec![1; 3]), (1, vec![1; 2]), (2, vec![1, 2, 3])],
            vec![(0, vec![1; 3]), (1, vec![1; 3]), (1, vec![1; 3])],
        ] {
            assert!(Model::fit(probes).is_none());
        }
    }
}
