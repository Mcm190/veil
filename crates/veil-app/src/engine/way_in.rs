//! The host's Way in (GLOSSARY.md): whether guests outside its network can reach the call.
//!
//! Purpose: adds up what the host knows, from Settings and from the router and outside
//! checks, into one state for the invite card, the phone invite sheet and the connection
//! report. `host/hosting.rs` recomputes it after each answer, for the first host and a
//! successor alike.
//!
//! Invariants:
//! - No warning before the router, the pinhole and a running outside check have answered:
//!   until then the state is Checking.
//! - Only an IPv4 or relay Way in is Confirmed. IPv6 alone, even confirmed, leaves out guests
//!   without IPv6.
//! - With Veil's port opening off, the warning names that setting rather than the router.

use crate::diagnostics::{Problem, State};
use crate::model::WayIn;

/// What the host knows. An answer is `None` while the router has not given it, and
/// `Some(false)` when it was not asked.
#[derive(Clone, Copy, Default)]
pub struct Inputs {
    pub local_only: bool,
    /// A rendezvous and relay set in Settings > Connection, which is public.
    pub public_rendezvous: bool,
    /// Public addresses set by hand.
    pub by_hand: bool,
    /// Open hosting ports (Settings > Connection) is on.
    pub open_port: bool,
    pub port_opened: Option<bool>,
    /// The host has a public IPv6 address.
    pub v6: bool,
    pub pinhole_opened: Option<bool>,
    /// An outside check is running.
    pub checking: bool,
    /// An outside check reached the call.
    pub checked: bool,
}

/// The host's state; `guide` is the router guide, for the warning's tooltip.
pub fn way_in(i: &Inputs, guide: impl FnOnce() -> String) -> WayIn {
    let guide = || i.open_port.then(guide);
    if i.local_only {
        WayIn::NotNeeded
    } else if i.public_rendezvous || i.by_hand || i.port_opened == Some(true) {
        WayIn::Confirmed
    } else if i.port_opened.is_none() || (i.v6 && i.pinhole_opened.is_none()) || i.checking {
        WayIn::Checking
    } else if i.v6 {
        let confirmed = i.pinhole_opened == Some(true) || i.checked;
        WayIn::Ipv6Only {
            confirmed,
            guide: guide(),
        }
    } else {
        WayIn::NoneFound(guide())
    }
}

/// The "Way in" step of the connection report.
pub fn evidence(way_in: &WayIn) -> State {
    match way_in {
        WayIn::NotNeeded => State::Skipped,
        WayIn::Checking => State::Waiting,
        WayIn::Confirmed => State::Passed,
        WayIn::Ipv6Only { .. } => State::Failed(Problem::Ipv6Only),
        WayIn::NoneFound(_) => State::Failed(Problem::NoWayIn),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(i: Inputs) -> WayIn {
        way_in(&i, || String::from("guide"))
    }

    #[test]
    fn every_row_of_the_table() {
        let none = Inputs {
            open_port: true,
            port_opened: Some(false),
            pinhole_opened: Some(false),
            ..Inputs::default()
        };
        let guide = Some(String::from("guide"));
        let local = Inputs {
            local_only: true,
            ..none
        };
        assert_eq!(state(local), WayIn::NotNeeded);
        let pending = Inputs {
            port_opened: None,
            ..none
        };
        assert_eq!(state(pending), WayIn::Checking, "router pending");
        let v6_pending = Inputs {
            v6: true,
            pinhole_opened: None,
            ..none
        };
        assert_eq!(state(v6_pending), WayIn::Checking, "pinhole pending");
        let outside_pending = Inputs {
            v6: true,
            checking: true,
            ..none
        };
        assert_eq!(
            state(outside_pending),
            WayIn::Checking,
            "outside check running"
        );
        for confirmed in [
            Inputs {
                public_rendezvous: true,
                port_opened: None,
                checking: true,
                ..none
            },
            Inputs {
                port_opened: Some(true),
                ..none
            },
            Inputs {
                by_hand: true,
                ..none
            },
        ] {
            assert_eq!(state(confirmed), WayIn::Confirmed);
        }
        for v6_confirmed in [
            Inputs {
                v6: true,
                pinhole_opened: Some(true),
                ..none
            },
            Inputs {
                v6: true,
                checked: true,
                ..none
            },
        ] {
            let can = WayIn::Ipv6Only {
                confirmed: true,
                guide: guide.clone(),
            };
            assert_eq!(state(v6_confirmed), can, "IPv6 alone is not Confirmed");
        }
        let may = WayIn::Ipv6Only {
            confirmed: false,
            guide: guide.clone(),
        };
        assert_eq!(state(Inputs { v6: true, ..none }), may);
        assert_eq!(state(none), WayIn::NoneFound(guide.clone()));
        let no_v6 = Inputs {
            pinhole_opened: None,
            ..none
        };
        assert_eq!(
            state(no_v6),
            WayIn::NoneFound(guide),
            "no IPv6 address, so no pinhole to wait for"
        );
        let off = Inputs {
            open_port: false,
            ..none
        };
        assert_eq!(
            state(off),
            WayIn::NoneFound(None),
            "port opening off: no router guide"
        );
    }
}
