//! Spots members who are in the call but not registered on the host's own rendezvous.
//!
//! Members link to each other only through the host's rendezvous: introductions for a punch,
//! and the relay when that fails. A member the rendezvous has never seen can reach the host
//! but no other member. Router answers cannot show this (a port can map and still be
//! unreachable), so the host reads who actually registered (`veil_rendezvous::Roster`).
//!
//! Invariants:
//! - A member gets [`GRACE`] to register after it is first seen in the call, since joiners
//!   register while they connect and a rejoin re-registers.
//! - Each member is reported once when it goes overdue, and once when it registers after that.
//! - "Apart" needs two or more other members: with one, there is nobody to be apart from.
//! - Only ever compares keys; addresses never leave the rendezvous.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use veil_rendezvous::Roster;
use veil_security::PublicId;

/// The host's own rendezvous room, read for who registered in it.
pub(in crate::engine) struct OwnRoom {
    pub roster: Roster,
    pub tag: [u8; 32],
    pub host: PublicId,
}

impl OwnRoom {
    pub fn registered(&self) -> Vec<PublicId> {
        self.roster.registered(self.tag, self.host)
    }
}

/// How long a member may be in the call without registering before it counts as overdue.
pub(super) const GRACE: Duration = Duration::from_secs(10);

/// What changed in one check.
#[derive(Debug, Default, PartialEq, Eq)]
pub(in crate::engine) struct Change {
    /// Members that just went overdue.
    pub late: Vec<PublicId>,
    /// Overdue members that have now registered.
    pub back: Vec<PublicId>,
    /// Whether members are apart now: one is overdue and there is someone to be apart from.
    pub apart: bool,
}

#[derive(Default)]
pub(in crate::engine) struct Unregistered {
    /// Members not registered, with when that was first seen.
    since: HashMap<PublicId, Instant>,
    /// Members already reported overdue.
    reported: HashSet<PublicId>,
    /// Whether the host is shown the warning now.
    pub shown: bool,
}

impl Unregistered {
    /// Compares `others` (everyone in the call but the host) with the keys `registered` on
    /// the rendezvous at `now`.
    pub fn check(&mut self, others: &[PublicId], registered: &[PublicId], now: Instant) -> Change {
        let registered: HashSet<&PublicId> = registered.iter().collect();
        let mut change = Change::default();
        self.since.retain(|member, _| others.contains(member));
        self.reported.retain(|member| others.contains(member));
        for member in others {
            if registered.contains(member) {
                self.since.remove(member);
                if self.reported.remove(member) {
                    change.back.push(*member);
                }
                continue;
            }
            let since = *self.since.entry(*member).or_insert(now);
            if now.duration_since(since) >= GRACE && self.reported.insert(*member) {
                change.late.push(*member);
            }
        }
        change.apart = !self.reported.is_empty() && others.len() >= 2;
        change
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(n: u8) -> PublicId {
        PublicId([n; 32])
    }

    #[test]
    fn a_member_gets_the_grace_period_then_is_reported_once() {
        let mut watch = Unregistered::default();
        let start = Instant::now();
        let others = [key(1), key(2)];
        let registered = [key(1)];
        let change = watch.check(&others, &registered, start);
        assert!(
            change.late.is_empty() && !change.apart,
            "still within the grace period"
        );
        let change = watch.check(&others, &registered, start + GRACE);
        assert_eq!(change.late, vec![key(2)]);
        assert!(change.apart);
        let change = watch.check(&others, &registered, start + GRACE * 2);
        assert!(change.late.is_empty(), "reported once");
        assert!(change.apart, "still apart");
    }

    #[test]
    fn registering_late_is_reported_and_ends_apart() {
        let mut watch = Unregistered::default();
        let start = Instant::now();
        let others = [key(1), key(2)];
        watch.check(&others, &[key(1)], start);
        watch.check(&others, &[key(1)], start + GRACE);
        let change = watch.check(&others, &[key(1), key(2)], start + GRACE * 2);
        assert_eq!(change.back, vec![key(2)]);
        assert!(!change.apart);
    }

    #[test]
    fn one_other_member_is_never_apart_and_leavers_are_forgotten() {
        let mut watch = Unregistered::default();
        let start = Instant::now();
        let change = watch.check(&[key(1)], &[], start + GRACE);
        assert!(!change.apart, "nobody to be apart from");
        watch.check(&[key(1)], &[], start + GRACE * 2);
        let change = watch.check(&[key(3), key(4)], &[key(3), key(4)], start + GRACE * 3);
        assert!(
            change.back.is_empty(),
            "a member who left is not reported back"
        );
        assert!(!change.apart);
    }
}
