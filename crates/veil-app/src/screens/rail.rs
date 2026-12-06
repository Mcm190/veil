//! The rail down the left of Home and the Calendar, as Teams' app bar: Calls, Calendar and
//! Settings, each an icon over its name, the page you are on marked with a bar and the accent.
//!
//! Purpose: one way between the pages that are not a call. Calendar carries a badge while a
//! meeting's reminder is showing (`calendar.rs`).
//!
//! Invariants:
//! - Desktop only; Android keeps its own navigation (`mobile.rs`).
//! - Leaving Home stops nearby discovery, as opening Settings from Home already does.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Rect, Role, Sense, Stroke, WidgetInfo, pos2, vec2,
};

use crate::app::{Screen, VeilApp};
use crate::icons::Icon;
use crate::theme::{self, ACCENT, MUTED, RAISED_HOVER, TEXT};

/// The rail's width and each item's height, as Teams' app bar.
const WIDTH: f32 = 68.0;
const ITEM_H: f32 = 56.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Calls,
    Calendar,
    Settings,
}

/// Draws the rail and goes where it was clicked. Call before the page's central panel.
pub fn show(app: &mut VeilApp, ui: &mut egui::Ui) {
    let here = match app.screen {
        Screen::Calendar => Page::Calendar,
        Screen::Connection(_) => Page::Settings,
        _ => Page::Calls,
    };
    let due = app.calendar.due(crate::calendar::local_now()).len();
    let mut go = None;
    egui::Panel::left("veil-rail")
        .exact_size(WIDTH)
        .resizable(false)
        .frame(
            egui::Frame::new()
                .fill(theme::SURFACE)
                .stroke(Stroke::new(1.0, theme::LINE)),
        )
        .show(ui, |ui| {
            ui.add_space(12.0);
            for (page, icon, label, badge) in [
                (Page::Calls, Icon::Video, "Calls", 0),
                (Page::Calendar, Icon::Calendar, "Calendar", due),
                (Page::Settings, Icon::Settings, "Settings", 0),
            ] {
                if item(ui, icon, label, page == here, badge) && page != here {
                    go = Some(page);
                }
                ui.add_space(4.0);
            }
        });
    match go {
        Some(Page::Calls) => app.screen = Screen::Home,
        Some(Page::Calendar) => {
            app.nearby.stop();
            app.screen = Screen::Calendar;
        }
        Some(Page::Settings) => {
            app.nearby.stop();
            let form = super::connection::Form::new(&app.connection);
            app.screen = Screen::Connection(Box::new(form));
        }
        None => {}
    }
}

/// One page of the rail. Returns true when clicked.
fn item(ui: &mut egui::Ui, icon: Icon, label: &str, current: bool, badge: usize) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(WIDTH, ITEM_H), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, current, label));
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let inner = rect.shrink2(vec2(6.0, 2.0));
        if response.hovered() || response.has_focus() {
            painter.rect_filled(inner, CornerRadius::same(6), RAISED_HOVER);
        }
        if current {
            let bar =
                Rect::from_min_size(pos2(rect.min.x, rect.center().y - 14.0), vec2(3.0, 28.0));
            painter.rect_filled(bar, CornerRadius::same(2), ACCENT);
        }
        let ink = if current { theme::ACCENT_HOVER } else { MUTED };
        let center = pos2(rect.center().x, rect.min.y + 21.0);
        icon.paint(painter, center, 20.0, if current { ink } else { TEXT });
        painter.text(
            pos2(rect.center().x, rect.max.y - 12.0),
            Align2::CENTER_CENTER,
            label,
            if current {
                theme::bold(10.5)
            } else {
                FontId::proportional(10.5)
            },
            ink,
        );
        if badge > 0 {
            crate::widgets::badge(painter, center + vec2(12.0, -9.0), badge);
        }
        if response.has_focus() {
            painter.rect_stroke(
                inner,
                CornerRadius::same(6),
                Stroke::new(2.0, Color32::WHITE),
                egui::StrokeKind::Inside,
            );
        }
    }
    response.clicked()
}
