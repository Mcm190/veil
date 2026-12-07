//! Asking the person for one file, on every platform, without blocking the interface.
//!
//! Purpose: [`start`] opens the system's own file chooser: the Windows file dialog, the macOS
//! open panel, the desktop portal on Linux, or the Storage Access Framework picker on Android.
//! The interface calls [`poll`] each frame until it returns the [`Outcome`]. Used to import a
//! LUT (FX-01) and to import and export calendar files (CAL-01).
//!
//! Invariants:
//! - At most one chooser is open; [`start`] returns false while one is.
//! - Each request names its owner, and [`poll`] hands an outcome only to that owner, so one
//!   page never takes the file another page asked for. An outcome waits for its owner.
//! - A chosen file is read here, at most `max` + 1 bytes, so an oversized file is detected
//!   without reading all of it. The caller's parser decides what is too large.
//! - Paths and file contents are never logged.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// A chosen file: its name without the folder, and its first `max` + 1 bytes.
#[derive(Debug, PartialEq, Eq)]
pub struct Picked {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// How a chooser ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Picked(Picked),
    /// A path confirmed in the system's save dialog. The caller writes the file.
    SavePath(PathBuf),
    Cancelled,
    /// The chooser or the read failed. The text is plain enough to show.
    Failed(String),
}

/// Who asked for a file. Each owner has its own outcome slot.
pub type Owner = &'static str;

struct State {
    /// The owner of the open chooser.
    open: Option<Owner>,
    /// Outcomes not yet taken, at most one per owner.
    done: Vec<(Owner, Outcome)>,
}

static STATE: Mutex<State> = Mutex::new(State {
    open: None,
    done: Vec::new(),
});

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn finish(outcome: Outcome) {
    let mut s = state();
    if let Some(owner) = s.open.take() {
        s.done.retain(|(o, _)| *o != owner);
        s.done.push((owner, outcome));
    }
}

/// Reads up to `max` + 1 bytes of `path`, named by its file name.
pub fn read_capped(path: &Path, max: usize) -> Result<Picked, String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(max as u64 + 1).read_to_end(&mut bytes))
        .map_err(|_| String::from("The file could not be read."))?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(Picked { name, bytes })
}

#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
fn from_path(path: Option<std::path::PathBuf>, max: usize) -> Outcome {
    match path.map(|p| read_capped(&p, max)) {
        None => Outcome::Cancelled,
        Some(Ok(picked)) => Outcome::Picked(picked),
        Some(Err(why)) => Outcome::Failed(why),
    }
}

/// Opens a chooser for one file matching `pattern` (such as `*.cube`), described as `kind`,
/// on behalf of `owner`. Returns false if a chooser is already open.
pub fn start(
    owner: Owner,
    title: &'static str,
    kind: &'static str,
    pattern: &'static str,
    max: usize,
) -> bool {
    if !begin(owner) {
        return false;
    }
    open(title, kind, pattern, max);
    true
}

/// Opens the system save dialog for `owner`. The suggested name includes the extension.
pub fn start_save(
    owner: Owner,
    title: &'static str,
    kind: &'static str,
    pattern: &'static str,
    suggested: String,
) -> bool {
    if !begin(owner) {
        return false;
    }
    save(title, kind, pattern, suggested);
    true
}

fn begin(owner: Owner) -> bool {
    let mut s = state();
    if s.open.is_some() {
        return false;
    }
    s.open = Some(owner);
    s.done.retain(|(o, _)| *o != owner);
    true
}

/// `owner`'s outcome once its chooser has closed, once. Another owner's outcome stays.
pub fn poll(owner: Owner) -> Option<Outcome> {
    // Read `open` on its own, so the lock is released before `finish` takes it again.
    #[cfg(target_os = "android")]
    let open = state().open.is_some();
    #[cfg(target_os = "android")]
    if open && let Some(result) = crate::ffi::android::take_picked() {
        finish(match result {
            Some((name, bytes)) => Outcome::Picked(Picked { name, bytes }),
            None => Outcome::Cancelled,
        });
    }
    let mut s = state();
    let index = s.done.iter().position(|(o, _)| *o == owner)?;
    Some(s.done.remove(index).1)
}

#[cfg(windows)]
fn open(title: &'static str, kind: &'static str, pattern: &'static str, max: usize) {
    spawn(
        move || match crate::ffi::windows::pick_file(title, kind, pattern) {
            Ok(path) => from_path(path, max),
            Err(_) => Outcome::Failed(String::from("The file chooser could not open.")),
        },
    );
}

#[cfg(windows)]
fn save(title: &'static str, kind: &'static str, pattern: &'static str, suggested: String) {
    spawn(
        move || match crate::ffi::windows::save_file(title, kind, pattern, &suggested) {
            Ok(path) => save_path(path),
            Err(_) => Outcome::Failed(String::from("The save dialog could not open.")),
        },
    );
}

#[cfg(target_os = "macos")]
fn open(title: &'static str, _kind: &'static str, _pattern: &'static str, max: usize) {
    crate::ffi::macos::pick_file(title, move |path| {
        // Read off the main thread, so a slow disk does not stall the window.
        spawn(move || from_path(path, max));
    });
}

#[cfg(target_os = "macos")]
fn save(title: &'static str, _kind: &'static str, pattern: &'static str, suggested: String) {
    crate::ffi::macos::save_file(title, pattern, suggested, |path| finish(save_path(path)));
}

#[cfg(target_os = "linux")]
fn open(title: &'static str, kind: &'static str, pattern: &'static str, max: usize) {
    spawn(move || match portal(title, kind, pattern, None) {
        Ok(path) => from_path(path, max),
        Err(PortalError::NonLocal) => Outcome::Cancelled,
        Err(PortalError::Request) => Outcome::Failed(String::from(
            "The file chooser could not open. Is xdg-desktop-portal installed?",
        )),
    });
}

#[cfg(target_os = "linux")]
fn save(title: &'static str, kind: &'static str, pattern: &'static str, suggested: String) {
    spawn(
        move || match portal(title, kind, pattern, Some(&suggested)) {
            Ok(path) => save_path(path),
            Err(PortalError::NonLocal) => {
                Outcome::Failed(String::from("Choose a local folder to save the file."))
            }
            Err(PortalError::Request) => Outcome::Failed(String::from(
                "The save dialog could not open. Is xdg-desktop-portal installed?",
            )),
        },
    );
}

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
fn save_path(path: Option<PathBuf>) -> Outcome {
    path.map_or(Outcome::Cancelled, Outcome::SavePath)
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn save(_title: &'static str, _kind: &'static str, _pattern: &'static str, _suggested: String) {
    finish(Outcome::Failed(String::from(
        "Saving a file is not available here.",
    )));
}

#[cfg(target_os = "android")]
fn open(_title: &'static str, _kind: &'static str, _pattern: &'static str, max: usize) {
    if crate::ffi::android::pick_file(max).is_err() {
        finish(Outcome::Failed(String::from(
            "The file chooser could not open.",
        )));
    }
}

#[cfg(not(any(
    windows,
    target_os = "linux",
    target_os = "macos",
    target_os = "android"
)))]
fn open(_title: &'static str, _kind: &'static str, _pattern: &'static str, _max: usize) {
    finish(Outcome::Failed(String::from(
        "Choosing a file is not available here.",
    )));
}

#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
fn spawn(work: impl FnOnce() -> Outcome + Send + 'static) {
    let started = std::thread::Builder::new()
        .name("veil-pick".into())
        .spawn(move || finish(work()));
    if started.is_err() {
        finish(Outcome::Failed(String::from(
            "The file chooser could not open.",
        )));
    }
}

#[cfg(target_os = "linux")]
enum PortalError {
    Request,
    NonLocal,
}

/// The desktop portal's file chooser. `Ok(None)` when cancelled.
#[cfg(target_os = "linux")]
fn portal(
    title: &str,
    kind: &str,
    pattern: &str,
    suggested: Option<&str>,
) -> Result<Option<PathBuf>, PortalError> {
    use ashpd::desktop::ResponseError;
    use ashpd::desktop::file_chooser::{FileFilter, SelectedFiles};
    pollster::block_on(async {
        let filter = FileFilter::new(kind).glob(pattern);
        let request = if let Some(suggested) = suggested {
            SelectedFiles::save_file()
                .title(title)
                .modal(true)
                .current_name(suggested)
                .filter(filter)
                .send()
                .await
        } else {
            SelectedFiles::open_file()
                .title(title)
                .accept_label("Import")
                .modal(true)
                .multiple(false)
                .filter(filter)
                .send()
                .await
        }
        .map_err(|_| PortalError::Request)?;
        match request.response() {
            Ok(files) => files
                .uris()
                .first()
                .and_then(|uri| file_path(uri.as_str()))
                .map(Some)
                .ok_or(PortalError::NonLocal),
            Err(ashpd::Error::Response(ResponseError::Cancelled)) => Ok(None),
            Err(_) => Err(PortalError::Request),
        }
    })
}

/// The local path in a `file://` URI, percent-decoded. Anything else is `None`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn file_path(uri: &str) -> Option<std::path::PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    if !rest.starts_with('/') {
        return None;
    }
    let mut out = Vec::with_capacity(rest.len());
    let mut bytes = rest.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let hex = [bytes.next()?, bytes.next()?];
            let s = std::str::from_utf8(&hex).ok()?;
            out.push(u8::from_str_radix(s, 16).ok()?);
        } else {
            out.push(b);
        }
    }
    let path = String::from_utf8(out).ok()?;
    Some(std::path::PathBuf::from(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_uris_decode() {
        assert_eq!(
            file_path("file:///home/a/My%20Looks/Warm%2B.cube"),
            Some("/home/a/My Looks/Warm+.cube".into())
        );
        assert_eq!(file_path("file://localhost/x.cube"), Some("/x.cube".into()));
        assert_eq!(file_path("https://example.com/x.cube"), None);
        assert_eq!(file_path("file:///bad%2"), None);
        assert_eq!(file_path("file:///bad%zz"), None);
        assert_eq!(file_path("file://host/x.cube"), None);
    }

    #[test]
    fn an_outcome_goes_only_to_its_owner() {
        // No chooser is opened here: `finish` stands in for the chooser closing.
        state().open = Some("calendar");
        finish(Outcome::Cancelled);
        assert_eq!(poll("luts"), None, "another page never takes it");
        assert_eq!(poll("calendar"), Some(Outcome::Cancelled));
        assert_eq!(poll("calendar"), None, "once");
    }

    #[test]
    fn reads_are_capped() {
        let path = std::env::temp_dir().join(format!("veil-pick-{}.cube", std::process::id()));
        std::fs::write(&path, [7u8; 100]).unwrap_or_default();
        let picked = read_capped(&path, 10);
        let _ = std::fs::remove_file(&path);
        let picked = picked.unwrap_or(Picked {
            name: String::new(),
            bytes: Vec::new(),
        });
        assert_eq!(picked.bytes.len(), 11, "max + 1, so oversize is detected");
        assert!(picked.name.starts_with("veil-pick-"));
        assert!(read_capped(Path::new("/no/such/file.cube"), 10).is_err());
    }
}
