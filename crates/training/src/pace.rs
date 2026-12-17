//! Plan EDGERACE controls from the visible progress marker and hit points.
//! The caller owns the simulator and can optionally evaluate trial inputs
//! from identical checkpoints. No replay labels are supplied to the policy.

pub const STEP: usize = 48;
pub const LOOKAHEAD: usize = 72;

/// Left steering intervals, relative to a checkpoint. The baseline always
/// steers right. All candidates hold Up, with B selected by the pace rule.
pub const SWERVES: [(usize, usize); 9] = [
    (0, 0),
    (0, 6),
    (0, 12),
    (0, 20),
    (0, 32),
    (0, 48),
    (12, 24),
    (24, 36),
    (32, 48),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policy {
    Cruise,
    Rush,
    Meter,
    Pace,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hud {
    /// Top of the blue progress icon, counting down toward the finish.
    pub marker: Option<u8>,
    /// Unknown when either digit is hidden by other sprites.
    pub hp: Option<u8>,
}

/// White-pixel glyphs for the ten digits, supplied by the visual adapter.
pub struct Gauge(pub [[u8; 8]; 10]);

impl Gauge {
    pub fn read(&self, frame: &[u8]) -> Option<Hud> {
        if frame.len() != 256 * 240 {
            return None;
        }
        let marker = (24..210)
            .find(|y| frame[y * 256 + 8..y * 256 + 16].contains(&17))
            .map(|y| y as u8);
        let digit = |x: usize| {
            let rows = std::array::from_fn(|i| {
                let start = (9 + i) * 256 + x;
                frame[start..start + 8]
                    .iter()
                    .fold(0u8, |mask, &p| (mask << 1) | u8::from(p == 48))
            });
            self.0
                .iter()
                .position(|&glyph| glyph == rows)
                .map(|n| n as u8)
        };
        let hp = digit(216).zip(digit(224)).map(|(a, b)| 10 * a + b);
        Some(Hud { marker, hp })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Choice {
    pub boost: bool,
    index: usize,
    /// HP visible after each simulated branch, in evaluation order.
    pub trials: Vec<Option<u8>>,
}

impl Choice {
    /// Index into [`SWERVES`] of the committed control.
    pub fn index(&self) -> usize {
        self.index
    }

    pub fn buttons(&self) -> [u8; STEP] {
        let plan = route(self.boost, SWERVES[self.index]);
        std::array::from_fn(|i| plan[i])
    }
}

fn route(boost: bool, (start, end): (usize, usize)) -> [u8; LOOKAHEAD] {
    std::array::from_fn(|t| {
        16 | if boost { 2 } else { 0 } | if (start..end).contains(&t) { 64 } else { 128 }
    })
}

pub struct Driver {
    policy: Policy,
    marker: u8,
}

impl Driver {
    pub fn new(policy: Policy) -> Self {
        Self {
            policy,
            marker: 210,
        }
    }

    /// Reuse the last visible marker on a dropout. Preserve the baseline on
    /// ties. Stop at the first branch that preserves current health, and do
    /// not interpret disappearance of the finish HUD as damage.
    pub fn choose<E>(
        &mut self,
        hud: Hud,
        mut trial: impl FnMut(&[u8; LOOKAHEAD]) -> Result<Option<u8>, E>,
    ) -> Result<Choice, E> {
        if let Some(y) = hud.marker {
            self.marker = y;
        }
        let boost = match self.policy {
            Policy::Cruise => false,
            Policy::Rush => true,
            Policy::Meter | Policy::Pace => self.marker > 190 || self.marker <= 135,
        };
        let mut choice = Choice {
            boost,
            index: 0,
            trials: vec![],
        };
        if let (Policy::Pace, Some(hp)) = (self.policy, hud.hp) {
            if hp > 0 && self.marker > 39 {
                for (i, bend) in SWERVES.into_iter().enumerate() {
                    let score = trial(&route(boost, bend))?;
                    choice.trials.push(score);
                    if score.unwrap_or(0) > choice.trials[choice.index].unwrap_or(0) {
                        choice.index = i;
                    }
                    if score.unwrap_or(0) >= hp {
                        break;
                    }
                }
            }
        }
        Ok(choice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_two_digits_and_tolerate_missing_sprites() {
        let mut pixels = vec![0; 256 * 240];
        let gauge = Gauge(std::array::from_fn(|i| [i as u8 + 1; 8]));
        assert_eq!(
            gauge.read(&pixels),
            Some(Hud {
                marker: None,
                hp: None
            })
        );
        pixels[90 * 256 + 11] = 17;
        for y in 9..17 {
            pixels[256 * y + 223] = 48;
            pixels[256 * y + 229] = 48;
        }
        assert_eq!(
            gauge.read(&pixels),
            Some(Hud {
                marker: Some(90),
                hp: Some(3)
            })
        );
        assert!(gauge.read(&pixels[1..]).is_none());
    }

    #[test]
    fn boost_at_start_and_finish_uses_last_known_marker() {
        let mut driver = Driver::new(Policy::Meter);
        for (y, b) in [
            (None, true),
            (Some(191), true),
            (Some(190), false),
            (None, false),
            (Some(136), false),
            (Some(135), true),
        ] {
            let c = driver
                .choose::<()>(
                    Hud {
                        marker: y,
                        hp: Some(3),
                    },
                    |_| panic!(),
                )
                .unwrap();
            assert_eq!(c.boost, b);
            assert_eq!(c.buttons(), [if b { 146 } else { 144 }; STEP]);
        }
    }

    #[test]
    fn commit_only_the_prefix_of_the_first_safe_plan() {
        let mut d = Driver::new(Policy::Pace);
        let mut scores = [None, Some(2), Some(3), Some(4)].into_iter();
        let result = d
            .choose::<()>(
                Hud {
                    marker: Some(90),
                    hp: Some(3),
                },
                |input| {
                    assert_eq!(input[STEP..], [146; LOOKAHEAD - STEP]);
                    Ok(scores.next().unwrap())
                },
            )
            .unwrap();
        assert_eq!(result.index, 2);
        assert_eq!(result.trials.len(), 3);
        assert_eq!(&result.buttons()[..12], &[82; 12]);
        assert_eq!(&result.buttons()[12..], &[146; 36]);
    }

    #[test]
    fn no_false_rewards_on_dropouts_and_no_hidden_trial_errors() {
        let mut d = Driver::new(Policy::Pace);
        let hud = Hud {
            marker: Some(120),
            hp: Some(2),
        };
        let choice = d.choose::<()>(hud, |_| Ok(Some(1))).unwrap();
        assert_eq!(choice.index, 0);
        assert_eq!(choice.trials.len(), SWERVES.len());
        assert_eq!(d.choose(hud, |_| Err(42)), Err(42));
        for state in [
            Hud {
                marker: Some(39),
                ..hud
            },
            Hud { hp: None, ..hud },
        ] {
            assert!(d
                .choose::<()>(state, |_| panic!())
                .unwrap()
                .trials
                .is_empty());
        }
    }
}
