//! Run the entire declared budget. No goal check or reward feeds back during play.

use arena_environment::Environment;
use arena_protocol::{legal, Observation, LIMIT};
use arena_replay::{Frame, Trace, Verified};
use std::time::Instant;

pub fn capture(
    env: impl Environment,
    budget: u32,
    mut decide: impl FnMut(&Observation) -> Result<u8, String>,
) -> Result<Trace, String> {
    capture_observed(env, budget, |view, _| decide(view), |_, _, _| Ok(None))
}

/// The trusted observer may supply a sidecar for the next decision. It must
/// correspond to the completed frame. The first decision has no video input.
pub fn capture_observed<E: Environment>(
    mut env: E,
    budget: u32,
    mut decide: impl FnMut(&Observation, Option<&[u8]>) -> Result<u8, String>,
    mut observe: impl FnMut(&mut E, &Observation, &Frame) -> Result<Option<Vec<u8>>, String>,
) -> Result<Trace, String> {
    let mut image: Option<Vec<u8>> = None;
    if !(1..=LIMIT).contains(&budget) {
        return Err("invalid frame budget".into());
    }
    let initial = env.observe()?;
    if initial.boundary != 0 {
        return Err("expected cold start".into());
    }
    let start = Instant::now();
    let mut frames: Vec<Frame> = Vec::with_capacity(budget as usize);
    for expected in 1..=budget {
        let before = frames.last().map_or(&initial, |row| &row.after);
        let buttons = decide(before, image.as_deref())?;
        if !legal(buttons) {
            return Err("opposing directions".into());
        }
        let after = env.advance(buttons)?;
        let elapsed_us = start.elapsed().as_micros() as u64;
        if after.boundary != expected {
            return Err(format!("unexpected boundary at {expected}"));
        }
        let row = Frame {
            buttons,
            elapsed_us,
            after,
        };
        image = observe(&mut env, before, &row)?;
        frames.push(row);
    }
    env.seal()?;
    Trace::new(initial, frames).map_err(str::to_owned)
}

pub fn verify(env: impl Environment, original: &Trace) -> Result<Verified<'_>, String> {
    let rows = original.frames();
    let second = capture(env, rows.len() as u32, |view| {
        Ok(rows[view.boundary as usize].buttons)
    })?;
    original
        .compare(&second)
        .map_err(|n| format!("replay diverged at boundary {n}"))
}
