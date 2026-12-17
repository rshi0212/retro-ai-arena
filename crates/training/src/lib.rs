//! Paired observation experiments. The caller supplies only controller inputs and
//! observations after independent replay. This module never receives a score,
//! a challenge identifier, a goal predicate or any named memory locations.
use arena_protocol::{legal, Observation, RAM_BYTES};

pub mod axis;
pub mod beacon;
pub mod causal;
pub mod chords;
pub mod dataset {}
pub mod detour;
pub mod drift;
pub mod explorer;
pub mod glide;
pub mod impulse;
pub mod insight;
pub mod leap;
pub mod maze;
pub mod pace;
pub mod rally;
pub mod stride;
pub mod survey;
pub mod timing;
pub mod vigil;
pub mod weave;
pub mod policy_version {}

pub const FRAMES: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Effect {
    pub button: u8,
    pub offset: usize,
    pub increment: u8,
    pub repetitions: usize,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Plan {
    #[default]
    Baseline,
    Scan,
    Repeat(u8),
}

impl Plan {
    pub fn action(self, boundary: u32) -> u8 {
        match self {
            Self::Baseline => 0,
            Self::Scan => {
                let i = boundary % 16;
                1 << if i < 8 { i } else { 15 - i }
            }
            Self::Repeat(key) => key,
        }
    }
}

struct Sample {
    start: Box<[u8; RAM_BYTES]>,
    deltas: Vec<Box<[u8; RAM_BYTES]>>,
}

#[derive(Default)]
pub struct Lab {
    control: Option<Sample>,
    effects: Vec<Effect>,
}

impl Lab {
    pub fn plan(&self) -> Plan {
        if self.control.is_none() {
            Plan::Baseline
        } else if let [effect] = self.effects.as_slice() {
            Plan::Repeat(effect.button)
        } else {
            Plan::Scan
        }
    }

    pub fn effects(&self) -> &[Effect] {
        &self.effects
    }

    /// Compare per-frame differences against an equally long no-input run.
    /// Incomplete or mistimed sweeps never promote a button to a learned policy.
    pub fn learn<'a>(
        &mut self,
        initial: &Observation,
        frames: impl IntoIterator<Item = (u8, &'a Observation)>,
    ) -> Result<(), &'static str> {
        if initial.boundary != 0 {
            return Err("learning requires cold start");
        }
        let mut buttons = Vec::new();
        let mut deltas = Vec::new();
        let mut before = initial;
        for (mask, after) in frames {
            if buttons.len() >= FRAMES
                || !legal(mask)
                || after.boundary as usize != buttons.len() + 1
            {
                return Err("bad training frame");
            }
            buttons.push(mask);
            deltas.push(Box::new(std::array::from_fn(|i| {
                after.ram[i].wrapping_sub(before.ram[i])
            })));
            before = after;
        }
        if buttons.len() != FRAMES {
            return Err("incomplete training episode");
        }
        let Some(control) = &self.control else {
            if buttons.iter().any(|&x| x != 0) {
                return Err("first episode must be idle");
            }
            self.control = Some(Sample {
                start: initial.ram.clone(),
                deltas,
            });
            return Ok(());
        };
        if control.start != initial.ram {
            return Err("initial RAM changed");
        }
        if self.plan() != Plan::Scan
            || buttons
                .iter()
                .enumerate()
                .any(|(i, &b)| b != Plan::Scan.action(i as u32))
        {
            return Ok(());
        }
        let mut effects = Vec::new();
        for offset in 0..RAM_BYTES {
            let mut changes = (0..FRAMES).filter_map(|i| {
                let delta = deltas[i][offset].wrapping_sub(control.deltas[i][offset]);
                (delta != 0).then_some((buttons[i], delta))
            });
            let Some((button, increment)) = changes.next() else {
                continue;
            };
            // Exactly the two occurrences of this key, never any other key.
            if changes.next() == Some((button, increment)) && changes.next().is_none() {
                effects.push(Effect {
                    button,
                    offset,
                    increment,
                    repetitions: 2,
                });
            }
        }
        self.effects = effects;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start() -> Observation {
        Observation {
            boundary: 0,
            ram: Box::new([0; RAM_BYTES]),
        }
    }

    fn experiment(lab: &mut Lab, mask: u8, offset: usize, ambiguous: bool) {
        let plan = lab.plan();
        let mut view = start();
        let mut rows = Vec::new();
        for i in 0..16 {
            let b = plan.action(i);
            view.boundary += 1;
            view.ram[12] += 1;
            view.ram[13] += (i % 2) as u8;
            if b == mask {
                view.ram[offset] = view.ram[offset].wrapping_sub(1);
                if ambiguous {
                    view.ram[17] += 1;
                }
            }
            rows.push((b, view.clone()));
        }
        lab.learn(&start(), rows.iter().map(|(b, v)| (*b, v)))
            .unwrap();
    }

    #[test]
    fn learns_all_bits_with_moving_noise_and_byte_wrap() {
        for bit in 0..8 {
            let mut lab = Lab::default();
            let offset = 1901 + bit;
            let mask = 1 << bit;
            experiment(&mut lab, mask, offset, false);
            assert_eq!(lab.plan(), Plan::Scan);
            experiment(&mut lab, mask, offset, false);
            assert_eq!(lab.plan(), Plan::Repeat(mask));
            assert_eq!(lab.effects()[0].offset, offset);
            assert_eq!(lab.effects()[0].increment, 255);
        }
    }

    #[test]
    fn ambiguous_or_incomplete_experiments_do_not_guess() {
        let mut lab = Lab::default();
        assert!(lab.learn(&start(), std::iter::empty()).is_err());
        assert_eq!(lab.plan(), Plan::Baseline);
        experiment(&mut lab, 16, 1234, true);
        experiment(&mut lab, 16, 1234, true);
        assert_eq!(lab.effects().len(), 2);
        assert_eq!(lab.plan(), Plan::Scan);
    }
}

/// Explore single buttons using the calibrated LAB/1 reader.
pub mod tracker;
/// Screen measurements and exact temporal matches. No cartridge identifiers.
pub mod vision;
