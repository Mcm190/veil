//! File chooser integration for iCalendar interchange.

use crate::app::VeilApp;
use eframe::egui;
use mailcraft_model::Id;
use mailcraft_time::Date;
use veil_media::pick::{self, Outcome};

use super::View;

pub(super) const IMPORT_OWNER: pick::Owner = "calendar-import";
const EXPORT_OWNER: pick::Owner = "calendar-export";
const ICS_KIND: &str = "Calendar (.ics)";
const ICS_PATTERN: &str = "*.ics";

pub(super) struct Export {
    meeting: (Id, Date),
    ics: String,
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
    format!("{}.ics", if named { stem } else { "Meeting" })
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
    view.saving = Some(Export { meeting, ics });
    Ok(())
}

pub fn poll_export(app: &mut VeilApp, ctx: &egui::Context) {
    let view = &mut app.calendar_view;
    if view.saving.is_none() {
        return;
    }
    let Some(outcome) = pick::poll(EXPORT_OWNER) else {
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
        return;
    };
    let Some(export) = view.saving.take() else {
        return;
    };
    let note = match outcome {
        Outcome::SavePath(path) => match crate::json_file::write_path(&path, export.ics.as_bytes())
        {
            Ok(()) => format!(
                "Saved {}. Send it to the people in the meeting.",
                path.display()
            ),
            Err(why) => format!("The file could not be saved: {why}"),
        },
        Outcome::Failed(why) => why,
        Outcome::Cancelled | Outcome::Picked(_) => return,
    };
    if view.open == Some(export.meeting) {
        view.dialog_notice = Some(note);
    } else {
        view.notice = Some(note);
    }
}

pub(super) fn poll(app: &mut VeilApp) {
    if !app.calendar_view.importing {
        return;
    }
    let Some(outcome) = pick::poll(IMPORT_OWNER) else {
        return;
    };
    app.calendar_view.importing = false;
    app.calendar_view.notice = match outcome {
        Outcome::Picked(picked) => Some(match app.calendar.import(&picked.bytes) {
            Ok(report) => {
                let mut text = match (report.added, report.updated) {
                    (0, 0) => String::from("Nothing new: those meetings are yours already."),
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
