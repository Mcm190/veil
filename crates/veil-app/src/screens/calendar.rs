//! The Calendar page (CAL-01), as Teams' calendar and drawn the way MailCraft draws its own
//! (`mailcraft-ui-egui`'s `calendar_view.rs`): a side pane with the date navigator and what is
//! coming up, a header strip with Today, Back and Forward and the days in view, and the Day,
//! Work week and Week grids with the working hours lit, today tinted and a line at the time now.
//!
//! Purpose: plan a call, send it to the people in it and start it on time. Clicking an empty
//! time opens a new meeting there; clicking a meeting opens it, with Start for one you host and
//! a place to paste the host's link for one you were sent.
//!
//! Invariants:
//! - What a meeting holds is a plan only (`calendar.rs`): starting it makes a fresh invite
//!   through the usual pre-join, and joining one checks the pasted link as Home does.
//! - Layout constants are MailCraft's, so the two calendars look alike; colours are Veil's
//!   theme in MailCraft's roles (surface, off hours, today, border, accent).
//! - Bounded work per frame: at most 200 blocks are laid out in a day.

use std::collections::HashMap;

use eframe::egui::{self, Color32, FontId, Painter, Rect, Sense, Stroke, Ui, pos2, vec2};
use mailcraft_model::Id;
use mailcraft_time::Date;
use veil_security::short_invite::InviteLink;

use crate::app::{Screen, VeilApp};
use crate::calendar::{self, Settings};
use crate::theme::{self, ACCENT, LINE, MUTED, TEXT};

mod blocks;
mod dialogs;
mod files;
mod grid;
mod header;
mod reminder;
mod side;

use dialogs::Editor;
pub(super) use reminder::{call_chip, home_today, show_quick_join};

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

const DAY_MINUTES: i64 = 24 * 60;
/// The colour of meetings you were sent: MailCraft's Teal.
const THEIRS: Color32 = Color32::from_rgb(0x2F, 0xA8, 0xA0);

/// Which days the grid shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Days {
    #[default]
    Day,
    WorkWeek,
    Week,
}

impl Days {
    fn week(settings: &Settings) -> Self {
        if settings.work_week_only {
            Self::WorkWeek
        } else {
            Self::Week
        }
    }
}

/// What the Calendar page remembers while you go between pages.
pub struct View {
    date: Date,
    days: Days,
    mini_month: Date,
    /// The grid date the mini month last followed, so a month arrow is not undone until the
    /// grid moves.
    mini_for: Date,
    editor: Option<Editor>,
    /// The meeting open in its dialog, and the day of the occurrence clicked.
    open: Option<(Id, Date)>,
    /// A link pasted to join a meeting you were sent.
    invite: String,
    confirm_delete: bool,
    settings: Option<Settings>,
    notice: Option<String>,
    /// What the open dialog's last action came to, shown in that dialog.
    dialog_notice: Option<String>,
    /// Pre-join did not open for want of a name: the meeting dialog asks for one.
    ask_name: bool,
    quick_join: Option<reminder::QuickJoin>,
    /// A reminder is dismissed only after pre-join starts the call.
    pub(crate) pending_call: Option<(Id, Date)>,
    importing: bool,
    saving: Option<files::Export>,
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
            mini_for: today,
            editor: None,
            open: None,
            invite: String::new(),
            confirm_delete: false,
            settings: None,
            notice: None,
            dialog_notice: None,
            ask_name: false,
            quick_join: None,
            pending_call: None,
            importing: false,
            saving: None,
            scrolled_for: None,
        }
    }
}

impl View {
    pub(crate) fn clear_transient(&mut self) {
        self.quick_join = None;
    }

    fn shift_days(&mut self, moved: &HashMap<Id, i64>) {
        let quick_join = self
            .quick_join
            .as_mut()
            .map(|join| (join.id, &mut join.day));
        let held = self.open.iter_mut().chain(&mut self.pending_call);
        for (id, day) in held.map(|(id, day)| (*id, day)).chain(quick_join) {
            *day = day.add_days(moved.get(&id).copied().unwrap_or(0));
        }
    }

    fn apply_week_preference(&mut self, settings: &Settings) {
        if self.days == Days::Day {
            return;
        }
        self.days = Days::week(settings);
        let days = days_in_view(self.date, self.days, settings);
        if !days.contains(&self.date)
            && let Some(&first) = days.first()
        {
            self.date = first;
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

fn calendar_button(ui: &Ui, rect: Rect, id: egui::Id, label: &str) -> egui::Response {
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    response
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

/// The Calendar page.
pub fn show(app: &mut VeilApp, ui: &mut Ui) {
    if header::page_tools(app, ui) {
        app.go_home();
        return;
    }
    side::show(app, ui);
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(theme::PAGE))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            header::show(app, ui);
            let days = days_in_view(
                app.calendar_view.date,
                app.calendar_view.days,
                &app.calendar.settings,
            );
            let (Some(&from), Some(&to)) = (days.first(), days.last()) else {
                return;
            };
            let shown = app.calendar.between(from, to);
            match grid::show(
                &mut app.calendar_view,
                &app.calendar.settings,
                ui,
                &days,
                &shown,
            ) {
                Some(grid::Selection::Meeting(id, day)) => open_details(app, id, day),
                Some(grid::Selection::Slot(start)) => dialogs::open_editor(app, start),
                None => {}
            }
        });
    dialogs::show(app, ui.ctx());
    show_quick_join(app, ui.ctx());
}

/// Keeps meetings at their instant when the system zone changes while Veil is open, and whatever
/// is open on the same occurrence.
pub fn follow_zone(app: &mut VeilApp) {
    let moved = app.calendar.follow_zone(calendar::zone());
    if !moved.is_empty() {
        app.calendar_view.shift_days(&moved);
    }
}

pub fn poll_files(app: &mut VeilApp, ctx: &egui::Context) {
    let view = &app.calendar_view;
    // A draft or invite can refer to an older snapshot. Let the existing save check handle
    // conflicts in open dialogs, then resume read-only refresh when the dialog closes.
    if !cfg!(target_os = "android")
        && view.editor.is_none()
        && view.settings.is_none()
        && view.open.is_none()
        && view.quick_join.is_none()
        && view.pending_call.is_none()
        && let Some(after) = app.calendar.poll_disk()
    {
        ctx.request_repaint_after(after);
    }
    files::poll_import(app, ctx);
    files::poll_export(&mut app.calendar_view, ctx);
}

/// Shows `day` in the grid. A view that would leave it out (a weekend in the work week)
/// becomes the day view, so the chosen day is always on screen.
fn go_to(view: &mut View, day: Date, settings: &Settings) {
    view.date = day;
    if !days_in_view(day, view.days, settings).contains(&day) {
        view.days = Days::Day;
    }
}

/// Opens the details of meeting `id` on `day`. Another meeting's pasted link, delete
/// confirmation and messages do not carry over to it.
fn open_details(app: &mut VeilApp, id: Id, day: Date) {
    let view = &mut app.calendar_view;
    if view.open != Some((id, day)) {
        view.invite.clear();
        view.confirm_delete = false;
        view.dialog_notice = None;
        view.ask_name = false;
    }
    view.open = Some((id, day));
}

/// Opens pre-join for a scheduled call. The call consumes its reminder after starting.
fn begin(app: &mut VeilApp, id: Id, day: Date, invite: Option<InviteLink>) {
    let host = invite.is_none();
    if !host {
        app.joining = invite;
    }
    app.demo = false;
    super::home::start(app, host);
    if let Some(problem) = app.home_error.take() {
        if !host {
            app.joining = None;
        }
        if matches!(app.screen, Screen::Home) {
            app.home_error = Some(problem);
            return;
        }
        app.nearby.stop();
        open_details(app, id, day);
        let date = app
            .calendar
            .get(id)
            .map_or(day, |event| calendar::occurrence_times(event, day).0.date);
        go_to(&mut app.calendar_view, date, &app.calendar.settings);
        app.calendar_view.ask_name = app.name.trim().is_empty();
        app.calendar_view.dialog_notice = Some(problem);
        app.screen = crate::app::Screen::Calendar;
        return;
    }
    let view = &mut app.calendar_view;
    view.pending_call = Some((id, day));
    view.open = None;
    view.invite.clear();
    view.ask_name = false;
    view.dialog_notice = None;
}

/// A small chevron pointing right (`forward`) or left.
fn chevron(painter: &Painter, center: egui::Pos2, forward: bool, colour: Color32) {
    let s = if forward { 1.0 } else { -1.0 };
    let stroke = Stroke::new(1.6, colour);
    let tip = pos2(center.x + 2.5 * s, center.y);
    painter.line_segment([pos2(center.x - 2.5 * s, center.y - 5.0), tip], stroke);
    painter.line_segment([pos2(center.x - 2.5 * s, center.y + 5.0), tip], stroke);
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

/// For `dev_start.rs` (`dev-ui` builds only): the page in Week view with a dialog open, so
/// screenshots need no clicks. `new` fills in an example meeting; `meeting` opens the next one.
#[cfg(feature = "dev-ui")]
pub fn dev_open(app: &mut VeilApp, open: &str) {
    app.calendar_view.days = Days::week(&app.calendar.settings);
    match open {
        "new" => {
            dialogs::open_editor(
                app,
                header::next_half_hour(calendar::local_now()).add_minutes(24 * 60),
            );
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
                .between(now.date, now.date.add_days(side::UPCOMING_DAYS))
                .into_iter()
                .find(|s| s.at.end > now);
            if let Some(next) = next {
                open_details(app, next.event.id, next.at.day);
            }
        }
        "settings" => {
            app.calendar_view.settings = Some(app.calendar.settings.clone());
            app.calendar_view.dialog_notice = None;
        }
        _ => {}
    }
}
