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
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};

pub(crate) enum LoadError {
    Io(std::io::Error),
    Invalid(String),
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => error.fmt(f),
            Self::Invalid(error) => error.fmt(f),
        }
    }
}

/// Reads `dir/name`. `Ok(None)` when there is no file yet.
pub fn load<T: DeserializeOwned>(dir: &Path, name: &str, max: u64) -> Result<Option<T>, String> {
    load_checked(dir, name, max).map_err(|e| e.to_string())
}

pub(crate) fn load_checked<T: DeserializeOwned>(
    dir: &Path,
    name: &str,
    max: u64,
) -> Result<Option<T>, LoadError> {
    read_bytes(dir, name, max)?
        .map(|bytes| {
            serde_json::from_slice(&bytes)
                .map_err(|e| LoadError::Invalid(format!("could not decode {name}: {e}")))
        })
        .transpose()
}

pub(crate) fn read_bytes(dir: &Path, name: &str, max: u64) -> Result<Option<Vec<u8>>, LoadError> {
    let file = match fs::File::open(dir.join(name)) {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(LoadError::Io(e)),
    };
    let mut bytes = Vec::new();
    file.take(max.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(LoadError::Io)?;
    if bytes.len() as u64 > max {
        return Err(LoadError::Invalid(String::from("the file is too large")));
    }
    Ok(Some(bytes))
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
    let path = dir.join(name);
    let prefix = stage_prefix(name.as_ref());
    clean_stale_stages(dir, |entry| matches_stage_name(name, &prefix, entry));
    publish(&path, bytes, &prefix, true)
}

/// Writes to an explicit path whose parent already exists, such as a chosen export path.
pub fn write_path(path: &Path, bytes: &[u8], replace: bool) -> Result<(), String> {
    let name = path
        .file_name()
        .ok_or_else(|| String::from("No file name was selected."))?;
    let prefix = stage_prefix(name);
    publish(path, bytes, &prefix, replace)?;
    // Export folders belong to the user. Reap only Veil's hashed staging names for this
    // destination, never legacy names that could also be ordinary user files.
    if let Some(dir) = path.parent() {
        let dir = if dir.as_os_str().is_empty() {
            Path::new(".")
        } else {
            dir
        };
        clean_stale_stages(dir, |entry| matches_hashed_stage(&prefix, entry));
    }
    Ok(())
}

fn publish(path: &Path, bytes: &[u8], prefix: &str, replace: bool) -> Result<(), String> {
    let (temp, mut file) = create_stage(path, prefix).map_err(|why| why.to_string())?;
    let written = file
        .write_all(bytes)
        // On disk before the rename, so a crash never leaves the name on an empty file.
        .and_then(|()| file.sync_all());
    drop(file);
    let published = written.and_then(|()| {
        if replace {
            fs::rename(&temp, path)
        } else {
            fs::hard_link(&temp, path)
        }
    });
    if !replace || published.is_err() {
        let _ = fs::remove_file(&temp);
    }
    published.map_err(|e| e.to_string())
}

fn create_stage(path: &Path, prefix: &str) -> std::io::Result<(PathBuf, fs::File)> {
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let pid = std::process::id();
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| u64::try_from(elapsed.as_nanos()).ok())
        .unwrap_or_default();

    for _ in 0..100 {
        let count = SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let temp = path.with_file_name(format!("{prefix}{pid:08x}{time:016x}{count:016x}.new"));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
        {
            Ok(file) => return Ok((temp, file)),
            Err(why) if why.kind() == ErrorKind::AlreadyExists => continue,
            Err(why) => return Err(why),
        }
    }
    Err(std::io::Error::new(
        ErrorKind::AlreadyExists,
        "No staging file name is available.",
    ))
}

// Leave recent stages alone. A unique name is never reused, so even a writer suspended
// past this grace period would fail its rename instead of publishing another writer's bytes.
const STAGE_GRACE: Duration = Duration::from_secs(7 * 24 * 60 * 60);

fn stage_prefix(name: &std::ffi::OsStr) -> String {
    let digest = Sha256::digest(name.as_encoded_bytes());
    let mut key = [0; 16];
    key.copy_from_slice(&digest[..16]);
    format!(".veil-stage-{:032x}-", u128::from_be_bytes(key))
}

fn clean_stale_stages(dir: &Path, matches_stage: impl Fn(&str) -> bool) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            if entry.file_name().to_str().is_some_and(&matches_stage)
                && entry.file_type().is_ok_and(|kind| kind.is_file())
                && entry
                    .metadata()
                    .and_then(|meta| meta.modified())
                    .is_ok_and(|modified| modified.elapsed().is_ok_and(|age| age >= STAGE_GRACE))
            {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

fn matches_hashed_stage(prefix: &str, name: &str) -> bool {
    name.strip_prefix(prefix)
        .and_then(|tail| tail.strip_suffix(".new"))
        .is_some_and(|nonce| {
            matches!(nonce.len(), 32 | 40) && nonce.bytes().all(|b| b.is_ascii_hexdigit())
        })
}

#[cfg(test)]
pub(crate) fn is_stage_name(destination: &str, name: &str) -> bool {
    matches_stage_name(destination, &stage_prefix(destination.as_ref()), name)
}

fn matches_stage_name(destination: &str, prefix: &str, name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".new") else {
        return false;
    };
    if matches_hashed_stage(prefix, name) {
        return true;
    }
    // Older builds used the destination name alone, or added a PID and optional attempt.
    if stem == destination {
        return true;
    }
    let Some(suffix) = stem
        .strip_prefix(destination)
        .and_then(|suffix| suffix.strip_prefix('.'))
    else {
        return false;
    };
    let (pid, attempt) = suffix.split_once('.').unwrap_or((suffix, "0"));
    pid.bytes().all(|b| b.is_ascii_digit())
        && pid.parse::<u32>().is_ok_and(|pid| pid > 0)
        && attempt.bytes().all(|b| b.is_ascii_digit())
        && attempt.parse::<u8>().is_ok_and(|n| n < 100)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn age_stage(path: &Path) {
        let modified = SystemTime::now() - STAGE_GRACE - Duration::from_secs(60);
        fs::OpenOptions::new()
            .write(true)
            .open(path)
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(modified))
            .unwrap();
    }

    #[test]
    fn decode_errors_name_the_file_for_invalid_syntax_and_wrong_types() {
        let dir = tempfile::tempdir().unwrap();
        for data in ["{", "[]"] {
            fs::write(dir.path().join("example.json"), data).unwrap();
            let error = load::<u32>(dir.path(), "example.json", 100).unwrap_err();
            assert!(error.contains("example.json"), "{error}");
            assert!(!error.contains("settings"));
        }
    }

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
    fn export_reaps_old_hashed_stages_only_after_publication() {
        let scratch = tempfile::tempdir().unwrap();
        let dir = scratch.path();
        let destination = dir.join("Meeting.ics");
        let prefix = stage_prefix("Meeting.ics".as_ref());
        let nonce = "0123456789abcdef0123456789abcdef";
        let old = dir.join(format!("{prefix}{nonce}.new"));
        let other = dir.join(format!("{}{nonce}.new", stage_prefix("Other.ics".as_ref())));
        let legacy = dir.join("Meeting.ics.42.new");
        let fresh = dir.join(format!("{prefix}{nonce}01234567.new"));
        for path in [&old, &other, &legacy, &fresh, &destination] {
            fs::write(path, b"existing").unwrap();
        }
        for path in [&old, &other, &legacy] {
            age_stage(path);
        }

        assert!(write_path(&destination, b"export", false).is_err());
        assert!(old.exists());
        write_path(&destination, b"export", true).unwrap();
        assert!(!old.exists());
        for path in [&other, &legacy, &fresh] {
            assert_eq!(fs::read(path).unwrap(), b"existing");
        }
    }

    #[test]
    fn a_write_reaps_only_old_stages_for_its_destination() {
        let scratch = tempfile::tempdir().unwrap();
        let dir = scratch.path();
        let prefix = stage_prefix("x.json".as_ref());
        let old = dir.join(format!("{prefix}0123456789abcdef0123456789abcdef.new"));
        let legacy = dir.join("x.json.new");
        let other = dir.join("other.json.12.new");
        let recent = dir.join("x.json.42.new");
        for path in [&old, &legacy, &other] {
            fs::File::create(path).unwrap();
            age_stage(path);
        }
        fs::write(&recent, b"active").unwrap();
        write_bytes(dir, "x.json", b"published").unwrap();
        assert!(!old.exists());
        assert!(!legacy.exists());
        assert!(other.exists());
        assert_eq!(fs::read(recent).unwrap(), b"active");
    }

    #[test]
    fn an_unconfirmed_export_path_does_not_replace_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Review.ics");
        write_path(&path, b"first", false).unwrap();
        assert!(write_path(&path, b"second", false).is_err());
        assert_eq!(fs::read(path).unwrap(), b"first");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_confirmed_export_replaces_only_the_selected_path() {
        let scratch = tempfile::tempdir().unwrap();
        let dir = scratch.path();
        let path = dir.join("Review.ics");
        fs::write(&path, b"old").unwrap();
        fs::write(dir.join("Other.ics"), b"other").unwrap();
        let occupied = dir.join(format!("Review.ics.{}.new", std::process::id()));
        fs::write(&occupied, b"existing sibling").unwrap();
        let legacy = dir.join("Review.ics.new");
        fs::write(&legacy, b"older sibling").unwrap();
        age_stage(&legacy);
        age_stage(&occupied);
        write_path(&path, b"new", true).unwrap();
        assert_eq!(fs::read(path).unwrap(), b"new");
        assert_eq!(fs::read(dir.join("Other.ics")).unwrap(), b"other");
        assert_eq!(fs::read(occupied).unwrap(), b"existing sibling");
        assert_eq!(fs::read(legacy).unwrap(), b"older sibling");
        assert_eq!(fs::read_dir(dir).unwrap().count(), 4);
    }
}
