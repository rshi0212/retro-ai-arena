//! Offline judge. No IPC or access to the player while a run is active.

use arena_replay::Verified;
use arena_results::Verdict;

/// Return the earliest matching post-input frame, even when play continued.
pub fn judge(run: &Verified<'_>, goal: impl Fn(&[u8]) -> bool) -> Verdict {
    for row in run.frames() {
        if goal(row.after.ram.as_slice()) {
            return Verdict::Cleared {
                boundary: row.after.boundary,
                elapsed_us: row.elapsed_us,
            };
        }
    }
    Verdict::Unfinished
}

/// This rule belongs exclusively to the original RAE diagnostic program.
pub fn diagnostic(run: &Verified<'_>) -> Verdict {
    judge(run, |ram| ram[0x42] >= 6)
}

/// Only valid for the public CHALLENGE/1 and LAB/1 profiles in the pinned NES host.
/// The runner binds the host identity before either pass.
pub fn challenge(run: &Verified<'_>, id: u8) -> Verdict {
    let offset = 0x80 + 3 * usize::from(id >> 3);
    judge(run, |ram| ram[offset] >= 6)
}

/// Only the judge knows the state address of the public QUEST/1 fixture.
pub fn quest(run: &Verified<'_>, id: u8) -> Verdict {
    let offset = 8 + usize::from(id % 16);
    judge(run, |ram| ram[offset] == 11)
}
