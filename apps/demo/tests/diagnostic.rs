//! In-process test double for fast unit tests. CI also uses the real emulator.

use arena_agent::Probe;
use arena_environment::Environment;
use arena_model::Policy;
use arena_protocol::{Observation, RAM_BYTES};
use arena_referee::diagnostic;
use arena_results::Verdict;
use arena_runtime::runner::{capture, verify};

struct TestMachine(u32, u8, u8);

impl Environment for TestMachine {
    fn observe(&mut self) -> Result<Observation, String> {
        let mut ram = Box::new([0; RAM_BYTES]);
        ram[1] = self.0 as u8;
        ram[0x42] = self.1;
        Ok(Observation {
            boundary: self.0,
            ram,
        })
    }

    fn advance(&mut self, mask: u8) -> Result<Observation, String> {
        self.0 += 1;
        self.1 += u8::from(mask & self.2 != 0);
        self.observe()
    }

    fn seal(self) -> Result<(), String> {
        Ok(())
    }
}

#[test]
fn discovers_key_and_judges_first_crossing_after_seal() {
    let mut agent = Probe::default();
    let t = capture(TestMachine(0, 0, 4), 16, |obs| agent.decide(obs)).unwrap();
    assert_eq!(agent.selected(), Some(4));
    assert_eq!(t.frames().len(), 16);
    let verified = verify(TestMachine(0, 0, 4), &t).unwrap();
    assert_eq!(
        diagnostic(&verified),
        Verdict::Cleared {
            boundary: 9,
            elapsed_us: t.frames()[8].elapsed_us,
        }
    );
    assert!(verify(TestMachine(0, 0, 8), &t).is_err());
}

#[test]
fn idle_is_unfinished_and_illegal_inputs_are_rejected() {
    let idle = capture(TestMachine(0, 0, 1), 16, |_| Ok(0)).unwrap();
    let verified = verify(TestMachine(0, 0, 1), &idle).unwrap();
    assert_eq!(diagnostic(&verified), Verdict::Unfinished);
    assert!(capture(TestMachine(0, 0, 1), 16, |_| Ok(0xc0)).is_err());
    assert!(capture(TestMachine(1, 0, 1), 16, |_| Ok(0)).is_err());
    assert!(capture(TestMachine(0, 0, 1), 0, |_| Ok(0)).is_err());
}
