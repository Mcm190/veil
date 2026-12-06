//! Find and dismiss reminders for scheduled meetings.

use super::{Due, LATE, MAX_REMINDER, Store, hosting};
use mailcraft_model::Id;
use mailcraft_time::{Date, DateTime};

pub(super) struct DueCache {
    minute: DateTime,
    candidates: Vec<Candidate>,
}

struct Candidate {
    due: Due,
    start: DateTime,
    reminder: i64,
    late: i64,
}

impl Store {
    /// Meetings whose reminder time has come and that have not ended (or are no more than
    /// [`LATE`] minutes in), not dismissed, soonest first.
    pub fn due(&mut self, now: DateTime) -> Vec<Due> {
        let minute = DateTime { second: 0, ..now };
        if self
            .due_cache
            .as_ref()
            .is_none_or(|cache| cache.minute != minute)
        {
            self.due_cache = Some(DueCache {
                minute,
                candidates: self.reminder_candidates(minute),
            });
        }
        let mut due: Vec<_> = self
            .due_cache
            .iter()
            .flat_map(|cache| &cache.candidates)
            .filter_map(|candidate| {
                let minutes = now.minutes_until(candidate.start);
                (minutes <= candidate.reminder && minutes >= candidate.late).then(|| Due {
                    minutes,
                    ..candidate.due.clone()
                })
            })
            .collect();
        due.sort_by_key(|d| (d.minutes, d.id));
        due
    }

    fn reminder_candidates(&self, minute: DateTime) -> Vec<Candidate> {
        let from = minute.date.add_days(-1);
        // Far enough ahead for the longest reminder a meeting keeps.
        let to = minute
            .date
            .add_days(i64::from(MAX_REMINDER / (24 * 60)) + 1);
        // Imports can start on any second. Expand recurrences once per minute and keep
        // occurrences which can be due at some point in that minute.
        let last_second = DateTime {
            second: 59,
            ..minute
        };
        self.events
            .iter()
            .filter(|e| !e.cancelled)
            .filter_map(|e| Some((e, i64::from(e.reminder_minutes?))))
            .flat_map(|(event, reminder)| {
                let late = -(LATE.min(event.duration_minutes()));
                event
                    .occurrences(from, to)
                    .into_iter()
                    .filter_map(move |at| {
                        let minutes = minute.minutes_until(at.start);
                        let wanted =
                            minutes >= late && last_second.minutes_until(at.start) <= reminder;
                        (wanted && !self.dismissed.contains(&(event.id, at.day))).then(|| {
                            Candidate {
                                due: Due {
                                    id: event.id,
                                    day: at.day,
                                    title: event.title.clone(),
                                    minutes,
                                    hosting: hosting(event),
                                },
                                start: at.start,
                                reminder,
                                late,
                            }
                        })
                    })
            })
            .collect()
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
