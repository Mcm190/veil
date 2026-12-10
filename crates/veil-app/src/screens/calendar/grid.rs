//! Day headers and the scrollable hour grid.

use eframe::egui::{self, Align2, Painter, Rect, Sense, Stroke, Ui, pos2, vec2};
use mailcraft_model::Id;
use mailcraft_time::{Date, DateTime};

use super::{
    DAY_MINUTES, T, View,
    blocks::{self, BlockLabel},
    calendar_button, mix, regular,
};
use crate::calendar::{self, Settings, Shown};
use crate::theme;

const GUTTER_W: f32 = 62.0;
const DAY_HEAD_H: f32 = 52.0;
const ROW_H: f32 = 24.0;
const MIN_BLOCK_H: f32 = 18.0;
const MIN_CLICKABLE_H: f32 = 6.0;

// Give very short meetings space before packing so they can sit beside the next meeting
// when their click targets would otherwise overlap.
pub(super) fn clickable_span((start, end): (i64, i64), hour_h: f32) -> (i64, i64) {
    let min_minutes = ((MIN_CLICKABLE_H + 2.0) * 60.0 / hour_h).ceil() as i64;
    (start, end.max(start + min_minutes).min(DAY_MINUTES))
}
/// Most blocks laid out in one day column or in the band above the hours.
const MAX_BLOCKS: usize = 200;
const ALL_DAY_ROW_H: f32 = 22.0;
const MULTI_DAY_ROW_H: f32 = 48.0;
/// Rows shown before the band scrolls.
const BAND_MAX_ROWS: f32 = 3.0;

pub(super) enum Selection {
    Meeting(Id, Date),
    Slot(DateTime),
}

pub(super) fn show(
    view: &mut View,
    settings: &Settings,
    ui: &mut Ui,
    days: &[Date],
    shown: &[Shown<'_>],
) -> Option<Selection> {
    let columns = Columns::new(ui.max_rect(), days.len());
    day_headers(ui, &columns, days);
    let (band, timed): (Vec<&Shown<'_>>, Vec<&Shown<'_>>) =
        shown.iter().partition(|s| blocks::all_day_band(s));
    let picked = day_band(settings, ui, &columns, days, &band);
    let in_hours = hour_grid(view, settings, ui, &columns, days, &timed);
    picked.or(in_hours)
}

/// Where each day's column is: the time bar on the left, then the days in equal widths.
struct Columns {
    left: f32,
    width: f32,
    n: usize,
}

impl Columns {
    fn new(area: Rect, n: usize) -> Self {
        let left = area.min.x + GUTTER_W;
        let width = ((area.max.x - left - 12.0) / n.max(1) as f32).max(20.0);
        Self { left, width, n }
    }
    fn x(&self, i: usize) -> f32 {
        self.left + i as f32 * self.width
    }
    fn right(&self) -> f32 {
        self.x(self.n)
    }
}

/// MailCraft's day headers: the weekday small, the day's number large, today in the accent with
/// a bar along its top.
fn day_headers(ui: &mut Ui, cols: &Columns, days: &[Date]) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), DAY_HEAD_H), Sense::hover());
    let today = calendar::today();
    for (i, day) in days.iter().enumerate() {
        let cell = Rect::from_min_max(pos2(cols.x(i), r.min.y), pos2(cols.x(i + 1), r.max.y));
        let painter = ui.painter().with_clip_rect(cell);
        let is_today = *day == today;
        if is_today {
            painter.rect_filled(cell, 0.0, T.today);
            painter.rect_filled(
                Rect::from_min_max(cell.min, pos2(cell.max.x, cell.min.y + 3.0)),
                0.0,
                T.accent,
            );
        }
        let name = if cell.width() >= 96.0 {
            day.weekday().name()
        } else {
            day.weekday().short()
        };
        let ink = if is_today { T.accent_text } else { T.dim };
        painter.text(
            pos2(cell.min.x + 10.0, cell.min.y + 16.0),
            Align2::LEFT_CENTER,
            name,
            if is_today {
                theme::bold(11.5)
            } else {
                regular(11.5)
            },
            ink,
        );
        painter.text(
            pos2(cell.min.x + 10.0, cell.min.y + 36.0),
            Align2::LEFT_CENTER,
            day.day.to_string(),
            if is_today {
                theme::bold(20.0)
            } else {
                regular(20.0)
            },
            if is_today { T.accent_text } else { T.text },
        );
        ui.painter()
            .vline(cell.min.x, r.y_range(), Stroke::new(1.0, T.border));
    }
    ui.painter()
        .vline(cols.right(), r.y_range(), Stroke::new(1.0, T.border));
    ui.painter()
        .hline(r.x_range(), r.max.y - 0.5, Stroke::new(1.0, T.border));
}

/// An hour in the time bar, as MailCraft's: the hour in large figures, `AM`/`PM` or `00` small.
fn paint_hour(painter: &Painter, at: egui::Pos2, hour: u8, twelve: bool) {
    let (figures, small) = if twelve {
        let hour12 = if hour.is_multiple_of(12) {
            12
        } else {
            hour % 12
        };
        (hour12.to_string(), if hour < 12 { "AM" } else { "PM" })
    } else {
        (format!("{hour:02}"), "00")
    };
    let suffix = painter.text(
        pos2(at.x, at.y + 1.0),
        Align2::RIGHT_TOP,
        small,
        regular(9.0),
        T.dim,
    );
    painter.text(
        pos2(suffix.min.x - 2.0, at.y),
        Align2::RIGHT_TOP,
        figures,
        regular(14.0),
        T.dim,
    );
}

/// Bars across the days covered by all-day and long timed meetings, above the hour slots.
fn day_band(
    settings: &Settings,
    ui: &mut Ui,
    cols: &Columns,
    days: &[Date],
    band: &[&Shown<'_>],
) -> Option<Selection> {
    let mut items: Vec<(&Shown<'_>, (usize, usize))> = band
        .iter()
        .filter_map(|&s| {
            let on = |day: &Date| blocks::span_on(s, *day).is_some();
            Some((s, (days.iter().position(on)?, days.iter().rposition(on)?)))
        })
        .take(MAX_BLOCKS)
        .collect();
    if items.is_empty() {
        return None;
    }
    // The longest first among those starting together, so each keeps one row across its days.
    items.sort_by_key(|(s, (first, last))| {
        (*first, std::cmp::Reverse(*last), s.at.start, s.event.id)
    });
    let ranges: Vec<_> = items.iter().map(|(_, range)| *range).collect();
    let rows = blocks::band_rows(&ranges);
    let count = rows.iter().max().map_or(0, |row| row + 1);
    let has_all_day = items.iter().any(|(item, _)| item.event.all_day);
    let has_timed = items.iter().any(|(item, _)| !item.event.all_day);
    let heading = match (has_all_day, has_timed) {
        (true, true) => "All day\nMulti-day",
        (_, true) => "Multi-day",
        (_, false) => "All day",
    };
    let row_h = if has_timed {
        MULTI_DAY_ROW_H
    } else {
        ALL_DAY_ROW_H
    };
    let now = calendar::local_now();
    let mut clicked = None;
    let out = egui::ScrollArea::vertical()
        .id_salt("calendar-all-day")
        .max_height(row_h * BAND_MAX_ROWS + 4.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            let (rect, _) = ui.allocate_exact_size(
                vec2(ui.available_width(), count as f32 * row_h + 4.0),
                Sense::hover(),
            );
            let painter = ui.painter().clone();
            painter.text(
                pos2(cols.left - 8.0, rect.min.y + 2.0 + row_h / 2.0),
                Align2::RIGHT_CENTER,
                heading,
                regular(9.5),
                T.dim,
            );
            for i in 0..=cols.n {
                painter.vline(cols.x(i), rect.y_range(), Stroke::new(1.0, T.border));
            }
            for ((item, (first, last)), row) in items.iter().zip(&rows) {
                let y = rect.min.y + 2.0 + *row as f32 * row_h;
                let block = Rect::from_min_max(
                    pos2(cols.x(*first) + 2.0, y),
                    pos2(cols.x(*last + 1) - 3.0, y + row_h - 2.0),
                );
                let when = blocks::when(
                    item.at.start,
                    item.at.end,
                    item.event.all_day,
                    settings.twelve_hour,
                );
                let resp = calendar_button(
                    ui,
                    block,
                    ui.scope_id()
                        .with(("calendar-all-day", item.event.id, item.at.day)),
                    &format!("{}. {when}", item.event.title),
                );
                let label = if item.event.all_day {
                    BlockLabel::Title
                } else {
                    BlockLabel::DatesAndTimes {
                        twelve: settings.twelve_hour,
                    }
                };
                blocks::paint_block(
                    &painter,
                    block,
                    item,
                    label,
                    resp.hovered() || resp.has_focus(),
                    item.at.end <= now,
                );
                if resp.has_focus() {
                    painter.rect_stroke(
                        block.shrink(1.0),
                        3.0,
                        Stroke::new(1.0, T.accent_text),
                        egui::StrokeKind::Inside,
                    );
                }
                let resp = resp.on_hover_ui(|ui| blocks::tooltip(ui, item, settings.twelve_hour));
                if resp.clicked() {
                    clicked = Some(Selection::Meeting(item.event.id, item.at.day));
                }
            }
        });
    let below = out.inner_rect;
    ui.painter().hline(
        below.x_range(),
        below.max.y - 0.5,
        Stroke::new(1.0, T.border),
    );
    clicked
}

fn hour_grid(
    view: &mut View,
    settings: &Settings,
    ui: &mut Ui,
    cols: &Columns,
    days: &[Date],
    shown: &[&Shown<'_>],
) -> Option<Selection> {
    let scale = i64::from(settings.time_scale.max(1));
    let hour_h = ROW_H * 60.0 / scale as f32;
    let height = hour_h * 24.0;
    let now = calendar::local_now();
    let today = now.date;
    let (work_start, work_end) = (
        i64::from(settings.work_start) * 60,
        i64::from(settings.work_end) * 60,
    );
    let y_of = |top: f32, minute: i64| top + minute as f32 / 60.0 * hour_h;

    let mut area = egui::ScrollArea::vertical()
        .id_salt("calendar-hours")
        .auto_shrink([false, false]);
    if view.scrolled_for != Some(settings.time_scale) {
        area = area.vertical_scroll_offset(((work_start - 60).max(0) as f32) / 60.0 * hour_h);
        view.scrolled_for = Some(settings.time_scale);
    }
    let mut clicked_slot = None;
    let mut clicked_event = None;
    area.show(ui, |ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let top = rect.min.y;
        let painter = ui.painter().clone();
        let seen = ui.clip_rect();

        for (i, day) in days.iter().enumerate() {
            let col = Rect::from_min_max(pos2(cols.x(i), top), pos2(cols.x(i + 1), rect.max.y));
            let (lit, off) = if *day == today {
                (T.today, mix(T.off_hours, T.today, 0.6))
            } else {
                (T.surface, T.off_hours)
            };
            painter.rect_filled(col, 0.0, off);
            if settings.work_days.contains(&day.weekday()) && work_end > work_start {
                let hours = Rect::from_min_max(
                    pos2(col.min.x, y_of(top, work_start)),
                    pos2(col.max.x, y_of(top, work_end)),
                );
                painter.rect_filled(hours, 0.0, lit);
            }
        }
        let rows = DAY_MINUTES / scale;
        for row in 0..=rows {
            let minute = row * scale;
            let y = y_of(top, minute);
            if y < seen.min.y - hour_h || y > seen.max.y + hour_h {
                continue;
            }
            if minute % 60 != 0 {
                painter.hline(
                    egui::Rangef::new(cols.left, cols.right()),
                    y,
                    Stroke::new(1.0, T.faint),
                );
                continue;
            }
            painter.hline(
                egui::Rangef::new(cols.left - 6.0, cols.right()),
                y,
                Stroke::new(1.0, T.border),
            );
            if let Ok(hour) = u8::try_from(minute / 60)
                && hour < 24
            {
                paint_hour(
                    &painter,
                    pos2(cols.left - 8.0, y + 2.0),
                    hour,
                    settings.twelve_hour,
                );
            }
        }
        if scale >= 60 {
            for hour in 0..24 {
                let y = y_of(top, hour * 60 + 30);
                painter.hline(
                    egui::Rangef::new(cols.left, cols.right()),
                    y,
                    Stroke::new(1.0, T.faint),
                );
            }
        }
        for i in 0..=cols.n {
            painter.vline(cols.x(i), rect.y_range(), Stroke::new(1.0, T.border));
        }

        // Place the slot targets first so the meeting buttons take precedence where they overlap.
        let snap = scale.min(30);
        for (i, day) in days.iter().enumerate() {
            for minute in (0..DAY_MINUTES).step_by(snap as usize) {
                let slot = Rect::from_min_max(
                    pos2(cols.x(i), y_of(top, minute)),
                    pos2(cols.x(i + 1), y_of(top, minute + snap)),
                );
                if !slot.intersects(seen) {
                    continue;
                }
                let start = DateTime::at_midnight(*day).add_minutes(minute);
                let label = format!(
                    "New meeting, {}, {}",
                    day.long(),
                    start.time_short(settings.twelve_hour)
                );
                let response = calendar_button(
                    ui,
                    slot,
                    ui.scope_id().with(("calendar-slot", day, minute)),
                    &label,
                );
                if response.has_focus() {
                    painter.rect_stroke(
                        slot.shrink(1.0),
                        3.0,
                        Stroke::new(1.0, T.accent_text),
                        egui::StrokeKind::Inside,
                    );
                }
                if response.clicked() {
                    clicked_slot = Some(start);
                }
            }
        }

        // The meetings, side by side where they overlap.
        for (i, day) in days.iter().enumerate() {
            let mut blocks: Vec<(&Shown<'_>, (i64, i64))> = shown
                .iter()
                .filter_map(|&s| {
                    blocks::span_on(s, *day).map(|span| (s, clickable_span(span, hour_h)))
                })
                .take(MAX_BLOCKS)
                .collect();
            blocks.sort_by_key(|(_, span)| *span);
            let spans: Vec<(i64, i64)> = blocks.iter().map(|(_, span)| *span).collect();
            let packed = blocks::pack_columns(&spans);
            for ((item, (start, end)), &(column, columns)) in blocks.iter().zip(&packed) {
                let lane = (cols.width - 6.0) / columns as f32;
                let inset = (lane * 0.2).min(2.0);
                let x = cols.x(i) + 2.0 + column as f32 * lane;
                // Keep the leading edge at the actual time, including in the last minute.
                let y0 = y_of(top, *start);
                // A short meeting grows to be readable, but never under the next block it
                // shares width with.
                let next_top = blocks::next_start(&spans, &packed, (*end, column, columns))
                    .map_or(y_of(top, DAY_MINUTES), |later| y_of(top, later) - 1.0);
                let y1 = (y_of(top, *end) - 1.0)
                    .max((y0 + MIN_BLOCK_H).min(next_top))
                    .max(y0);
                let block = Rect::from_min_max(pos2(x, y0), pos2(x + lane - inset, y1));
                let resp = calendar_button(
                    ui,
                    block,
                    ui.scope_id()
                        .with(("calendar-block", item.event.id, item.at.day, *day)),
                    &format!(
                        "{}. {}",
                        item.event.title,
                        blocks::when(item.at.start, item.at.end, false, settings.twelve_hour,)
                    ),
                );
                let past = item.at.end <= now;
                blocks::paint_block(
                    &painter,
                    block,
                    item,
                    BlockLabel::TimeRange {
                        twelve: settings.twelve_hour,
                    },
                    resp.hovered() || resp.has_focus(),
                    past,
                );
                if resp.has_focus() {
                    painter.rect_stroke(
                        block.shrink(1.0),
                        3.0,
                        Stroke::new(1.0, T.accent_text),
                        egui::StrokeKind::Inside,
                    );
                }
                let resp = resp.on_hover_ui(|ui| blocks::tooltip(ui, item, settings.twelve_hour));
                if resp.clicked() {
                    clicked_event = Some((item.event.id, item.at.day));
                }
            }
        }

        // The time now: a line across today and its mark in the time bar.
        if let Some(i) = days.iter().position(|d| *d == today) {
            let y = y_of(top, i64::from(now.minutes_of_day()));
            painter.hline(
                egui::Rangef::new(cols.x(i), cols.x(i + 1)),
                y,
                Stroke::new(2.0, T.accent),
            );
            painter.circle_filled(pos2(cols.x(i), y), 4.0, T.accent);
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs(30));
        }
    });
    clicked_event
        .map(|(id, day)| Selection::Meeting(id, day))
        .or_else(|| clicked_slot.map(Selection::Slot))
}
