//! Transparent offline baselines. These are not trained models.

use arena_model::Policy;
use arena_protocol::{Observation, RAM_BYTES};

pub struct Constant(pub u8);

impl Policy for Constant {
    fn decide(&mut self, _: &Observation) -> Result<u8, String> {
        Ok(self.0)
    }
}

/// Measure one idle frame, then probe each button in order. Repeat the first
/// button that changes a byte outside the idle delta. No address or goal is given.
#[derive(Default)]
pub struct Probe {
    previous: Option<Observation>,
    idle_delta: Vec<bool>,
    last: u8,
    selected: Option<u8>,
}

impl Probe {
    pub fn selected(&self) -> Option<u8> {
        self.selected
    }
}

impl Policy for Probe {
    fn decide(&mut self, view: &Observation) -> Result<u8, String> {
        if let Some(mask) = self.selected {
            return Ok(mask);
        }
        let Some(prev) = self.previous.replace(view.clone()) else {
            return Ok(0);
        };
        let changed = |i: usize| prev.ram[i] != view.ram[i];
        if self.idle_delta.is_empty() {
            self.idle_delta = (0..RAM_BYTES).map(changed).collect();
            self.last = 1;
        } else if (0..RAM_BYTES).any(|i| !self.idle_delta[i] && changed(i)) {
            self.selected = Some(self.last);
        } else {
            self.last = self.last.rotate_left(1);
        }
        Ok(self.last)
    }
}

#[test]
fn learns_an_unrelated_bit_and_address() {
    let mut policy = Probe::default();
    let mut view = Observation {
        boundary: 0,
        ram: Box::new([0; RAM_BYTES]),
    };
    for expected in [0, 1, 2, 4, 4, 4] {
        assert_eq!(policy.decide(&view).unwrap(), expected);
        view.boundary += 1;
        view.ram[700] += 1;
        if expected == 4 {
            view.ram[1789] += 1;
        }
    }
    assert_eq!(policy.selected(), Some(4));
}

/// Deterministic controls for testing what a planning call contributes.
pub enum Priority {
    Oldest,
    Newest,
    Second,
}

impl arena_model::Planner for Priority {
    fn choose(
        &mut self,
        _turn: usize,
        options: &[arena_model::Candidate],
    ) -> Result<usize, String> {
        if options.is_empty() {
            return Err("empty planning menu".into());
        }
        Ok(match self {
            Self::Oldest => 0,
            Self::Newest => options.len() - 1,
            Self::Second => 1.min(options.len() - 1),
        })
    }
}
