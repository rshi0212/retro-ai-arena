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
