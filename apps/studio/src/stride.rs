//! Versioned, bounded aggregate action counts for the private Weave runner.
use arena_training::stride::{Model, Rows};
use ring::digest::{digest, SHA256};
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
};

const VERSION: &str = "stride/1";
const LIMIT: u64 = 1_048_576;

pub fn load(path: Option<&Path>) -> Result<Model, String> {
    let Some(path) = path else {
        return Ok(Model::default());
    };
    let mut bytes = vec![];
    File::open(path)
        .and_then(|f| f.take(LIMIT + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() > LIMIT as usize {
        return Err("oversize Stride model".into());
    }
    let (version, rows): (String, Rows) =
        serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if version != VERSION || rows.is_empty() {
        return Err("invalid Stride model".into());
    }
    Model::from_rows(rows)
}

fn encode(model: &Model) -> Vec<u8> {
    serde_json::to_vec(&(VERSION, model.rows())).expect("serializable counts")
}

pub fn fingerprint(model: &Model) -> String {
    digest(&SHA256, &encode(model))
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub fn save(path: &Path, model: &Model) -> Result<(), String> {
    let bytes = encode(model);
    if model.visits() == 0 || bytes.len() > LIMIT as usize {
        return Err("empty or oversize Stride model".into());
    }
    File::create_new(path)
        .and_then(|mut f| {
            f.write_all(&bytes)?;
            f.sync_all()
        })
        .map_err(|e| e.to_string())
}
