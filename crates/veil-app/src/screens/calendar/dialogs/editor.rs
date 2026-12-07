//! The new and edit meeting form.

use eframe::egui::{self, Align, Layout, RichText, TextEdit};
use mailcraft_model::Id;
use mailcraft_time::{Date, DateTime};

use super::{field_label, reminder_combo};
use crate::app::VeilApp;
use crate::calendar::{self, Draft};
use crate::screens::{
    calendar::{blocks, go_to, open_details},
    dialog,
};
use crate::theme::{self, MUTED};
use crate::widgets::Tone;

/// A meeting being written or changed.
pub(in crate::screens::calendar) struct Editor {
    id: Option<Id>,
    pub(in crate::screens::calendar) title: String,
    date: String,
    time: String,
    pub(in crate::screens::calendar) minutes: i64,
    pub(in crate::screens::calendar) people: String,
    pub(in crate::screens::calendar) notes: String,
    reminder: Option<u32>,
    problem: Option<String>,
    focus_title: bool,
}

pub(in crate::screens::calendar) fn open_editor(app: &mut VeilApp, start: DateTime) {
    app.calendar_view.open = None;
    app.calendar_view.editor = Some(Editor {
        id: None,
        title: String::new(),
        date: start.date.iso(),
        time: format!("{:02}:{:02}", start.hour, start.minute),
        minutes: 30,
        people: String::new(),
        notes: String::new(),
        reminder: app.calendar.settings.default_reminder,
        problem: None,
        focus_title: true,
    });
}

pub(super) fn edit(app: &mut VeilApp, id: Id) {
    let Some(event) = app
        .calendar
        .get(id)
        .filter(|event| calendar::hosting(event))
    else {
        return;
    };
    let editor = Editor {
        id: Some(id),
        title: event.title.clone(),
        date: event.start.date.iso(),
        time: format!("{:02}:{:02}", event.start.hour, event.start.minute),
        minutes: event.duration_minutes().clamp(5, calendar::MAX_MINUTES),
        people: calendar::people(event).join(", "),
        notes: event.description.clone(),
        reminder: event.reminder_minutes,
        problem: None,
        focus_title: false,
    };
    app.calendar_view.open = None;
    app.calendar_view.editor = Some(editor);
}

pub(super) fn show(app: &mut VeilApp, ctx: &egui::Context, width: f32) {
    let title = if app
        .calendar_view
        .editor
        .as_ref()
        .is_some_and(|e| e.id.is_some())
    {
        "Edit meeting"
    } else {
        "New meeting"
    };
    let twelve = app.calendar.settings.twelve_hour;
    let mut save = false;
    let mut cancel = false;
    let Some(editor) = app.calendar_view.editor.as_mut() else {
        return;
    };
    let open = dialog::show(ctx, "calendar-editor", title, width, |ui| {
        let label = field_label(ui, "Title");
        let title = ui
            .add(
                TextEdit::singleline(&mut editor.title)
                    .hint_text("Add a title")
                    .char_limit(calendar::MAX_TITLE)
                    .desired_width(width),
            )
            .labelled_by(label.id);
        if std::mem::take(&mut editor.focus_title) {
            title.request_focus();
        }
        ui.horizontal(|ui| {
            let half = dialog::half(width);
            ui.vertical(|ui| {
                ui.set_width(half);
                let label = field_label(ui, "Date");
                ui.add(
                    TextEdit::singleline(&mut editor.date)
                        .hint_text("YYYY-MM-DD")
                        .desired_width(half),
                )
                .labelled_by(label.id);
            });
            ui.vertical(|ui| {
                ui.set_width(half);
                let label = field_label(ui, "Start");
                ui.add(
                    TextEdit::singleline(&mut editor.time)
                        .hint_text("HH:MM")
                        .desired_width(half),
                )
                .labelled_by(label.id);
            });
        });
        let parsed = parse_start(&editor.date, &editor.time);
        if let Some(start) = parsed {
            let end = start.add_minutes(editor.minutes);
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.label(
                    RichText::new(blocks::when(start, end, false, twelve))
                        .small()
                        .color(MUTED),
                );
            });
        }
        ui.horizontal(|ui| {
            let half = dialog::half(width);
            ui.vertical(|ui| {
                ui.set_width(half);
                field_label(ui, "Length");
                egui::ComboBox::from_id_salt("calendar-length")
                    .width(half - 8.0)
                    .selected_text(mailcraft_time::duration_label(editor.minutes))
                    .show_ui(ui, |ui| {
                        for minutes in calendar::LENGTHS {
                            ui.selectable_value(
                                &mut editor.minutes,
                                minutes,
                                mailcraft_time::duration_label(minutes),
                            );
                        }
                    });
            });
            ui.vertical(|ui| {
                ui.set_width(half);
                field_label(ui, "Reminder");
                reminder_combo(ui, "calendar-reminder", &mut editor.reminder, half - 8.0);
            });
        });
        let label = field_label(ui, "People");
        ui.add(
            TextEdit::singleline(&mut editor.people)
                .hint_text("Names, separated by commas")
                .desired_width(width),
        )
        .labelled_by(label.id);
        let label = field_label(ui, "Notes");
        ui.add(
            TextEdit::multiline(&mut editor.notes)
                .hint_text("Agenda, links, anything people need")
                .char_limit(calendar::MAX_NOTES)
                .desired_rows(4)
                .desired_width(width),
        )
        .labelled_by(label.id);
        if let Some(problem) = &editor.problem {
            ui.label(RichText::new(problem).color(theme::DANGER_HOVER));
        }
        let (left, right) = dialog::pair(
            ui,
            width,
            dialog::Choice::new(None, "Cancel", Tone::Quiet),
            dialog::Choice::new(None, "Save", Tone::Primary),
        );
        cancel = left.clicked();
        save = right.clicked();
    });
    if cancel || !open {
        app.calendar_view.editor = None;
        return;
    }
    if !save {
        return;
    }
    let Some(editor) = app.calendar_view.editor.as_mut() else {
        return;
    };
    let Some(start) = parse_start(&editor.date, &editor.time) else {
        editor.problem = Some(String::from(
            "Enter the date as 2026-12-07 and the time as 09:30.",
        ));
        return;
    };
    let draft = Draft {
        title: editor.title.clone(),
        start,
        minutes: editor.minutes,
        people: calendar::parse_people(&editor.people),
        notes: editor.notes.clone(),
        reminder: editor.reminder,
    };
    let id = editor.id;
    match app.calendar.put(id, &draft, &app.name) {
        Ok(id) => {
            app.calendar_view.editor = None;
            go_to(&mut app.calendar_view, start.date, &app.calendar.settings);
            open_details(app, id, start.date);
        }
        Err(problem) => {
            if let Some(editor) = app.calendar_view.editor.as_mut() {
                editor.problem = Some(problem);
            }
        }
    }
}

fn parse_start(date: &str, time: &str) -> Option<DateTime> {
    let date = Date::parse_iso(date.trim())?;
    let (hour, minute, _) = mailcraft_time::parse_time(time.trim())?;
    DateTime::new(date, hour, minute, 0)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_start_is_read_from_the_date_and_time_fields() {
        let date = Date::new(2026, 12, 7).unwrap();
        assert_eq!(
            parse_start("2026-12-07", "09:30"),
            DateTime::new(date, 9, 30, 0)
        );
        assert_eq!(
            parse_start(" 2026-12-07 ", " 9:30 pm "),
            DateTime::new(date, 21, 30, 0),
            "space around a field and a 12-hour time are accepted"
        );
        assert_eq!(
            parse_start("2026-12-07", "09:30:45"),
            DateTime::new(date, 9, 30, 0),
            "a meeting starts on the minute"
        );
    }

    #[test]
    fn a_malformed_date_or_time_is_refused() {
        for (date, time) in [
            ("2026-13-07", "09:30"),
            ("2026-02-30", "09:30"),
            ("", "09:30"),
            ("2026-12-07", "25:00"),
            ("2026-12-07", "24:00"),
            ("2026-12-07", "09:60"),
            ("2026-12-07", ""),
            ("2026-12-07", "09:30x"),
        ] {
            assert_eq!(parse_start(date, time), None, "{date:?} {time:?}");
        }
    }
}
