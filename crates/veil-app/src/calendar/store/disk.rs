//! The calendar file on disk: reading a snapshot, the writer lock (an OS file lock, or a
//! directory where the filesystem has none), and setting an unreadable file aside.

use super::*;
use crate::calendar::valid_uid;

pub(super) enum CalendarLoad {
    Missing,
    UnsupportedVersion(u64),
    File(CalendarFile),
}

pub(super) fn read_bytes(dir: &Path) -> Result<Option<Vec<u8>>, LoadError> {
    crate::json_file::read_bytes(dir, FILE, MAX_FILE)
}

pub(super) fn hash(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

pub(super) fn read_snapshot(dir: &Path) -> (Result<CalendarLoad, LoadError>, Option<[u8; 32]>) {
    match read_bytes(dir) {
        Ok(bytes) => (
            decode_calendar(bytes.as_deref()),
            bytes.as_deref().map(hash),
        ),
        Err(error) => (Err(error), None),
    }
}

/// Inspect the version before deserializing data that can change between formats.
pub(super) fn decode_calendar(bytes: Option<&[u8]>) -> Result<CalendarLoad, LoadError> {
    let Some(bytes) = bytes else {
        return Ok(CalendarLoad::Missing);
    };
    let envelope: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|why| LoadError::Invalid(why.to_string()))?;
    if let Some(version) = envelope.get("formatVersion") {
        let version = version
            .as_u64()
            .ok_or_else(|| LoadError::Invalid(String::from("invalid calendar format version")))?;
        if !matches!(version, 1) && version != u64::from(FILE_FORMAT_VERSION) {
            return Ok(CalendarLoad::UnsupportedVersion(version));
        }
    }
    let file: CalendarFile =
        serde_json::from_value(envelope).map_err(|why| LoadError::Invalid(why.to_string()))?;
    if file.events.iter().any(|event| !valid_uid(&event.uid)) {
        return Err(LoadError::Invalid(String::from(
            "invalid or overlong meeting ID",
        )));
    }
    Ok(CalendarLoad::File(file))
}

pub(super) enum CalendarLock {
    Native { _file: File },
    Directory(PathBuf),
}

impl Drop for CalendarLock {
    fn drop(&mut self) {
        if let Self::Directory(path) = self {
            let _ = fs::remove_dir(path);
        }
    }
}

/// The lock file is separate from the live file, whose inode changes on every save.
pub(super) fn lock_calendar(dir: &Path) -> io::Result<CalendarLock> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("calendar.lock"))?;
    match file.try_lock() {
        Ok(()) => Ok(CalendarLock::Native { _file: file }),
        Err(TryLockError::WouldBlock) => Err(io::Error::new(
            ErrorKind::WouldBlock,
            "Another Veil instance is using the calendar. Try again shortly.",
        )),
        Err(TryLockError::Error(why)) if is_lock_unsupported(&why) => lock_directory(dir),
        Err(TryLockError::Error(why)) => Err(why),
    }
}

/// Detect filesystems (such as some NFS, SMB or FUSE mounts) that reject OS file locks.
pub(super) fn is_lock_unsupported(why: &io::Error) -> bool {
    if why.kind() == ErrorKind::Unsupported {
        return true;
    }
    #[cfg(all(
        target_os = "linux",
        any(
            target_arch = "x86_64",
            target_arch = "aarch64",
            target_arch = "x86",
            target_arch = "arm",
            target_arch = "riscv64"
        )
    ))]
    if why.raw_os_error() == Some(37) {
        // ENOLCK on mounts without lockd.
        return true;
    }
    #[cfg(target_os = "macos")]
    if why.raw_os_error() == Some(77) {
        // ENOLCK on network mounts without file locking.
        return true;
    }
    #[cfg(windows)]
    if why.raw_os_error() == Some(1) {
        // ERROR_INVALID_FUNCTION on filesystems that do not support LockFileEx.
        return true;
    }
    false
}

pub(super) fn lock_directory(dir: &Path) -> io::Result<CalendarLock> {
    let path = dir.join("calendar.writing");
    match fs::create_dir(&path) {
        Ok(()) => Ok(CalendarLock::Directory(path)),
        Err(why) if why.kind() == ErrorKind::AlreadyExists => Err(io::Error::new(
            ErrorKind::WouldBlock,
            "Another Veil instance is using the calendar. If all copies of Veil have closed, remove the empty calendar.writing directory in Veil's folder and try again.",
        )),
        Err(why) => Err(why),
    }
}

/// Preserves the unreadable calendar under the first free backup name.
pub(super) fn set_aside(
    dir: &Path,
    unlink_source: impl FnOnce(&Path) -> io::Result<()>,
) -> Result<String, String> {
    let source = dir.join(FILE);
    for n in 1..=100 {
        let name = if n == 1 {
            format!("{FILE}.bad")
        } else {
            format!("{FILE}.bad-{n}")
        };
        let to = dir.join(&name);
        // A hard link fails if the destination already exists, including dangling symlinks.
        match fs::hard_link(&source, &to) {
            Ok(()) => {
                // A future atomic save can replace the source while the backup remains intact.
                if let Err(why) = unlink_source(&source) {
                    crate::log::note(&format!(
                        "calendar: backed up {FILE}, but cleanup failed: {why}"
                    ));
                }
                return Ok(name);
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(_) => match move_into_backup_dir(&source, &to) {
                Ok(()) => return Ok(format!("{name}/{FILE}")),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.to_string()),
            },
        }
    }
    Err(String::from("too many earlier copies"))
}

// Filesystems without hard links can still rename into an exclusively created directory.
pub(super) fn move_into_backup_dir(source: &Path, backup: &Path) -> io::Result<()> {
    fs::create_dir(backup)?;
    if let Err(why) = fs::rename(source, backup.join(FILE)) {
        let _ = fs::remove_dir(backup);
        return Err(why);
    }
    Ok(())
}
