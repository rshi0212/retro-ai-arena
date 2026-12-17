//! Single-jump planning from Axis release curves. A contact describes a
//! deadline window in input frames and required clearance in pixels.
//! Only the visual adapter below knows the layout of Runner v1.
use crate::axis::Model;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Contact {
    /// Inclusive, counted from the last observation (next input = 1).
    pub first: usize,
    pub last: usize,
    pub height: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Jump {
    pub wait: usize,
    pub hold: usize,
    /// Smallest excess clearance across the expanded contact windows.
    pub spare: i32,
}

/// Index by hold duration, then airborne time. The zero row and column
/// represent no jump and the instant before takeoff, respectively.
#[derive(Debug)]
pub struct Curves(Vec<Vec<i32>>);

impl Curves {
    /// The tracked coordinate decreases on ascent. Correct for the display
    /// delay and subtract the idle trace to reduce pose animation noise.
    pub fn learn(model: &Model, holds: usize, horizon: usize, release: bool) -> Option<Self> {
        if holds == 0 || holds > horizon || horizon > 255 {
            return None;
        }
        let mut curves = vec![vec![0; horizon + 1]; holds + 1];
        for t in 1..=horizon {
            let deadline = t + model.latency();
            let f = model.forecast(deadline)?;
            let offsets = if release { f.release } else { f.sustained };
            for (h, curve) in curves.iter_mut().enumerate() {
                curve[t] = offsets[0] - offsets[h.min(deadline)];
            }
        }
        Some(Self(curves))
    }

    /// Minimize time pressing the button, then maximize worst-case margin,
    /// then prefer earlier takeoff. A plan must cover every contact even
    /// if the jump starts up to `tolerance` frames early or late.
    pub fn plan(&self, contacts: &[Contact], earliest: usize, tolerance: usize) -> Option<Jump> {
        self.plan_with(contacts, earliest, tolerance, |_| true)
    }

    /// Restrict candidate durations, for example to physically measured releases.
    pub fn plan_with(
        &self,
        contacts: &[Contact],
        earliest: usize,
        tolerance: usize,
        allowed: impl Fn(usize) -> bool,
    ) -> Option<Jump> {
        let mut windows = Vec::new();
        for c in contacts {
            if c.first > c.last || c.height <= 0 {
                return None;
            }
            windows.push((
                c.first.checked_sub(tolerance)?,
                c.last.checked_add(tolerance)?,
                c.height,
            ));
        }
        let first = windows.iter().map(|w| w.0).min()?;
        let last = windows.iter().map(|w| w.1).max()?;
        let start = earliest.max(last.saturating_sub(self.0[0].len() - 1));
        for (hold, curve) in self.0.iter().enumerate().skip(1) {
            if !allowed(hold) {
                continue;
            }
            let mut best = None;
            for wait in start..first {
                let spare = windows
                    .iter()
                    .map(|&(lo, hi, height)| {
                        curve[lo - wait..=hi - wait]
                            .iter()
                            .min()
                            .unwrap()
                            .saturating_sub(height)
                    })
                    .min()?;
                if spare >= 0 && best.is_none_or(|j: Jump| j.spare < spare) {
                    best = Some(Jump { wait, hold, spare });
                }
            }
            if best.is_some() {
                return best;
            }
        }
        None
    }
}

/// Read the white pixels on the runner's head in the fixed player lane.
pub fn head(frame: &[u8]) -> Option<u8> {
    if frame.len() != 256 * 240 {
        return None;
    }
    (12..128)
        .find(|y| frame[y * 256 + 16..y * 256 + 32].contains(&48))
        .map(|y| y as u8)
}

/// Sample once per tile of scroll on a grid-aligned frame. A column at
/// x=80 enters the game's two-column collision zone at x=32, 24 frames
/// later. Include contiguous cells of the same obstacle, up to three.
/// The sloped lips of a pit still contain brown ground and are walkable.
pub fn runner(frame: &[u8]) -> Option<Vec<Contact>> {
    if frame.len() != 256 * 240 || !frame[128 * 256..160 * 256].contains(&7) {
        return None;
    }
    let mut contacts = Vec::new();
    for i in 0..3 {
        let x = 80 + 16 * i;
        let any = |y: usize, colors: &[u8]| {
            (y..y + 16).any(|row| {
                // Ignore flames or vehicle outlines spilling into an adjacent cell.
                frame[row * 256 + x + 3..row * 256 + x + 13]
                    .iter()
                    .any(|c| colors.contains(c))
            })
        };
        let height = if any(96, &[16, 39, 48]) {
            31
        } else if any(112, &[16, 39, 48]) {
            15
        } else if !any(128, &[7, 23]) {
            3
        } else {
            break;
        };
        contacts.push(Contact {
            first: 24 + 8 * i,
            last: 39 + 8 * i,
            height,
        });
    }
    Some(contacts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn infer_height_after_latency_and_release() {
        let model = Model::fit(vec![
            (0, vec![9; 6]),
            (2, vec![9, 9, 5, 2, 5, 9]),
            (5, vec![9, 9, 5, 2, 1, 1]),
        ])
        .unwrap();
        let c = Curves::learn(&model, 2, 4, true).unwrap();
        assert_eq!(c.0[2], [0, 4, 7, 4, 0]);
        assert_eq!(
            Curves::learn(&model, 2, 4, false).unwrap().0[2],
            [0, 4, 7, 7, 7]
        );
        assert!(Curves::learn(&model, 2, 5, true).is_none());
    }

    #[test]
    fn shortest_safe_hold_must_clear_the_entire_interval() {
        let c = Curves(vec![
            vec![0; 6],
            vec![0, 4, 1, 4, 0, 0],
            vec![0, 3, 6, 3, 0, 0],
        ]);
        let a = Contact {
            first: 10,
            last: 10,
            height: 3,
        };
        assert_eq!(
            c.plan(&[a], 0, 0),
            Some(Jump {
                wait: 7,
                hold: 1,
                spare: 1
            })
        );
        assert_eq!(
            c.plan(&[a], 0, 1),
            Some(Jump {
                wait: 8,
                hold: 2,
                spare: 0
            })
        );
        assert_eq!(c.plan_with(&[a], 0, 0, |h| h == 2).unwrap().wait, 8);
        assert!(c.plan_with(&[a], 0, 0, |_| false).is_none());
        assert!(c.plan(&[a], 9, 1).is_none());
        assert!(c
            .plan(
                &[
                    a,
                    Contact {
                        first: 15,
                        last: 17,
                        ..a
                    }
                ],
                0,
                0
            )
            .is_none());
        assert!(c.plan(&[a], 0, usize::MAX).is_none());
        assert!(c.plan(&[Contact { last: 9, ..a }], 0, 0).is_none());
        assert!(c.plan(&[], 0, 0).is_none());
    }

    #[test]
    fn invalid_windows_and_unreachable_heights_fail_closed() {
        let c = Curves(vec![vec![0; 3], vec![0, -3, -2]]);
        let mut target = Contact {
            first: 1,
            last: 2,
            height: i32::MAX,
        };
        assert!(c.plan(&[target], 0, 0).is_none());
        target.last = usize::MAX;
        assert!(c.plan(&[target], 0, 1).is_none());
        target.height = 0;
        assert!(c.plan(&[target], 0, 0).is_none());
    }

    #[test]
    fn read_pit_and_tall_wall_but_ignore_sky_runner_and_pit_lips() {
        let mut frame = vec![15; 256 * 240];
        frame[128 * 256..160 * 256].fill(7);
        frame[48 * 256 + 20] = 48;
        frame[96 * 256 + 28] = 48;
        assert_eq!(head(&frame), Some(48));
        assert_eq!(runner(&frame), Some(vec![]));
        for y in 128..144 {
            frame[y * 256 + 80..y * 256 + 96].fill(15);
        }
        frame[99 * 256 + 102] = 39;
        frame[128 * 256 + 115] = 15;
        frame[96 * 256 + 113] = 39;
        assert_eq!(
            runner(&frame),
            Some(vec![
                Contact {
                    first: 24,
                    last: 39,
                    height: 3
                },
                Contact {
                    first: 32,
                    last: 47,
                    height: 31
                }
            ])
        );
        frame[118 * 256 + 92] = 16;
        assert_eq!(runner(&frame).unwrap()[0].height, 15);
        assert!(runner(&frame[1..]).is_none());
        assert!(head(&[]).is_none());
    }
}
