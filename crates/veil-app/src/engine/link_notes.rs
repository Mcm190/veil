//! Log lines for each member's media link: when it comes up, and once if it has not.
//!
//! Purpose: two guests who cannot link to each other see only "Guest" and a key prefix, and
//! the side that waits to be dialled logs nothing of its own (`MediaSession::apply` returns
//! failures to the dialling side only). [`LinkNotes`] gives both sides a line, so a log
//! shows which links came up, how, and which never did.
//!
//! Invariants:
//! - At most one "linked" and one "no link" line per member per epoch it joins, so a link that
//!   never comes up cannot fill the log. Drops and redials are `session.rs`'s own lines.
//! - Holds device keys only, never names.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use veil_call::Path;
use veil_security::PublicId;

use super::short;

/// How long a member may stay unlinked before the log says so. A hole punch takes a few
/// seconds, and the relay starts after it.
pub const NO_LINK_AFTER: Duration = Duration::from_secs(20);

#[derive(Default)]
pub struct LinkNotes {
    /// Members not linked yet, since when.
    waiting: HashMap<PublicId, Instant>,
    /// Waiting members already noted as unlinked.
    noted: HashSet<PublicId>,
    /// Members linked at least once.
    linked: HashSet<PublicId>,
}

impl LinkNotes {
    /// A new epoch's other members. Newcomers start waiting; those who left are forgotten.
    pub fn members(&mut self, others: &[PublicId], now: Instant) {
        let current: HashSet<PublicId> = others.iter().copied().collect();
        self.waiting.retain(|d, _| current.contains(d));
        self.noted.retain(|d| current.contains(d));
        self.linked.retain(|d| current.contains(d));
        for device in others {
            if !self.linked.contains(device) {
                self.waiting.entry(*device).or_insert(now);
            }
        }
    }

    /// The lines to log, given the links up now. Through a forwarder every member is reached
    /// on its one link, which is keyed by the forwarder.
    pub fn update(&mut self, paths: &HashMap<PublicId, Path>, now: Instant) -> Vec<String> {
        let forwarded = paths
            .values()
            .any(|p| *p == Path::Forwarder)
            .then_some(Path::Forwarder);
        let mut lines = Vec::new();
        let mut waiting: Vec<(PublicId, Instant)> =
            self.waiting.iter().map(|(d, at)| (*d, *at)).collect();
        // Key order, so the lines come out the same way each time.
        waiting.sort_by_key(|(d, _)| d.0);
        for (device, since) in waiting {
            let waited = now.saturating_duration_since(since);
            if let Some(path) = paths.get(&device).copied().or(forwarded) {
                lines.push(format!(
                    "call: linked to {} ({}) after {waited:.1?}",
                    short(&device),
                    how(path)
                ));
                self.waiting.remove(&device);
                self.noted.remove(&device);
                self.linked.insert(device);
            } else if waited >= NO_LINK_AFTER && self.noted.insert(device) {
                lines.push(format!(
                    "call: no link to {} after {}s: neither a direct dial, a punch through \
                     the rendezvous nor its relay worked",
                    short(&device),
                    waited.as_secs()
                ));
            }
        }
        lines
    }
}

fn how(path: Path) -> &'static str {
    match path {
        Path::Direct => "direct",
        Path::Punched => "punched",
        Path::Relayed => "relayed",
        Path::Forwarder => "forwarder",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(n: u8) -> PublicId {
        PublicId([n; 32])
    }

    #[test]
    fn a_link_is_noted_once_when_it_comes_up() {
        let start = Instant::now();
        let mut notes = LinkNotes::default();
        notes.members(&[key(1)], start);
        assert!(notes.update(&HashMap::new(), start).is_empty());
        let up = HashMap::from([(key(1), Path::Punched)]);
        let lines = notes.update(&up, start + Duration::from_secs(3));
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("punched"), "{lines:?}");
        assert!(notes.update(&up, start + Duration::from_secs(4)).is_empty());
        // A later epoch with the same member does not note it again.
        notes.members(&[key(1)], start + Duration::from_secs(5));
        assert!(notes.update(&up, start + Duration::from_secs(6)).is_empty());
    }

    #[test]
    fn a_link_that_never_comes_up_is_noted_once() {
        let start = Instant::now();
        let mut notes = LinkNotes::default();
        notes.members(&[key(1), key(2)], start);
        let up = HashMap::from([(key(1), Path::Direct)]);
        assert_eq!(notes.update(&up, start).len(), 1);
        let late = start + NO_LINK_AFTER;
        let lines = notes.update(&up, late);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].starts_with("call: no link to"), "{lines:?}");
        assert!(notes.update(&up, late + Duration::from_secs(30)).is_empty());
        // Coming up later still says so.
        let both = HashMap::from([(key(1), Path::Direct), (key(2), Path::Relayed)]);
        let lines = notes.update(&both, late + Duration::from_secs(31));
        assert!(
            lines.len() == 1 && lines[0].contains("relayed"),
            "{lines:?}"
        );
    }

    #[test]
    fn a_forwarder_link_reaches_everyone() {
        let start = Instant::now();
        let mut notes = LinkNotes::default();
        notes.members(&[key(1), key(2)], start);
        let up = HashMap::from([(key(9), Path::Forwarder)]);
        let lines = notes.update(&up, start + NO_LINK_AFTER);
        assert!(
            lines.len() == 2 && lines.iter().all(|l| l.contains("forwarder")),
            "{lines:?}"
        );
    }

    #[test]
    fn someone_who_left_is_forgotten() {
        let start = Instant::now();
        let mut notes = LinkNotes::default();
        notes.members(&[key(1)], start);
        notes.members(&[], start);
        assert!(
            notes
                .update(&HashMap::new(), start + NO_LINK_AFTER)
                .is_empty()
        );
    }
}
