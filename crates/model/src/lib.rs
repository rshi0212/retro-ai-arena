//! A synchronous, one-pad decision interface for step mode.

use arena_protocol::Observation;

pub trait Policy {
    fn decide(&mut self, view: &Observation) -> Result<u8, String>;

    /// Optional PNG of the same boundary as the RAM observation. No picture
    /// exists at cold start. RAM-only policies need no changes.
    fn decide_with_frame(&mut self, view: &Observation, _png: Option<&[u8]>) -> Result<u8, String> {
        self.decide(view)
    }

    /// The actual last input may differ from a timed-out model proposal.
    fn decide_applied(
        &mut self,
        view: &Observation,
        png: Option<&[u8]>,
        _previous: u8,
    ) -> Result<u8, String> {
        self.decide_with_frame(view, png)
    }
}

/// One unexpanded observation. No cartridge name, goal, score or oracle label.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub route: Vec<u8>,
    pub ram: Vec<[usize; 2]>,
    pub pixels: usize,
    pub image: Option<Vec<u8>>,
}

/// Choose an index in a bounded menu of recorded controller routes.
/// The trusted controller owns the experiment and validates the index.
pub trait Planner {
    fn choose(&mut self, turn: usize, options: &[Candidate]) -> Result<usize, String>;

    /// Propose one follow-up button. The last mask of each route is untried.
    /// Observations describe the common boundary just before that button.
    fn choose_tap(&mut self, turn: usize, options: &[Candidate]) -> Result<usize, String> {
        self.choose(turn, options)
    }
}

/// Each candidate occupies each menu position once. Restore the original
/// indices before voting. A tied lead means abstention.
pub fn rotated_vote(
    options: &[Candidate],
    mut query: impl FnMut(usize, &[Candidate]) -> Result<usize, String>,
) -> Result<(Option<usize>, Vec<usize>), String> {
    let n = options.len();
    if !(2..=8).contains(&n) {
        return Err("invalid rotation width".into());
    }
    let mut rotated = options.to_vec();
    let mut counts = vec![0; n];
    for shift in 0..n {
        let pick = query(shift, &rotated)?;
        if pick >= n {
            return Err("rotation choice outside menu".into());
        }
        counts[(pick + shift) % n] += 1;
        rotated.rotate_left(1);
    }
    let maximum = *counts.iter().max().unwrap();
    let mut leaders = (0..n).filter(|&i| counts[i] == maximum);
    let top = leaders.next().filter(|_| leaders.next().is_none());
    Ok((top, counts))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_only_abstains_and_button_preference_survives() {
        let menu: Vec<_> = (0..7)
            .map(|i| Candidate {
                route: vec![1 << i],
                ram: vec![],
                pixels: 0,
                image: None,
            })
            .collect();
        assert_eq!(rotated_vote(&menu, |_, _| Ok(1)), Ok((None, vec![1; 7])));
        let vote = rotated_vote(&menu, |_, v| {
            Ok(v.iter().position(|c| c.route == [8]).unwrap())
        });
        assert_eq!(vote, Ok((Some(3), vec![0, 0, 0, 7, 0, 0, 0])));
        assert!(rotated_vote(&menu, |_, _| Ok(7)).is_err());
        assert!(rotated_vote(&menu, |_, _| Err("timeout".into())).is_err());
    }
}
