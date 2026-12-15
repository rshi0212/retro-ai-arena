//! Only adjudicated facts cross into the scoring package.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Cleared { boundary: u32, elapsed_us: u64 },
    Unfinished,
    PendingReview,
    Invalid,
}
