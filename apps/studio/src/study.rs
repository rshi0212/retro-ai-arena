//! A fixed, disclosed training budget. No scoring, labels or provider calls.
use arena_runtime::runner::{capture, verify};
use arena_rust_emulator::Host;
use arena_training::{
    impulse::{probe, Model, Study, TRIALS},
    FRAMES,
};
use serde_json::{json, Value};

pub fn inspect(open: impl Fn() -> Result<Host, String>, skip: u32) -> Result<Model, String> {
    if skip > arena_protocol::LIMIT - FRAMES as u32 {
        return Err("warm-up exceeds the per-episode budget".into());
    }
    let mut study = Study::default();
    for trial in 0..TRIALS {
        let trace = capture(open()?, skip + FRAMES as u32, |v| {
            Ok(v.boundary
                .checked_sub(skip)
                .map_or(0, |t| probe(trial, t as usize)))
        })?;
        let replay = verify(open()?, &trace)?;
        let (warmup, test) = replay.frames().split_at(skip as usize);
        let mut initial = warmup.last().map_or(trace.initial(), |f| &f.after).clone();
        initial.boundary = 0;
        let mut rows = test.to_vec();
        for row in &mut rows {
            row.after.boundary -= skip;
        }
        study.add(&initial, rows.iter().map(|f| (f.buttons, &f.after)))?;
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
