//! Asking someone to verify, on screen: your ask while it waits, the notice when someone asks
//! you, and the comparison both people see once one accepts. Desktop and phone share it.
//!
//! Purpose: verifying in a call takes one tap to ask and one to accept. Both then see the
//! whole safety number, read it aloud to each other, and each taps Same number.
//!
//! Invariants:
//! - The notice is not a dialog: the call goes on underneath, and Not now is as easy as
//!   Accept.
//! - Same number is offered only when both devices show the same number. When they differ the
//!   comparison says so plainly and the only ways on are Close and Leave call.
//! - The number is shown whole, all twelve groups. Never a shortened code (`safety.rs`).
//! - Closing the comparison verifies nobody.

use eframe::egui::{self, Align2, RichText, vec2};

use crate::icons::Icon;
use crate::model::verify_ask::Stage;
use crate::screens::call::CallView;
use crate::screens::dialog::{self, Choice, pair};
use crate::theme::{self, MUTED, SPEAKING};
use crate::widgets::{self, Tone};

const NOTICE_WIDTH: f32 = 400.0;

/// The first word of a name, for short lines.
fn first(name: &str) -> &str {
    name.split_whitespace().next().unwrap_or(name)
}

/// Draws whatever the open ask needs, and says what came of it. Returns false when you chose
/// Leave call.
pub fn show(view: &mut CallView, ctx: &egui::Context) -> bool {
    if let Some(note) = view.call.verify_note.take() {
        view.notify(&note);
    }
    let Some(ask) = view.call.verify_ask.clone() else {
        return true;
    };
    match ask.stage {
        Stage::Asked => {
            waiting(view, ctx, &ask.name);
            true
        }
        Stage::Incoming { .. } => {
            notice(view, ctx, &ask.name);
            true
        }
        Stage::Comparing { same } => compare(view, ctx, ask.id, &ask.name, same),
    }
}

fn notice(view: &mut CallView, ctx: &egui::Context, name: &str) {
    let width = NOTICE_WIDTH.min(ctx.content_rect().width() - 32.0);
    let mut answer = None;
    egui::Area::new(egui::Id::unique("verify-ask-notice"))
        .anchor(Align2::CENTER_TOP, vec2(0.0, 72.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            widgets::card().show(ui, |ui| {
                ui.set_width(width - 40.0);
                ui.spacing_mut().item_spacing.y = theme::GAP;
                ui.label(
                    RichText::new(format!("{} wants to verify you", first(name)))
                        .font(theme::bold(16.0)),
                );
                ui.label(
                    RichText::new("You'll read one number aloud to each other.")
                        .small()
                        .color(MUTED),
                );
                let (later, accept) = pair(
                    ui,
                    width - 40.0,
                    Choice::new(None, "Not now", Tone::Quiet),
                    Choice::new(Some(Icon::Shield), "Accept", Tone::Primary),
                );
                if later.clicked() {
                    answer = Some(false);
                } else if accept.clicked() {
                    answer = Some(true);
                }
            });
        });
    if let Some(accept) = answer {
        view.call.answer_verify(accept);
    }
}

/// Your ask, still waiting for them, with a way to stop waiting.
fn waiting(view: &mut CallView, ctx: &egui::Context, name: &str) {
    let width = NOTICE_WIDTH.min(ctx.content_rect().width() - 32.0);
    let mut cancel = false;
    egui::Area::new(egui::Id::unique("verify-ask-waiting"))
        .anchor(Align2::CENTER_TOP, vec2(0.0, 72.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            widgets::card().show(ui, |ui| {
                ui.set_width(width - 40.0);
                ui.spacing_mut().item_spacing.y = theme::GAP;
                ui.label(RichText::new(format!("Waiting for {} to accept", first(name))).color(MUTED));
                cancel = widgets::pill(ui, None, "Cancel", Tone::Quiet, width - 40.0).clicked();
            });
        });
    if cancel {
        view.call.cancel_verify();
    }
}

fn compare(view: &mut CallView, ctx: &egui::Context, id: u32, name: &str, same: bool) -> bool {
    let number = view
        .call
        .participants
        .iter()
        .find(|p| p.id == id)
        .map(|p| p.safety.clone())
        .unwrap_or_default();
    let width = dialog::width(ctx.content_rect().width(), 440.0);
    let title = format!("Verify {}", first(name));
    let mut tapped = None;
    let mut leave = false;
    let open = dialog::show(ctx, "verify-compare", &title, width, |ui| {
        if !same {
            ui.label(RichText::new("These numbers don't match").font(theme::bold(18.0)));
            ui.label(
                RichText::new(format!(
                    "{}'s Veil shows a different number, so someone may be in the middle. \
                     Nobody was marked verified.",
                    first(name)
                ))
                .color(MUTED),
            );
            let (out, close) = pair(
                ui,
                width,
                Choice::new(None, "Leave call", Tone::Danger),
                Choice::new(None, "Close", Tone::Primary),
            );
            leave = out.clicked();
            if close.clicked() {
                tapped = Some(false);
            }
            return;
        }
        ui.label(
            RichText::new(format!(
                "Read it aloud to each other, slowly. If nobody is in the middle, {} sees \
                 exactly this.",
                first(name)
            ))
            .color(MUTED),
        );
        let groups: Vec<&str> = number.split(' ').collect();
        for line in groups.chunks(4) {
            ui.label(RichText::new(line.join("   ")).monospace().size(18.0));
        }
        ui.label(
            RichText::new(format!("{}'s Veil shows the same number", first(name)))
                .small()
                .color(SPEAKING),
        )
        .on_hover_text(
            "Both devices agree. Someone in the middle could fake this line, so read the \
             number aloud too.",
        );
        ui.label(
            RichText::new("Only tap Same number once you have heard every group.")
                .small()
                .color(MUTED),
        );
        let (no, yes) = pair(
            ui,
            width,
            Choice::new(None, "Not the same", Tone::Quiet),
            Choice::new(None, "Same number", Tone::Primary),
        );
        if yes.clicked() {
            tapped = Some(true);
        } else if no.clicked() {
            tapped = Some(false);
        }
    });
    if leave {
        view.call.cancel_verify();
        return false;
    }
    match tapped {
        Some(matches) if same => {
            if let Some(note) = view.call.confirm_verify(matches) {
                view.notify(&note);
            }
        }
        Some(_) => view.call.cancel_verify(),
        None if !open => view.call.cancel_verify(),
        None => {}
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_lines_use_the_first_name() {
        assert_eq!(first("Kenji Watanabe"), "Kenji");
        assert_eq!(first(""), "");
    }
}
