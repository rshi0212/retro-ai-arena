//! Fit two-frame vertical motion from video, then plan across the visible gap.
//! The caller supplies screen measurements, never a seed, clock phase or RAM.
const UNIT: i32 = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Model {
    curve: i32,
    fall: i32,
    flap: i32,
    offset: i32,
}

// At sample i a displayed row y means y <= true position < y + 1.
// Intersect the corresponding subpixel intervals for the starting position.
fn interval(rows: &[i32], curve: i32, speed: i32) -> Option<(i32, i32)> {
    let mut lo = 0;
    let mut hi = UNIT - 1;
    for (i, &y) in rows.iter().enumerate() {
        let t = i as i32;
        let a = (y - rows[0]) * UNIT - t * (speed + t * curve);
        lo = lo.max(a);
        hi = hi.min(a + UNIT - 1);
        if lo > hi {
            return None;
        }
    }
    Some((hi - lo + 1, (lo + hi) / 2))
}

fn fit_speed(rows: &[i32], curve: i32) -> Option<(i32, i32, i32)> {
    // The first and last pixels bound the linear term. Prefer a wide
    // feasible interval to a fit dependent on exact rounding.
    let n = rows.len() as i32 - 1;
    let center = (rows[n as usize] - rows[0]) * UNIT / n - curve * n;
    let radius = UNIT / n + 1;
    (center - radius..=center + radius)
        .filter_map(|v| interval(rows, curve, v).map(|(width, offset)| (width, v, offset)))
        .max()
}

impl Model {
    /// One uninterrupted trial. The tap at sample k changes the slope
    /// after sample k+1. Reject short, out-of-bounds or inconsistent traces.
    pub fn fit(rows: &[i32], tap: usize) -> Option<Self> {
        if !(24..=128).contains(&rows.len())
            || tap < 10
            || tap > rows.len() - 12
            || rows.iter().any(|&y| !(0..240).contains(&y))
        {
            return None;
        }
        let first = &rows[..=tap + 1];
        let second = &rows[tap + 1..];
        (1..=UNIT)
            .filter_map(|curve| {
                let (a, fall, offset) = fit_speed(first, curve)?;
                let (b, flap, _) = fit_speed(second, curve)?;
                (flap < 0 && fall >= 0).then_some((a * b, curve, fall, flap, offset))
            })
            .max()
            .map(|(_, curve, fall, flap, offset)| Self {
                curve,
                fall,
                flap,
                offset,
            })
    }

    /// Coefficients in 1/256 pixels. Displacement at sample n is
    /// n * (initial slope + n * quadratic coefficient).
    pub fn parameters(self) -> [i32; 4] {
        [self.curve, self.fall, self.flap, self.offset]
    }

    /// A control using the mean parameters instead of classifying the start.
    pub fn mean(self, other: Self) -> Self {
        Self {
            curve: (self.curve + other.curve) / 2,
            fall: (self.fall + other.fall) / 2,
            flap: (self.flap + other.flap) / 2,
            offset: (self.offset + other.offset) / 2,
        }
    }
}

/// Start without the extra climb. On failure compare thresholds, in
/// half-units of the estimated vertical travel of a single flap.
pub const TRIALS: [u8; 4] = [0, 5, 4, 3];

/// Each row gives the survival times for one training start, in TRIALS
/// order. Refuse to trade away a completed start. Ties keep the first rule.
pub fn learn_climb(rows: &[[u16; 4]], limit: u16) -> Option<u8> {
    if rows.is_empty() || limit == 0 || rows.iter().flatten().any(|&v| v > limit) {
        return None;
    }
    let mut best = (0, 0);
    for (i, &rule) in TRIALS.iter().enumerate() {
        if rows.iter().any(|r| r[0] == limit && r[i] < limit) {
            continue;
        }
        let duration = rows.iter().map(|r| u64::from(r[i])).sum();
        if duration > best.0 {
            best = (duration, rule);
        }
    }
    Some(best.1)
}

#[derive(Clone, Copy)]
struct State {
    y: i32,
    v: i32,
    model: Model,
}
impl State {
    fn height(self, n: i32) -> i32 {
        self.y + n * (self.v + n * self.model.curve)
    }
    fn advance(self, steps: i32, tap: bool) -> Self {
        Self {
            y: self.height(steps),
            v: if tap {
                self.model.flap
            } else {
                (self.v + 2 * steps * self.model.curve).min(240 * UNIT)
            },
            ..self
        }
    }

    fn plan(self, edge: i32, goal: i32, climb: u8) -> bool {
        if edge == 256 {
            return self.y >= 116 * UNIT && self.v > 0;
        }
        // Visible passage, including the leading and trailing edges.
        let start = ((edge - 81) / 2).max(1);
        let end = (edge - 41) / 2;
        if end < start {
            return false;
        }
        let lift = self.model.flap * self.model.flap / (4 * self.model.curve);
        if climb > 0 && self.y - goal * UNIT > i32::from(climb) * lift / 2 {
            return self.v > self.model.flap / 2;
        }
        let mut best = (i32::MAX, 0);
        // Two optional taps; their effects begin one sample later.
        // Equal times merge to one tap. At the end, a tap has no effect.
        for a in (1..=end).rev() {
            let first = self.advance(a, true);
            if first.y >= 199 * UNIT || (a < end && first.y < 39 * UNIT) {
                continue;
            }
            for b in (a..=end).rev() {
                let second = first.advance(b - a, true);
                if second.y >= 199 * UNIT || (b < end && second.y < 39 * UNIT) {
                    continue;
                }
                let mut cost = 0;
                for t in start..=end {
                    let y = if t <= a {
                        self.height(t)
                    } else if t <= b {
                        first.height(t - a)
                    } else {
                        second.height(t - b)
                    };
                    cost = cost.max((y - goal * UNIT - UNIT / 2).abs());
                    if cost >= best.0 {
                        break;
                    }
                }
                best = best.min((cost, -a));
            }
        }
        (end > 1 && best.1 == -1) || best.0 == i32::MAX
    }
}

pub struct Pilot {
    models: Vec<Model>,
    prefix: Vec<i32>,
    state: Option<State>,
    climb: u8,
    width: i32,
}

impl Pilot {
    pub fn new(models: &[Model], climb: u8) -> Option<Self> {
        if models.is_empty() || !TRIALS.contains(&climb) {
            return None;
        }
        Some(Self {
            models: models.to_vec(),
            prefix: vec![],
            state: None,
            climb,
            width: UNIT - 1,
        })
    }
    pub fn selected(&self) -> Option<Model> {
        self.state.map(|s| s.model)
    }

    /// Returns the A pulse and the next predicted row, two frames later.
    /// Release on None during initial identification. The screen adapter
    /// uses x=256 while the next pipe is still out of view.
    pub fn step(&mut self, y: i32, (edge, goal): (i32, i32)) -> Option<(bool, i32)> {
        if !(0..240).contains(&y) || !(0..=256).contains(&edge) || !(0..240).contains(&goal) {
            return None;
        }
        let mut s = if let Some(s) = self.state {
            s
        } else {
            self.prefix.push(y);
            if self.prefix.len() < 12 {
                return None;
            }
            let model = *self.models.iter().min_by_key(|m| {
                self.prefix
                    .iter()
                    .enumerate()
                    .map(|(i, &p)| {
                        let t = i as i32;
                        let expected =
                            self.prefix[0] + (m.offset + t * (m.fall + t * m.curve)) / UNIT;
                        (p - expected).abs()
                    })
                    .sum::<i32>()
            })?;
            State {
                y: self.prefix[0] * UNIT + (UNIT - 1) / 2,
                v: model.fall,
                model,
            }
            .advance(11, false)
        };
        // Preserve feasible subpixel offsets across observations. A
        // contradictory measurement re-anchors the estimate to that row.
        let low = s.y - self.width / 2;
        let high = (low + self.width).min(y * UNIT + UNIT - 1);
        let low = low.max(y * UNIT);
        if low > high {
            s.y = y * UNIT + (UNIT - 1) / 2;
            self.width = UNIT - 1;
        } else {
            self.width = high - low;
            s.y = low + self.width / 2;
        }
        let tap = s.plan(edge, goal, self.climb);
        let next = s.advance(1, tap);
        self.state = Some(next);
        Some((tap, next.y.div_euclid(UNIT)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Artificial two-segment trace, independent of the ROM and its camera.
    fn trace(fall: i32) -> Vec<i32> {
        (0..=80)
            .map(|i| {
                let t = i.min(33);
                let d = i - t;
                50 + (50 + t * (fall + 12 * t) + d * (-600 + 12 * d)) / UNIT
            })
            .collect()
    }

    #[test]
    fn fit_unknown_curvature_from_rounded_pixels() {
        let rows = trace(30);
        let model = Model::fit(&rows, 32).unwrap();
        assert_eq!(model.curve, 12);
        assert!((model.fall - 30).abs() <= 2);
        assert!((model.flap + 600).abs() <= 2);
        for (i, y) in rows.iter().enumerate().take(34) {
            let t = i as i32;
            assert_eq!(
                *y,
                50 + (model.offset + t * (model.fall + t * model.curve)) / UNIT
            );
        }
    }

    #[test]
    fn reject_bad_probe_and_invalid_sensor_input() {
        let mut a = trace(30);
        assert!(Model::fit(&a, usize::MAX).is_none());
        assert!(Model::fit(&a[..10], 2).is_none());
        let model = Model::fit(&a, 32).unwrap();
        a[45] += 10;
        assert!(Model::fit(&a, 32).is_none());
        assert!(Pilot::new(&[], 0).is_none());
        assert!(Pilot::new(&[model], 9).is_none());
        let mut p = Pilot::new(&[model], 0).unwrap();
        assert!(p.step(-1, (255, 100)).is_none());
        assert!(p.step(50, (257, 100)).is_none());
        assert_eq!(p.prefix.len(), 0);
    }

    #[test]
    fn choose_by_visible_prefix_even_if_order_reverses() {
        let first = Model::fit(&trace(30), 32).unwrap();
        let second = Model::fit(&trace(180), 32).unwrap();
        for pair in [[first, second], [second, first]] {
            let mut pilot = Pilot::new(&pair, 0).unwrap();
            let rows = trace(180);
            for y in &rows[..11] {
                assert!(pilot.step(*y, (256, 96)).is_none());
            }
            let (tap, forecast) = pilot.step(rows[11], (256, 96)).unwrap();
            assert_eq!(pilot.selected(), Some(second));
            assert!(!tap && (forecast - rows[12]).abs() <= 1);
        }
    }

    #[test]
    fn recovery_protects_finished_starts_and_keeps_first_tie() {
        assert_eq!(
            learn_climb(&[[100, 99, 100, 100], [10, 100, 80, 80]], 100),
            Some(4)
        );
        assert_eq!(learn_climb(&[[100; 4]; 2], 100), Some(0));
        assert_eq!(learn_climb(&[], 100), None);
        assert_eq!(learn_climb(&[[101; 4]], 100), None);
    }

    #[test]
    fn climbing_uses_fitted_lift_and_waits_while_rising() {
        let model = Model::fit(&trace(30), 32).unwrap();
        let s = State {
            y: 170 * UNIT,
            v: 0,
            model,
        };
        assert!(s.plan(225, 40, 4));
        assert!(!s.advance(1, true).plan(223, 40, 4));
        assert!(!s.plan(40, 40, 4));
    }
}

#[cfg(test)]
mod rounding {
    use super::*;

    #[test]
    fn reset_preserves_both_endpoints_of_the_measured_pixel() {
        let m = Model {
            curve: 16,
            fall: 16,
            flap: -688,
            offset: 0,
        };
        let mut p = Pilot::new(&[m], 0).unwrap();
        p.state = Some(State {
            y: 0,
            v: 240,
            model: m,
        });
        assert_eq!(p.step(50, (256, 96)), Some((false, 51)));
        let center = p.state.unwrap().y;
        assert_eq!(center - p.width / 2, 51 * UNIT);
        assert_eq!(center - p.width / 2 + p.width, 52 * UNIT - 1);
    }
}
