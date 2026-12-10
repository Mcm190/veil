//! The calendar display and reminder preferences dialog.

use eframe::egui::{self, Align, Layout, RichText, Ui};
use mailcraft_time::Weekday;

use super::reminder_combo;
use crate::app::VeilApp;
use crate::calendar;
use crate::screens::dialog;
use crate::theme::{self, GAP, MUTED};
use crate::widgets::Tone;

pub(super) fn show(app: &mut VeilApp, ctx: &egui::Context, width: f32) {
    let mut save = false;
    let mut cancel = false;
    let notice = app.calendar_view.dialog_notice.as_deref();
    let Some(draft) = app.calendar_view.settings.as_mut() else {
        return;
    };
    let open = dialog::show(ctx, "calendar-settings", "Calendar settings", width, |ui| {
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            ui.label(RichText::new("Working hours").font(theme::bold(14.0)));
            ui.horizontal(|ui| {
                let from = ui.label("From");
                hour_combo(
                    ui,
                    "calendar-work-start",
                    from.id,
                    &mut draft.work_start,
                    0..=draft.work_end.saturating_sub(1).min(23),
                    draft.twelve_hour,
                );
                let to = ui.label("to");
                hour_combo(
                    ui,
                    "calendar-work-end",
                    to.id,
                    &mut draft.work_end,
                    draft.work_start.min(23) + 1..=24,
                    draft.twelve_hour,
                );
            });
            ui.horizontal_wrapped(|ui| {
                for day in Weekday::ALL {
                    let mut on = draft.work_days.contains(&day);
                    if ui.toggle_value(&mut on, day.short()).changed() {
                        if on {
                            draft.work_days.push(day);
                            draft.work_days.sort();
                        } else {
                            draft.work_days.retain(|d| *d != day);
                        }
                    }
                }
            });
            ui.add_space(GAP);
            ui.label(RichText::new("Display").font(theme::bold(14.0)));
            ui.horizontal(|ui| {
                let label = ui.label("First day of the week");
                egui::ComboBox::from_id_salt("calendar-week-start")
                    .selected_text(draft.week_start.name())
                    .show_ui(ui, |ui| {
                        for day in Weekday::ALL {
                            ui.selectable_value(&mut draft.week_start, day, day.name());
                        }
                    })
                    .response
                    .labelled_by(label.id);
            });
            ui.horizontal(|ui| {
                let label = ui.label("Time scale");
                egui::ComboBox::from_id_salt("calendar-time-scale")
                    .selected_text(format!("{} minutes", draft.time_scale))
                    .show_ui(ui, |ui| {
                        for scale in calendar::TIME_SCALES {
                            ui.selectable_value(
                                &mut draft.time_scale,
                                scale,
                                format!("{scale} minutes"),
                            );
                        }
                    })
                    .response
                    .labelled_by(label.id);
            });
            ui.checkbox(&mut draft.twelve_hour, "12-hour clock (3:05 PM)");
            ui.checkbox(&mut draft.week_numbers, "Show week numbers");
            ui.checkbox(&mut draft.work_week_only, "Show only working days in Week");
            ui.add_space(GAP);
            ui.label(RichText::new("New meetings").font(theme::bold(14.0)));
            ui.horizontal(|ui| {
                let label = ui.label("Reminder");
                reminder_combo(
                    ui,
                    "calendar-default-reminder",
                    label.id,
                    &mut draft.default_reminder,
                    160.0,
                );
            });
            ui.label(RichText::new(
                "Veil shows call reminders up to five minutes before the meeting. Calendar files keep the selected alarm time.",
            ).small().color(MUTED));
        });
        let (left, right) = dialog::pair(
            ui,
            width,
            dialog::Choice::new(None, "Cancel", Tone::Quiet),
            dialog::Choice::new(None, "Save", Tone::Primary),
        );
        cancel = left.clicked();
        save = right.clicked();
        if let Some(notice) = notice {
            ui.label(RichText::new(notice).color(MUTED));
        }
    });
    if save && let Some(settings) = app.calendar_view.settings.clone() {
        match app.calendar.set_settings(settings) {
            Ok(()) => {
                let view = &mut app.calendar_view;
                view.apply_week_preference(&app.calendar.settings);
                view.settings = None;
                view.dialog_notice = None;
                view.scrolled_for = None;
            }
            // Kept open with the choices made, to try again.
            Err(problem) => app.calendar_view.dialog_notice = Some(problem),
        }
    } else if cancel || !open {
        app.calendar_view.settings = None;
        app.calendar_view.dialog_notice = None;
    }
}

fn hour_combo(
    ui: &mut Ui,
    id: &str,
    label_id: egui::Id,
    value: &mut u8,
    hours: std::ops::RangeInclusive<u8>,
    twelve: bool,
) {
    let label = |h| {
        if h == 24 {
            format!("{} (next day)", mailcraft_time::time_short(0, 0, twelve))
        } else {
            mailcraft_time::time_short(h, 0, twelve)
        }
    };
    egui::ComboBox::from_id_salt(id)
        .selected_text(label(*value))
        .show_ui(ui, |ui| {
            for hour in hours {
                ui.selectable_value(value, hour, label(hour));
            }
        })
        .response
        .labelled_by(label_id);
}
