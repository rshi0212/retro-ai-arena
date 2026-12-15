//! Separate best wall time and shortest route. Each time is relative to its
//! attempt. The caller supplies the offset since the start of the task.

use arena_results::Verdict;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Best {
    pub first_clear_us: Option<u64>,
    pub speedrun_frames: Option<u32>,
}

impl Best {
    pub fn record(&mut self, offset_us: u64, verdict: Verdict) -> Result<(), &'static str> {
        if let Verdict::Cleared {
            boundary,
            elapsed_us,
        } = verdict
        {
            if boundary == 0 {
                return Err("invalid completion boundary");
            }
            let us = offset_us.checked_add(elapsed_us).ok_or("clock overflow")?;
            self.first_clear_us = Some(self.first_clear_us.map_or(us, |old| old.min(us)));
            self.speedrun_frames = Some(
                self.speedrun_frames
                    .map_or(boundary, |old| old.min(boundary)),
            );
        }
        Ok(())
    }
}

#[test]
fn first_clear_and_best_route_can_have_different_winners() {
    fn cleared(boundary: u32, seconds: u64) -> Verdict {
        Verdict::Cleared {
            boundary,
            elapsed_us: seconds * 1_000_000,
        }
    }
    let mut a = Best::default();
    let mut b = Best::default();
    a.record(0, Verdict::Unfinished).unwrap();
    a.record(200_000_000, cleared(1200, 50)).unwrap();
    a.record(300_000_000, cleared(1060, 60)).unwrap();
    b.record(0, cleared(1450, 380)).unwrap();
    b.record(400_000_000, cleared(980, 40)).unwrap();
    assert_eq!(a.first_clear_us, Some(250_000_000));
    assert_eq!(b.first_clear_us, Some(380_000_000));
    assert_eq!(a.speedrun_frames, Some(1060));
    assert_eq!(b.speedrun_frames, Some(980));
}

#[test]
fn unverified_attempts_do_not_rank() {
    let mut best = Best::default();
    for v in [
        Verdict::Unfinished,
        Verdict::PendingReview,
        Verdict::Invalid,
    ] {
        best.record(0, v).unwrap();
    }
    let clear = Verdict::Cleared {
        boundary: 1,
        elapsed_us: 1,
    };
    assert!(best.record(u64::MAX, clear).is_err());
    assert_eq!(best, Best::default());
}
