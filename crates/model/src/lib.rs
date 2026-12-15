//! A synchronous, one-pad decision interface for step mode.

use arena_protocol::Observation;

pub trait Policy {
    fn decide(&mut self, view: &Observation) -> Result<u8, String>;
}
