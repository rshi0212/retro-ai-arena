//! Screen-only controllers for the pinned Falling and Flappy NES releases.
//! Feed consecutive 256 × 240 palette-index frames at the specified cadence.
//! Coordinates refer to screen pixels, with y increasing downwards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policy {
    Idle,
    Reactive,
    Predictive,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Decision {
    pub key: u8,
    pub player: (i32, i32),
    pub target: (i32, i32),
    pub coin: Option<(i32, i32)>,
    pub obstacles: Vec<(i32, i32)>,
}

// Centre of a sparse, distinctive sprite colour. Reject implausibly large
// regions (e.g. palette changes on a menu).
fn sprite(video: &[u8], color: u8, rows: std::ops::Range<usize>, width: i32) -> Option<(i32, i32)> {
    let (mut left, mut right, mut top, mut bottom) = (256, -1, 240, -1);
    for y in rows {
        for (x, &c) in video[y * 256..y * 256 + 256].iter().enumerate() {
            if c == color {
                left = left.min(x as i32);
                right = right.max(x as i32);
                top = top.min(y as i32);
                bottom = bottom.max(y as i32);
            }
        }
    }
    (right - left >= 3 && right - left < width && bottom - top < 16)
        .then_some(((left + right + 1) / 2, (top + bottom + 1) / 2))
}

#[derive(Default)]
pub struct Falling {
    last: Vec<(i32, i32)>,
}

impl Falling {
    /// Hold the returned horizontal input for four frames. Release on None.
    pub fn observe(&mut self, video: &[u8], policy: Policy) -> Option<Decision> {
        if video.len() != 256 * 240 {
            return None;
        }
        let player = sprite(video, 8, 48..108, 16)?;
        let coin = sprite(video, 39, 23..240, 9).filter(|&(_, y)| y > 58);
        // Dark 32-pixel leading edge with a lighter underside. Exclude the HUD.
        let mut obstacles = vec![];
        for y in 40..236 {
            let line = &video[y * 256..y * 256 + 256];
            if let Some(x) = line.iter().position(|&c| c == 7) {
                let end = line.iter().rposition(|&c| c == 7).unwrap();
                if end - x >= 31 {
                    for start in x..=end - 31 {
                        if line[start..start + 32].iter().all(|&c| c == 7)
                            && video[(y + 1) * 256 + start..(y + 1) * 256 + start + 32]
                                .contains(&62)
                        {
                            obstacles.push((start as i32 + 16, y as i32));
                            break;
                        }
                    }
                }
            }
        }
        let x = player.0;
        let goal = coin.map_or(128, |c| c.0).clamp(14, 245);
        let mut safe = (14, 245);
        if policy == Policy::Predictive {
            for &(ox, oy) in &obstacles {
                let rise = self
                    .last
                    .iter()
                    .find(|&&(a, b)| a == ox && (1..=12).contains(&(b - oy)))
                    .map_or(6, |&(_, b)| b - oy);
                // Reserve a corridor before the edge reaches the player's feet.
                if oy < 74 || oy > 98 + rise * 7 {
                    continue;
                }
                if ox < 48 || (ox <= 208 && x >= ox) {
                    safe.0 = safe.0.max(ox + 33);
                } else {
                    safe.1 = safe.1.min(ox - 33);
                }
            }
        }
        let target = if safe.0 <= safe.1 {
            goal.clamp(safe.0, safe.1)
        } else {
            x
        };
        let key = if policy == Policy::Idle || (x - target).abs() <= 3 {
            0
        } else if target > x {
            128
        } else {
            64
        };
        self.last.clone_from(&obstacles);
        Some(Decision {
            key,
            player,
            target: (target, player.1),
            coin,
            obstacles,
        })
    }
}

fn opening(video: &[u8]) -> Option<(i32, i32)> {
    // Locate the lower shaft, then read the gap near its edge to avoid
    // occlusion by the score and the player.
    let row = &video[192 * 256..193 * 256];
    let x = (40..=249).find(|&x| row[x..x + 6].iter().all(|&c| c == 25))?;
    for col in [x + 2, (x + 17).min(255)] {
        for y in (16..=136).step_by(8) {
            let at = |i: usize| video[i * 256 + col];
            if at(y - 1) == 56 && at(y + 32) == 56 && (y..y + 32).all(|i| at(i) == 33) {
                return Some((x as i32 - 2, y as i32 + 16));
            }
        }
    }
    None
}

#[derive(Default)]
pub struct Flappy {
    last: Option<(i32, i32)>,
    previous_y: Option<i32>,
    // Estimated vertical velocity in units of 1/32 pixel per frame.
    velocity: i32,
}

impl Flappy {
    /// Sample every two frames. Pulse A for the first frame only.
    pub fn observe(&mut self, video: &[u8], policy: Policy) -> Option<Decision> {
        if video.len() != 256 * 240 {
            return None;
        }
        let player = sprite(video, 7, 0..208, 18)?;
        let y = player.1;
        let dy = y - self.previous_y.replace(y).unwrap_or(y);
        let gap =
            opening(video).or_else(|| self.last.filter(|&(x, _)| x > 42).map(|(x, t)| (x - 2, t)));
        self.last = gap;
        let (edge, goal) = gap.unwrap_or((256, 96));
        let jump = match policy {
            Policy::Idle => false,
            Policy::Reactive => y >= goal + 20 && dy >= 0,
            Policy::Predictive => plan(y, self.velocity, edge, goal),
        };
        self.velocity = if jump {
            -42
        } else {
            (self.velocity + 2).min(250)
        };
        Some(Decision {
            key: u8::from(jump),
            player,
            target: (edge, goal),
            coin: None,
            obstacles: vec![],
        })
    }
}

// Predict in 1/64 pixels to keep calculations deterministic. A tap resets
// velocity to about -21/16 px/frame, gravity adds 1/32 px/frame each tick.
fn plan(y: i32, v: i32, edge: i32, goal: i32) -> bool {
    if edge > 210 {
        return y >= (goal + 26).min(155) && v > 0;
    }
    let entry = edge - 83;
    if entry < -40 {
        return false;
    }
    // Video trails the simulation and input has a frame of latency.
    let coast = |t: i32| 64 * y + t * (2 * v + t);
    let arc = |t: i32| t * (t - 85);
    let samples = (entry.max(2)..=entry + 40).step_by(4);
    let deviation = |t: i32| (coast(t) - goal * 64).abs();
    let mut best = (samples.clone().map(deviation).max().unwrap_or(0), -256);
    // Optional setup tap, then try different take-off times near the
    // nominal apex-centred arc. For difficult approaches also try flapping
    // during the crossing. Ties favour waiting.
    for launch in ((entry - 38).max(0)..=(entry + 38).max(0)).step_by(2) {
        if launch > entry - 6 && best.0 <= 5 * 64 {
            break;
        }
        for first in (0..=launch).step_by(2) {
            let start = coast(first + 2);
            let mut error = (start - 197 * 64).max(0) * 20;
            for t in samples.clone() {
                let height = if t <= first + 2 {
                    coast(t)
                } else {
                    start + arc(t.min(launch + 2) - first - 2) + arc((t - launch - 2).max(0))
                };
                error = error.max((height - goal * 64).abs());
                if error > best.0 {
                    break;
                }
            }
            best = best.min((error, -first));
        }
    }
    best.1 == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_or_invalid_sprite_releases_controls() {
        for frame in [
            vec![7; 2048],
            vec![7; 61440],
            vec![8; 61440],
            vec![0; 61440],
        ] {
            assert!(Flappy::default()
                .observe(&frame, Policy::Predictive)
                .is_none());
            assert!(Falling::default()
                .observe(&frame, Policy::Predictive)
                .is_none());
        }
    }

    fn scene(edge: usize) -> Vec<u8> {
        let mut v = vec![17; 61440];
        v[72 * 256 + 124..72 * 256 + 132].fill(8);
        v[188 * 256 + 156..188 * 256 + 164].fill(39);
        v[edge * 256 + 116..edge * 256 + 148].fill(7);
        v[(edge + 1) * 256 + 117] = 62;
        v
    }

    #[test]
    fn imminent_edge_overrides_coin_while_reactive_chases_it() {
        let mut f = Falling::default();
        let v = scene(109);
        let chase = f.observe(&v, Policy::Reactive).unwrap();
        assert_eq!(chase.coin, Some((160, 188)));
        assert_eq!(chase.key, 128);
        let avoid = f.observe(&v, Policy::Predictive).unwrap();
        assert_eq!(avoid.obstacles, vec![(132, 109)]);
        assert_eq!(avoid.key, 64);
        assert_eq!(f.observe(&v, Policy::Idle).unwrap().key, 0);
    }

    #[test]
    fn faster_approach_changes_corridor_at_same_position() {
        for (before, key) in [(152, 128), (159, 64)] {
            let mut f = Falling::default();
            f.observe(&scene(before), Policy::Predictive);
            assert_eq!(f.observe(&scene(149), Policy::Predictive).unwrap().key, key);
        }
    }

    #[test]
    fn track_occluded_gap_and_expire_it() {
        let mut f = Flappy::default();
        let mut v = vec![33; 61440];
        v[60 * 256 + 66..60 * 256 + 78].fill(7);
        v[192 * 256 + 50..192 * 256 + 70].fill(25);
        v[79 * 256 + 52] = 56;
        v[112 * 256 + 52] = 56;
        assert_eq!(f.observe(&v, Policy::Idle).unwrap().target, (48, 96));
        v[93 * 256 + 52] = 25;
        for x in [46, 44, 42, 256] {
            assert_eq!(f.observe(&v, Policy::Idle).unwrap().target, (x, 96));
        }
    }

    #[test]
    fn same_height_can_require_waiting_or_tapping() {
        assert!(plan(168, 100, 131, 128));
        assert!(!plan(168, -42, 131, 128));
        assert!(!plan(90, 20, 41, 96));
    }
}
