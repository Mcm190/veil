//! Small JSON files in Veil's folder: read with a size cap, written so a crash never leaves
//! half a file.
//!
//! Purpose: `connection.json` and `preferences.json` share these two functions, so both read
//! and write the same safe way.
//!
//! Invariants:
//! - Reading stops after `max` bytes; a larger file is an error, not read whole.
//! - A missing file is `Ok(None)`, not an error.
//! - Writes go to a staging file only that write opened (`create_new`, named for the process
//!   and the write), are flushed to disk and renamed over `name`. Two writers, even in two Veil
//!   processes, never share a staging file, so `name` only ever names a complete file.

use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Serialize;
use serde::de::DeserializeOwned;

/// Reads `dir/name`. `Ok(None)` when there is no file yet.
pub fn load<T: DeserializeOwned>(dir: &Path, name: &str, max: u64) -> Result<Option<T>, String> {
    let file = match fs::File::open(dir.join(name)) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let mut text = String::new();
    file.take(max + 1)
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    if text.len() as u64 > max {
        return Err(String::from("the file is too large"));
    }
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|e| format!("not valid settings: {e}"))
}

/// Writes `value` to `dir/name`, creating `dir` if needed.
pub fn write<T: Serialize>(dir: &Path, name: &str, value: &T) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    write_bytes(dir, name, text.as_bytes())
}

/// Writes `bytes` to `dir/name` the same safe way, creating `dir` if needed. Also used for
/// imported LUTs (`luts.rs`).
pub fn write_bytes(dir: &Path, name: &str, bytes: &[u8]) -> Result<(), String> {
    static WRITES: AtomicU64 = AtomicU64::new(0);
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let (temp, mut file) = loop {
        let n = WRITES.fetch_add(1, Ordering::Relaxed);
        let temp = dir.join(format!("{name}.{}-{n}.new", std::process::id()));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
        {
            Ok(file) => break (temp, file),
            // Left by an earlier run with the same process id: take the next number.
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.to_string()),
        }
    };
    let written = file
        .write_all(bytes)
        // On disk before the rename, so a crash never leaves the name on an empty file.
        .and_then(|()| file.sync_all())
        .and_then(|()| {
            drop(file);
            fs::rename(&temp, dir.join(name))
        });
    if let Err(e) = written {
        let _ = fs::remove_file(&temp);
        return Err(e.to_string());
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn writers_at_once_never_publish_a_partial_file() {
        let dir = std::env::temp_dir().join(format!("veil-json-file-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let writers: Vec<_> = (0..8u8)
            .map(|n| {
                let dir = dir.clone();
                std::thread::spawn(move || {
                    for _ in 0..20 {
                        write_bytes(&dir, "x.json", &vec![b'a' + n; 64 * 1024]).unwrap();
                    }
                })
            })
            .collect();
        for writer in writers {
            writer.join().unwrap();
        }
        let bytes = fs::read(dir.join("x.json")).unwrap();
        assert_eq!(bytes.len(), 64 * 1024, "one writer's whole file");
        assert!(
            bytes.iter().all(|b| *b == bytes[0]),
            "never two writers mixed"
        );
        let left: Vec<_> = fs::read_dir(&dir).unwrap().flatten().collect();
        assert_eq!(left.len(), 1, "no staging files are left");
        let _ = fs::remove_dir_all(&dir);
    }
}
