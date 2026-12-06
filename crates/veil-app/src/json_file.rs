//! Small JSON files in Veil's folder: read with a size cap, written so a crash never leaves
//! half a file.
//!
//! Purpose: `connection.json` and `preferences.json` share these two functions, so both read
//! and write the same safe way.
//!
//! Invariants:
//! - Reading stops after `max` bytes; a larger file is an error, not read whole.
//! - A missing file is `Ok(None)`, not an error.
//! - Writes exclusively create a staging file beside the destination, flush it and rename
//!   it over the destination. Concurrent writers publish whole files.

use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::path::Path;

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
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    write_path(&dir.join(name), bytes)
}

/// Writes to an explicit path whose parent already exists, such as a chosen export path.
pub fn write_path(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut name = path
        .file_name()
        .ok_or_else(|| String::from("No file name was selected."))?
        .to_os_string();
    name.push(format!(".{}", std::process::id()));
    let (temp, mut file) = (0..100)
        .find_map(|attempt| {
            let mut candidate = name.clone();
            if attempt > 0 {
                candidate.push(format!(".{attempt}"));
            }
            candidate.push(".new");
            let temp = path.with_file_name(candidate);
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp)
            {
                Ok(file) => Some(Ok((temp, file))),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => None,
                Err(e) => Some(Err(e.to_string())),
            }
        })
        .unwrap_or_else(|| Err(String::from("No staging file name is available.")))?;
    let written = file
        .write_all(bytes)
        // On disk before the rename, so a crash never leaves the name on an empty file.
        .and_then(|()| file.sync_all());
    drop(file);
    if let Err(e) = written.and_then(|()| fs::rename(&temp, path)) {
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
        fs::create_dir(&dir).unwrap();
        let occupied = dir.join(format!("x.json.{}.new", std::process::id()));
        fs::write(&occupied, b"existing sibling").unwrap();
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
        assert_eq!(fs::read(occupied).unwrap(), b"existing sibling");
        assert_eq!(
            left.len(),
            2,
            "only the destination and existing sibling remain"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_confirmed_export_replaces_only_the_selected_path() {
        let dir = std::env::temp_dir().join(format!("veil-export-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Review.ics");
        fs::write(&path, b"old").unwrap();
        fs::write(dir.join("Other.ics"), b"other").unwrap();
        let occupied = dir.join(format!("Review.ics.{}.new", std::process::id()));
        fs::write(&occupied, b"existing sibling").unwrap();
        write_path(&path, b"new").unwrap();
        assert_eq!(fs::read(path).unwrap(), b"new");
        assert_eq!(fs::read(dir.join("Other.ics")).unwrap(), b"other");
        assert_eq!(fs::read(occupied).unwrap(), b"existing sibling");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
        let _ = fs::remove_dir_all(&dir);
    }
}
