//! Find and dismiss reminders for scheduled meetings.

use super::{CAPSULE_LEAD, Due, LATE, Store, hosting, sharing::occurrence_instants, zone};
use mailcraft_model::Id;
use mailcraft_time::{Date, Timestamp, Zone};

pub(super) struct DueCache {
    minute: Timestamp,
    here: Zone,
    candidates: Vec<Candidate>,
}

struct Candidate {
    due: Due,
    from: Timestamp,
    until: Timestamp,
}

impl Store {
    /// Meetings whose reminder time has come and that have not ended (or are no more than
    /// [`LATE`] minutes in), not dismissed, soonest first.
    pub fn due(&mut self, now: Timestamp) -> Vec<Due> {
        self.due_in(now, zone())
    }

    pub(super) fn due_in(&mut self, now: Timestamp, here: Zone) -> Vec<Due> {
        let minute = now.div_euclid(60) * 60;
        if self
            .due_cache
            .as_ref()
            .is_none_or(|cache| cache.minute != minute || cache.here != here)
        {
            self.due_cache = Some(DueCache {
                minute,
                here,
                candidates: self.reminder_candidates(minute, here),
            });
        }
        self.due_cache
            .iter()
            .flat_map(|cache| &cache.candidates)
            .filter(|candidate| (candidate.from..=candidate.until).contains(&now))
            .map(|candidate| candidate.due.clone())
            .collect()
    }

    fn reminder_candidates(&self, minute: Timestamp, here: Zone) -> Vec<Candidate> {
        let from = here.wall(minute - LATE * 60).date;
        let to = here.wall(minute + i64::from(CAPSULE_LEAD) * 60 + 59).date;
        let mut candidates: Vec<_> = self
            .occurrences(from, to, here)
            .filter_map(|shown| {
                let event = shown.event;
                let at = shown.at;
                let reminder = i64::from(event.reminder_minutes?.min(CAPSULE_LEAD)) * 60;
                let (start, end) = occurrence_instants(event, at.day, (at.start, at.end), here);
                let from = start - reminder;
                let until = (start + LATE * 60).min((end - 1).max(start));
                (from <= minute + 59
                    && until >= minute
                    && !self.dismissed.contains(&(event.id, at.day)))
                .then(|| Candidate {
                    due: Due {
                        id: event.id,
                        day: at.day,
                        title: event.title.clone(),
                        start: at.start,
                        starts_at: start,
                        hosting: hosting(event),
                    },
                    from,
                    until,
                })
            })
            .collect();
        candidates.sort_by_key(|c| (c.due.starts_at, c.due.id));
        candidates
    }

    pub fn dismiss(&mut self, id: Id, day: Date) {
        if self.dismissed.insert((id, day))
            && let Some(cache) = &mut self.due_cache
        {
            cache
                .candidates
                .retain(|candidate| (candidate.due.id, candidate.due.day) != (id, day));
        }
    }
}
