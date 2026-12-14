//! Calendar modal dialogs and their shared controls.

use eframe::egui::{self, Align, Layout, RichText, Ui};

use crate::app::VeilApp;
use crate::calendar;
use crate::screens::dialog;
use crate::theme::MUTED;

mod details;
mod editor;
mod settings;

pub(super) use editor::{Editor, open_editor};

const DIALOG_WIDTH: f32 = 420.0;

pub(super) fn show(app: &mut VeilApp, ctx: &egui::Context) {
    let width = dialog::width(ctx.content_rect().width(), DIALOG_WIDTH);
    if app.calendar_view.editor.is_some() {
        editor::show(app, ctx, width);
    } else if app.calendar_view.settings.is_some() {
        settings::show(app, ctx, width);
    } else if app.calendar_view.open.is_some() {
        details::show(app, ctx, width);
    }
}

fn field_label(ui: &mut Ui, text: &str) -> egui::Response {
    ui.with_layout(Layout::top_down(Align::Min), |ui| {
        ui.label(RichText::new(text).color(MUTED))
    })
    .inner
}

fn reminder_label(reminder: Option<u32>) -> String {
    match reminder {
        None => String::from("None"),
        Some(0) => String::from("At the start"),
        // A longer reminder (an import's) shows only this long before, so it reads as that.
        Some(minutes) => format!(
            "{} before",
            mailcraft_time::duration_label(i64::from(minutes.min(calendar::CAPSULE_LEAD)))
        ),
    }
}

fn reminder_combo(ui: &mut Ui, id: &str, label: egui::Id, value: &mut Option<u32>, width: f32) {
    egui::ComboBox::from_id_salt(id)
        .width(width)
        .selected_text(reminder_label(*value))
        .show_ui(ui, |ui| {
            ui.selectable_value(value, None, reminder_label(None));
            for minutes in calendar::REMINDERS {
                ui.selectable_value(value, Some(minutes), reminder_label(Some(minutes)));
            }
        })
        .response
        .labelled_by(label);
}
