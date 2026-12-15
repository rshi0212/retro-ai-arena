//! Offline matrix for the pinned research ROM generator. Linking both Rust
//! workspaces here keeps test-only knowledge out of the real player process.
use arena_environment::Environment;
use arena_protocol::Observation;
use arena_referee::challenge;
use arena_results::Verdict;
use arena_runtime::runner::{capture, verify};
use arena_training::{Lab, Plan, FRAMES};
use rae_nes::{challenge_image, load, Nes};

struct Console(Nes, u32);

impl Environment for Console {
    fn observe(&mut self) -> Result<Observation, String> {
        Ok(Observation {
            boundary: self.1,
            ram: Box::new(*self.0.ram()),
        })
    }

    fn advance(&mut self, buttons: u8) -> Result<Observation, String> {
        self.0.frame(buttons).map_err(|e| format!("{e:?}"))?;
        self.1 += 1;
        self.observe()
    }

    fn seal(self) -> Result<(), String> {
        assert_eq!(self.1, FRAMES as u32);
        Ok(())
    }
}

fn main() {
    let mut discovered = std::collections::BTreeSet::new();
    let mut completions = [0u32; 3];
    for id in 0..=255 {
        let cart = load(&challenge_image(id)).unwrap();
        let cold = || Console(Nes::cold(cart.clone()), 0);
        let mut learner = Lab::default();
        for (i, count) in completions.iter_mut().enumerate() {
            let plan = learner.plan();
            let trace =
                capture(cold(), FRAMES as u32, |v| Ok(plan.action(v.boundary))).unwrap();
            let checked = verify(cold(), &trace).unwrap();
            let verdict = challenge(&checked, id);
            if let Verdict::Cleared { boundary, .. } = verdict {
                *count += 1;
                assert_eq!(boundary, 6);
                assert_eq!(i, 2);
            } else {
                assert_eq!(verdict, Verdict::Unfinished);
            }
            learner
                .learn(
                    trace.initial(),
                    trace.frames().iter().map(|f| (f.buttons, &f.after)),
                )
                .unwrap();
        }
        let [effect] = learner.effects() else {
            panic!("ambiguous challenge {id}");
        };
        assert_eq!(learner.plan(), Plan::Repeat(effect.button));
        discovered.insert((effect.offset, effect.button));
    }
    assert_eq!(completions, [0, 0, 256]);
    assert_eq!(discovered.len(), 256);
    println!("Matrix passed: 256 variants, clears by round {completions:?}, all clears on frame 6");
}
