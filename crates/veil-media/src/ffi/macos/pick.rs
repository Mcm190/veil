//! The macOS open and save panels. Part of the macOS `ffi` module;
//! the same rules apply (see `mod.rs`).
//!
//! Invariants:
//! - AppKit panels belong to the main thread, so the panel is queued onto the main queue and
//!   `done` is called there once with the chosen path, or `None` when cancelled.
//! - Only one file can be chosen, never a folder.

use std::path::PathBuf;

use dispatch2::DispatchQueue;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSModalResponseOK, NSOpenPanel, NSSavePanel};
use objc2_foundation::{NSArray, NSString};

/// Shows the open panel titled `title` and calls `done` with the result on the main thread.
pub fn pick_file(title: &str, done: impl FnOnce(Option<PathBuf>) + Send + 'static) {
    let title = title.to_string();
    DispatchQueue::main().exec_async(move || {
        let Some(mtm) = MainThreadMarker::new() else {
            done(None);
            return;
        };
        let panel = NSOpenPanel::openPanel(mtm);
        panel.setCanChooseFiles(true);
        panel.setCanChooseDirectories(false);
        panel.setAllowsMultipleSelection(false);
        panel.setMessage(Some(&NSString::from_str(&title)));
        if panel.runModal() != NSModalResponseOK {
            done(None);
            return;
        }
        let path = panel
            .URLs()
            .firstObject()
            .and_then(|url| url.path())
            .map(|p| PathBuf::from(p.to_string()));
        done(path);
    });
}

/// Shows the save panel, with the system's normal confirmation before replacing a file.
pub fn save_file(
    title: &str,
    pattern: &'static str,
    suggested: String,
    done: impl FnOnce(Option<PathBuf>) + Send + 'static,
) {
    let title = title.to_owned();
    DispatchQueue::main().exec_async(move || {
        let Some(mtm) = MainThreadMarker::new() else {
            done(None);
            return;
        };
        let panel = NSSavePanel::savePanel(mtm);
        panel.setMessage(Some(&NSString::from_str(&title)));
        if let Some(extension) = pattern
            .strip_prefix("*.")
            .filter(|ext| !ext.is_empty() && ext.bytes().all(|c| c.is_ascii_alphanumeric()))
        {
            let types = NSArray::from_retained_slice(&[NSString::from_str(extension)]);
            // AppKit adds the first allowed extension when the user leaves it out.
            #[allow(deprecated)]
            panel.setAllowedFileTypes(Some(&types));
            panel.setAllowsOtherFileTypes(false);
            panel.setCanSelectHiddenExtension(false);
            panel.setExtensionHidden(false);
        }
        panel.setNameFieldStringValue(&NSString::from_str(&suggested));
        if panel.runModal() != NSModalResponseOK {
            done(None);
            return;
        }
        done(
            panel
                .URL()
                .and_then(|url| url.path())
                .map(|p| PathBuf::from(p.to_string())),
        );
    });
}
