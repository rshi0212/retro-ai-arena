//! Local, append-only episode storage. The path contains no direct user input.
//! Bytes still require independent replay before use. No keys or verdicts here.
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
const LIMIT: u64 = 65536;

pub struct Archive {
    dir: PathBuf,
}

impl Archive {
    pub fn open(root: &Path, identity: &[&str]) -> io::Result<Self> {
        let mut dir = root.join("lab-v1");
        for label in identity {
            if label.is_empty() || label.len() > 160 {
                return Err(io::Error::other("invalid identity"));
            }
            let text: String = label.bytes().map(|c| format!("{c:02x}")).collect();
            for part in text.as_bytes().chunks(120) {
                dir.push(std::str::from_utf8(part).unwrap());
            }
            dir.push("end");
        }
        fs::create_dir_all(&dir)?;
        Ok(Self { dir })
    }
    pub fn recent(&self) -> io::Result<Vec<Vec<u8>>> {
        let mut paths = Vec::new();
        for entry in fs::read_dir(&self.dir)? {
            let item = entry?;
            if item.file_type()?.is_file()
                && item.path().extension().is_some_and(|ext| ext == "rae")
            {
                paths.push(item.path());
            }
        }
        paths.sort_unstable();
        paths.drain(..paths.len().saturating_sub(7));
        paths
            .into_iter()
            .map(|path| {
                let mut bytes = vec![];
                File::open(path)?.take(LIMIT + 1).read_to_end(&mut bytes)?;
                if bytes.len() > LIMIT as usize {
                    return Err(io::Error::other("oversize episode"));
                }
                Ok(bytes)
            })
            .collect()
    }
    pub fn append(&self, bytes: &[u8]) -> io::Result<()> {
        if bytes.is_empty() || bytes.len() > LIMIT as usize {
            return Err(io::Error::other("invalid episode size"));
        }
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_nanos();
        for n in 0..32 {
            let stem = format!("{time:032}-{}-{n:02}", std::process::id());
            let temp = self.dir.join(format!("{stem}.part"));
            let final_path = self.dir.join(format!("{stem}.rae"));
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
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
            if result
                .as_ref()
                .is_err_and(|e| e.kind() == io::ErrorKind::AlreadyExists)
            {
                continue;
            }
            return result;
        }
        Err(io::Error::other("episode name conflict"))
    }
}

#[test]
fn separate_namespaces_and_bounded_history() {
    let root = std::env::temp_dir().join(format!(
        "lab-test-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let a = Archive::open(&root, &["17", "local", "../../example"]).unwrap();
    let b = Archive::open(&root, &["17", "cloud", "../../example"]).unwrap();
    assert!(a.dir.starts_with(&root));
    for n in 0..10 {
        a.append(&[n]).unwrap();
    }
    assert_eq!(a.recent().unwrap().len(), 7);
    assert_eq!(fs::read_dir(&a.dir).unwrap().count(), 10);
    assert!(b.recent().unwrap().is_empty());
    assert!(a.append(&[0; 65537]).is_err());
    fs::remove_dir_all(root).unwrap();
}
