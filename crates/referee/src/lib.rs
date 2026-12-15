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
