//! Rank short controller trials from a sequence of visual observations.
//! The caller runs each trial on a fresh clone. Only the selected prefix is committed.

use crate::pace::{LOOKAHEAD, STEP, SWERVES};

pub const CHECKS: [usize; 3] = [STEP, 60, LOOKAHEAD];
pub const DIVES: [(usize, usize); 3] = [(0, 16), (12, 36), (24, 48)];
pub const THRUST: [(u8, usize); 7] = [
    (0, 0),
    (16, 8),
    (32, 8),
    (16, 16),
    (32, 16),
    (16, 24),
    (32, 24),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Last,
    Vigil,
}

/// A visible play indicator can survive an unreadable counter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Signal {
    pub present: bool,
    pub health: Option<u8>,
}

impl Signal {
    /// Look for the ship colour only in the player's 16-pixel column.
    pub fn ship(pixels: &[u8]) -> Option<Self> {
        if pixels.len() != 256 * 240 {
            return None;
        }
        let present = ship_y(pixels).is_some();
        Some(Self {
            present,
            health: present.then_some(1),
        })
    }
}

/// First row of the ship's bright pixels, used to measure a control response.
pub fn ship_y(pixels: &[u8]) -> Option<u8> {
    if pixels.len() != 256 * 240 {
        return None;
    }
    pixels
        .chunks_exact(256)
        .position(|line| line[16..32].contains(&40))
        .map(|y| y as u8)
}

pub const NUDGE: usize = 4;

/// Probe toward the middle, away from either wall. Never commit these keys.
pub fn nudge(y: u8) -> [u8; NUDGE] {
    [if y < 120 { 32 } else { 16 }; NUDGE]
}

pub fn responded(before: u8, after: Option<u8>) -> bool {
    after.is_some_and(|y| if before < 120 { y > before } else { y < before })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Controls {
    Race { boost: bool },
    Ship,
}

impl Controls {
    pub fn count(self) -> usize {
        match self {
            Self::Race { .. } => SWERVES.len() + DIVES.len(),
            Self::Ship => THRUST.len(),
        }
    }

    /// The final 24 frames are the default course, including after a dive.
    pub fn plan(self, index: usize) -> Option<[u8; LOOKAHEAD]> {
        match self {
            Self::Ship => {
                let &(key, hold) = THRUST.get(index)?;
                Some(std::array::from_fn(|i| if i < hold { key } else { 0 }))
            }
            Self::Race { boost } => {
                let (change, (lo, hi)) = if let Some(&span) = SWERVES.get(index) {
                    (16 | 64, span)
                } else {
                    (32 | 64, *DIVES.get(index - SWERVES.len())?)
                };
                Some(std::array::from_fn(|i| {
                    let dir = if (lo..hi).contains(&i) {
                        change
                    } else {
                        16 | 128
                    };
                    dir | (u8::from(boost) << 1)
                }))
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Pick {
    pub index: usize,
    pub keys: [u8; STEP],
    /// Estimated remaining health and simulation frames spent on each probe.
    pub trials: Vec<(u8, usize)>,
}

/// Ask the simulator to advance only the requested segment of a branch.
/// The callback sees a new branch at offset 0. Never carries health between
/// candidates. A missing number retains the last plausible reading in
/// this branch, or a lower bound of one while the indicator is present.
/// A target of zero returns the default route without probing.
pub fn choose<E>(
    controls: Controls,
    mode: Mode,
    target: u8,
    mut advance: impl FnMut(usize, &[u8]) -> Result<Signal, E>,
) -> Result<Pick, E> {
    let mut pick = Pick {
        index: 0,
        keys: [0; STEP],
        trials: vec![],
    };
    if target == 0 {
        pick.keys
            .copy_from_slice(&controls.plan(0).unwrap()[..STEP]);
        return Ok(pick);
    }
    let mut best = 0;
    let checks = match mode {
        Mode::Last => &CHECKS[2..],
        Mode::Vigil => &CHECKS[..],
    };
    for i in 0..controls.count() {
        let plan = controls.plan(i).unwrap();
        let mut estimate = 1;
        let mut start = 0;
        for &end in checks {
            let signal = advance(start, &plan[start..end])?;
            start = end;
            if !signal.present {
                estimate = 0;
                break;
            }
            if let Some(hp) = signal.health.filter(|&hp| hp <= target) {
                estimate = hp;
                if hp < target {
                    break;
                }
            }
        }
        pick.trials.push((estimate, start));
        if i == 0 || estimate > best {
            best = estimate;
            pick.index = i;
            pick.keys.copy_from_slice(&plan[..STEP]);
        }
        if best >= target {
            break;
        }
    }
    Ok(pick)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pace::{Driver, Hud, Policy};

    fn visible(hp: Option<u8>) -> Signal {
        Signal {
            present: true,
            health: hp,
        }
    }
    const LOST: Signal = Signal {
        present: false,
        health: None,
    };

    #[test]
    fn early_exit_resets_offset_and_reuses_only_this_trial() {
        let mut calls = vec![];
        let mut readings = [
            visible(Some(2)),
            visible(Some(3)),
            visible(None),
            visible(Some(7)),
        ]
        .into_iter();
        let pick = choose(
            Controls::Race { boost: true },
            Mode::Vigil,
            3,
            |start, slice| {
                calls.push((start, slice.len()));
                Ok::<_, ()>(readings.next().unwrap())
            },
        )
        .unwrap();
        assert_eq!(calls, [(0, 48), (0, 48), (48, 12), (60, 12)]);
        assert_eq!(pick.trials, [(2, 48), (3, 72)]);
        assert_eq!(pick.index, 1);
        assert_eq!(pick.keys[..6], [82; 6]);
        assert_eq!(pick.keys[6..], [146; 42]);
    }

    #[test]
    fn missing_counter_does_not_mask_a_disappearing_indicator() {
        let mut readings = [
            visible(Some(1)),
            LOST,
            visible(None),
            visible(None),
            visible(None),
        ]
        .into_iter();
        let pick = choose(Controls::Ship, Mode::Vigil, 1, |_, _| {
            Ok::<_, ()>(readings.next().unwrap())
        })
        .unwrap();
        assert_eq!(pick.trials, [(0, 60), (1, 72)]);
        assert_eq!(pick.index, 1);
        assert_eq!(pick.keys[..8], [16; 8]);
        assert_eq!(pick.keys[8..], [0; 40]);
    }

    #[test]
    fn tied_unreadable_trials_retain_first_and_use_no_previous_branch_data() {
        let mut readings = [visible(Some(4)), LOST].into_iter();
        let pick = choose(Controls::Race { boost: false }, Mode::Vigil, 4, |_, _| {
            Ok::<_, ()>(readings.next().unwrap_or(visible(None)))
        })
        .unwrap();
        assert_eq!(pick.trials.len(), 12);
        assert_eq!(pick.trials[0], (0, 60));
        assert!(pick.trials[1..].iter().all(|&p| p == (1, 72)));
        assert_eq!(pick.index, 1);
    }

    #[test]
    fn single_sample_and_dives_keep_normal_tail_and_original_routes() {
        let controls = Controls::Race { boost: true };
        let mut calls = 0;
        let pick = choose(controls, Mode::Last, 2, |start, k| {
            assert_eq!((start, k.len()), (0, 72));
            assert_eq!(k[48..], [146; 24]);
            calls += 1;
            Ok::<_, ()>(if calls == 12 { visible(Some(2)) } else { LOST })
        })
        .unwrap();
        assert_eq!(pick.index, 11);
        assert_eq!(pick.keys[..24], [146; 24]);
        assert_eq!(pick.keys[24..], [98; 24]);
        assert!(controls.plan(12).is_none() && Controls::Ship.plan(7).is_none());
        let mut i = 0;
        Driver::new(Policy::Pace)
            .choose(
                Hud {
                    marker: Some(90),
                    hp: Some(2),
                },
                |plan| {
                    assert_eq!(plan, &controls.plan(i).unwrap());
                    i += 1;
                    Ok::<_, ()>(None)
                },
            )
            .unwrap();
        assert_eq!(i, 9);
    }

    #[test]
    fn ship_mask_is_local_and_checked() {
        let mut screen = vec![0; 256 * 240];
        screen[123 * 256 + 32] = 40;
        assert_eq!(Signal::ship(&screen), Some(LOST));
        screen[123 * 256 + 31] = 40;
        assert_eq!(Signal::ship(&screen), Some(visible(Some(1))));
        assert_eq!(Signal::ship(&screen[1..]), None);
    }

    #[test]
    fn challenge_requires_motion_in_the_requested_direction() {
        assert_eq!(nudge(11), [32; 4]);
        assert_eq!(nudge(217), [16; 4]);
        assert!(responded(11, Some(17)));
        assert!(responded(217, Some(211)));
        assert!(!responded(120, Some(120)));
        assert!(!responded(120, Some(124)));
        assert!(!responded(96, None));
    }

    #[test]
    fn no_trial_after_zero_target_and_no_suppressed_errors() {
        let pick = choose::<()>(Controls::Ship, Mode::Vigil, 0, |_, _| panic!()).unwrap();
        assert!(pick.trials.is_empty());
        assert_eq!(
            choose(Controls::Ship, Mode::Vigil, 1, |_, _| Err(42)),
            Err(42)
        );
    }
}
