//! Private, bounded probe history. Publish a sealed batch by its starting
//! index, so concurrent writers cannot silently overwrite each other.
//! Digests detect damage and reordering. They do not authenticate a writer.
use arena_protocol::{legal, RAM_BYTES};
use ring::digest::{digest, SHA256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

pub const BATCH: usize = 32;
const MAX_RECORDS: usize = 4096;
const MAX_KEYS: usize = 48;
const MAGIC: &[u8; 4] = b"RAJ1";
const HEADER: usize = 4 + 32 + 32 + 1;
const MAX_BYTES: usize = HEADER + BATCH * (1 + MAX_KEYS + RAM_BYTES) + 32;

#[derive(Debug, PartialEq)]
pub struct Probe {
    pub keys: Vec<u8>,
    pub ram: Vec<u8>,
}

impl Probe {
    fn valid(&self) -> bool {
        (1..=MAX_KEYS).contains(&self.keys.len())
            && self.keys.iter().copied().all(legal)
            && self.ram.len() == RAM_BYTES
    }
}

type Hash = [u8; 32];

fn hash(bytes: &[u8]) -> Hash {
    digest(&SHA256, bytes).as_ref().try_into().unwrap()
}

fn decode(bytes: &[u8], identity: &Hash, previous: &Hash) -> Result<Vec<Probe>, String> {
    if !(HEADER + 32..=MAX_BYTES).contains(&bytes.len()) || &bytes[..4] != MAGIC {
        return Err("invalid memory batch".into());
    }
    let (body, checksum) = bytes.split_at(bytes.len() - 32);
    if hash(body) != checksum {
        return Err("memory checksum mismatch".into());
    }
    if &body[4..36] != identity {
        return Err("memory belongs to a different experiment or host".into());
    }
    if &body[36..68] != previous {
        return Err("memory chain mismatch".into());
    }
    let count = body[68] as usize;
    if !(1..=BATCH).contains(&count) {
        return Err("bad memory count".into());
    }
    let mut data = &body[HEADER..];
    let mut rows = Vec::with_capacity(count);
    for _ in 0..count {
        let (&n, tail) = data.split_first().ok_or("missing memory record")?;
        let n = n as usize;
        if tail.len() < n + RAM_BYTES {
            return Err("short memory record".into());
        }
        let row = Probe {
            keys: tail[..n].to_vec(),
            ram: tail[n..n + RAM_BYTES].to_vec(),
        };
        if !row.valid() {
            return Err("invalid memory record".into());
        }
        rows.push(row);
        data = &tail[n + RAM_BYTES..];
    }
    if !data.is_empty() {
        return Err("extra memory bytes".into());
    }
    Ok(rows)
}

fn publish(dir: &Path, index: usize, bytes: &[u8]) -> io::Result<()> {
    let final_path = dir.join(format!("{index:04}.rae"));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    for n in 0..32 {
        let temp = dir.join(format!("{index:04}-{}-{n}.part", std::process::id()));
        let mut file = match options.open(&temp) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        let result = file
            .write_all(bytes)
            .and_then(|_| file.sync_all())
            .and_then(|_| fs::hard_link(&temp, &final_path));
        drop(file);
        fs::remove_file(temp)?;
        result?;
        #[cfg(unix)]
        File::open(dir)?.sync_all()?;
        return Ok(());
    }
    Err(io::Error::other("memory staging conflict"))
}

pub struct Journal {
    dir: PathBuf,
    identity: Hash,
    previous: Hash,
    size: usize,
    count: usize,
    limit: usize,
}

impl Journal {
    /// The caller binds the namespace to the complete experiment settings.
    pub fn open(root: &Path, key: &[u8], limit: usize) -> Result<(Self, Vec<Probe>), String> {
        if key.is_empty() || !(1..=MAX_RECORDS).contains(&limit) {
            return Err("invalid memory parameters".into());
        }
        let dir = root.join("recall-v1");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let mut paths = vec![];
        for entry in fs::read_dir(&dir).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            if path.extension().is_some_and(|s| s == "part") {
                continue;
            }
            if paths.len() >= MAX_RECORDS
                || !entry.file_type().map_err(|e| e.to_string())?.is_file()
            {
                return Err("invalid memory directory".into());
            }
            paths.push(path);
        }
        paths.sort_unstable();
        let mut journal = Self {
            dir,
            identity: hash(key),
            previous: [0; 32],
            size: 0,
            count: 0,
            limit,
        };
        let mut history = vec![];
        for path in paths {
            if path != journal.dir.join(format!("{:04}.rae", history.len())) {
                return Err("missing or unexpected memory batch".into());
            }
            let mut bytes = vec![];
            File::open(path)
                .and_then(|f| f.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes))
                .map_err(|e| e.to_string())?;
            history.extend(decode(&bytes, &journal.identity, &journal.previous)?);
            if history.len() > limit {
                return Err("probe budget below saved progress".into());
            }
            journal.previous = hash(&bytes);
            journal.size += bytes.len();
        }
        journal.count = history.len();
        Ok((journal, history))
    }

    pub fn bytes(&self) -> usize {
        self.size
    }

    pub fn append(&mut self, rows: &[Probe]) -> Result<(), String> {
        if !(1..=BATCH).contains(&rows.len())
            || self.count + rows.len() > self.limit
            || !rows.iter().all(Probe::valid)
        {
            return Err("invalid memory append".into());
        }
        let mut bytes = MAGIC.to_vec();
        bytes.extend(self.identity);
        bytes.extend(self.previous);
        bytes.push(rows.len() as u8);
        for row in rows {
            bytes.push(row.keys.len() as u8);
            bytes.extend_from_slice(&row.keys);
            bytes.extend_from_slice(&row.ram);
        }
        bytes.extend(hash(&bytes));
        publish(&self.dir, self.count, &bytes).map_err(|e| format!("commit memory: {e}"))?;
        self.previous = hash(&bytes);
        self.count += rows.len();
        self.size += bytes.len();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_rejects_stale_writers_gaps_damage_and_wrong_inputs() {
        let dir = std::env::temp_dir().join(format!("recall-{}", std::process::id()));
        let (mut a, _) = Journal::open(&dir, b"one", 3).unwrap();
        let (mut b, _) = Journal::open(&dir, b"one", 3).unwrap();
        let rows = [Probe {
            keys: vec![2, 3],
            ram: vec![17; RAM_BYTES],
        }];
        assert!(a.append(&[]).is_err());
        a.append(&rows).unwrap();
        assert!(b.append(&rows).is_err());
        assert!(Journal::open(&dir, b"two", 3).is_err());
        fs::write(a.dir.join("partial.part"), b"torn").unwrap();
        let (mut c, restored) = Journal::open(&dir, b"one", 3).unwrap();
        assert_eq!(restored, rows);
        c.append(&rows).unwrap();
        assert_eq!(Journal::open(&dir, b"one", 3).unwrap().1.len(), 2);
        assert!(Journal::open(&dir, b"one", 1).is_err());
        let first = a.dir.join("0000.rae");
        let bytes = fs::read(&first).unwrap();
        assert!(decode(&bytes, &a.identity, &[1; 32]).is_err());
        assert!(decode(&bytes[..50], &a.identity, &[0; 32]).is_err());
        fs::write(&first, &bytes[..bytes.len() - 1]).unwrap();
        assert!(Journal::open(&dir, b"one", 3).is_err());
        fs::remove_file(first).unwrap();
        assert!(Journal::open(&dir, b"one", 3).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
