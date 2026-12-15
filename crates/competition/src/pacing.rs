//! One clock per episode. A rate is an experiment setting, not hardware timing.
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Pace {
    Step,
    Realtime(Rate),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Rate(u32);

impl Pace {
    pub fn realtime(fps: u32) -> Result<Self, &'static str> {
        if !(1..=60).contains(&fps) {
            return Err("experiment rate must be 1..60 fps");
        }
        Ok(Self::Realtime(Rate(fps)))
    }

    pub fn fps(self) -> Option<u32> {
        match self {
            Self::Step => None,
            Self::Realtime(Rate(hz)) => Some(hz),
        }
    }

    pub fn deadline(self, boundary: u32) -> Option<Duration> {
        self.fps().map(|hz| Duration::from_nanos(
            1_000_000_000 * u64::from(boundary) / u64::from(hz)
        ))
    }
}

#[test]
fn absolute_schedule_never_accumulates_rounding() {
    assert_eq!(Pace::Step.deadline(2),None);
    assert!(Pace::realtime(0).is_err());
    assert!(Pace::realtime(61).is_err());
    let clock=Pace::realtime(60).unwrap();
    assert_eq!(clock.deadline(60),Some(Duration::from_secs(1)));
    assert_eq!(clock.deadline(3600),Some(Duration::from_secs(60)));
}
