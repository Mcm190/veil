//! The calendar toolbar, date range and view controls.

use eframe::egui::{
    self, Align, Align2, Layout, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use mailcraft_time::{Date, DateTime};

use super::{Days, T, chevron, clipped, days_in_view, dialogs::open_editor, files, go_to, mix};
use crate::app::VeilApp;
use crate::calendar;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::Tone;

const HEADER_H: f32 = 46.0;

/// MailCraft's title for the days in view: `December 7 – 11, 2026` and its other forms.
pub(super) fn range_title(from: Date, to: Date) -> String {
    let month = |d: Date| mailcraft_time::month_name(d.month);
    let long = |d: Date| format!("{} {}, {}", month(d), d.day, d.year);
    if from.year != to.year {
        format!("{} – {}", long(from), long(to))
    } else if from.month != to.month {
        format!(
            "{} {} – {} {}, {}",
            month(from),
            from.day,
            month(to),
            to.day,
            to.year
        )
    } else if from.day != to.day {
        format!("{} {} – {}, {}", month(from), from.day, to.day, to.year)
    } else {
        format!("{}, {}", from.weekday().name(), long(from))
    }
}

/// The start of the next half hour after `now`.
pub(super) fn next_half_hour(now: DateTime) -> DateTime {
    let minutes = i64::from(now.minutes_of_day());
    let next = (minutes / 30 + 1) * 30;
    DateTime::at_midnight(now.date).add_minutes(next)
}

pub(super) fn page_tools(app: &mut VeilApp, ui: &mut Ui) -> bool {
    let mut home = false;
    egui::Panel::top("calendar-page-tools")
        .frame(
            egui::Frame::new()
                .fill(theme::PAGE)
                .stroke(Stroke::new(1.0, T.border))
                .inner_margin(egui::Margin::symmetric(16, 8)),
        )
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                home = ui
                    .add(egui::Button::new(RichText::new("‹ Home").color(T.dim)).frame(false))
                    .clicked();
                ui.add_space(8.0);
                ui.label(RichText::new("Calendar").font(theme::bold(19.0)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if crate::widgets::pill_sized(
                        ui,
                        Some(Icon::Calendar),
                        "New meeting",
                        Tone::Primary,
                        140.0,
                        36.0,
                    )
                    .clicked()
                    {
                        let start = next_half_hour(calendar::local_now());
                        open_editor(app, start);
                    }
                    if ui.link("Import .ics").clicked()
                        && veil_media::pick::start(
                            files::IMPORT_OWNER,
                            "Import a meeting",
                            "Calendar (.ics)",
                            "*.ics",
                            calendar::MAX_ICS,
                        )
                    {
                        app.calendar_view.importing = true;
                    }
                });
            });
        });
    home
}

pub(super) fn show(app: &mut VeilApp, ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEADER_H), Sense::hover());
    let painter = ui.painter().clone();
    let (top, height) = (r.center().y - 14.0, 28.0);
    let view = &mut app.calendar_view;
    let settings = &app.calendar.settings;

    let label = "Today";
    let text_w = painter
        .layout_no_wrap(label.into(), theme::bold(12.0), T.text)
        .size()
        .x;
    let today_rect = Rect::from_min_size(pos2(r.min.x + 16.0, top), vec2(text_w + 26.0, height));
    let resp = ui.interact(
        today_rect,
        ui.scope_id().with("calendar-today"),
        Sense::click(),
    );
    painter.rect(
        today_rect,
        4.0,
        if resp.hovered() { T.hover } else { T.surface },
        Stroke::new(1.0, mix(T.border, T.text, 0.25)),
        StrokeKind::Inside,
    );
    painter.text(
        today_rect.center(),
        Align2::CENTER_CENTER,
        label,
        theme::bold(12.0),
        T.text,
    );
    if resp.on_hover_text(calendar::today().long()).clicked() {
        go_to(view, calendar::today(), settings);
    }

    let step = if view.days == Days::Day { 1 } else { 7 };
    let mut x = today_rect.max.x + 8.0;
    for (forward, tip) in [(false, "Back"), (true, "Forward")] {
        let br = Rect::from_min_size(pos2(x, top), vec2(28.0, height));
        let resp = ui.interact(
            br,
            ui.scope_id().with(("calendar-step", forward)),
            Sense::click(),
        );
        if resp.hovered() {
            painter.rect_filled(br, 4.0, T.hover);
        }
        chevron(&painter, br.center(), forward, T.text);
        if resp.on_hover_text(tip).clicked() {
            view.date = view.date.add_days(if forward { step } else { -step });
        }
        x = br.max.x + 2.0;
    }

    let segments = Rect::from_min_size(pos2(r.max.x - 126.0, top), vec2(110.0, height));
    let mut switch = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("calendar-view-switch")
            .max_rect(segments)
            .layout(Layout::left_to_right(Align::Min)),
    );
    switch.spacing_mut().item_spacing.x = 0.0;
    switch.spacing_mut().interact_size.y = height;
    let week = Days::week(settings);
    for (label, days, corners) in [
        (
            "Day",
            Days::Day,
            egui::CornerRadius {
                nw: 6,
                sw: 6,
                ..Default::default()
            },
        ),
        (
            "Week",
            week,
            egui::CornerRadius {
                ne: 6,
                se: 6,
                ..Default::default()
            },
        ),
    ] {
        let selected = view.days == days;
        let button = egui::Button::new(RichText::new(label).font(theme::bold(12.0)))
            .selected(selected)
            .fill(if selected { T.hover } else { T.surface })
            .stroke(Stroke::new(1.0, T.border))
            .min_size(vec2(55.0, height))
            .corner_radius(corners);
        if switch.add(button).clicked() {
            view.days = days;
        }
    }

    let days = days_in_view(view.date, view.days, settings);
    if let (Some(&from), Some(&to)) = (days.first(), days.last()) {
        clipped(
            &painter,
            pos2(x + 10.0, r.center().y),
            (segments.min.x - x - 24.0).max(0.0),
            &range_title(from, to),
            theme::bold(17.0),
            T.text,
        );
    }
    painter.hline(r.x_range(), r.max.y - 0.5, Stroke::new(1.0, T.border));
}
