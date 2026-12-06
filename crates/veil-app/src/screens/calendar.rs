//! The Calendar page (CAL-01), as Teams' calendar and drawn the way MailCraft draws its own
//! (`mailcraft-ui-egui`'s `calendar_view.rs`): a side pane with the date navigator and what is
//! coming up, a header strip with Today, Back and Forward and the days in view, and the Day,
//! Work week and Week grids with the working hours lit, today tinted and a line at the time now.
//!
//! Purpose: plan a call, send it to the people in it and start it on time. Clicking an empty
//! time opens a new meeting there; clicking a meeting opens it, with Start for one you host and
//! a place to paste the host's link for one you were sent. The reminder banner over Home and
//! this page ([`due_banner`]) offers the same when a meeting is about to start.
//!
//! Invariants:
//! - What a meeting holds is a plan only (`calendar.rs`): starting it makes a fresh invite
//!   through the usual pre-join, and joining one checks the pasted link as Home does.
//! - Layout constants are MailCraft's, so the two calendars look alike; colours are Veil's
//!   theme in MailCraft's roles (surface, off hours, today, border, accent).
//! - Bounded work per frame: at most [`MAX_BLOCKS`] blocks are laid out in a day.

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Layout, Painter, Rect, RichText, Sense,
    Stroke, StrokeKind, TextEdit, Ui, pos2, vec2,
};
use mailcraft_model::{Event, Id};
use mailcraft_time::{Date, DateTime, Weekday};

use crate::app::VeilApp;
use crate::calendar::{self, Draft, Settings, Shown};
use crate::icons::Icon;
use crate::theme::{self, ACCENT, GAP, LINE, MUTED, TEXT};
use crate::widgets::{Tone, pill};

/// MailCraft's sizes: the header strip, the hour labels' width, the weekday row, a row of the
/// hours at the usual scale, the least block height and the coloured edge of a block.
const HEADER_H: f32 = 46.0;
const GUTTER_W: f32 = 62.0;
const DAY_HEAD_H: f32 = 52.0;
const ROW_H: f32 = 24.0;
const MIN_BLOCK_H: f32 = 18.0;
const EDGE_W: f32 = 5.0;
/// The date navigator, as MailCraft's.
const MINI_ROW_H: f32 = 22.0;
const MINI_HEAD_H: f32 = 18.0;
const MINI_TITLE_H: f32 = 26.0;
const MINI_MARGIN: f32 = 18.0;
const SIDE_W: f32 = 248.0;
const DAY_MINUTES: i64 = 24 * 60;
/// Most blocks laid out in one day column.
const MAX_BLOCKS: usize = 200;
/// How many meetings "Coming up" lists, and how far ahead it looks.
const UPCOMING: usize = 6;
const UPCOMING_DAYS: i64 = 14;
/// The colour of meetings you were sent: MailCraft's Teal (`CALENDAR_COLORS`).
const THEIRS: Color32 = Color32::from_rgb(0x2F, 0xA8, 0xA0);
const DIALOG_WIDTH: f32 = 420.0;

/// Which days the grid shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Days {
    Day,
    #[default]
    WorkWeek,
    Week,
}

impl Days {
    fn label(self) -> &'static str {
        match self {
            Self::Day => "Day",
            Self::WorkWeek => "Work week",
            Self::Week => "Week",
        }
    }
}

/// A meeting being written or changed.
struct Editor {
    id: Option<Id>,
    title: String,
    date: String,
    time: String,
    minutes: i64,
    people: String,
    notes: String,
    reminder: Option<u32>,
    problem: Option<String>,
}

/// What the Calendar page remembers while you go between pages.
pub struct View {
    date: Date,
    days: Days,
    mini_month: Date,
    editor: Option<Editor>,
    /// The meeting open in its dialog, and the day of the occurrence clicked.
    open: Option<(Id, Date)>,
    /// A link pasted to join a meeting you were sent.
    invite: String,
    confirm_delete: bool,
    settings: Option<Settings>,
    notice: Option<String>,
    importing: bool,
    /// The hours were scrolled to the working day for this scale.
    scrolled_for: Option<u8>,
}

impl Default for View {
    fn default() -> Self {
        let today = calendar::today();
        Self {
            date: today,
            days: Days::default(),
            mini_month: today.start_of_month(),
            editor: None,
            open: None,
            invite: String::new(),
            confirm_delete: false,
            settings: None,
            notice: None,
            importing: false,
            scrolled_for: None,
        }
    }
}

/// MailCraft's colour roles in Veil's palette.
struct Tokens {
    surface: Color32,
    off_hours: Color32,
    today: Color32,
    border: Color32,
    faint: Color32,
    hover: Color32,
    accent: Color32,
    accent_text: Color32,
    text: Color32,
    dim: Color32,
}

const T: Tokens = Tokens {
    surface: theme::SURFACE,
    off_hours: Color32::from_rgb(0x1B, 0x1A, 0x21),
    today: Color32::from_rgb(0x27, 0x25, 0x3A),
    border: LINE,
    faint: Color32::from_rgb(0x2C, 0x2B, 0x34),
    hover: theme::RAISED_HOVER,
    accent: ACCENT,
    accent_text: theme::ACCENT_HOVER,
    text: TEXT,
    dim: MUTED,
};

fn mix(a: Color32, b: Color32, k: f32) -> Color32 {
    let m = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * k).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

/// The days the grid shows for `view`: one, the working days of the week, or all seven.
fn days_in_view(date: Date, days: Days, settings: &Settings) -> Vec<Date> {
    let first = date.start_of_week(settings.week_start);
    let week = (0..7).map(|i| first.add_days(i));
    match days {
        Days::Day => vec![date],
        Days::Week => week.collect(),
        Days::WorkWeek => {
            let work: Vec<Date> = week
                .filter(|d| settings.work_days.contains(&d.weekday()))
                .collect();
            if work.is_empty() {
                (0..5).map(|i| first.add_days(i)).collect()
            } else {
                work
            }
        }
    }
}

/// MailCraft's title for the days in view: `December 7 – 11, 2026` and its other forms.
pub(crate) fn range_title(from: Date, to: Date) -> String {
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

/// MailCraft's side-by-side columns for blocks that overlap: `spans` are `(start, end)` in
/// minutes, sorted by start; each block gets its column and the number of columns in its
/// cluster.
pub(crate) fn pack_columns(spans: &[(i64, i64)]) -> Vec<(usize, usize)> {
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

/// The minutes of `day` that an occurrence covers, clipped to the day.
fn span_on(shown: &Shown, day: Date) -> Option<(i64, i64)> {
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

/// The Calendar page.
pub fn show(app: &mut VeilApp, ui: &mut Ui) {
    poll_import(app);
    side_pane(app, ui);
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(theme::PAGE))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            header(app, ui);
            let days = days_in_view(
                app.calendar_view.date,
                app.calendar_view.days,
                &app.calendar.settings,
            );
            let (Some(&from), Some(&to)) = (days.first(), days.last()) else {
                return;
            };
            let shown = app.calendar.between(from, to);
            let columns = Columns::new(ui.max_rect(), days.len());
            day_headers(ui, &columns, &days);
            hour_grid(app, ui, &columns, &days, &shown);
        });
    dialogs(app, ui.ctx());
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

// ---- the side pane ----

fn side_pane(app: &mut VeilApp, ui: &mut Ui) {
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
            let width = ui.available_width();
            date_navigator(app, ui);
            ui.add_space(4.0);
            ui.label(RichText::new("Coming up").font(theme::bold(14.0)));
            upcoming(app, ui);
            ui.add_space(8.0);
            if pill(ui, Some(Icon::Folder), "Import .ics", Tone::Quiet, width)
                .on_hover_text("Add a meeting someone sent you as a calendar (.ics) file.")
                .clicked()
                && veil_media::pick::start(
                    "Import a meeting",
                    "Calendar (.ics)",
                    "*.ics",
                    calendar::MAX_ICS,
                )
            {
                app.calendar_view.importing = true;
            }
            if pill(
                ui,
                Some(Icon::Settings),
                "Calendar settings",
                Tone::Quiet,
                width,
            )
            .clicked()
            {
                app.calendar_view.settings = Some(app.calendar.settings.clone());
            }
            for text in [&app.calendar_view.notice, &app.calendar.problem]
                .into_iter()
                .flatten()
            {
                ui.label(RichText::new(text).small().color(MUTED));
            }
        });
}

/// The start of the next half hour after `now`.
fn next_half_hour(now: DateTime) -> DateTime {
    let minutes = i64::from(now.minutes_of_day());
    let next = (minutes / 30 + 1) * 30;
    DateTime::at_midnight(now.date).add_minutes(next)
}

/// MailCraft's date navigator: a month of days, today in the accent, the days in view on a
/// band, the days with a meeting in bold. A click on a day shows it.
fn date_navigator(app: &mut VeilApp, ui: &mut Ui) {
    let view = &mut app.calendar_view;
    let settings = &app.calendar.settings;
    let today = calendar::today();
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
    for (i, (by, tip)) in [(1, "Next month"), (-1, "Previous month")]
        .into_iter()
        .enumerate()
    {
        let r = Rect::from_center_size(
            pos2(title.max.x - 12.0 - i as f32 * 26.0, title.center().y),
            vec2(24.0, 24.0),
        );
        let resp = ui.interact(r, ui.scope_id().with(("mini-step", by)), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(r, 4.0, T.hover);
        }
        chevron(ui.painter(), r.center(), by > 0, T.dim);
        if resp.on_hover_text(tip).clicked() {
            step = by;
        }
    }

    let first_day = month.start_of_week(settings.week_start);
    let last_day = first_day.add_days(41);
    let busy: Vec<Date> = app
        .calendar
        .between(first_day, last_day)
        .into_iter()
        .map(|s| s.at.start.date)
        .collect();

    let (head, _) = ui.allocate_exact_size(vec2(width, MINI_HEAD_H), Sense::hover());
    for i in 0..7u8 {
        let weekday = Weekday::from_index(i64::from(settings.week_start.index()) + i64::from(i));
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
        if settings.week_numbers {
            painter.text(
                pos2(x0 - 5.0, top + MINI_ROW_H / 2.0),
                Align2::RIGHT_CENTER,
                day_of(0).iso_week().to_string(),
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
            let resp = ui.interact(
                cell,
                ui.scope_id().with(("mini-day", row, col)),
                Sense::click(),
            );
            let radius = (MINI_ROW_H / 2.0 - 1.0).min(cell_w / 2.0);
            let is_today = day == today;
            if is_today {
                painter.circle_filled(cell.center(), radius, T.accent);
            } else if resp.hovered() {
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
            if resp.clicked() {
                view.date = day;
            }
        }
    }
    if step != 0 {
        view.mini_month = month.add_months(step);
    } else if !(month..=month.end_of_month()).contains(&view.date)
        && view.date.start_of_month() != month
    {
        // The navigator follows the grid to a month it does not show.
        let shows = |d: Date| d.start_of_month() == month;
        if !in_view.iter().any(|d| shows(*d)) {
            view.mini_month = view.date.start_of_month();
        }
    }
}

/// A small chevron pointing right (`forward`) or left.
fn chevron(painter: &Painter, center: egui::Pos2, forward: bool, colour: Color32) {
    let s = if forward { 1.0 } else { -1.0 };
    let stroke = Stroke::new(1.6, colour);
    let tip = pos2(center.x + 2.5 * s, center.y);
    painter.line_segment([pos2(center.x - 2.5 * s, center.y - 5.0), tip], stroke);
    painter.line_segment([pos2(center.x - 2.5 * s, center.y + 5.0), tip], stroke);
}

/// The next meetings, soonest first, each a line you can click to open it.
fn upcoming(app: &mut VeilApp, ui: &mut Ui) {
    let now = calendar::local_now();
    let twelve = app.calendar.settings.twelve_hour;
    let soon: Vec<Shown> = app
        .calendar
        .between(now.date, now.date.add_days(UPCOMING_DAYS))
        .into_iter()
        .filter(|s| s.at.end > now)
        .take(UPCOMING)
        .collect();
    if soon.is_empty() {
        ui.label(
            RichText::new("Nothing planned in the next two weeks.")
                .small()
                .color(MUTED),
        );
        return;
    }
    let width = ui.available_width();
    for shown in soon {
        let (rect, resp) = ui.allocate_exact_size(vec2(width, 40.0), Sense::click());
        let painter = ui.painter();
        if resp.hovered() {
            painter.rect_filled(rect, 6.0, T.hover);
        }
        let colour = colour_of(&shown.event);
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
            app.calendar_view.open = Some((shown.event.id, shown.at.day));
            app.calendar_view.date = shown.at.start.date;
        }
    }
}

/// Text from `pos`, left and vertically centred, cut with an ellipsis to `width`.
fn clipped(
    painter: &Painter,
    pos: egui::Pos2,
    width: f32,
    text: &str,
    font: FontId,
    colour: Color32,
) {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_owned(),
        egui::TextFormat::simple(font, colour),
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(0.0));
    let galley = painter.layout_job(job);
    let at = pos2(pos.x, pos.y - galley.size().y / 2.0);
    painter.galley(at, galley, colour);
}

// ---- the header strip ----

fn header(app: &mut VeilApp, ui: &mut Ui) {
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
        view.date = calendar::today();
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

    // The view switch and New meeting on the right, as in Teams.
    let mut right = r.max.x - 16.0;
    let new_w = 140.0;
    let new_rect = Rect::from_min_size(pos2(right - new_w, top - 4.0), vec2(new_w, 36.0));
    let mut new_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(new_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    if crate::widgets::pill_sized(
        &mut new_ui,
        Some(Icon::Video),
        "New meeting",
        Tone::Primary,
        new_w,
        36.0,
    )
    .clicked()
    {
        let start = next_half_hour(calendar::local_now());
        open_editor(app, start);
        return;
    }
    let view = &mut app.calendar_view;
    right = new_rect.min.x - 16.0;
    // Which days are shown: one button with a menu, as Teams' "Work week" drop-down.
    let label = view.days.label();
    let w = painter
        .layout_no_wrap(label.into(), theme::bold(12.0), T.text)
        .size()
        .x
        + 36.0;
    let br = Rect::from_min_size(pos2(right - w, top), vec2(w, height));
    let resp = ui.interact(br, ui.scope_id().with("calendar-days"), Sense::click());
    painter.rect(
        br,
        4.0,
        if resp.hovered() { T.hover } else { T.surface },
        Stroke::new(1.0, mix(T.border, T.text, 0.25)),
        StrokeKind::Inside,
    );
    painter.text(
        pos2(br.min.x + 12.0, br.center().y),
        Align2::LEFT_CENTER,
        label,
        theme::bold(12.0),
        T.text,
    );
    crate::widgets::chevron(&painter, pos2(br.max.x - 13.0, br.center().y), false, T.dim);
    egui::Popup::menu(&resp).show(|ui| {
        ui.set_min_width(140.0);
        for days in [Days::Day, Days::WorkWeek, Days::Week] {
            if ui
                .selectable_label(view.days == days, days.label())
                .clicked()
            {
                view.days = days;
            }
        }
    });
    right = br.min.x - 2.0;

    let days = days_in_view(view.date, view.days, settings);
    if let (Some(&from), Some(&to)) = (days.first(), days.last()) {
        clipped(
            &painter,
            pos2(x + 10.0, r.center().y),
            (right - x - 24.0).max(0.0),
            &range_title(from, to),
            theme::bold(17.0),
            T.text,
        );
    }
    painter.hline(r.x_range(), r.max.y - 0.5, Stroke::new(1.0, T.border));
}

// ---- the grid ----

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

fn colour_of(event: &Event) -> Color32 {
    if calendar::hosting(event) {
        T.accent
    } else {
        THEIRS
    }
}

fn hour_grid(app: &mut VeilApp, ui: &mut Ui, cols: &Columns, days: &[Date], shown: &[Shown]) {
    let settings = app.calendar.settings.clone();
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
    if app.calendar_view.scrolled_for != Some(settings.time_scale) {
        area = area.vertical_scroll_offset(((work_start - 60).max(0) as f32) / 60.0 * hour_h);
        app.calendar_view.scrolled_for = Some(settings.time_scale);
    }
    let mut clicked_slot = None;
    let mut clicked_event = None;
    area.show(ui, |ui| {
        let (rect, background) =
            ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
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

        // The meetings, side by side where they overlap.
        for (i, day) in days.iter().enumerate() {
            let mut blocks: Vec<(&Shown, (i64, i64))> = shown
                .iter()
                .filter_map(|s| span_on(s, *day).map(|span| (s, span)))
                .take(MAX_BLOCKS)
                .collect();
            blocks.sort_by_key(|(_, span)| *span);
            let spans: Vec<(i64, i64)> = blocks.iter().map(|(_, span)| *span).collect();
            let packed = pack_columns(&spans);
            for ((item, (start, end)), (column, columns)) in blocks.iter().zip(packed) {
                let lane = (cols.width - 6.0) / columns as f32;
                let x = cols.x(i) + 2.0 + column as f32 * lane;
                let y0 = y_of(top, *start) + 1.0;
                let y1 = (y_of(top, *end) - 1.0).max(y0 + MIN_BLOCK_H);
                let block = Rect::from_min_max(pos2(x, y0), pos2(x + lane - 2.0, y1));
                let resp = ui.interact(
                    block,
                    ui.scope_id()
                        .with(("calendar-block", item.event.id, item.at.day, *day)),
                    Sense::click(),
                );
                let past = item.at.end <= now;
                paint_block(
                    &painter,
                    block,
                    item,
                    settings.twelve_hour,
                    resp.hovered(),
                    past,
                );
                let resp = resp.on_hover_ui(|ui| tooltip(ui, item, settings.twelve_hour));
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

        // A click in an empty part of a day opens a new meeting at that time.
        if background.clicked()
            && let Some(pos) = background.interact_pointer_pos()
            && pos.x >= cols.left
        {
            let i = ((pos.x - cols.left) / cols.width).floor() as usize;
            if let Some(day) = days.get(i) {
                let minute = (((pos.y - top) / hour_h * 60.0) as i64).clamp(0, DAY_MINUTES - 1);
                let snapped = minute - minute.rem_euclid(scale.min(30));
                clicked_slot = Some(DateTime::at_midnight(*day).add_minutes(snapped));
            }
        }
    });
    if let Some(open) = clicked_event {
        app.calendar_view.open = Some(open);
        app.calendar_view.invite.clear();
        app.calendar_view.confirm_delete = false;
    } else if let Some(start) = clicked_slot {
        open_editor(app, start);
    }
}

/// MailCraft's block: a soft fill of the meeting's colour, a stronger edge down its left, the
/// title in bold and the times under it when there is room. A meeting that is over is dimmer.
fn paint_block(
    painter: &Painter,
    rect: Rect,
    item: &Shown,
    twelve: bool,
    hovered: bool,
    past: bool,
) {
    let colour = colour_of(&item.event);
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
    let times = format!(
        "{} – {}",
        item.at.start.time_short(twelve),
        item.at.end.time_short(twelve)
    );
    if rect.height() < 32.0 {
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

fn tooltip(ui: &mut Ui, item: &Shown, twelve: bool) {
    ui.label(RichText::new(&item.event.title).font(theme::bold(13.0)));
    ui.label(format!(
        "{}, {} – {}",
        item.at.start.date.long(),
        item.at.start.time_short(twelve),
        item.at.end.time_short(twelve)
    ));
    if let Some(host) = &item.event.organizer
        && !host.name.is_empty()
    {
        ui.label(RichText::new(format!("Host: {}", host.name)).color(MUTED));
    }
    let people = calendar::people(&item.event);
    if !people.is_empty() {
        ui.label(RichText::new(format!("With: {}", people.join(", "))).color(MUTED));
    }
}

// ---- the dialogs ----

/// For `dev_start.rs` (`dev-ui` builds only): the page in Week view with a dialog open, so
/// screenshots need no clicks. `new` fills in an example meeting; `meeting` opens the next one.
#[cfg(feature = "dev-ui")]
pub fn dev_open(app: &mut VeilApp, open: &str) {
    app.calendar_view.days = Days::Week;
    match open {
        "new" => {
            open_editor(app, next_half_hour(calendar::local_now()).add_minutes(24 * 60));
            if let Some(editor) = app.calendar_view.editor.as_mut() {
                editor.title = String::from("Roadmap review");
                editor.minutes = 60;
                editor.people = String::from("Jeremy, Ada, Grace");
                editor.notes = String::from("Go through CAL-01 and what ships in 0.2.0.");
            }
        }
        "meeting" => {
            let now = calendar::local_now();
            let next = app
                .calendar
                .between(now.date, now.date.add_days(UPCOMING_DAYS))
                .into_iter()
                .find(|s| s.at.end > now);
            app.calendar_view.open = next.map(|s| (s.event.id, s.at.day));
        }
        "settings" => app.calendar_view.settings = Some(app.calendar.settings.clone()),
        _ => {}
    }
}

fn open_editor(app: &mut VeilApp, start: DateTime) {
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
    });
}

fn edit(app: &mut VeilApp, id: Id) {
    let Some(event) = app.calendar.get(id) else {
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
    };
    app.calendar_view.open = None;
    app.calendar_view.editor = Some(editor);
}

fn dialogs(app: &mut VeilApp, ctx: &egui::Context) {
    let width = super::dialog::width(ctx.content_rect().width(), DIALOG_WIDTH);
    if app.calendar_view.editor.is_some() {
        editor_dialog(app, ctx, width);
    } else if app.calendar_view.settings.is_some() {
        settings_dialog(app, ctx, width);
    } else if app.calendar_view.open.is_some() {
        details_dialog(app, ctx, width);
    }
}

fn field_label(ui: &mut Ui, text: &str) -> egui::Response {
    ui.with_layout(Layout::top_down(Align::Min), |ui| {
        ui.label(RichText::new(text).color(MUTED))
    })
    .inner
}

fn editor_dialog(app: &mut VeilApp, ctx: &egui::Context, width: f32) {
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
    let open = super::dialog::show(ctx, "calendar-editor", title, width, |ui| {
        let label = field_label(ui, "Title");
        let title = ui
            .add(
                TextEdit::singleline(&mut editor.title)
                    .hint_text("Add a title")
                    .char_limit(calendar::MAX_TITLE)
                    .desired_width(width),
            )
            .labelled_by(label.id);
        if editor.id.is_none() && editor.title.is_empty() && !title.has_focus() {
            title.request_focus();
        }
        ui.horizontal(|ui| {
            let half = super::dialog::half(width);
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
                    RichText::new(format!(
                        "{}, {} – {}",
                        start.date.long(),
                        start.time_short(twelve),
                        end.time_short(twelve)
                    ))
                    .small()
                    .color(MUTED),
                );
            });
        }
        ui.horizontal(|ui| {
            let half = super::dialog::half(width);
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
        let (left, right) = super::dialog::pair(
            ui,
            width,
            super::dialog::Choice::new(None, "Cancel", Tone::Quiet),
            super::dialog::Choice::new(None, "Save", Tone::Primary),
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
            app.calendar_view.date = start.date;
            app.calendar_view.open = Some((id, start.date));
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

fn reminder_label(reminder: Option<u32>) -> String {
    match reminder {
        None => String::from("None"),
        Some(0) => String::from("At the start"),
        Some(minutes) => format!(
            "{} before",
            mailcraft_time::duration_label(i64::from(minutes))
        ),
    }
}

fn reminder_combo(ui: &mut Ui, id: &str, value: &mut Option<u32>, width: f32) {
    egui::ComboBox::from_id_salt(id)
        .width(width)
        .selected_text(reminder_label(*value))
        .show_ui(ui, |ui| {
            ui.selectable_value(value, None, reminder_label(None));
            for minutes in calendar::REMINDERS {
                ui.selectable_value(value, Some(minutes), reminder_label(Some(minutes)));
            }
        });
}

fn details_dialog(app: &mut VeilApp, ctx: &egui::Context, width: f32) {
    let Some((id, day)) = app.calendar_view.open else {
        return;
    };
    let Some(event) = app.calendar.get(id).cloned() else {
        app.calendar_view.open = None;
        return;
    };
    let twelve = app.calendar.settings.twelve_hour;
    let minutes = event.duration_minutes();
    let start = DateTime {
        date: day,
        ..event.start
    };
    let end = start.add_minutes(minutes);
    let hosting = calendar::hosting(&event);
    #[derive(PartialEq)]
    enum Act {
        None,
        Start,
        Join,
        Edit,
        Copy,
        Save,
        Delete,
    }
    let mut act = Act::None;
    let view = &mut app.calendar_view;
    let open = super::dialog::show(ctx, "calendar-details", &event.title, width, |ui| {
        ui.label(
            RichText::new(format!(
                "{}, {} – {}",
                start.date.long(),
                start.time_short(twelve),
                end.time_short(twelve)
            ))
            .font(theme::bold(14.0)),
        );
        let host = event
            .organizer
            .as_ref()
            .map(|a| a.name.clone())
            .unwrap_or_default();
        let who = match (hosting, host.is_empty()) {
            (true, _) => String::from("You host this meeting."),
            (false, false) => format!("{host} hosts this meeting."),
            (false, true) => String::from("Sent to you as a calendar file."),
        };
        ui.label(RichText::new(who).color(MUTED));
        let people = calendar::people(&event);
        if !people.is_empty() {
            ui.label(RichText::new(format!("With: {}", people.join(", "))).color(MUTED));
        }
        if let Some(reminder) = event.reminder_minutes {
            ui.label(
                RichText::new(format!("Reminder: {}", reminder_label(Some(reminder))))
                    .small()
                    .color(MUTED),
            );
        }
        if !event.description.trim().is_empty() {
            egui::Frame::new()
                .fill(theme::RAISED)
                .corner_radius(CornerRadius::same(theme::RADIUS))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(width - 20.0);
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        ui.label(event.description.trim());
                    });
                });
        }
        ui.add_space(4.0);
        if hosting {
            let start = pill(ui, Some(Icon::Video), "Start meeting", Tone::Primary, width)
                .on_hover_text("Opens the pre-join screen. Veil makes a fresh invite link there for you to send.");
            if start.clicked() {
                act = Act::Start;
            }
        } else {
            let label = field_label(ui, "Invite link from the host");
            let field = ui
                .add(
                    TextEdit::singleline(&mut view.invite)
                        .hint_text("Paste the link they send when it starts (veil:...)")
                        .desired_width(width),
                )
                .labelled_by(label.id);
            let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let join = ui
                .add_enabled_ui(!view.invite.trim().is_empty(), |ui| {
                    pill(ui, Some(Icon::Link), "Join", Tone::Primary, width)
                })
                .inner;
            if join.clicked() || (entered && !view.invite.trim().is_empty()) {
                act = Act::Join;
            }
        }
        let (copy, save) = super::dialog::pair(
            ui,
            width,
            super::dialog::Choice::new(Some(Icon::Copy), "Copy invitation", Tone::Quiet)
                .hint("Copies the meeting as text to paste into a chat or email. It holds no invite link."),
            super::dialog::Choice::new(Some(Icon::Send), "Save .ics", Tone::Quiet)
                .hint("Saves a calendar file to send to the people in the meeting."),
        );
        if copy.clicked() {
            act = Act::Copy;
        }
        if save.clicked() {
            act = Act::Save;
        }
        let delete_label = if view.confirm_delete {
            "Click again to delete"
        } else {
            "Delete"
        };
        let (edit, delete) = super::dialog::pair(
            ui,
            width,
            super::dialog::Choice::new(None, "Edit", Tone::Quiet).enabled(hosting),
            super::dialog::Choice::new(None, delete_label, Tone::Danger),
        );
        if edit.clicked() {
            act = Act::Edit;
        }
        if delete.clicked() {
            act = Act::Delete;
        }
    });
    if !open {
        app.calendar_view.open = None;
        app.calendar_view.confirm_delete = false;
        return;
    }
    match act {
        Act::None => {}
        Act::Start => {
            app.calendar.dismiss(id, day);
            app.calendar_view.open = None;
            app.demo = false;
            super::home::start(app, true);
            if let Some(problem) = app.home_error.take() {
                app.calendar_view.notice = Some(problem);
            }
        }
        Act::Join => match super::home::check_invite(&app.calendar_view.invite) {
            Ok(invite) => {
                app.calendar.dismiss(id, day);
                app.calendar_view.open = None;
                app.calendar_view.invite.clear();
                app.joining = Some(invite);
                app.demo = false;
                super::home::start(app, false);
                if let Some(problem) = app.home_error.take() {
                    app.calendar_view.notice = Some(problem);
                }
            }
            Err(problem) => app.calendar_view.notice = Some(problem),
        },
        Act::Edit => edit(app, id),
        Act::Copy => {
            if let Some(text) = app.calendar.invitation(id) {
                ctx.copy_text(text);
                app.calendar_view.notice = Some(String::from("Invitation copied."));
            }
        }
        Act::Save => {
            app.calendar_view.notice = Some(match app.calendar.export(id) {
                Some(ics) => save_ics(&event.title, &ics),
                None => String::from("That meeting is no longer in your calendar."),
            });
        }
        Act::Delete => {
            if app.calendar_view.confirm_delete {
                app.calendar.remove(id);
                app.calendar_view.open = None;
                app.calendar_view.confirm_delete = false;
            } else {
                app.calendar_view.confirm_delete = true;
            }
        }
    }
}

/// A file name for a meeting: its title with only letters, digits, spaces and dashes.
pub(crate) fn file_name(title: &str) -> String {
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

/// The Downloads folder, else Veil's own folder.
fn downloads() -> Option<std::path::PathBuf> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(std::path::PathBuf::from);
    home.map(|h| h.join("Downloads"))
        .filter(|d| d.is_dir())
        .or_else(crate::keystore::default_dir)
}

/// Writes `ics` beside your other downloads, without replacing a file there. Returns what to
/// tell you.
fn save_ics(title: &str, ics: &str) -> String {
    let Some(dir) = downloads() else {
        return String::from("Veil has no folder to save the file in on this device.");
    };
    let name = file_name(title);
    let mut chosen = name.clone();
    for n in 2..100 {
        if !dir.join(&chosen).exists() {
            break;
        }
        chosen = format!("{} ({n}).ics", name.trim_end_matches(".ics"));
    }
    match crate::json_file::write_bytes(&dir, &chosen, ics.as_bytes()) {
        Ok(()) => format!(
            "Saved {} to {}. Send it to the people in the meeting.",
            chosen,
            dir.display()
        ),
        Err(why) => format!("The file could not be saved: {why}"),
    }
}

fn settings_dialog(app: &mut VeilApp, ctx: &egui::Context, width: f32) {
    let mut save = false;
    let mut cancel = false;
    let Some(draft) = app.calendar_view.settings.as_mut() else {
        return;
    };
    let open = super::dialog::show(ctx, "calendar-settings", "Calendar settings", width, |ui| {
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            ui.label(RichText::new("Working hours").font(theme::bold(14.0)));
            ui.horizontal(|ui| {
                ui.label("From");
                hour_combo(
                    ui,
                    "calendar-work-start",
                    &mut draft.work_start,
                    0..=23,
                    draft.twelve_hour,
                );
                ui.label("to");
                hour_combo(
                    ui,
                    "calendar-work-end",
                    &mut draft.work_end,
                    1..=24,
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
                ui.label("First day of the week");
                egui::ComboBox::from_id_salt("calendar-week-start")
                    .selected_text(draft.week_start.name())
                    .show_ui(ui, |ui| {
                        for day in Weekday::ALL {
                            ui.selectable_value(&mut draft.week_start, day, day.name());
                        }
                    });
            });
            ui.horizontal(|ui| {
                ui.label("Time scale");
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
                    });
            });
            ui.checkbox(&mut draft.twelve_hour, "12-hour clock (3:05 PM)");
            ui.checkbox(&mut draft.week_numbers, "Show week numbers");
            ui.add_space(GAP);
            ui.label(RichText::new("New meetings").font(theme::bold(14.0)));
            ui.horizontal(|ui| {
                ui.label("Reminder");
                reminder_combo(
                    ui,
                    "calendar-default-reminder",
                    &mut draft.default_reminder,
                    160.0,
                );
            });
        });
        let (left, right) = super::dialog::pair(
            ui,
            width,
            super::dialog::Choice::new(None, "Cancel", Tone::Quiet),
            super::dialog::Choice::new(None, "Save", Tone::Primary),
        );
        cancel = left.clicked();
        save = right.clicked();
    });
    if save && let Some(settings) = app.calendar_view.settings.take() {
        app.calendar.set_settings(settings);
        app.calendar_view.scrolled_for = None;
    } else if cancel || !open {
        app.calendar_view.settings = None;
    }
}

fn hour_combo(
    ui: &mut Ui,
    id: &str,
    value: &mut u8,
    hours: std::ops::RangeInclusive<u8>,
    twelve: bool,
) {
    let label = |h: u8| mailcraft_time::time_short(h % 24, 0, twelve);
    egui::ComboBox::from_id_salt(id)
        .selected_text(label(*value))
        .show_ui(ui, |ui| {
            for hour in hours {
                ui.selectable_value(value, hour, label(hour));
            }
        });
}

fn poll_import(app: &mut VeilApp) {
    if !app.calendar_view.importing {
        return;
    }
    let Some(outcome) = veil_media::pick::poll() else {
        return;
    };
    app.calendar_view.importing = false;
    app.calendar_view.notice = match outcome {
        veil_media::pick::Outcome::Picked(picked) => {
            Some(match app.calendar.import(&picked.bytes) {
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
            })
        }
        veil_media::pick::Outcome::Cancelled => None,
        veil_media::pick::Outcome::Failed(why) => Some(why),
    };
}

/// The strip over Home and the Calendar while a meeting's reminder shows: what starts when,
/// Start (or Open, for one you join) and Dismiss. Returns nothing; acts on `app`.
pub fn due_banner(app: &mut VeilApp, ui: &mut Ui) {
    let now = calendar::local_now();
    let Some(due) = app.calendar.due(now).into_iter().next() else {
        return;
    };
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_secs(20));
    let mut act = 0;
    egui::Panel::top("calendar-due")
        .frame(
            egui::Frame::new()
                .fill(mix(theme::SURFACE, ACCENT, 0.18))
                .stroke(Stroke::new(1.0, LINE))
                .inner_margin(egui::Margin::symmetric(16, 8)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                Icon::Calendar.paint(
                    ui.painter(),
                    ui.cursor().min + vec2(9.0, 14.0),
                    16.0,
                    theme::ACCENT_HOVER,
                );
                ui.add_space(24.0);
                let when = match due.minutes {
                    m if m > 1 => format!("starts in {m} minutes"),
                    1 => String::from("starts in a minute"),
                    0 => String::from("is starting now"),
                    m => format!(
                        "started {} minute{} ago",
                        -m,
                        if m == -1 { "" } else { "s" }
                    ),
                };
                ui.label(RichText::new(format!("{} {when}", due.title)).font(theme::bold(14.0)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pill(ui, None, "Dismiss", Tone::Quiet, 0.0).clicked() {
                        act = 1;
                    }
                    let (label, icon) = if due.hosting {
                        ("Start meeting", Icon::Video)
                    } else {
                        ("Open", Icon::Link)
                    };
                    if pill(ui, Some(icon), label, Tone::Primary, 0.0).clicked() {
                        act = 2;
                    }
                });
            });
        });
    match act {
        1 => app.calendar.dismiss(due.id, due.day),
        2 if due.hosting => {
            app.calendar.dismiss(due.id, due.day);
            app.demo = false;
            super::home::start(app, true);
            if let Some(problem) = app.home_error.take() {
                app.calendar_view.notice = Some(problem);
                app.screen = crate::app::Screen::Calendar;
            }
        }
        2 => {
            app.nearby.stop();
            app.calendar_view.open = Some((due.id, due.day));
            app.calendar_view.date = due.day;
            app.screen = crate::app::Screen::Calendar;
        }
        _ => {}
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::new(y, m, day).unwrap()
    }

    #[test]
    fn titles_name_the_days_in_view_as_mailcraft_does() {
        assert_eq!(
            range_title(d(2026, 12, 7), d(2026, 12, 11)),
            "December 7 – 11, 2026"
        );
        assert_eq!(
            range_title(d(2026, 11, 30), d(2026, 12, 4)),
            "November 30 – December 4, 2026"
        );
        assert_eq!(
            range_title(d(2026, 12, 28), d(2027, 1, 3)),
            "December 28, 2026 – January 3, 2027"
        );
        assert_eq!(
            range_title(d(2026, 12, 7), d(2026, 12, 7)),
            "Monday, December 7, 2026"
        );
    }

    #[test]
    fn the_work_week_is_the_working_days_and_never_empty() {
        let mut settings = Settings::default();
        let days = days_in_view(d(2026, 12, 9), Days::WorkWeek, &settings);
        assert_eq!(days, (7..=11).map(|n| d(2026, 12, n)).collect::<Vec<_>>());
        settings.week_start = Weekday::Sun;
        assert_eq!(
            days_in_view(d(2026, 12, 9), Days::Week, &settings)[0],
            d(2026, 12, 6)
        );
        settings.work_days.clear();
        assert_eq!(
            days_in_view(d(2026, 12, 9), Days::WorkWeek, &settings).len(),
            5
        );
    }

    #[test]
    fn overlapping_meetings_stand_side_by_side() {
        assert_eq!(
            pack_columns(&[(540, 600), (570, 630), (600, 660), (700, 720)]),
            [(0, 2), (1, 2), (0, 2), (0, 1)]
        );
    }

    #[test]
    fn a_file_name_keeps_only_safe_characters() {
        assert_eq!(
            file_name("Q4 review: plan/../x"),
            "Q4 review_ plan____x.ics"
        );
        assert_eq!(file_name("..."), "Meeting.ics");
    }

    #[test]
    fn a_new_meeting_starts_at_the_next_half_hour() {
        let at = |h, m| DateTime::new(d(2026, 12, 7), h, m, 0).unwrap();
        assert_eq!(next_half_hour(at(9, 10)), at(9, 30));
        assert_eq!(next_half_hour(at(9, 30)), at(10, 0));
        assert_eq!(next_half_hour(at(23, 45)).date, d(2026, 12, 8));
    }
}
