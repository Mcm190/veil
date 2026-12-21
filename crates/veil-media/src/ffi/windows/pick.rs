//! The Windows file open and save dialogs.
//!
//! Invariants:
//! - Runs on its own thread with COM initialised as a single-threaded apartment, as the
//!   dialog needs, and balanced before returning. It blocks only that thread.
//! - Every COM pointer is a `windows` interface type, released exactly once. The path string
//!   the dialog allocates is copied and then freed with `CoTaskMemFree`.

use std::path::PathBuf;

use windows::Win32::Foundation::ERROR_CANCELLED;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
    CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST, FileOpenDialog,
    FileSaveDialog, IFileDialog, SIGDN_FILESYSPATH,
};
use windows::core::{HRESULT, w};

use crate::MediaError;

/// What the dialog returns when the person cancels: `ERROR_CANCELLED` as an HRESULT, like
/// `HRESULT_FROM_WIN32` (windows 0.101 dropped `HRESULT::from_win32`).
fn cancelled() -> HRESULT {
    const FACILITY_WIN32: u32 = 7;
    HRESULT::from_components(1, FACILITY_WIN32, ERROR_CANCELLED.0)
}

/// Shows the dialog for one file of `pattern` (such as `*.cube`), labelled `kind`.
/// `Ok(None)` when the person cancels.
pub fn pick_file(title: &str, kind: &str, pattern: &str) -> Result<Option<PathBuf>, MediaError> {
    file_dialog(title, kind, pattern, None)
}

/// Shows the save dialog, with the system's normal confirmation before replacing a file.
pub fn save_file(
    title: &str,
    kind: &str,
    pattern: &str,
    suggested: &str,
) -> Result<Option<PathBuf>, MediaError> {
    file_dialog(title, kind, pattern, Some(suggested))
}

fn file_dialog(
    title: &str,
    kind: &str,
    pattern: &str,
    suggested: Option<&str>,
) -> Result<Option<PathBuf>, MediaError> {
    // SAFETY: initialises COM for this thread only; balanced below when it succeeded.
    let com =
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.is_ok();
    let result = show(title, kind, pattern, suggested);
    if com {
        // SAFETY: balances the successful CoInitializeEx above, on the same thread.
        unsafe { CoUninitialize() };
    }
    result
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn show(
    title: &str,
    kind: &str,
    pattern: &str,
    suggested: Option<&str>,
) -> Result<Option<PathBuf>, MediaError> {
    let failed = |_| MediaError::Unavailable("file dialog");
    let class = if suggested.is_some() {
        &FileSaveDialog
    } else {
        &FileOpenDialog
    };
    // SAFETY: creates the system file dialog; the interface owns the reference.
    let dialog: IFileDialog =
        unsafe { CoCreateInstance(class, None, CLSCTX_INPROC_SERVER) }.map_err(failed)?;
    let extension = pattern.strip_prefix("*.").map(wide);
    let (title, kind, pattern) = (wide(title), wide(kind), wide(pattern));
    let filters = [COMDLG_FILTERSPEC {
        pszName: windows::core::PCWSTR(kind.as_ptr()),
        pszSpec: windows::core::PCWSTR(pattern.as_ptr()),
    }];
    // SAFETY: the strings are NUL-terminated and outlive these calls; the dialog copies them.
    unsafe {
        dialog.SetFileTypes(&filters).map_err(failed)?;
        dialog
            .SetTitle(windows::core::PCWSTR(title.as_ptr()))
            .map_err(failed)?;
        let mut options = dialog.GetOptions().map_err(failed)? | FOS_FORCEFILESYSTEM;
        if let Some(suggested) = suggested {
            let name = wide(suggested);
            dialog
                .SetFileName(windows::core::PCWSTR(name.as_ptr()))
                .map_err(failed)?;
            if let Some(extension) = extension {
                dialog
                    .SetDefaultExtension(windows::core::PCWSTR(extension.as_ptr()))
                    .map_err(failed)?;
            }
            options |= FOS_OVERWRITEPROMPT | FOS_PATHMUSTEXIST;
        } else {
            dialog.SetOkButtonLabel(w!("Import")).map_err(failed)?;
            options |= FOS_FILEMUSTEXIST;
        }
        dialog.SetOptions(options).map_err(failed)?;
    }
    // SAFETY: a modal dialog with no owner window; it runs its own message loop on this thread.
    match unsafe { dialog.Show(None) } {
        Ok(()) => {}
        Err(e) if e.code() == cancelled() => return Ok(None),
        Err(e) => return Err(failed(e)),
    }
    // SAFETY: Show succeeded, so the dialog holds one chosen item.
    let item = unsafe { dialog.GetResult() }.map_err(failed)?;
    // SAFETY: FOS_FORCEFILESYSTEM means the item has a file system path.
    let name = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH) }.map_err(failed)?;
    // SAFETY: `name` is a NUL-terminated string from the dialog, copied before it is freed
    // once, here.
    let path = unsafe {
        let path = name.to_string();
        CoTaskMemFree(Some(name.0 as *const _));
        path
    };
    path.map(|p| Some(PathBuf::from(p)))
        .map_err(|_| MediaError::Malformed("file path"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn cancelled_is_hresult_from_win32() {
        assert_eq!(super::cancelled().0 as u32, 0x8007_04C7);
    }
}
