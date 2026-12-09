//! File chooser integration for iCalendar interchange.

use std::{path::PathBuf, thread, time::Duration};

use crate::app::VeilApp;
use eframe::egui;
use mailcraft_model::Id;
use mailcraft_time::Date;
use veil_media::pick::{self, Outcome};

use super::View;

const IMPORT_OWNER: pick::Owner = "calendar-import";
const EXPORT_OWNER: pick::Owner = "calendar-export";
const ICS_KIND: &str = "Calendar (.ics)";
const ICS_PATTERN: &str = "*.ics";

const POLL_INTERVAL: Duration = Duration::from_millis(250);

pub(super) enum Export {
    Choosing {
        meeting: (Id, Date),
        ics: String,
    },
    Writing {
        meeting: (Id, Date),
        worker: thread::JoinHandle<String>,
    },
}

/// A file name for a meeting: its title with only letters, digits, spaces and dashes.
pub(super) fn file_name(title: &str) -> String {
    let stem: String = title
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .take(60)
        .collect();
    let stem = stem.trim();
    let named = stem.chars().any(char::is_alphanumeric);
    let upper = stem.to_ascii_uppercase();
    let reserved = matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || upper
            .strip_prefix("COM")
            .or_else(|| upper.strip_prefix("LPT"))
            .is_some_and(|port| {
                matches!(
                    port,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            });
    format!("{}.ics", if named && !reserved { stem } else { "Meeting" })
}

pub(super) fn save_ics(
    view: &mut View,
    meeting: (Id, Date),
    title: &str,
    ics: String,
) -> Result<(), &'static str> {
    if view.saving.is_some()
        || !pick::start_save(
            EXPORT_OWNER,
            "Save calendar file",
            ICS_KIND,
            ICS_PATTERN,
            file_name(title),
        )
    {
        return Err("Finish the open file dialog first.");
    }
    view.dialog_notice = None;
    view.saving = Some(Export::Choosing { meeting, ics });
    Ok(())
}

pub(super) fn poll_export(view: &mut View, ctx: &egui::Context) {
    let Some(export) = view.saving.take() else {
        return;
    };
    let (meeting, note) = match export {
        Export::Choosing { meeting, ics } => match pick::poll(EXPORT_OWNER) {
            None => {
                view.saving = Some(Export::Choosing { meeting, ics });
                ctx.request_repaint_after(POLL_INTERVAL);
                return;
            }
            Some(Outcome::SavePath(path)) => {
                let (path, confirmed) = export_path(path);
                let worker =
                    thread::Builder::new()
                        .name("calendar-export".into())
                        .spawn(
                            move || match crate::json_file::write_path(&path, ics.as_bytes(), confirmed) {
                                Ok(()) => format!(
                                    "Saved {}. Send it to the people in the meeting.",
                                    path.display()
                                ),
                                Err(why) if !confirmed => format!(
                                    "The file could not be saved: {why}. Choose a filename ending in .ics in the save dialog."
                                ),
                                Err(why) => format!("The file could not be saved: {why}"),
                            },
                        );
                match worker {
                    Ok(worker) => {
                        view.saving = Some(Export::Writing { meeting, worker });
                        ctx.request_repaint_after(POLL_INTERVAL);
                        return;
                    }
                    Err(why) => (meeting, format!("The file could not be saved: {why}")),
                }
            }
            Some(Outcome::Failed(why)) => (meeting, why),
            Some(Outcome::Cancelled | Outcome::Picked(_)) => return,
        },
        Export::Writing { meeting, worker } if worker.is_finished() => (
            meeting,
            worker
                .join()
                .unwrap_or_else(|_| String::from("The file could not be saved.")),
        ),
        pending => {
            view.saving = Some(pending);
            ctx.request_repaint_after(POLL_INTERVAL);
            return;
        }
    };
    if view.open == Some(meeting) {
        view.dialog_notice = Some(note);
    } else {
        view.notice = Some(note);
    }
}

/// The Linux portal can return a name with no .ics suffix. Appending one changes the
/// destination, so publication must not overwrite a file at the unconfirmed path.
fn export_path(path: PathBuf) -> (PathBuf, bool) {
    if cfg!(target_os = "linux")
        && !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("ics"))
        && let Some(file_name) = path.file_name()
    {
        let mut name = file_name.to_os_string();
        name.push(".ics");
        return (path.with_file_name(name), false);
    }
    (path, true)
}

pub(super) fn start_import(view: &mut View) {
    if pick::start(
        IMPORT_OWNER,
        "Import a meeting",
        ICS_KIND,
        ICS_PATTERN,
        crate::calendar::MAX_ICS,
    ) {
        view.importing = true;
        view.notice = None;
    } else {
        view.notice = Some(String::from("Finish the open file dialog first."));
    }
}

pub(super) fn poll_import(app: &mut VeilApp, ctx: &egui::Context) {
    if !app.calendar_view.importing {
        return;
    }
    let Some(outcome) = pick::poll(IMPORT_OWNER) else {
        ctx.request_repaint_after(POLL_INTERVAL);
        return;
    };
    app.calendar_view.importing = false;
    app.calendar_view.notice = match outcome {
        Outcome::Picked(picked) => Some(match app.calendar.import(&picked.bytes) {
            Ok(report) => {
                let mut text = match (report.added, report.updated) {
                    (0, 0) => String::from("No meetings added or updated."),
                    (added, 0) => format!(
                        "Added {added} meeting{}.",
                        if added == 1 { "" } else { "s" }
                    ),
                    (0, updated) => format!(
                        "Updated {updated} meeting{}.",
                        if updated == 1 { "" } else { "s" }
                    ),
                    (added, updated) => format!("Added {added} and updated {updated}."),
                };
                if report.skipped > 0 {
                    text.push_str(&format!(" Skipped {}.", report.skipped));
                }
                for note in report.notes.iter().take(2) {
                    text.push(' ');
                    text.push_str(note);
                }
                text
            }
            Err(problem) => problem,
        }),
        Outcome::Cancelled | Outcome::SavePath(_) => None,
        Outcome::Failed(why) => Some(why),
    };
}
