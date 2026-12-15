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
