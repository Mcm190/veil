//! Review, start, join or share the selected occurrence.

use eframe::egui::{self, Align, CornerRadius, Layout, RichText, TextEdit};

use super::{editor::edit, field_label, reminder_combo, reminder_label};
use crate::app::VeilApp;
use crate::calendar;
use crate::icons::Icon;
use crate::screens::calendar::{begin, blocks, files::save_ics};
use crate::screens::{dialog, home};
use crate::theme::{self, MUTED};
use crate::widgets::{Tone, pill};

pub(super) fn show(app: &mut VeilApp, ctx: &egui::Context, width: f32) {
    let Some((id, day)) = app.calendar_view.open else {
        return;
    };
    let Some(event) = app.calendar.get(id).cloned() else {
        app.calendar_view.open = None;
        return;
    };
    let twelve = app.calendar.settings.twelve_hour;
    let (start, end) = calendar::occurrence_times(&event, day);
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
    let mut reminder = event.reminder_minutes;
    let view = &mut app.calendar_view;
    let name = &mut app.name;
    let open = dialog::show(ctx, "calendar-details", &event.title, width, |ui| {
        ui.label(
            RichText::new(blocks::when(start, end, event.all_day, twelve)).font(theme::bold(14.0)),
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
        if !hosting {
            let label = field_label(ui, "Your reminder");
            reminder_combo(ui, "received-reminder", label.id, &mut reminder, width);
        } else if let Some(reminder) = event.reminder_minutes {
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
        if view.ask_name {
            let label = field_label(ui, "Your name");
            ui.add(
                TextEdit::singleline(name)
                    .hint_text("How others see you")
                    .char_limit(veil_call::app_msg::MAX_NAME_CHARS)
                    .desired_width(width),
            )
            .labelled_by(label.id);
        }
        if hosting {
            let start = pill(ui, Some(Icon::Video), "Start call", Tone::Primary, width)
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
        let (copy, save) = dialog::pair(
            ui,
            width,
            dialog::Choice::new(Some(Icon::Copy), "Copy invitation", Tone::Quiet)
                .hint("Copies the meeting as text to paste into a chat or email. It holds no invite link."),
            dialog::Choice::new(Some(Icon::Send), "Save .ics", Tone::Quiet)
                .hint("Saves a calendar file to send to the people in the meeting."),
        );
        if copy.clicked() {
            act = Act::Copy;
        }
        if save.clicked() {
            act = Act::Save;
        }
        let delete_label = if event.recurrence.is_some() {
            "Delete series"
        } else {
            "Delete"
        };
        ui.horizontal(|ui| {
            if hosting && ui.link("Edit").clicked() {
                act = Act::Edit;
            }
            if ui
                .add(
                    egui::Button::new(RichText::new(delete_label).color(theme::DANGER_HOVER))
                        .frame(false),
                )
                .clicked()
            {
                act = Act::Delete;
            }
            if view.confirm_delete && ui.link("Cancel").clicked() {
                view.confirm_delete = false;
            }
        });
        if view.confirm_delete {
            ui.label(
                RichText::new(if event.recurrence.is_some() {
                    "Click Delete series again to remove every occurrence from your calendar."
                } else {
                    "Click Delete again to remove this meeting from your calendar."
                })
                .color(MUTED),
            );
        }
        if let Some(notice) = &view.dialog_notice {
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.label(RichText::new(notice).color(MUTED));
            });
        }
    });
    if !open {
        let view = &mut app.calendar_view;
        view.open = None;
        view.confirm_delete = false;
        view.dialog_notice = None;
        view.ask_name = false;
        return;
    }
    if reminder != event.reminder_minutes {
        app.calendar_view.dialog_notice = match app.calendar.set_received_reminder(id, reminder) {
            Ok(()) => Some(String::from("Reminder saved.")),
            Err(problem) => Some(problem),
        };
        return;
    }
    let said = match act {
        Act::None => return,
        Act::Start => {
            begin(app, id, day, None);
            return;
        }
        Act::Join => match home::check_invite(&app.calendar_view.invite) {
            Ok(invite) => {
                begin(app, id, day, Some(invite));
                return;
            }
            Err(problem) => problem,
        },
        Act::Edit => {
            edit(app, id);
            return;
        }
        Act::Copy => match app.calendar.invitation(id, day) {
            Some(text) => {
                ctx.copy_text(text);
                String::from("Invitation copied.")
            }
            None => String::from("That meeting is no longer in your calendar."),
        },
        Act::Save => match app.calendar.export(id) {
            Some(ics) => match save_ics(&mut app.calendar_view, (id, day), &event.title, ics) {
                Ok(()) => return,
                Err(problem) => problem.to_owned(),
            },
            None => String::from("That meeting is no longer in your calendar."),
        },
        Act::Delete if !app.calendar_view.confirm_delete => {
            app.calendar_view.confirm_delete = true;
            return;
        }
        Act::Delete => match app.calendar.remove(id) {
            Ok(()) => {
                app.calendar_view.open = None;
                app.calendar_view.confirm_delete = false;
                return;
            }
            Err(problem) => {
                app.calendar_view.confirm_delete = false;
                problem
            }
        },
    };
    app.calendar_view.dialog_notice = Some(said);
}
