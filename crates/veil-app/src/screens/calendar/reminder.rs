//! Calendar entry and today's meetings on Home, with a quiet reminder in the call header.

use std::time::Duration;

use eframe::egui::{self, Align, Layout, RichText, Ui, vec2};
use mailcraft_time::DateTime;

use super::{T, begin, go_to, mix, open_details};
use crate::app::{Screen, VeilApp};
use crate::calendar::{self, Due, Shown};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, Tone};

const SOON_MINUTES: i64 = 5;

pub(in crate::screens) fn home_today(app: &mut VeilApp, ui: &mut Ui, width: f32) {
    if !matches!(app.screen, Screen::Home) {
        return;
    }
    ui.ctx().request_repaint_after(Duration::from_secs(15));
    let now = calendar::local_now();
    let meetings = app.calendar.upcoming_today(now, 3);
    let soon = meetings.first().and_then(|first| {
        app.calendar.due(now).into_iter().find(|due| {
            (due.id, due.day) == (first.event.id, first.at.day)
                && (0..SOON_MINUTES).contains(&due.minutes)
        })
    });
    ui.add_space(8.0);
    ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(width);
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
        for (index, shown) in meetings.iter().enumerate() {
            if let Some(due) = soon.as_ref().filter(|_| index == 0) {
                home_capsule(app, ui, now, shown, due);
            } else {
                ui.horizontal(|ui| {
                    ui.add_sized(
                        vec2(65.0, 22.0),
                        egui::Label::new(
                            RichText::new(
                                shown.at.start.time_short(app.calendar.settings.twelve_hour),
                            )
                            .color(T.dim),
                        ),
                    );
                    let title = egui::Button::new(RichText::new(&shown.event.title).color(T.text))
                        .frame(false)
                        .truncate();
                    if ui.add(title).on_hover_text(&shown.event.title).clicked() {
                        open_from_home(app, shown);
                    }
                });
            }
        }
    });
}

fn open_from_home(app: &mut VeilApp, shown: &Shown) {
    app.nearby.stop();
    go_to(
        &mut app.calendar_view,
        shown.at.start.date,
        &app.calendar.settings,
    );
    open_details(app, shown.event.id, shown.at.day);
    app.screen = Screen::Calendar;
}

fn home_capsule(app: &mut VeilApp, ui: &mut Ui, now: DateTime, shown: &Shown, due: &Due) {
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
                        open_from_home(app, shown);
                    }
                }
                let when = countdown(due, now);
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
    let now = calendar::local_now();
    // Starting a scheduled call dismisses its own reminder in `begin`.
    let Some(due) = app
        .calendar
        .due(now)
        .into_iter()
        .find(|due| (0..SOON_MINUTES).contains(&due.minutes))
    else {
        return;
    };
    let width = ui.available_width().min(245.0);
    let label = format!("{} · {}", due.title, countdown(&due, now));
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

fn countdown(due: &Due, now: DateTime) -> String {
    let seconds = due.start.civil_seconds() - now.civil_seconds();
    if seconds <= 0 {
        String::from("Starting now")
    } else {
        let minutes = (seconds + 59) / 60;
        format!("in {minutes} min")
    }
}
