//! Where a UI development build opens, for `tools/dev-ui.ps1`.
//!
//! Purpose: reopening on the screen being worked on saves clicking back to it after every
//! rebuild. `VEIL_START` names the screen.
//!
//! Invariants:
//! - This module exists only with the `dev-ui` feature, so released builds ignore the variable.
//! - It opens Home, the Calendar, the simulated demo or synthetic report evidence, never a
//!   real call.
//! - `way-in-*` opens the demo as a host alone, with the invite card (the invite sheet on a
//!   phone) showing that Way in state (`screens/invite.rs::way_in`).

use crate::app::{Screen, VeilApp};
use crate::model::WayIn;

#[derive(Debug, PartialEq, Eq)]
enum Start {
    Home,
    PreJoin,
    Call,
    Report,
    /// The Calendar page in Week view, with `new`, `meeting` or `settings` open (or nothing).
    Calendar(&'static str),
    WayIn(WayIn),
}

fn parse(value: Option<&str>) -> Start {
    match value {
        Some("prejoin") => Start::PreJoin,
        Some("call") => Start::Call,
        Some("report") => Start::Report,
        Some("calendar") => Start::Calendar(""),
        Some("calendar-new") => Start::Calendar("new"),
        Some("calendar-meeting") => Start::Calendar("meeting"),
        Some("calendar-settings") => Start::Calendar("settings"),
        Some("way-in-checking") => Start::WayIn(WayIn::Checking),
        Some("way-in-router") => Start::WayIn(WayIn::NoneFound(Some(GUIDE.into()))),
        Some("way-in-off") => Start::WayIn(WayIn::NoneFound(None)),
        Some(v6 @ ("way-in-v6-may" | "way-in-v6-can")) => Start::WayIn(WayIn::Ipv6Only {
            confirmed: v6.ends_with("can"),
            guide: Some(GUIDE.into()),
        }),
        _ => Start::Home,
    }
}

/// A router guide for the `way-in-*` screens' tooltips.
const GUIDE: &str = "Your router did not open a port (PCP: no answer; UPnP: no router answered). \
    The full guide names the call port and this computer.";

/// `app`, moved to the screen `VEIL_START` asks for.
pub fn opened(mut app: VeilApp) -> VeilApp {
    let start = parse(std::env::var("VEIL_START").ok().as_deref());
    if matches!(start, Start::PreJoin | Start::Call | Start::WayIn(_)) {
        app.demo = true;
        // UI layout checks can run without opening real capture devices.
        if std::env::var("VEIL_DEV_NO_CAPTURE").as_deref() == Ok("1") {
            app.want_camera = false;
            app.want_mic = false;
        }
        app.go_pre_join(true);
    }
    if matches!(start, Start::Call | Start::WayIn(_)) {
        app.go_call(true);
    }
    if let Start::Calendar(open) = start {
        app.screen = Screen::Calendar;
        crate::screens::calendar::dev_open(&mut app, open);
    }
    if start == Start::Report {
        use crate::diagnostics::{Problem, Report, Snapshot, State, Step};
        let mut report = Report { started: true, ended: true, ..Default::default() };
        report.set(Step::Socket, State::Passed);
        report.set(Step::Invitation, State::Passed);
        report.set(Step::Helper, State::Failed(Problem::NoUdpReply));
        app.diagnostics.call = Some(Snapshot { report, ..Default::default() });
        app.diagnostics.previewing = true;
        app.diagnostics.open();
    }
    if let (Start::WayIn(way_in), Screen::Call(view)) = (start, &mut app.screen) {
        // Alone on the stage, where the invite card shows.
        view.call.participants.retain(|p| p.is_you);
        view.call.way_in = way_in;
        view.mobile_invite = true;
    }
    app
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_names_leave_home() {
        assert_eq!(parse(Some("call")), Start::Call);
        assert_eq!(parse(Some("prejoin")), Start::PreJoin);
        assert_eq!(parse(Some("report")), Start::Report);
        assert_eq!(parse(Some("calendar")), Start::Calendar(""));
        assert_eq!(parse(Some("calendar-new")), Start::Calendar("new"));
        assert_eq!(parse(Some("home")), Start::Home);
        assert_eq!(
            parse(Some("way-in-off")),
            Start::WayIn(WayIn::NoneFound(None))
        );
        assert!(matches!(
            parse(Some("way-in-v6-can")),
            Start::WayIn(WayIn::Ipv6Only {
                confirmed: true,
                ..
            })
        ));
        assert_eq!(parse(Some("anything")), Start::Home);
        assert_eq!(parse(None), Start::Home);
    }
}
