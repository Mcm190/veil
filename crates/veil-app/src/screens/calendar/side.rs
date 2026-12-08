//! The calendar sidebar, with the month navigator and upcoming meetings.

use eframe::egui::{self, Align2, Color32, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};
use mailcraft_time::{Date, DateTime, Weekday};

use super::{
    T, blocks::colour_of, calendar_button, chevron, clipped, days_in_view, go_to, mix,
    open_details, regular, reminder,
};
use crate::app::VeilApp;
use crate::calendar::{self, Due};
use crate::icons::Icon;
use crate::theme::{self, GAP, MUTED};
use crate::widgets::{Tone, pill};

const MINI_ROW_H: f32 = 22.0;
const MINI_HEAD_H: f32 = 18.0;
const MINI_TITLE_H: f32 = 26.0;
const MINI_MARGIN: f32 = 18.0;
const SIDE_W: f32 = 248.0;
const UPCOMING: usize = 6;
pub(super) const UPCOMING_DAYS: i64 = 14;

pub(super) fn show(app: &mut VeilApp, ui: &mut Ui) {
    egui::Panel::left("calendar-side")
        .exact_size(SIDE_W)
        .resizable(false)
        .frame(
            egui::Frame::new()
                .fill(T.surface)
                .stroke(Stroke::new(1.0, T.border))
                .inner_margin(egui::Margin::symmetric(10, 14)),
        )
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = GAP;
            if pill(
                ui,
                Some(Icon::Settings),
                "Calendar settings",
                Tone::Quiet,
                ui.available_width(),
            )
            .clicked()
            {
                app.calendar_view.settings = Some(app.calendar.settings.clone());
                app.calendar_view.dialog_notice = None;
            }
            egui::ScrollArea::vertical().show(ui, |ui| {
                date_navigator(app, ui);
                let now = mailcraft_time::now();
                let due = reminder::calendar_capsule(app, ui, now);
                for text in [&app.calendar_view.notice, &app.calendar.problem]
                    .into_iter()
                    .flatten()
                {
                    ui.label(RichText::new(text).small().color(MUTED));
                }
                ui.label(RichText::new("Coming up").font(theme::bold(14.0)));
                upcoming(app, ui, calendar::zone().wall(now), due.as_ref());
            });
        });
}

/// The middle day gives the ISO week containing most of the row. For Friday, Saturday and
/// Sunday starts, the row's first day belongs to the preceding ISO week.
pub(super) fn week_number(row_start: Date) -> u8 {
    row_start.add_days(3).iso_week()
}

/// MailCraft's date navigator: a month of days, today in the accent, the days in view on a
/// band, the days with a meeting in bold. A click on a day shows it.
fn date_navigator(app: &mut VeilApp, ui: &mut Ui) {
    let view = &mut app.calendar_view;
    let settings = &app.calendar.settings;
    let here = calendar::zone();
    let today = here.wall(mailcraft_time::now()).date;
    let in_view = days_in_view(view.date, view.days, settings);
    let (range_from, range_to) = (
        in_view.first().copied().unwrap_or(view.date),
        in_view.last().copied().unwrap_or(view.date),
    );
    let month = view.mini_month;
    let width = ui.available_width();
    let x0 = ui.cursor().min.x + MINI_MARGIN;
    let cell_w = ((width - MINI_MARGIN) / 7.0).max(1.0);

    let (title, _) = ui.allocate_exact_size(vec2(width, MINI_TITLE_H), Sense::hover());
    ui.painter().text(
        pos2(x0 + 4.0, title.center().y),
        Align2::LEFT_CENTER,
        month.month_year(),
        theme::bold(13.0),
        T.text,
    );
    let mut step = 0;
    let mut selected = None;
    for (i, (by, tip)) in [(1, "Next month"), (-1, "Previous month")]
        .into_iter()
        .enumerate()
    {
        let r = Rect::from_center_size(
            pos2(title.max.x - 12.0 - i as f32 * 26.0, title.center().y),
            vec2(24.0, 24.0),
        );
        let resp = calendar_button(ui, r, ui.scope_id().with(("mini-step", by)), tip);
        if resp.hovered() || resp.has_focus() {
            ui.painter().rect_filled(r, 4.0, T.hover);
        }
        chevron(ui.painter(), r.center(), by > 0, T.dim);
        if resp.on_hover_text(tip).clicked() {
            step = by;
        }
    }

    let week_start = settings.week_start;
    let week_numbers = settings.week_numbers;
    let first_day = month.start_of_week(week_start);
    let last_day = first_day.add_days(41);
    let busy = app.calendar.days_with_meetings(first_day, last_day, here);

    let (head, _) = ui.allocate_exact_size(vec2(width, MINI_HEAD_H), Sense::hover());
    for i in 0..7u8 {
        let weekday = Weekday::from_index(i64::from(week_start.index()) + i64::from(i));
        let initial: String = weekday.short().chars().take(1).collect();
        ui.painter().text(
            pos2(x0 + (f32::from(i) + 0.5) * cell_w, head.center().y),
            Align2::CENTER_CENTER,
            initial,
            regular(10.5),
            T.dim,
        );
    }
    let (grid, _) = ui.allocate_exact_size(vec2(width, 6.0 * MINI_ROW_H), Sense::hover());
    let painter = ui.painter().clone();
    for row in 0..6i64 {
        let top = grid.min.y + row as f32 * MINI_ROW_H;
        let day_of = |col: i64| first_day.add_days(row * 7 + col);
        let in_range = |col: &i64| (range_from..=range_to).contains(&day_of(*col));
        if let (Some(lo), Some(hi)) = ((0..7).find(in_range), (0..7).rev().find(in_range)) {
            let band = Rect::from_min_max(
                pos2(x0 + lo as f32 * cell_w, top + 1.0),
                pos2(x0 + (hi + 1) as f32 * cell_w, top + MINI_ROW_H - 1.0),
            );
            painter.rect_filled(
                band.shrink2(vec2(1.0, 0.0)),
                10.0,
                mix(T.surface, T.accent, 0.22),
            );
        }
        if week_numbers {
            painter.text(
                pos2(x0 - 5.0, top + MINI_ROW_H / 2.0),
                Align2::RIGHT_CENTER,
                week_number(day_of(0)).to_string(),
                regular(9.5),
                T.dim,
            );
        }
        for col in 0..7i64 {
            let day = day_of(col);
            let cell = Rect::from_min_size(
                pos2(x0 + col as f32 * cell_w, top),
                vec2(cell_w, MINI_ROW_H),
            );
            let resp = calendar_button(
                ui,
                cell,
                ui.scope_id().with(("mini-day", row, col)),
                &day.long(),
            );
            let radius = (MINI_ROW_H / 2.0 - 1.0).min(cell_w / 2.0);
            let is_today = day == today;
            if is_today {
                painter.circle_filled(cell.center(), radius, T.accent);
            } else if resp.hovered() || resp.has_focus() {
                painter.circle_filled(cell.center(), radius, T.hover);
            }
            let outside = day.month != month.month || day.year != month.year;
            let ink = if is_today {
                Color32::WHITE
            } else if outside {
                mix(T.surface, T.dim, 0.55)
            } else {
                T.text
            };
            let font = if is_today || busy.contains(&day) {
                theme::bold(11.0)
            } else {
                regular(11.0)
            };
            painter.text(
                cell.center(),
                Align2::CENTER_CENTER,
                day.day.to_string(),
                font,
                ink,
            );
            if resp.has_focus() {
                painter.circle_stroke(cell.center(), radius, Stroke::new(1.0, T.accent_text));
            }
            if resp.clicked() {
                selected = Some(day);
            }
        }
    }
    if step != 0 {
        view.mini_month = month.add_months(step);
        ui.ctx().request_repaint();
    } else if let Some(day) = selected {
        go_to(view, day, &app.calendar.settings);
        view.mini_month = day.start_of_month();
        view.mini_for = day;
        ui.ctx().request_repaint();
    } else if view.mini_for != view.date {
        // The navigator follows the grid when the grid moves to a month it does not show,
        // and leaves a month chosen with its arrows alone until then.
        view.mini_for = view.date;
        if !days_in_view(view.date, view.days, &app.calendar.settings)
            .iter()
            .any(|d| d.start_of_month() == month)
        {
            view.mini_month = view.date.start_of_month();
            ui.ctx().request_repaint();
        }
    }
}

/// The next meetings, soonest first, each a line you can click to open it.
fn upcoming(app: &mut VeilApp, ui: &mut Ui, now: DateTime, due: Option<&Due>) {
    let twelve = app.calendar.settings.twelve_hour;
    let soon: Vec<_> = app
        .calendar
        .between(now.date, now.date.add_days(UPCOMING_DAYS))
        .into_iter()
        .filter(|s| {
            s.at.end > now && due.is_none_or(|due| (due.id, due.day) != (s.event.id, s.at.day))
        })
        .take(UPCOMING)
        .collect();
    if soon.is_empty() && due.is_none() {
        ui.label(
            RichText::new("Nothing planned in the next two weeks.")
                .small()
                .color(MUTED),
        );
        return;
    }
    let width = ui.available_width();
    let mut selected = None;
    for shown in soon {
        let (rect, resp) = ui.allocate_exact_size(vec2(width, 40.0), Sense::click());
        let painter = ui.painter();
        if resp.hovered() || resp.has_focus() {
            painter.rect_filled(rect, 6.0, T.hover);
        }
        let colour = colour_of(shown.event);
        painter.rect_filled(
            Rect::from_min_size(rect.min + vec2(4.0, 6.0), vec2(3.0, 28.0)),
            2.0,
            colour,
        );
        let when = if shown.at.start.date == now.date {
            format!("Today {}", shown.at.start.time_short(twelve))
        } else {
            format!(
                "{} {} {}",
                shown.at.start.date.weekday().short(),
                shown.at.start.date.day,
                shown.at.start.time_short(twelve)
            )
        };
        let label = format!("{}, {when}", shown.event.title);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &label));
        clipped(
            painter,
            pos2(rect.min.x + 14.0, rect.min.y + 13.0),
            width - 18.0,
            &shown.event.title,
            theme::bold(12.0),
            T.text,
        );
        clipped(
            painter,
            pos2(rect.min.x + 14.0, rect.min.y + 28.0),
            width - 18.0,
            &when,
            regular(11.0),
            T.dim,
        );
        if resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            selected = Some((shown.event.id, shown.at.day, shown.at.start.date));
        }
    }
    if let Some((id, day, date)) = selected {
        open_details(app, id, day);
        go_to(&mut app.calendar_view, date, &app.calendar.settings);
    }
}
