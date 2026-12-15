//! Learn a short impulse response from matched cold starts. No image, ROM
//! identifier, task offset, score or terminal flag enters the estimator.
use crate::FRAMES;
use arena_protocol::{Observation, RAM_BYTES};

pub const TRIALS: usize = 5;
const WINDOW: usize = FRAMES / 4;

/// One neutral episode, then two sweeps of all eight buttons. Reverse order
/// on the second pass so that neither elapsed time nor slot identifies a key.
pub fn probe(trial: usize, t: usize) -> u8 {
    if !(1..TRIALS).contains(&trial) || t >= FRAMES || t % WINDOW != 0 {
        return 0;
    }
    let index = ((trial - 1) * 4 + t / WINDOW) % 8;
    1 << if trial <= 2 { index } else { 7 - index }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Weight {
    pub button: u8,
    pub offset: usize,
    pub lag: usize,
    pub delta: i8,
}

#[derive(Default)]
pub struct Model {
    pub weights: Vec<Weight>,
}

/// Training accepts only sequential, complete episodes with the declared
/// inputs. Store raw observations until both sweeps have been checked.
#[derive(Default)]
pub struct Study {
    initial: Option<Observation>,
    episodes: Vec<Vec<Observation>>,
}

impl Study {
    pub fn add<'a>(
        &mut self,
        initial: &Observation,
        rows: impl IntoIterator<Item = (u8, &'a Observation)>,
    ) -> Result<(), &'static str> {
        let trial = self.episodes.len();
        if trial >= TRIALS
            || initial.boundary != 0
            || self.initial.as_ref().is_some_and(|x| x != initial)
        {
            return Err("unmatched reset");
        }
        let mut episode = vec![];
        for (t, (action, obs)) in rows.into_iter().enumerate() {
            if t >= FRAMES || obs.boundary as usize != t + 1 || action != probe(trial, t) {
                return Err("unexpected intervention or timing");
            }
            episode.push(obs.clone());
        }
        if episode.len() != FRAMES {
            return Err("incomplete intervention");
        }
        self.initial.get_or_insert_with(|| initial.clone());
        self.episodes.push(episode);
        Ok(())
    }

    pub fn fit(self) -> Result<Model, &'static str> {
        if self.episodes.len() != TRIALS {
            return Err("missing control or sweep");
        }
        let initial = self.initial.as_ref().unwrap();
        let diff = |trial: usize, t: usize, i: usize| {
            let ep = &self.episodes[trial];
            let before = if t == 0 { initial } else { &ep[t - 1] };
            ep[t].ram[i].wrapping_sub(before.ram[i])
        };
        let mut model = Model::default();
        for offset in 0..RAM_BYTES {
            let mut weight = None;
            let mut count = 0;
            // Separate impulse windows make the design matrix orthogonal.
            // Require zero residual on the reversed sweep. Reject transients,
            // time-varying effects and multi-input bytes instead of guessing.
            for trial in 1..TRIALS {
                for t in 0..FRAMES {
                    let delta = diff(trial, t, offset).wrapping_sub(diff(0, t, offset)) as i8;
                    if delta == 0 {
                        continue;
                    }
                    let lag = t % WINDOW;
                    let current = Weight {
                        button: probe(trial, t - lag),
                        offset,
                        lag,
                        delta,
                    };
                    if weight.as_ref().is_some_and(|x| x != &current) {
                        count = usize::MAX;
                        break;
                    }
                    weight = Some(current);
                    count += 1;
                }
                if count == usize::MAX {
                    break;
                }
            }
            if count == 2 {
                model.weights.push(weight.unwrap());
            }
        }
        Ok(model)
    }
}

impl Model {
    /// Predicted delta relative to the no-input episode, in signed byte units.
    pub fn predict(&self, mask: u8, lag: usize) -> impl Iterator<Item = (usize, i8)> + '_ {
        self.weights
            .iter()
            .filter(move |w| w.lag == lag && mask & w.button != 0)
            .map(|w| (w.offset, w.delta))
    }

    /// The demonstration controller assumes that only one button produces
    /// persistent change. An ambiguous result is not a direction or a goal.
    pub fn unique_action(&self) -> Option<u8> {
        let mut keys = (0..8)
            .map(|i| 1 << i)
            .filter(|&key| (0..WINDOW).any(|lag| self.predict(key, lag).next().is_some()));
        let first = keys.next()?;
        keys.next().is_none().then_some(first)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(extra: bool, noisy: bool) -> Model {
        let mut study = Study::default();
        let initial = Observation {
            boundary: 0,
            ram: Box::new([0; RAM_BYTES]),
        };
        for trial in 0..TRIALS {
            let mut rows = vec![];
            let mut state = initial.clone();
            for t in 0..FRAMES {
                state.boundary += 1;
                state.ram[0] = (t / 2) as u8;
                let button = probe(trial, t);
                state.ram[22] = button;
                if t >= 3 && probe(trial, t - 3) == 64 {
                    state.ram[2010] = if noisy && trial > 2 { 4 } else { 253 };
                }
                if extra && button == 1 {
                    state.ram[93] = 1;
                }
                rows.push((button, state.clone()));
            }
            study
                .add(&initial, rows.iter().map(|(b, r)| (*b, r)))
                .unwrap();
        }
        study.fit().unwrap()
    }

    #[test]
    fn signed_delayed_changes_ignore_clocks_and_temporary_input_copies() {
        let m = run(false, false);
        assert_eq!(m.unique_action(), Some(64));
        assert_eq!(m.predict(64, 3).collect::<Vec<_>>(), vec![(2010, -3)]);
        assert_eq!(m.weights.len(), 1);
        assert!(run(false, true).weights.is_empty());
        assert_eq!(run(true, false).unique_action(), None);
    }

    #[test]
    fn no_partial_or_mixed_trials() {
        let empty = Observation {
            boundary: 0,
            ram: Box::new([0; RAM_BYTES]),
        };
        let mut s = Study::default();
        assert!(s.add(&empty, [(0, &empty)]).is_err());
        assert!(s.fit().is_err());
        assert_eq!(probe(4, 12), 1);
        assert_eq!(probe(3, 0), 128);
    }
}
