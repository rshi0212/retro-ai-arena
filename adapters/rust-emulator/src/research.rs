//! Isolated research-only connection. Never implements Environment, so a
//! competition cannot consume a cached branch as an ordinary match.
use super::{parse_ram, Environment, Host};
use arena_protocol::legal;
use std::path::Path;

pub struct Research {
    host: Host,
    initial: Vec<u8>,
    next: usize,
    reuse: bool,
    healthy: bool,
}

impl Research {
    /// Capture an immutable slot at cold start. No mutable handles escape.
    pub fn open(host: &Path, rom: &Path, reuse: bool) -> Result<Self, String> {
        let mut conn = Host::connect(host, None, Some(rom), true)?;
        let initial = conn.observe()?.ram.to_vec();
        conn.send("SAVE")?;
        conn.expect("SAVED 0 0")?;
        Ok(Self {
            host: conn,
            initial,
            next: 0,
            reuse,
            healthy: true,
        })
    }

    /// The final mask is always executed, including on a repeated request.
    pub fn probe(&mut self, keys: &[u8]) -> Result<(Vec<u8>, usize), String> {
        if !self.healthy || self.next >= 4096 {
            return Err("research connection unavailable".into());
        }
        if !(1..=48).contains(&keys.len()) || !keys.iter().copied().all(legal) {
            return Err("invalid research input".into());
        }
        self.healthy = false;
        let hex: String = keys.iter().map(|b| format!("{b:02x}")).collect();
        let flag = u8::from(self.reuse);
        let id = self.next;
        self.host.send(&format!("PROBE 0 {id} 0 {flag} {hex}"))?;
        let row = parse_sample(&self.host.line()?, id, keys.len(), self.reuse)?;
        self.next += 1;
        self.healthy = true;
        Ok(row)
    }

    /// Reject a host that altered the root session while exploring branches.
    pub fn finish(mut self) -> Result<(), String> {
        if !self.healthy || self.host.observe()?.ram.as_slice() != self.initial {
            return Err("research root changed or connection lost".into());
        }
        self.host.send("SEAL")?;
        self.host.expect("RESEARCH 0 0")
    }
}

fn parse_sample(
    line: &str,
    id: usize,
    len: usize,
    reuse: bool,
) -> Result<(Vec<u8>, usize), String> {
    let tail = line
        .strip_prefix(&format!("SAMPLE 0 {id} 0 "))
        .ok_or("unexpected research receipt")?;
    let (n, data) = tail.split_once(' ').ok_or("missing research sample")?;
    let used = n.parse::<usize>().map_err(|_| "bad prefix length")?;
    if used >= len || !reuse && used != 0 {
        return Err("impossible prefix length".into());
    }
    let sample = parse_ram(&format!("RAM {data}"), len as u32)?;
    Ok((sample.ram.to_vec(), used))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_mismatched_branch_slot_trial_boundary_and_reuse() {
        let bytes = "7f".repeat(2048);
        let valid = format!("SAMPLE 0 3 0 2 3 {bytes}");
        let (ram, frames) = parse_sample(&valid, 3, 3, true).unwrap();
        assert_eq!(frames, 2);
        assert_eq!(ram, vec![127; 2048]);
        assert!(parse_sample(&valid, 3, 3, false).is_err());
        for prefix in [
            "SAMPLE 1 3 0 2 3",
            "SAMPLE 0 2 0 2 3",
            "SAMPLE 0 3 1 2 3",
            "SAMPLE 0 3 0 3 3",
            "SAMPLE 0 3 0 2 4",
        ] {
            assert!(parse_sample(&format!("{prefix} {bytes}"), 3, 3, true).is_err());
        }
        assert!(parse_sample("SAMPLE 0 3 0 2 3 11", 3, 3, true).is_err());
    }
}
