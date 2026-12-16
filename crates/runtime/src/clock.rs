//! Deadlines are measured from the first observation. A missed decision always
//! produces a neutral input. Never move a late action into a later slot.
use arena_competition::pacing::Pace;
use arena_protocol::{legal, Observation};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

type Decision = Result<u8, String>;
type Request = (Observation, Option<Vec<u8>>, u8);
type Response = (u32, Instant, Decision);
type Callback = Box<dyn FnMut(&Observation, Option<&[u8]>, u8) -> Decision + Send>;

enum Driver {
    Step(Callback),
    Timed {
        send: SyncSender<Request>,
        receive: Receiver<Response>,
        busy: bool,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Metrics {
    pub requests: u32,
    pub misses: u32,
}

pub struct Clock {
    origin: Option<Instant>,
    pace: Pace,
    driver: Driver,
    next: u32,
    applied: u8,
    metrics: Metrics,
}

impl Clock {
    pub fn new(
        pace: Pace,
        mut decide: impl FnMut(&Observation, Option<&[u8]>, u8) -> Decision + Send + 'static,
    ) -> Self {
        let driver = if pace == Pace::Step {
            Driver::Step(Box::new(decide))
        } else {
            let (send, work) = sync_channel::<Request>(1);
            let (result, receive) = sync_channel(1);
            thread::spawn(move || {
                while let Ok((view, png, previous)) = work.recv() {
                    let answer = decide(&view, png.as_deref(), previous);
                    if result
                        .send((view.boundary, Instant::now(), answer))
                        .is_err()
                    {
                        break;
                    }
                }
            });
            Driver::Timed {
                send,
                receive,
                busy: false,
            }
        };
        Self {
            origin: None,
            pace,
            driver,
            next: 0,
            applied: 0,
            metrics: Metrics::default(),
        }
    }

    pub fn metrics(&self) -> Metrics {
        self.metrics
    }

    pub fn act(&mut self, view: &Observation, png: Option<&[u8]>) -> Decision {
        if view.boundary != self.next {
            return Err("clock received a stale or skipped observation".into());
        }
        let origin = *self.origin.get_or_insert_with(Instant::now);
        let button = match &mut self.driver {
            Driver::Step(decide) => {
                self.metrics.requests += 1;
                decide(view, png, self.applied)?
            }
            Driver::Timed {
                send,
                receive,
                busy,
            } => {
                let due = origin + self.pace.deadline(self.next + 1).unwrap();
                if *busy {
                    match receive.try_recv() {
                        Ok((_, _, expired)) => {
                            // Discard a stale action. A transport or protocol error
                            // must still stop us from sending another request.
                            expired?;
                            *busy = false;
                        }
                        Err(TryRecvError::Empty) => {}
                        Err(TryRecvError::Disconnected) => {
                            return Err("decision worker closed".into())
                        }
                    }
                }
                let mut chosen = None;
                if !*busy && Instant::now() < due {
                    send.send((view.clone(), png.map(<[u8]>::to_vec), self.applied))
                        .map_err(|_| "decision worker closed")?;
                    *busy = true;
                    self.metrics.requests += 1;
                    match receive.recv_timeout(due.saturating_duration_since(Instant::now())) {
                        Ok((boundary, finished, answer)) => {
                            *busy = false;
                            let response = answer?;
                            if boundary == self.next && finished <= due {
                                chosen = Some(response);
                            }
                        }
                        Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => {
                            return Err("decision worker closed".into())
                        }
                    }
                }
                let wait = due.saturating_duration_since(Instant::now());
                if wait > Duration::ZERO {
                    thread::sleep(wait);
                }
                chosen.unwrap_or_else(|| {
                    self.metrics.misses += 1;
                    0
                })
            }
        };
        if !legal(button) {
            return Err("opposing directions".into());
        }
        self.applied = button;
        self.next += 1;
        Ok(button)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arena_protocol::RAM_BYTES;

    fn view(boundary: u32) -> Observation {
        Observation {
            boundary,
            ram: Box::new([0; RAM_BYTES]),
        }
    }

    #[test]
    fn step_passes_the_last_applied_input_and_rejects_duplicate_slots() {
        let mut c = Clock::new(Pace::Step, |v, _, last| {
            Ok(if v.boundary == 0 { 1 } else { last + 1 })
        });
        assert_eq!(c.act(&view(0), None), Ok(1));
        assert!(c.act(&view(0), None).is_err());
        assert_eq!(c.act(&view(1), None), Ok(2));
        assert_eq!(c.metrics().requests, 2);
    }

    #[test]
    fn slow_player_does_not_block_the_next_frame_or_reuse_expired_buttons() {
        let (release, wait) = sync_channel::<()>(1);
        let mut c = Clock::new(Pace::realtime(40).unwrap(), move |v, _, previous| {
            // The worker can finish the expired request before boundary 2.
            // Its fresh answer for slot 2 may then reach slot 3 as history.
            assert!(previous == 0 || (v.boundary == 3 && previous == 1));
            if v.boundary == 0 {
                wait.recv_timeout(Duration::from_secs(2)).unwrap();
                return Ok(128);
            }
            Ok(1)
        });
        assert_eq!(c.act(&view(0), None), Ok(0));
        assert_eq!(c.act(&view(1), None), Ok(0));
        assert_eq!(
            c.metrics(),
            Metrics {
                requests: 1,
                misses: 2
            }
        );
        release.send(()).unwrap();
        assert_ne!(c.act(&view(2), None).unwrap(), 128);
        assert_ne!(c.act(&view(3), None).unwrap(), 128);
    }
}
