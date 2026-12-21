//! Which meetings fall on which days: the views' queries, with their caches.

use super::*;

mod counted;

impl Store {
    /// Every occurrence from `from` to `to` (inclusive), in start order.
    pub fn between(&self, from: Date, to: Date) -> Vec<Shown<'_>> {
        self.between_in(from, to, zone())
    }

    pub(in crate::calendar) fn between_in(
        &self,
        from: Date,
        to: Date,
        here: Zone,
    ) -> Vec<Shown<'_>> {
        let mut shown: Vec<_> = self.occurrences(from, to, here).collect();
        shown.sort_by_key(|s| (s.at.start, s.at.end, s.event.id));
        shown
    }

    /// The days from `from` to `to` with any part of a meeting: one over several days marks
    /// each of them, as the grid draws it on each.
    pub fn days_with_meetings(&mut self, from: Date, to: Date, here: Zone) -> &HashSet<Date> {
        let range = Some((from, to, here));
        if self.meeting_days_cache.range != range {
            let mut days = HashSet::new();
            for shown in self.occurrences(from, to, here) {
                let first = shown.at.start.date.max(from);
                let last = last_day(shown.at.start, shown.at.end).min(to);
                for offset in 0..=first.days_until(last) {
                    days.insert(first.add_days(offset));
                }
            }
            self.meeting_days_cache = MeetingDaysCache { range, days };
        }
        &self.meeting_days_cache.days
    }

    pub fn remaining_today(
        &self,
        now: Timestamp,
        here: Zone,
    ) -> impl Iterator<Item = (Shown<'_>, bool)> {
        let today = here.wall(now).date;
        let mut meetings: Vec<_> = self
            .occurrences(today, today, here)
            .filter_map(|shown| {
                let at = shown.at;
                let (start, end) =
                    occurrence_instants(shown.event, at.day, (at.start, at.end), here);
                (end > now).then_some((start, shown))
            })
            .collect();
        meetings.sort_by_key(|(start, shown)| (*start, shown.event.id));
        meetings
            .into_iter()
            .map(move |(start, shown)| (shown, start <= now))
    }

    pub(in crate::calendar) fn occurrences(
        &self,
        from: Date,
        to: Date,
        here: Zone,
    ) -> impl Iterator<Item = Shown<'_>> {
        let range = (from, to, here);
        let mut entries = self.occurrence_cache.ranges.borrow_mut();
        let cached = entries
            .iter()
            .position(|(key, _)| *key == range)
            .and_then(|index| entries.remove(index))
            .unwrap_or_else(|| (range, self.expand_occurrences(from, to, here)));
        let shown = cached
            .1
            .iter()
            .map(|&(index, at)| Shown {
                event: &self.events[index],
                at,
            })
            .collect::<Vec<_>>();
        entries.push_front(cached);
        entries.truncate(5); // Today, reminders, grid, upcoming and the mini-month.
        shown.into_iter()
    }

    fn expand_occurrences(&self, from: Date, to: Date, here: Zone) -> CachedOccurrences {
        let mut expanded = Vec::new();
        let window_start = DateTime::at_midnight(from);
        let window_end = DateTime::at_midnight(to).add_days(1);
        let offset_at = |ts| here.offset_at(ts);
        for (index, event) in self.events.iter().enumerate().filter(|(_, e)| !e.cancelled) {
            if let Some(original) = hosted_zone(event) {
                let (start, end) = event.instants(&|ts| original.offset_at(ts));
                let (start, end) = (here.wall(start), here.wall(end));
                if start < window_end && (end > window_start || start >= window_start) {
                    expanded.push((
                        index,
                        Occurrence {
                            event: event.id,
                            start,
                            end,
                            day: event.start.date,
                        },
                    ));
                }
                continue;
            }
            let mut adjusted;
            let event = if let Some(rule) = event.recurrence.as_ref().filter(|rule| {
                rule.count.is_some()
                    && match rule.freq {
                        Freq::Daily => !rule.by_day.is_empty(),
                        Freq::Monthly | Freq::Yearly => rule.nth == Some(5),
                        Freq::Weekly => false,
                    }
            }) {
                let first = event.zone().map_or(event.start.date, |original| {
                    original.wall(event.instants(&offset_at).0).date
                });
                let bounded = if rule.freq == Freq::Daily {
                    counted_daily_rule(rule, first)
                } else {
                    let mut ends = self.occurrence_cache.count_ends.borrow_mut();
                    let end = *ends
                        .entry((index, first))
                        .or_insert_with(|| counted::fifth_weekday_end(rule, first));
                    end.map(|end| Recurrence {
                        count: None,
                        until: Some(end),
                        ..rule.clone()
                    })
                };
                let Some(bounded) = bounded else {
                    continue;
                };
                adjusted = event.clone();
                adjusted.recurrence = Some(bounded);
                &adjusted
            } else {
                event
            };
            expanded.extend(event.occurrences_in(from, to, &offset_at).into_iter().map(
                |mut at| {
                    // MailCraft's non-zoned expansion rounds the length to whole minutes.
                    if event.recurrence.is_none() || event.zone().is_none() {
                        at.end = event.end.add_days(event.start.date.days_until(at.day));
                    }
                    (index, at)
                },
            ));
        }
        expanded
    }
}

/// The weekday filter repeats after seven daily steps. Calculate the last counted
/// occurrence directly so MailCraft can skip to the window. EXDATE still consumes COUNT.
pub(super) fn counted_daily_rule(rule: &Recurrence, first: Date) -> Option<Recurrence> {
    let last = i64::from(rule.count?.checked_sub(1)?);
    let step = i64::from(rule.interval.clamp(1, 1000));
    let first_weekday = i64::from(first.weekday().index());
    let hits: Vec<_> = (0..7)
        .filter(|n| {
            rule.by_day
                .iter()
                .any(|day| i64::from(day.index()) == (first_weekday + n * step).rem_euclid(7))
        })
        .collect();
    let hits_per_cycle = hits.len() as i64;
    if hits_per_cycle == 0 {
        return None;
    }
    let period = (last / hits_per_cycle)
        .saturating_mul(7)
        .saturating_add(hits[(last % hits_per_cycle) as usize]);
    let last_day = first.add_days(period.saturating_mul(step));
    Some(Recurrence {
        count: None,
        until: Some(rule.until.map_or(last_day, |until| until.min(last_day))),
        ..rule.clone()
    })
}
