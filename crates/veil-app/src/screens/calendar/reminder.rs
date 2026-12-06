//! The reminder banner shared by Home and Calendar.

use eframe::egui::{self, Align, Layout, RichText, Stroke, Ui, vec2};

use super::{begin, mix, open_details};
use crate::app::VeilApp;
use crate::calendar;
use crate::icons::Icon;
use crate::theme::{self, ACCENT, LINE};
use crate::widgets::{Tone, pill};

/// The strip over Home and the Calendar while a meeting's reminder shows: what starts when,
/// Start (or Open, for one you join) and Dismiss. Returns nothing; acts on `app`.
pub fn due_banner(app: &mut VeilApp, ui: &mut Ui, due: &[calendar::Due]) {
    // Looked at again while idle, so a reminder that comes due shows on time on any page.
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_secs(20));
    let Some(due) = due.first().cloned() else {
        return;
    };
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
        2 if due.hosting => begin(app, due.id, due.day, None),
        2 => {
            app.nearby.stop();
            open_details(app, due.id, due.day);
            app.calendar_view.date = due.day;
            app.screen = crate::app::Screen::Calendar;
        }
        _ => {}
    }
}
