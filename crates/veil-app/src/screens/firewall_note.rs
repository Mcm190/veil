//! For a host: whether this computer's firewall lets guests in, and what to do about it.
//!
//! Purpose: one note for the pre-join screen and the call's People panel. Windows gets an
//! Allow button (through Windows' own prompt); Linux and macOS get the fix in a tooltip and,
//! when there is one, a command to copy and run (`crate::firewall`).
//!
//! Invariants:
//! - Shows nothing until a check has answered something worth saying.
//! - Veil never changes a Linux or macOS firewall itself.

use eframe::egui::{self, RichText};

use crate::firewall::{Firewall, Profile, State};
use crate::icons::Icon;
use crate::theme::{self, MUTED};
use crate::widgets::{Tone, pill};

/// How long "Copied" shows on the Copy command button, in seconds.
const COPIED_FOR: f64 = 2.0;

/// For a host: whether guests can reach you, and the button that lets them.
pub fn show(firewall: &Firewall, ui: &mut egui::Ui) {
    let width = ui.available_width().min(280.0);
    let state = firewall.state();
    // Linux and macOS: a note with the fix in its tooltip. Veil changes nothing (that needs
    // root): a command, when there is one, is offered to copy and run yourself.
    if let State::Closed(blocker, ports) = &state {
        let guide = crate::firewall::guide(blocker, *ports);
        ui.add_space(8.0);
        ui.label(RichText::new(guide.note).small().color(theme::WARN))
            .on_hover_text(&guide.text);
        if let Some(command) = guide.command {
            // Shown, not only in a tooltip, so keyboard and touch users can read it first.
            let shown = RichText::new(&command).small().monospace().color(MUTED);
            ui.add(egui::Label::new(shown).wrap());
            let copied_id = egui::Id::unique("firewall_command_copied");
            let now = ui.input(|i| i.time);
            let copied = ui
                .ctx()
                .data(|d| d.get_temp::<f64>(copied_id))
                .is_some_and(|at| now - at < COPIED_FOR);
            let text = if copied { "Copied" } else { "Copy command" };
            if pill(ui, Some(Icon::Copy), text, Tone::Quiet, width)
                .on_hover_text(&guide.text)
                .clicked()
            {
                ui.ctx().copy_text(command);
                ui.ctx().data_mut(|d| d.insert_temp(copied_id, now));
            }
            if copied {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f64(COPIED_FOR));
            }
        }
        // After changing the firewall, see the answer here rather than going back.
        if pill(ui, Some(Icon::Refresh), "Check again", Tone::Quiet, width).clicked() {
            firewall.check(*ports, ui.ctx());
        }
        return;
    }
    // The button needs the kind of network a rule is for. A failed check never guesses it: a
    // Private rule clicked on a Public network would change nothing and keep failing.
    let (note, profile) = match &state {
        State::Unknown | State::Allowed | State::Closed(..) => return,
        State::Checking => ("Checking your firewall…", None),
        State::Asking => ("Confirm in the Windows prompt", None),
        State::Blocked(Profile::Public) => ("This network is set to Public", Some(Profile::Public)),
        State::Blocked(profile) => ("Your firewall may block guests", Some(*profile)),
        State::Failed(_) => ("Could not allow Veil", firewall.profile()),
    };
    let warn = matches!(state, State::Blocked(_) | State::Failed(_));
    ui.add_space(8.0);
    let colour = if warn { theme::WARN } else { MUTED };
    let label = ui.label(RichText::new(note).small().color(colour));
    if let State::Failed(why) = &state {
        let help = if profile.is_some() {
            why.clone()
        } else {
            format!(
                "{why}. Veil could not tell which kind of network this is. In Windows \
                 Defender Firewall, allow inbound UDP for Veil on the network type shown in \
                 Windows Settings > Network."
            )
        };
        label.on_hover_text(help);
    }
    if let Some(profile) = profile {
        let (text, tip) = if profile == Profile::Public {
            (
                "Allow on Public networks",
                "Windows treats this network as Public, like a café or hotel. If it is your \
                 home or office, set it to Private in Windows Settings > Network instead. \
                 Allowing Public lets anyone on any Public network try to reach Veil while \
                 you host. Windows asks you to confirm.",
            )
        } else {
            (
                "Allow guests",
                "Adds one Windows firewall rule so guests can reach this call: Veil only, \
                 network calls only, this kind of network only. Windows asks you to confirm.",
            )
        };
        if pill(ui, Some(Icon::Shield), text, Tone::Quiet, width)
            .on_hover_text(tip)
            .clicked()
        {
            firewall.allow(profile, ui.ctx());
        }
    }
}
