//! Calendar entry and today's meetings on Home, with a quiet reminder in the call header.

use std::time::Duration;

use eframe::egui::{self, Align, Layout, RichText, Ui, vec2};
use mailcraft_model::Id;
use mailcraft_time::{Date, Timestamp};

use super::{T, begin, go_to, mix, open_details};
use crate::app::{Screen, VeilApp};
use crate::calendar::{self, Due};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, Tone};

pub(in crate::screens) fn home_today(app: &mut VeilApp, ui: &mut Ui, width: f32) {
    if !matches!(app.screen, Screen::Home) {
        return;
    }
    ui.ctx().request_repaint_after(Duration::from_secs(15));
    let now = mailcraft_time::now();
    let here = calendar::zone();
    let due = app.calendar.due(now).into_iter().next();
    let mut selected = None;
    ui.add_space(8.0);
    ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(width);
        if let Some(due) = &due {
            capsule(app, ui, now, due);
            if !matches!(app.screen, Screen::Home) {
                return;
            }
        }
        let meetings = app
            .calendar
            .remaining_today(now, here)
            .filter(|(meeting, _)| {
                due.as_ref()
                    .is_none_or(|due| (due.id, due.day) != (meeting.event.id, meeting.at.day))
            });
        let today = here.wall(now).date;
        let capsule_is_today = due.as_ref().is_some_and(|due| due.start.date == today);
        let meetings: Vec<_> = meetings.take(3 - usize::from(capsule_is_today)).collect();
        ui.horizontal(|ui| {
            if !meetings.is_empty() {
                ui.label(RichText::new("Today").small().color(T.dim));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.link("Calendar").clicked() {
                    app.nearby.stop();
                    app.screen = Screen::Calendar;
                }
            });
        });
        for (shown, in_progress) in meetings {
            ui.horizontal(|ui| {
                let when = if in_progress {
                    String::from("In progress")
                } else {
                    shown.at.start.time_short(app.calendar.settings.twelve_hour)
                };
                ui.add_sized(
                    vec2(65.0, 22.0),
                    egui::Label::new(RichText::new(when).small().color(T.dim)),
                );
                let title = egui::Button::new(RichText::new(&shown.event.title).color(T.text))
                    .frame(false)
                    .truncate();
                if ui.add(title).on_hover_text(&shown.event.title).clicked() {
                    selected = Some((shown.event.id, shown.at.day, shown.at.start.date));
                }
            });
        }
    });
    if let Some((id, day, date)) = selected {
        open_meeting(app, id, day, date);
    }
}

fn open_meeting(app: &mut VeilApp, id: Id, day: Date, date: Date) {
    app.nearby.stop();
    go_to(&mut app.calendar_view, date, &app.calendar.settings);
    open_details(app, id, day);
    app.screen = Screen::Calendar;
}

pub(super) fn calendar_capsule(app: &mut VeilApp, ui: &mut Ui, now: Timestamp) -> Option<Due> {
    ui.ctx().request_repaint_after(Duration::from_secs(15));
    let due = app.calendar.due(now).into_iter().next()?;
    capsule(app, ui, now, &due);
    Some(due)
}

fn capsule(app: &mut VeilApp, ui: &mut Ui, now: Timestamp, due: &Due) {
    egui::Frame::new()
        .fill(mix(T.surface, T.accent, 0.20))
        .corner_radius(18)
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::icon_button(ui, Icon::Close, "Dismiss meeting reminder").clicked() {
                    app.calendar.dismiss(due.id, due.day);
                }
                let label = if due.hosting { "Start" } else { "Join" };
                if widgets::pill_sized(ui, None, label, Tone::Primary, 60.0, 30.0).clicked() {
                    if due.hosting {
                        begin(app, due.id, due.day, None);
                    } else {
                        open_meeting(app, due.id, due.day, due.start.date);
                    }
                }
                let when = countdown(due.starts_at, now);
                ui.label(RichText::new(when).small().color(T.dim));
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(
                        egui::Label::new(RichText::new(&due.title).font(theme::bold(12.0)))
                            .truncate(),
                    )
                    .on_hover_text(&due.title);
                });
            });
        });
}

pub(in crate::screens) fn call_chip(app: &mut VeilApp, ui: &mut Ui) {
    if ui.available_width() < 105.0 {
        return;
    }
    let now = mailcraft_time::now();
    // Starting a scheduled call dismisses its own reminder in `begin`.
    ui.ctx().request_repaint_after(Duration::from_secs(15));
    let Some(due) = app.calendar.due(now).into_iter().next() else {
        return;
    };
    let width = ui.available_width().min(245.0);
    let label = format!("{} · {}", due.title, countdown(due.starts_at, now));
    egui::Frame::new()
        .fill(theme::RAISED)
        .corner_radius(15)
        .inner_margin(egui::Margin::symmetric(6, 0))
        .show(ui, |ui| {
            ui.set_max_width(width - 12.0);
            ui.horizontal_centered(|ui| {
                if widgets::icon_button(ui, Icon::Close, "Dismiss meeting reminder").clicked() {
                    app.calendar.dismiss(due.id, due.day);
                }
                ui.add(egui::Label::new(RichText::new(&label).small().color(T.dim)).truncate())
                    .on_hover_text(&label);
            });
        });
}

fn countdown(starts_at: Timestamp, now: Timestamp) -> String {
    let seconds = starts_at - now;
    if seconds == 0 {
        return String::from("Starting now");
    }
    if seconds < 0 {
        let minutes_ago = -seconds / 60;
        return if minutes_ago == 0 {
            String::from("Just started")
        } else {
            format!("Started {minutes_ago} min ago")
        };
    }
    let minutes = (seconds + 59) / 60;
    match minutes {
        1..=59 => format!("in {minutes} min"),
        60..=1439 => format!("in {} h", (minutes + 30) / 60),
        _ => {
            let days = (seconds + 43_200) / 86_400;
            let unit = if days == 1 { "day" } else { "days" };
            format!("in {days} {unit}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::countdown;

    #[test]
    fn countdown_uses_units_that_fit_the_time_remaining() {
        assert_eq!(countdown(0, 0), "Starting now");
        assert_eq!(countdown(31, 0), "in 1 min");
        assert_eq!(countdown(4 * 3_600, 0), "in 4 h");
        assert_eq!(countdown(86_400, 0), "in 1 day");
        assert_eq!(countdown(86_460, 0), "in 1 day");
        assert_eq!(countdown(2 * 86_400, 0), "in 2 days");
        assert_eq!(countdown(0, 5), "Just started");
        assert_eq!(countdown(0, 7 * 60 + 20), "Started 7 min ago");
        assert_eq!(countdown(0, 10 * 60), "Started 10 min ago");
    }
}
