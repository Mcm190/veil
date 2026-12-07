//! Find and dismiss reminders for scheduled meetings.

use super::{Due, LATE, MAX_REMINDER, Store, hosting, zone};
use mailcraft_model::Id;
use mailcraft_time::{Date, DateTime, Zone};

pub(super) struct DueCache {
    minute: DateTime,
    here: Zone,
    candidates: Vec<Candidate>,
}

struct Candidate {
    due: Due,
    from: i64,
    until: i64,
}

impl Store {
    /// Meetings whose reminder time has come and that have not ended (or are no more than
    /// [`LATE`] minutes in), not dismissed, soonest first.
    pub fn due(&mut self, now: DateTime) -> Vec<Due> {
        self.due_in(now, zone())
    }

    pub(super) fn due_in(&mut self, now: DateTime, here: Zone) -> Vec<Due> {
        let minute = DateTime { second: 0, ..now };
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
        let now = now.civil_seconds();
        self.due_cache
            .iter()
            .flat_map(|cache| &cache.candidates)
            .filter(|candidate| (candidate.from..=candidate.until).contains(&now))
            .map(|candidate| candidate.due.clone())
            .collect()
    }

    fn reminder_candidates(&self, minute: DateTime, here: Zone) -> Vec<Candidate> {
        let from = minute.date.add_days(-1);
        let to = minute
            .date
            .add_days(i64::from(MAX_REMINDER / (24 * 60)) + 1);
        let seconds = minute.civil_seconds();
        let mut candidates: Vec<_> = self
            .occurrences(from, to, here)
            .filter_map(|shown| {
                let event = shown.event;
                let at = shown.at;
                let reminder = i64::from(event.reminder_minutes?) * 60;
                let start = at.start.civil_seconds();
                let end = at.end.civil_seconds();
                let from = start - reminder;
                let until = (start + LATE * 60).min((end - 1).max(start));
                (from <= seconds + 59
                    && until >= seconds
                    && !self.dismissed.contains(&(event.id, at.day)))
                .then(|| Candidate {
                    due: Due {
                        id: event.id,
                        day: at.day,
                        title: event.title.clone(),
                        start: at.start,
                        hosting: hosting(event),
                    },
                    from,
                    until,
                })
            })
            .collect();
        candidates.sort_by_key(|c| (c.due.start, c.due.id));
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
