//! A diagnostic episode starts once and progresses by one input frame at a time.

use arena_protocol::Observation;

pub trait Environment: Sized {
    fn observe(&mut self) -> Result<Observation, String>;
    fn advance(&mut self, buttons: u8) -> Result<Observation, String>;
    fn seal(self) -> Result<(), String>;
}
