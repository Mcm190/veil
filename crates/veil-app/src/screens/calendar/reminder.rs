//! Calendar entry and today's meetings on Home, with a quiet reminder in the call header.

use std::time::Duration;

use eframe::egui::{self, Align, Layout, RichText, Ui, vec2};
use mailcraft_model::Id;
use mailcraft_time::{Date, Timestamp, Zone};

use super::{T, begin, go_to, mix, open_details};
use crate::app::{Screen, VeilApp};
use crate::calendar::{self, Due, Shown, Store};
use crate::icons::Icon;
use crate::screens::{dialog, home};
use crate::theme;
use crate::widgets::{self, Tone};

/// Returns whether the Home name field should take focus.
pub(in crate::screens) fn home_today(app: &mut VeilApp, ui: &mut Ui, width: f32) -> bool {
    if !matches!(app.screen, Screen::Home) {
        return false;
    }
    ui.ctx().request_repaint_after(Duration::from_secs(15));
    let now = mailcraft_time::now();
    let here = calendar::zone();
    let due = app.calendar.due(now).into_iter().next();
    let mut selected = None;
    let mut focus_name = false;
    ui.add_space(8.0);
    ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(width);
        if let Some(due) = &due {
            focus_name = capsule(app, ui, now, due);
            if !matches!(app.screen, Screen::Home) {
                return;
            }
        }
        let meetings = home_rows(&app.calendar, now, here, due.as_ref());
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
    focus_name
}

fn home_rows<'a>(
    calendar: &'a Store,
    now: Timestamp,
    here: Zone,
    due: Option<&Due>,
) -> Vec<(Shown<'a>, bool)> {
    calendar
        .remaining_today(now, here)
        .filter(|(meeting, _)| {
            due.is_none_or(|due| (due.id, due.day) != (meeting.event.id, meeting.at.day))
        })
        .take(3 - usize::from(due.is_some()))
        .collect()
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CapsuleAction {
    Start,
    Join,
}

impl CapsuleAction {
    fn for_meeting(due: &Due) -> Self {
        if due.hosting { Self::Start } else { Self::Join }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Start => "Start",
            Self::Join => "Join",
        }
    }
}

enum CapsuleClick {
    Dismiss,
    Action(CapsuleAction),
}

fn capsule(app: &mut VeilApp, ui: &mut Ui, now: Timestamp, due: &Due) -> bool {
    let mut focus_name = false;
    match capsule_frame(ui, now, due) {
        Some(CapsuleClick::Dismiss) => app.calendar.dismiss(due.id, due.day),
        Some(CapsuleClick::Action(CapsuleAction::Start)) => {
            begin(app, due.id, due.day, None);
            focus_name = matches!(app.screen, Screen::Home) && app.name.trim().is_empty();
        }
        Some(CapsuleClick::Action(CapsuleAction::Join)) => {
            app.calendar_view.quick_join = Some(QuickJoin {
                id: due.id,
                day: due.day,
                invite: String::new(),
                problem: None,
                ask_name: app.name.trim().is_empty(),
                focus: true,
            });
        }
        None => {}
    }
    focus_name
}

fn capsule_frame(ui: &mut Ui, now: Timestamp, due: &Due) -> Option<CapsuleClick> {
    let mut clicked = None;
    egui::Frame::new()
        .fill(mix(T.surface, T.accent, 0.20))
        .corner_radius(18)
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), 0.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                    if widgets::icon_button(ui, Icon::Close, "Dismiss meeting reminder").clicked() {
                        clicked = Some(CapsuleClick::Dismiss);
                    }
                    let action = CapsuleAction::for_meeting(due);
                    if widgets::pill_sized(ui, None, action.label(), Tone::Quiet, 60.0, 30.0)
                        .clicked()
                    {
                        clicked = Some(CapsuleClick::Action(action));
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
                },
            );
        });
    clicked
}

pub(super) struct QuickJoin {
    pub(super) id: Id,
    pub(super) day: Date,
    invite: String,
    problem: Option<String>,
    ask_name: bool,
    focus: bool,
}

/// Takes the host's fresh invitation directly from the reminder.
pub(in crate::screens) fn show_quick_join(app: &mut VeilApp, ctx: &egui::Context) {
    let Some(mut join) = app.calendar_view.quick_join.take() else {
        return;
    };
    let Some(title) = app.calendar.get(join.id).map(|event| event.title.clone()) else {
        return;
    };
    let (open, submit) = quick_join_dialog(ctx, &title, &mut app.name, &mut join);
    if !open {
        return;
    }
    if submit {
        if app.name.trim().is_empty() {
            join.ask_name = true;
            join.problem = Some(String::from("Enter your name first."));
        } else {
            match home::check_invite(&join.invite) {
                Ok(invite) => {
                    begin(app, join.id, join.day, Some(invite));
                    return;
                }
                Err(problem) => join.problem = Some(problem),
            }
        }
    }
    app.calendar_view.quick_join = Some(join);
}

fn quick_join_dialog(
    ctx: &egui::Context,
    title: &str,
    name: &mut String,
    join: &mut QuickJoin,
) -> (bool, bool) {
    let width = dialog::width(ctx.content_rect().width(), 420.0);
    let mut submit = false;
    if name.trim().is_empty() {
        join.ask_name = true;
    }
    let open = dialog::show(ctx, "calendar-quick-join", "Join meeting", width, |ui| {
        ui.label(RichText::new(title).font(theme::bold(14.0)));
        let mut name_field = None;
        if join.ask_name {
            let label = ui.label("Your name");
            name_field = Some(
                ui.add(
                    egui::TextEdit::singleline(name)
                        .char_limit(veil_call::app_msg::MAX_NAME_CHARS)
                        .desired_width(width),
                )
                .labelled_by(label.id),
            );
        }
        let label = ui.label("Invite link from the host");
        let field = ui
            .add(
                egui::TextEdit::singleline(&mut join.invite)
                    .hint_text("Paste the link they send when it starts (veil:...)")
                    .desired_width(width),
            )
            .labelled_by(label.id);
        if std::mem::take(&mut join.focus) {
            name_field.as_ref().unwrap_or(&field).request_focus();
        }
        submit = ui
            .add_enabled_ui(!join.invite.trim().is_empty(), |ui| {
                widgets::pill(ui, Some(Icon::Link), "Join", Tone::Primary, width)
            })
            .inner
            .clicked()
            || (field.lost_focus()
                && ui.input(|i| i.key_pressed(egui::Key::Enter))
                && !join.invite.trim().is_empty());
        if let Some(problem) = &join.problem {
            ui.label(RichText::new(problem).color(theme::DANGER_HOVER));
        }
    });
    (open, submit)
}

pub(in crate::screens) fn call_chip(app: &mut VeilApp, ui: &mut Ui) {
    if ui.available_width() < 105.0 {
        return;
    }
    let now = mailcraft_time::now();
    // Starting a scheduled call dismisses its own reminder after pre-join.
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
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::calendar::Draft;
    use mailcraft_time::DateTime;

    #[test]
    fn home_counts_tomorrows_capsule_and_chooses_start_or_join() {
        let here = calendar::zone();
        let day = Date::new(2026, 12, 7).unwrap();
        let midnight = DateTime::at_midnight(day.add_days(1));
        let now = here.instant(midnight) - 60;
        let mut store = Store::open(None);
        for title in ["First", "Second", "Third"] {
            store
                .put(
                    None,
                    &Draft {
                        title: title.into(),
                        start: midnight.add_minutes(-30),
                        minutes: 60,
                        people: Vec::new(),
                        notes: String::new(),
                        reminder: None,
                    },
                    "Max",
                )
                .unwrap();
        }
        assert_eq!(home_rows(&store, now, here, None).len(), 3);
        let next = store
            .put(
                None,
                &Draft {
                    title: String::from("After midnight"),
                    start: midnight,
                    minutes: 30,
                    people: Vec::new(),
                    notes: String::new(),
                    reminder: Some(5),
                },
                "Max",
            )
            .unwrap();
        let due = store.due(now).remove(0);
        assert_eq!(due.id, next);
        assert_eq!(due.start.date, day.add_days(1));
        assert_eq!(home_rows(&store, now, here, Some(&due)).len(), 2);
        assert_eq!(CapsuleAction::for_meeting(&due), CapsuleAction::Start);

        let mut guest = Store::open(None);
        guest
            .import(store.export(next).unwrap().as_bytes())
            .unwrap();
        let due = guest.due(now).remove(0);
        assert_eq!(CapsuleAction::for_meeting(&due), CapsuleAction::Join);
    }

    #[test]
    fn calendar_capsule_stays_compact_inside_a_tall_scroll_area() {
        let ctx = egui::Context::default();
        let day = Date::new(2026, 12, 7).unwrap();
        let start = DateTime::new(day, 10, 0, 0).unwrap();
        let due = Due {
            id: 1,
            day,
            title: String::from("Standup"),
            start,
            starts_at: 300,
            hosting: true,
        };
        let mut capsule_height = 0.0;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(248.0, 600.0),
                )),
                ..Default::default()
            },
            |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let top = ui.cursor().min.y;
                    let _ = capsule_frame(ui, 0, &due);
                    capsule_height = ui.cursor().min.y - top;
                });
            },
        );
        output.textures_delta.clear();
        assert!(
            capsule_height > 20.0 && capsule_height < 80.0,
            "capsule height was {capsule_height}, expected compact row rather than filling ScrollArea"
        );
    }

    #[test]
    fn quick_join_keeps_the_name_field_visible_while_typing() {
        let ctx = egui::Context::default();
        let day = Date::new(2026, 12, 7).unwrap();
        let mut name = String::new();
        let mut join = QuickJoin {
            id: 1,
            day,
            invite: String::new(),
            problem: None,
            ask_name: true,
            focus: true,
        };
        let run = |name: &mut String, join: &mut QuickJoin, events: Vec<egui::Event>| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(640.0, 480.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let (open, _) = quick_join_dialog(ui.ctx(), "Standup", name, join);
                    assert!(open);
                },
            );
            output.textures_delta.clear();
        };
        run(&mut name, &mut join, Vec::new());
        run(
            &mut name,
            &mut join,
            vec![egui::Event::Text(String::from("A"))],
        );
        assert_eq!(name, "A");
        assert!(
            join.ask_name,
            "name input must remain visible after first character"
        );
        run(
            &mut name,
            &mut join,
            vec![egui::Event::Text(String::from("lice"))],
        );
        assert_eq!(name, "Alice");
    }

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
