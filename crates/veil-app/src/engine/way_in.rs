//! The host's Way in (GLOSSARY.md): whether guests outside its network can reach the call.
//!
//! Purpose: adds up what the host knows, from Settings and from the router and outside
//! checks, into one state for the invite card, the phone invite sheet and the connection
//! report. `host/hosting.rs` recomputes it after each answer, for the first host and a
//! successor alike.
//!
//! Invariants:
//! - No warning before the router has answered: until then the state is Checking.
//! - A public IPv6 address alone is not a Way in: the router's firewall may drop it.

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
    pub port_opened: Option<bool>,
    /// The host has a public IPv6 address.
    pub v6: bool,
    pub pinhole_opened: Option<bool>,
    /// The outside check reached the call.
    pub checked: bool,
}

/// The host's state; `guide` is the router guide, for the warning's tooltip.
pub fn way_in(i: &Inputs, guide: impl FnOnce() -> String) -> WayIn {
    let pinhole = i.v6 && i.pinhole_opened == Some(true);
    if i.local_only {
        WayIn::NotNeeded
    } else if i.public_rendezvous
        || i.by_hand
        || i.port_opened == Some(true)
        || pinhole
        || i.checked
    {
        WayIn::Confirmed
    } else if i.port_opened.is_none() || (i.v6 && i.pinhole_opened.is_none()) {
        WayIn::Checking
    } else if i.v6 {
        WayIn::Ipv6Only(guide())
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
        WayIn::Ipv6Only(_) => State::Failed(Problem::Ipv6Only),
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
            port_opened: Some(false),
            pinhole_opened: Some(false),
            ..Inputs::default()
        };
        let guide = || String::from("guide");
        assert_eq!(
            state(Inputs {
                local_only: true,
                ..none
            }),
            WayIn::NotNeeded
        );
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
        for confirmed in [
            Inputs {
                public_rendezvous: true,
                port_opened: None,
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
            Inputs {
                v6: true,
                pinhole_opened: Some(true),
                ..none
            },
            Inputs {
                checked: true,
                ..none
            },
        ] {
            assert_eq!(state(confirmed), WayIn::Confirmed);
        }
        assert_eq!(state(Inputs { v6: true, ..none }), WayIn::Ipv6Only(guide()));
        assert_eq!(state(none), WayIn::NoneFound(guide()));
        assert_eq!(
            state(Inputs {
                pinhole_opened: None,
                ..none
            }),
            WayIn::NoneFound(guide()),
            "no IPv6 address, so no pinhole to wait for"
        );
    }
}
