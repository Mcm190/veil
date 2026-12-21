//! The calendar file on disk: reading a snapshot, the writer lock (an OS file lock, or a
//! directory where the filesystem has none), and setting an unreadable file aside.

use super::*;
mod fallback;
use crate::calendar::valid_uid;
use fallback::DirectoryLock;
pub(super) use fallback::lock_directory;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

type Revision = Option<[u8; 32]>;
type DiskRead = Result<Option<Vec<u8>>, LoadError>;

#[derive(Default)]
pub(in crate::calendar) struct DiskRefresh {
    next: Option<Instant>,
    worker: Option<(Revision, JoinHandle<DiskRead>)>,
}

impl Store {
    pub fn poll_disk(&mut self) -> Option<Duration> {
        const INTERVAL: Duration = Duration::from_secs(5);
        const WORKER_POLL: Duration = Duration::from_millis(250);
        let dir = self.dir.as_ref()?;
        if self.blocked.is_some() {
            return None;
        }
        if let Some((revision, worker)) = self.refresh.worker.take() {
            if !worker.is_finished() {
                self.refresh.worker = Some((revision, worker));
                return Some(WORKER_POLL);
            }
            // Discard the result if this instance saved while the read was in flight.
            if let Ok(Ok(bytes)) = worker.join()
                && revision == self.revision
            {
                self.reload_snapshot(bytes.as_deref(), zone());
            }
            self.refresh.next = Some(Instant::now() + INTERVAL);
            return Some(INTERVAL);
        }
        let now = Instant::now();
        if let Some(next) = self.refresh.next
            && next > now
        {
            return Some(next - now);
        }
        let dir = dir.clone();
        match thread::Builder::new()
            .name("calendar-refresh".into())
            .spawn(move || read_bytes(&dir))
        {
            Ok(worker) => {
                self.refresh.worker = Some((self.revision, worker));
                Some(WORKER_POLL)
            }
            Err(_) => {
                self.refresh.next = Some(now + INTERVAL);
                Some(INTERVAL)
            }
        }
    }

    /// Read-only refresh. A bad or transiently unreadable snapshot leaves the last good
    /// calendar on screen, and the writer still checks the revision under its lock.
    pub(super) fn reload_snapshot(&mut self, bytes: Option<&[u8]>, here: Zone) {
        let revision = bytes.map(hash);
        if revision == self.revision {
            return;
        }
        let file = match decode_calendar(bytes) {
            Ok(CalendarLoad::Missing) => CalendarFile::default(),
            Ok(CalendarLoad::File(file)) if file.events.len() <= MAX_EVENTS => file,
            _ => return,
        };
        let previous = std::mem::take(&mut self.events);
        let retained = std::mem::take(&mut self.dismissed);
        self.load_snapshot_in(file, revision, here);
        if !retained.is_empty() {
            let previous: HashMap<_, _> = previous.iter().map(|event| (event.id, event)).collect();
            let current: HashMap<_, _> =
                self.events.iter().map(|event| (event.id, event)).collect();
            self.dismissed = retained
                .into_iter()
                .filter(|(id, _)| {
                    previous
                        .get(id)
                        .zip(current.get(id))
                        .is_some_and(|(old, new)| old.uid == new.uid && !schedule_changed(old, new))
                })
                .collect();
        }
        self.problem = None;
    }
}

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
    Directory { _lock: DirectoryLock },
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
        Err(TryLockError::Error(why)) if is_lock_unsupported(&why) => {
            lock_directory(dir).map(|lock| CalendarLock::Directory { _lock: lock })
        }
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
