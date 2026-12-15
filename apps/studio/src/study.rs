//! A fixed, disclosed training budget. No scoring, labels or provider calls.
use arena_runtime::runner::{capture, verify};
use arena_rust_emulator::Host;
use arena_training::{
    impulse::{probe, Model, Study, TRIALS},
    FRAMES,
};
use serde_json::{json, Value};

pub fn inspect(open: impl Fn() -> Result<Host, String>) -> Result<Model, String> {
    let mut study = Study::default();
    for trial in 0..TRIALS {
        let trace = capture(open()?, FRAMES as u32, |v| {
            Ok(probe(trial, v.boundary as usize))
        })?;
        let replay = verify(open()?, &trace)?;
        study.add(
            trace.initial(),
            replay.frames().iter().map(|f| (f.buttons, &f.after)),
        )?;
    }
    Ok(study.fit()?)
}

pub fn describe(model: &Model) -> Value {
    let weights: Vec<_> = model
        .weights
        .iter()
        .map(|w| {
            json!({
                "button":w.button,"offset":w.offset,"delta":w.delta,"lag":w.lag
            })
        })
        .collect();
    json!({"format":"impulse/1","trials":TRIALS,"frames_per_trial":FRAMES,
           "unique_action":model.unique_action(),"weights":weights})
}
