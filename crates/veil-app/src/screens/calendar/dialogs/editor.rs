//! The new and edit meeting form.

use eframe::egui::{self, Align, Layout, RichText, TextEdit};
use mailcraft_model::{Event, Id};
use mailcraft_time::{Date, DateTime, Weekday};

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
    original: Option<Event>,
    dirty: bool,
    confirm_discard: bool,
    month: Date,
}

pub(in crate::screens::calendar) fn open_editor(app: &mut VeilApp, start: DateTime) {
    app.calendar_view.open = None;
    app.calendar_view.editor = Some(Editor {
        id: None,
        title: String::new(),
        date: start.date.iso(),
        time: start.time_short(app.calendar.settings.twelve_hour),
        minutes: 30,
        people: String::new(),
        notes: String::new(),
        reminder: app.calendar.settings.default_reminder,
        problem: None,
        focus_title: true,
        original: None,
        dirty: false,
        confirm_discard: false,
        month: start.date.start_of_month(),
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
    let (start, _) = calendar::occurrence_times(event, event.start.date);
    let editor = Editor {
        id: Some(id),
        title: event.title.clone(),
        date: start.date.iso(),
        time: start.time_short(app.calendar.settings.twelve_hour),
        minutes: app
            .calendar
            .duration_minutes(event)
            .clamp(5, calendar::MAX_MINUTES),
        people: calendar::people(event).join(", "),
        notes: event.description.clone(),
        reminder: event.reminder_minutes,
        problem: None,
        focus_title: false,
        original: Some(event.clone()),
        dirty: false,
        confirm_discard: false,
        month: start.date.start_of_month(),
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
    let week_start = app.calendar.settings.week_start;
    let mut save = false;
    let mut cancel = false;
    let mut discard = false;
    let Some(editor) = app.calendar_view.editor.as_mut() else {
        return;
    };
    let open = dialog::show(ctx, "calendar-editor", title, width, |ui| {
        if editor.confirm_discard {
            ui.label("Discard your unsaved changes to this meeting?");
            let (remove, keep) = dialog::pair(
                ui,
                width,
                dialog::Choice::new(None, "Discard draft", Tone::Quiet),
                dialog::Choice::new(None, "Keep editing", Tone::Primary),
            );
            if keep.clicked() {
                editor.confirm_discard = false;
            }
            discard = remove.clicked();
            return;
        }
        let label = field_label(ui, "Title");
        let title = ui
            .add(
                TextEdit::singleline(&mut editor.title)
                    .hint_text("Add a title")
                    .char_limit(calendar::MAX_TITLE)
                    .desired_width(width),
            )
            .labelled_by(label.id);
        editor.dirty |= title.changed();
        if std::mem::take(&mut editor.focus_title) {
            title.request_focus();
        }
        ui.horizontal(|ui| {
            let half = dialog::half(width);
            ui.vertical(|ui| {
                ui.set_width(half);
                editor.dirty |= date_picker(ui, editor, week_start, half);
            });
            ui.vertical(|ui| {
                ui.set_width(half);
                let label = field_label(ui, "Start");
                editor.dirty |= ui
                    .add(
                        TextEdit::singleline(&mut editor.time)
                            .hint_text(if twelve { "9:30 AM" } else { "09:30" })
                            .desired_width(half),
                    )
                    .labelled_by(label.id)
                    .changed();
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
        let old_options = (editor.minutes, editor.reminder);
        ui.horizontal(|ui| {
            let half = dialog::half(width);
            ui.vertical(|ui| {
                ui.set_width(half);
                let label = field_label(ui, "Length");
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
                    })
                    .response
                    .labelled_by(label.id);
            });
            ui.vertical(|ui| {
                ui.set_width(half);
                let label = field_label(ui, "Reminder");
                reminder_combo(
                    ui,
                    "calendar-reminder",
                    label.id,
                    &mut editor.reminder,
                    half - 8.0,
                );
            });
        });
        editor.dirty |= old_options != (editor.minutes, editor.reminder);
        let label = field_label(ui, "People");
        editor.dirty |= ui
            .add(
                TextEdit::singleline(&mut editor.people)
                    .hint_text("Names, separated by commas")
                    .desired_width(width),
            )
            .labelled_by(label.id)
            .changed();
        let label = field_label(ui, "Notes");
        editor.dirty |= ui
            .add(
                TextEdit::multiline(&mut editor.notes)
                    .hint_text("Agenda, links, anything people need")
                    .char_limit(calendar::MAX_NOTES)
                    .desired_rows(4)
                    .desired_width(width),
            )
            .labelled_by(label.id)
            .changed();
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
    if discard || ((cancel || !open) && !editor.dirty) {
        app.calendar_view.editor = None;
        return;
    }
    if cancel || !open {
        editor.confirm_discard = !editor.confirm_discard;
        ctx.request_repaint();
        return;
    }
    if !save {
        return;
    }
    let Some(editor) = app.calendar_view.editor.as_mut() else {
        return;
    };
    let Some(start) = parse_start(&editor.date, &editor.time) else {
        editor.problem = Some(if twelve {
            String::from("Choose a date and enter a time such as 9:30 AM.")
        } else {
            String::from("Choose a date and enter a time such as 09:30.")
        });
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
    if let Some(id) = id
        && app.calendar.get(id) != editor.original.as_ref()
    {
        editor.problem = Some(String::from(
            "This meeting changed elsewhere. Copy any edits you want to keep, then reopen the meeting.",
        ));
        return;
    }
    match app.calendar.put(id, &draft, &app.name) {
        Ok(id) => {
            app.calendar_view.editor = None;
            go_to(&mut app.calendar_view, start.date, &app.calendar.settings);
            if let Some(event) = app.calendar.get(id) {
                open_details(app, id, event.start.date);
            }
        }
        Err(problem) => {
            if let Some(editor) = app.calendar_view.editor.as_mut() {
                editor.problem = Some(problem);
            }
        }
    }
}

fn date_picker(ui: &mut egui::Ui, editor: &mut Editor, week_start: Weekday, width: f32) -> bool {
    let selected = Date::parse_iso(&editor.date);
    let label = field_label(ui, "Date");
    let mut changed = false;
    egui::ComboBox::from_id_salt("calendar-date")
        .width(width - 8.0)
        .height(360.0)
        .selected_text(&editor.date)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.button("‹").on_hover_text("Previous month").clicked() {
                    editor.month = editor.month.add_months(-1);
                }
                ui.label(editor.month.month_year());
                if ui.button("›").on_hover_text("Next month").clicked() {
                    editor.month = editor.month.add_months(1);
                }
            });
            ui.spacing_mut().interact_size.y = 28.0;
            egui::Grid::new("editor-month").show(ui, |ui| {
                let first = editor.month.start_of_week(week_start);
                let weeks = first.days_until(editor.month.end_of_month()) / 7 + 1;
                for i in 0..7u8 {
                    let weekday = Weekday::from_index(i64::from(week_start.index()) + i64::from(i));
                    ui.label(weekday.short());
                }
                ui.end_row();
                for row in 0..weeks {
                    for col in 0..7 {
                        let day = first.add_days(row * 7 + col);
                        if day.start_of_month() == editor.month {
                            let response =
                                ui.selectable_label(selected == Some(day), day.day.to_string());
                            response.widget_info(|| {
                                egui::WidgetInfo::labeled(
                                    egui::Role::Button,
                                    ui.is_enabled(),
                                    day.long(),
                                )
                            });
                            if response.clicked() {
                                editor.date = day.iso();
                                changed = true;
                                ui.close();
                            }
                        } else {
                            ui.label("");
                        }
                    }
                    ui.end_row();
                }
            });
            let iso = ui.label("Date (YYYY-MM-DD)");
            if ui
                .text_edit_singleline(&mut editor.date)
                .labelled_by(iso.id)
                .changed()
            {
                changed = true;
                if let Some(day) = Date::parse_iso(&editor.date) {
                    editor.month = day.start_of_month();
                }
            }
        })
        .response
        .labelled_by(label.id);
    changed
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
