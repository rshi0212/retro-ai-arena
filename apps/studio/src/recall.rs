//! Rebuild the deterministic planner from private, local observations.
//! The learner never sees the checkpoint, host identity or review outcome.
use crate::survey::fingerprint;
use arena_rust_emulator::{research::Research, Host};
use arena_storage::journal::{Journal, Probe, BATCH};
use ring::digest::{Context, SHA256};
use serde_json::{json, Value};
use std::{fs::File, io::Read, path::Path};

fn host_hash(path: &Path) -> Result<Vec<u8>, String> {
    let mut f = File::open(path).map_err(|e| format!("expected a host binary path: {e}"))?;
    let mut hash = Context::new(&SHA256);
    let mut buf = [0; 16384];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            return Ok(hash.finish().as_ref().to_vec());
        }
        hash.update(&buf[..n]);
    }
}

pub struct Memory {
    journal: Journal,
    history: Vec<Probe>,
    pending: Vec<Probe>,
    rom: String,
    binary: Vec<u8>,
    strict: bool,
    verified: usize,
    skipped_frames: usize,
    audit_frames: usize,
    batches: usize,
}

impl Memory {
    pub fn open(
        dir: &Path,
        version: &str,
        host: &Path,
        sha: &str,
        singles: bool,
        prior: &[Vec<u8>],
        limit: usize,
        strict: bool,
    ) -> Result<Self, String> {
        let binary = host_hash(host)?;
        let key = json!([version, sha, binary, singles, prior]).to_string();
        let (journal, history) = Journal::open(dir, key.as_bytes(), limit)?;
        Ok(Self {
            journal,
            history,
            pending: vec![],
            rom: sha.into(),
            binary,
            strict,
            verified: 0,
            skipped_frames: 0,
            audit_frames: 0,
            batches: 0,
        })
    }

    fn check(&self, host: &Path, cart: &Path) -> Result<(), String> {
        if fingerprint(cart)? != self.rom || host_hash(host)? != self.binary {
            return Err("memory inputs changed during exploration".into());
        }
        Ok(())
    }

    fn commit(&mut self, host: &Path, cart: &Path) -> Result<(), String> {
        self.check(host, cart)?;
        if !self.pending.is_empty() {
            self.journal.append(&self.pending)?;
            self.pending.clear();
            self.batches += 1;
        }
        Ok(())
    }
}

pub struct Probes<'a> {
    host: &'a Path,
    cart: &'a Path,
    engine: &'a str,
    conn: Option<Research>,
    trace: Context,
    count: usize,
    processes: usize,
    reuse: Vec<usize>,
    memory: Option<Memory>,
}

impl<'a> Probes<'a> {
    pub fn new(host: &'a Path, cart: &'a Path, engine: &'a str, memory: Option<Memory>) -> Self {
        Self {
            host,
            cart,
            engine,
            conn: None,
            trace: Context::new(&SHA256),
            count: 0,
            processes: 0,
            reuse: vec![],
            memory,
        }
    }

    fn execute(&mut self, route: &[u8]) -> Result<(Vec<u8>, usize), String> {
        if self.engine == "cold" {
            self.processes += 1;
            return Ok((Host::rom(self.host, self.cart)?.probe_ram(route)?, 0));
        }
        if self.conn.is_none() {
            self.conn = Some(Research::open(
                self.host,
                self.cart,
                self.engine == "snapshot",
            )?);
            self.processes += 1;
        }
        self.conn.as_mut().unwrap().probe(route)
    }

    fn seal(&mut self) -> Result<(), String> {
        if let Some(conn) = self.conn.take() {
            conn.finish()?;
        }
        if let Some(memory) = &mut self.memory {
            memory.commit(self.host, self.cart)?;
        }
        Ok(())
    }

    pub fn observe(&mut self, route: &[u8]) -> Result<Vec<u8>, String> {
        let i = self.count;
        let mut cached = None;
        let mut audit = false;
        if let Some(m) = &mut self.memory {
            if let Some(row) = m.history.get(i) {
                if row.keys != route {
                    return Err(format!("memory route mismatch at probe {}", i + 1));
                }
                let n = m.history.len();
                audit = m.strict || i == 0 || i == n / 2 || i == n - 1;
                if !audit {
                    m.skipped_frames += route.len();
                }
                cached = Some(row.ram.clone());
            }
        }
        let ram = match cached {
            Some(saved) if !audit => saved,
            saved => {
                let (actual, used) = self.execute(route)?;
                self.reuse.push(used);
                if let Some(m) = &mut self.memory {
                    if let Some(expected) = saved {
                        if actual != expected {
                            return Err(format!("memory RAM mismatch at probe {}", i + 1));
                        }
                        m.verified += 1;
                        m.audit_frames += route.len() - used;
                    } else {
                        m.pending.push(Probe {
                            keys: route.to_vec(),
                            ram: actual.clone(),
                        });
                        if m.pending.len() == BATCH {
                            self.seal()?;
                        }
                    }
                }
                actual
            }
        };
        // Frame the logical stream identically across budgets and engines.
        self.trace.update(&[route.len() as u8]);
        self.trace.update(route);
        self.trace.update(&ram);
        self.count += 1;
        Ok(ram)
    }

    pub fn finish(&mut self, trials: usize) -> Result<(), String> {
        if self.count != trials
            || self
                .memory
                .as_ref()
                .is_some_and(|m| m.history.len() > trials)
        {
            return Err("unaccounted probes or unused memory".into());
        }
        self.seal()
    }

    pub fn report(self, frames: usize, report: &mut Value) -> Result<(), String> {
        let hash: String = self
            .trace
            .finish()
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let reused: usize = self.reuse.iter().sum();
        let mut advanced = frames - reused;
        if let Some(m) = self.memory {
            m.check(self.host, self.cart)?;
            advanced -= m.skipped_frames;
            let restored = m.history.len();
            let fresh = self.count - restored;
            if self.reuse.len() != fresh + m.verified {
                return Err("invalid memory accounting".into());
            }
            report["replays"] = self.reuse.len().into();
            report["memory"] = json!({
                "format":"recall/1", "strict":m.strict, "restored":restored, "fresh":fresh,
                "verified":m.verified, "skipped_frames":m.skipped_frames,
                "audit_frames":m.audit_frames, "fresh_frames":advanced - m.audit_frames,
                "bytes":m.journal.bytes(), "batches_written":m.batches
            });
        }
        report["execution"] = json!({
            "engine":self.engine, "probe_sha256":hash, "probe_processes":self.processes,
            "prefix_hits":self.reuse.iter().filter(|&&n| n > 0).count(),
            "reused":reused, "advanced":advanced, "checked":advanced,
            "prefix_lengths":self.reuse
        });
        Ok(())
    }
}
