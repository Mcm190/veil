//! Place and paint meeting blocks, including overlapping meetings.

use eframe::egui::{Color32, CornerRadius, Painter, Rect, RichText, Ui, pos2};
use mailcraft_model::Event;
use mailcraft_time::{Date, DateTime, month_short};

use super::{DAY_MINUTES, T, THEIRS, clipped, header, mix, regular};
use crate::calendar::{self, Shown};
use crate::theme::{self, MUTED};

const EDGE_W: f32 = 5.0;

/// MailCraft's side-by-side columns for blocks that overlap: `spans` are `(start, end)` in
/// minutes, sorted by start; each block gets its column and the number of columns in its
/// cluster.
pub(super) fn pack_columns(spans: &[(i64, i64)]) -> Vec<(usize, usize)> {
    let mut out = vec![(0usize, 1usize); spans.len()];
    let mut ends: Vec<i64> = Vec::new();
    let (mut cluster, mut cluster_end) = (0usize, i64::MIN);
    let close = |out: &mut Vec<(usize, usize)>, range: std::ops::Range<usize>, columns: usize| {
        for slot in out.iter_mut().take(range.end).skip(range.start) {
            slot.1 = columns.max(1);
        }
    };
    for (i, &(start, end)) in spans.iter().enumerate() {
        let end = end.max(start.saturating_add(1));
        if i > cluster && start >= cluster_end {
            close(&mut out, cluster..i, ends.len());
            ends.clear();
            cluster = i;
            cluster_end = i64::MIN;
        }
        let column = match ends.iter().position(|e| *e <= start) {
            Some(c) => c,
            None => {
                ends.push(end);
                ends.len() - 1
            }
        };
        if let Some(e) = ends.get_mut(column) {
            *e = end;
        }
        if let Some(slot) = out.get_mut(i) {
            slot.0 = column;
        }
        cluster_end = cluster_end.max(end);
    }
    close(&mut out, cluster..spans.len(), ends.len());
    out
}

/// The rows of the band above the hours: `ranges` are the first and last day columns each meeting
/// covers, in the order they are laid out. Each takes the first row free across all its days.
pub(super) fn band_rows(ranges: &[(usize, usize)]) -> Vec<usize> {
    let mut rows: Vec<Vec<(usize, usize)>> = Vec::new();
    ranges
        .iter()
        .map(|&(first, last)| {
            let free =
                |taken: &Vec<(usize, usize)>| taken.iter().all(|&(a, b)| last < a || b < first);
            let row = rows.iter().position(free).unwrap_or(rows.len());
            if row == rows.len() {
                rows.push(Vec::new());
            }
            rows[row].push((first, last));
            row
        })
        .collect()
}

/// The minutes of `day` that an occurrence covers, clipped to the day.
pub(super) fn span_on(shown: &Shown<'_>, day: Date) -> Option<(i64, i64)> {
    let midnight = DateTime::at_midnight(day);
    let start = midnight.minutes_until(shown.at.start).max(0);
    let end = midnight
        .minutes_until(shown.at.end)
        .min(DAY_MINUTES)
        .max(start);
    let touches =
        shown.at.start.date <= day && (shown.at.end > midnight || shown.at.start == midnight);
    (touches && start < DAY_MINUTES).then_some((start, end))
}

/// The band above the hours holds all-day meetings and timed meetings lasting a day or more.
pub(super) fn all_day_band(shown: &Shown<'_>) -> bool {
    shown.event.all_day || shown.at.start.minutes_until(shown.at.end) >= DAY_MINUTES
}

/// When an occurrence runs, for a label. The end's date is given when it is another day, and
/// an all-day meeting gives its days, not midnight to midnight.
pub(super) fn when(start: DateTime, end: DateTime, all_day: bool, twelve: bool) -> String {
    if all_day {
        let last = calendar::last_day(start, end);
        return format!("{}, all day", header::range_title(start.date, last));
    }
    let end_label = if end.date == start.date {
        end.time_short(twelve)
    } else {
        format!("{}, {}", end.date.long(), end.time_short(twelve))
    };
    format!(
        "{}, {} – {end_label}",
        start.date.long(),
        start.time_short(twelve)
    )
}

pub(super) fn colour_of(event: &Event) -> Color32 {
    if calendar::hosting(event) {
        T.accent
    } else {
        THEIRS
    }
}

/// The earliest start, at or after `end`, of a block whose share of the column's width
/// overlaps the share of the block in `column` of `columns`.
pub(super) fn next_start(
    spans: &[(i64, i64)],
    packed: &[(usize, usize)],
    (end, column, columns): (i64, usize, usize),
) -> Option<i64> {
    // Shares as fractions of the width, compared without rounding: a/b < c/d is a*d < c*b.
    let overlaps =
        |(c, n): (usize, usize)| c * columns < (column + 1) * n && column * n < (c + 1) * columns;
    spans
        .iter()
        .zip(packed)
        .filter(|((later, _), place)| *later >= end && overlaps(**place))
        .map(|((later, _), _)| *later)
        .min()
}

pub(super) enum BlockLabel {
    Title,
    TimeRange { twelve: bool },
    DatesAndTimes { twelve: bool },
}

/// Compact endpoints for a timed meeting in the band, even when only one of its days is visible.
pub(super) fn band_times(start: DateTime, end: DateTime, twelve: bool) -> [String; 2] {
    [start, end].map(|at| {
        format!(
            "{} · {} {}",
            at.time_short(twelve),
            month_short(at.date.month),
            at.date.day
        )
    })
}

/// MailCraft's block: a soft fill of the meeting's colour, a stronger edge down its left, the
/// title in bold and the times under it when there is room. A meeting that is over is dimmer.
pub(super) fn paint_block(
    painter: &Painter,
    rect: Rect,
    item: &Shown<'_>,
    label: BlockLabel,
    hovered: bool,
    past: bool,
) {
    let colour = colour_of(item.event);
    let strength = if hovered { 0.42 } else { 0.32 } * if past { 0.55 } else { 1.0 };
    painter.rect_filled(rect, 3.0, mix(T.surface, colour, strength));
    let edge = Rect::from_min_max(
        rect.min,
        pos2(rect.min.x + EDGE_W.min(rect.width()), rect.max.y),
    );
    painter.rect_filled(
        edge,
        CornerRadius {
            nw: 3,
            sw: 3,
            ne: 0,
            se: 0,
        },
        if past {
            mix(T.surface, colour, 0.5)
        } else {
            colour
        },
    );
    if rect.width() < 22.0 {
        return;
    }
    let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    let (left, width) = (rect.min.x + EDGE_W + 5.0, rect.width() - EDGE_W - 9.0);
    let ink = if past { T.dim } else { T.text };
    if rect.height() < 32.0 || matches!(label, BlockLabel::Title) {
        clipped(
            &painter,
            pos2(left, rect.center().y),
            width,
            &item.event.title,
            theme::bold(11.5),
            ink,
        );
        return;
    }
    clipped(
        &painter,
        pos2(left, rect.min.y + 11.0),
        width,
        &item.event.title,
        theme::bold(11.5),
        ink,
    );
    let twelve = match label {
        BlockLabel::Title => return,
        BlockLabel::DatesAndTimes { twelve } => {
            let times = band_times(item.at.start, item.at.end, twelve);
            for (y, time) in [24.0, 37.0].into_iter().zip(&times) {
                clipped(
                    &painter,
                    pos2(left, rect.min.y + y),
                    width,
                    time,
                    regular(10.5),
                    T.dim,
                );
            }
            return;
        }
        BlockLabel::TimeRange { twelve } => twelve,
    };
    let times = format!(
        "{} – {}",
        item.at.start.time_short(twelve),
        item.at.end.time_short(twelve)
    );
    clipped(
        &painter,
        pos2(left, rect.min.y + 26.0),
        width,
        &times,
        regular(10.5),
        T.dim,
    );
    let host = item
        .event
        .organizer
        .as_ref()
        .map(|a| a.name.as_str())
        .unwrap_or("");
    if rect.height() >= 46.0 && !host.is_empty() {
        clipped(
            &painter,
            pos2(left, rect.min.y + 40.0),
            width,
            host,
            regular(10.5),
            T.dim,
        );
    }
}

pub(super) fn tooltip(ui: &mut Ui, item: &Shown<'_>, twelve: bool) {
    ui.label(RichText::new(&item.event.title).font(theme::bold(13.0)));
    ui.label(when(item.at.start, item.at.end, item.event.all_day, twelve));
    if let Some(host) = &item.event.organizer
        && !host.name.is_empty()
    {
        ui.label(RichText::new(format!("Host: {}", host.name)).color(MUTED));
    }
    let people = calendar::people(item.event);
    if !people.is_empty() {
        ui.label(RichText::new(format!("With: {}", people.join(", "))).color(MUTED));
    }
}
